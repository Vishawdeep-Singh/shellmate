//! One chat turn with a jelly working in its own sandbox computer, and the transcript the app shows for it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, bail};
use async_openai::{Client, config::OpenAIConfig};
use serde::Serialize;

use crate::agent::{self, AgentContext};
use crate::api::{ContentPart, Message, UserContent};
use crate::events::Reporter;
use crate::machine::Machine;
use crate::sandbox::Sandbox;
use crate::tools::{SANDBOX_TOOLS, ToolCall, ToolInput};
use crate::workspace::Workspace;

const SANDBOX_HOME: &str = "/workspace";

const TITLE_LENGTH: usize = 48;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum ChatEntry {
    User { text: String },
    Assistant { text: String },
    /// Something the jelly said while working, next to its steps, like "Let me check the second page".
    Note { text: String },
    Tool {
        name: String,
        detail: String,
        /// What the step did in plain words, when the tool says so.
        summary: Option<String>,
        is_failed: bool,
    },
    /// What the jelly saw in its browser, as a `data:` URL.
    Screenshot { src: String },
}

fn system_prompt(today: &str) -> String {
    format!(
        "You are Shellmate, a friendly assistant that does tasks for people. Today is {today}. \
A date without a year means its next occurrence from today.

You have your own Linux computer to work on; the user cannot see it, only your replies. Your shell starts in /workspace and your files must stay inside it. Python 3, Node, git, curl and jq are installed; install more with pip install --user or npm.

For anything on the web, use the Browser tool. It keeps one browser open and lists each page's buttons and fields with ids. Read that listing before every action and only use ids from it; never guess. To search the web, always use Google (https://www.google.com/search?q=...). Only if Google shows a robot check or an \"unusual traffic\" page, use look to confirm it, then search on Bing instead. Prefer sites that are open to visitors (GitHub, Wikipedia, news, company sites). Use look when the listing is not enough, such as captchas, popups, maps or checking a layout.

Work like a careful person:
- Plan the steps, then check each result before the next step.
- If something fails, try at least three different ways (another site, a search, a different route) before saying you can't.
- Be honest. Only present as current what you saw yourself during this task. If you could not get live information, say so plainly in your first sentence. Anything from your own memory must be marked as possibly out of date, and never invent details.

When the result is a list or table, also save it as a file in /workspace/out: a .csv for tables, a .md for written reports. The app shows those files to the user, so do not paste the whole table again; give a short summary of what you found and the most interesting points.

The user is not technical: never mention commands, file paths or tools unless they ask. Keep replies short and plain."
    )
}

async fn today(machine: &Machine) -> Result<String> {
    let output = machine.exec("date '+%A %-d %B %Y'").await?;
    if output.exit_code != Some(0) {
        bail!("could not read the date in the sandbox: {}", output.stderr.trim());
    }
    Ok(output.stdout.trim().to_string())
}

/// The instructions are written fresh every turn, so the date is current and older chats get the newest rules.
fn set_instructions(messages: &mut Vec<Message>, instructions: String) {
    let system = Message::System { content: instructions };
    match messages.first_mut() {
        Some(first @ Message::System { .. }) => *first = system,
        _ => messages.insert(0, system),
    }
}

/// Adds the user's prompt to `messages` and runs the agent in `sandbox` until it answers; `messages` keeps everything said, even on error.
pub async fn reply(
    client: &Client<OpenAIConfig>,
    model: String,
    messages: &mut Vec<Message>,
    prompt: String,
    sandbox: &Sandbox,
    reporter: Reporter,
) -> Result<()> {
    let machine = sandbox.machine();
    set_instructions(messages, system_prompt(&today(&machine).await?));
    let workspace = Arc::new(Workspace::at(PathBuf::from(SANDBOX_HOME)));
    let mut ctx = AgentContext::new(client, model, reporter, workspace, machine);
    ctx.tools = SANDBOX_TOOLS.to_vec();
    ctx.skills = Vec::new();
    ctx.push_prompt(messages, prompt);
    agent::agent_loop(messages, &ctx).await?;
    Ok(())
}

pub fn title_for(prompt: &str) -> String {
    let first_line = prompt.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    if first_line.chars().count() <= TITLE_LENGTH {
        return first_line.to_string();
    }
    let shortened: String = first_line.chars().take(TITLE_LENGTH - 1).collect();
    format!("{}…", shortened.trim_end())
}

pub fn transcript(messages: &[Message]) -> Vec<ChatEntry> {
    let results: HashMap<&str, &str> = messages
        .iter()
        .filter_map(|message| match message {
            Message::Tool { tool_call_id, content } => Some((tool_call_id.as_str(), content.as_str())),
            _ => None,
        })
        .collect();
    messages.iter().flat_map(|message| entries_for(message, &results)).collect()
}

fn entries_for(message: &Message, results: &HashMap<&str, &str>) -> Vec<ChatEntry> {
    match message {
        Message::User {
            content: UserContent::Text(text),
        } => vec![ChatEntry::User { text: text.clone() }],
        Message::User {
            content: UserContent::Parts(parts),
        } => parts
            .iter()
            .filter_map(|part| match part {
                ContentPart::ImageUrl { image_url } => Some(ChatEntry::Screenshot {
                    src: image_url.url.clone(),
                }),
                ContentPart::Text { .. } => None,
            })
            .collect(),
        Message::Assistant(reply) => {
            let text = reply.content.as_deref().map(str::trim).filter(|text| !text.is_empty());
            let said = text.map(|text| {
                if reply.tool_calls.is_empty() {
                    ChatEntry::Assistant { text: text.to_string() }
                } else {
                    ChatEntry::Note { text: text.to_string() }
                }
            });
            let steps = reply.tool_calls.iter().map(|call| step_entry(call, results.get(call.id.as_str()).copied()));
            said.into_iter().chain(steps).collect()
        }
        Message::System { .. } | Message::Tool { .. } => Vec::new(),
    }
}

fn step_entry(call: &ToolCall, result: Option<&str>) -> ChatEntry {
    ChatEntry::Tool {
        name: call.function.name.clone(),
        detail: ToolInput::from_call(&call.function)
            .map(|input| input.detail())
            .unwrap_or_default(),
        summary: result.and_then(step_summary),
        is_failed: result.is_some_and(|result| result.starts_with("error:")),
    }
}

/// The browser starts its results with a plain-language line like `Did: Opened github.com`.
pub fn step_summary(result: &str) -> Option<String> {
    result.lines().next()?.strip_prefix("Did: ").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::AssistantMessage;
    use crate::tools::FunctionCall;

    #[test]
    fn titles_use_the_first_line_and_shorten_long_ones() {
        assert_eq!(title_for("\n  fix the build \nplease"), "fix the build");
        let long = "a".repeat(60);
        let title = title_for(&long);
        assert_eq!(title.chars().count(), TITLE_LENGTH);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn transcript_shows_what_was_said_and_which_tools_ran() {
        let messages = vec![
            Message::System { content: "be nice".into() },
            Message::User { content: "list files".to_string().into() },
            Message::Assistant(AssistantMessage {
                content: Some("Checking.".into()),
                tool_calls: vec![ToolCall {
                    id: "1".into(),
                    kind: "function".into(),
                    function: FunctionCall {
                        name: "Bash".into(),
                        arguments: r#"{"command": "ls"}"#.into(),
                    },
                }],
            }),
            Message::Tool { tool_call_id: "1".into(), content: "a.txt".into() },
            Message::Assistant(AssistantMessage { content: Some("One file: a.txt".into()), tool_calls: vec![] }),
        ];
        assert_eq!(
            transcript(&messages),
            vec![
                ChatEntry::User { text: "list files".into() },
                ChatEntry::Note { text: "Checking.".into() },
                ChatEntry::Tool { name: "Bash".into(), detail: "ls".into(), summary: None, is_failed: false },
                ChatEntry::Assistant { text: "One file: a.txt".into() },
            ]
        );
    }

    #[test]
    fn steps_use_the_browser_summary_and_show_failures() {
        let call = |id: &str, arguments: &str| ToolCall {
            id: id.into(),
            kind: "function".into(),
            function: FunctionCall { name: "Browser".into(), arguments: arguments.into() },
        };
        let messages = vec![
            Message::Assistant(AssistantMessage {
                content: None,
                tool_calls: vec![call("1", r#"{"action": "open", "url": "github.com"}"#), call("2", r#"{"action": "click", "target": "e9"}"#)],
            }),
            Message::Tool { tool_call_id: "1".into(), content: "Did: Opened github.com\nPage: GitHub".into() },
            Message::Tool { tool_call_id: "2".into(), content: "error: there is no element e9".into() },
        ];
        assert_eq!(
            transcript(&messages),
            vec![
                ChatEntry::Tool {
                    name: "Browser".into(),
                    detail: "open github.com".into(),
                    summary: Some("Opened github.com".into()),
                    is_failed: false,
                },
                ChatEntry::Tool { name: "Browser".into(), detail: "click e9".into(), summary: None, is_failed: true },
            ]
        );
    }
}
