use anyhow::Result;
use async_openai::{Client, config::OpenAIConfig};
use std::env;
use std::sync::Arc;

use crate::api::{self, Message};
use std::path::Path;

use crate::events::{AgentEvent, Reporter};
use crate::machine::Machine;
use crate::skills::Skill;
use crate::task::Artifact;
use crate::tools::{self, CHAT_TOOLS, SUBAGENT_TOOLS, ToolCall, ToolInput, ToolName, ToolOutput};
use crate::workspace::Workspace;

#[derive(Clone)]
pub struct AgentContext {
    pub tools: Vec<ToolName>,
    pub skills: Vec<Skill>,
    pub client: Client<OpenAIConfig>,
    /// The model every request goes to, like `anthropic/claude-haiku-4.5`.
    pub model: String,
    /// 0 for the main agent, 1 for a subagent started by a forked skill, and so on.
    pub depth: usize,
    /// Where progress events go: stderr in the CLI, a channel for a UI.
    pub reporter: Reporter,
    pub workspace: Arc<Workspace>,
    pub machine: Machine,
}
impl AgentContext {
    pub fn new(
        client: &Client<OpenAIConfig>,
        model: String,
        reporter: Reporter,
        workspace: Arc<Workspace>,
        machine: Machine,
    ) -> Self {
        // Build list of skill paths: project-specific first, then global
        let mut skill_paths: Vec<&Path> = vec![Path::new(".claude/skills")];
        let home_skills_path;
        
        // Try to add global skills from ~/.agents/skills
        if let Ok(home) = env::var("HOME") {
            let path_str = format!("{}/.agents/skills", home);
            if Path::new(&path_str).is_dir() {
                home_skills_path = path_str;
                skill_paths.push(Path::new(&home_skills_path));
            }
        }

        AgentContext {
            tools: CHAT_TOOLS.to_vec(),
            skills: Skill::scan_skills(&skill_paths),
            client: client.clone(),
            model,
            depth: 0,
            reporter,
            workspace,
            machine,
        }
    }

    pub fn fork(&self) -> AgentContext {
        AgentContext {
            skills: Vec::new(),
            tools: self
                .tools
                .iter()
                .filter(|tool| SUBAGENT_TOOLS.contains(tool))
                .copied()
                .collect(),
            depth: self.depth + 1,
            ..self.clone()
        }
    }

    pub fn initial_messages(&self) -> Vec<Message> {
        let mut messages = Vec::new();
        if !self.skills.is_empty() {
            messages.push(Message::System {
                content: build_skill_prompt(&self.skills),
            });
        }
        messages
    }

    pub fn push_prompt(&self, messages: &mut Vec<Message>, prompt: String) {
        let expanded = expand_prompt(prompt.clone(), &self.skills);
        if expanded != [prompt] {
            self.reporter.report(AgentEvent::SlashExpanded {
                count: expanded.len(),
            });
        }
        messages.extend(
            expanded
                .into_iter()
                .map(|content| Message::User { content: content.into() }),
        );
    }
}

pub async fn run(
    client: &Client<OpenAIConfig>,
    model: String,
    prompt: String,
    workspace: Arc<Workspace>,
    machine: Machine,
) -> Result<Option<String>> {
    let ctx = AgentContext::new(client, model, Reporter::Stderr, workspace, machine);
    let mut messages = ctx.initial_messages();
    ctx.push_prompt(&mut messages, prompt);
    Ok(agent_loop(&mut messages, &ctx).await?.into_answer())
}

pub enum LoopEnd {
    Answer(Option<String>),
    Finished {
        summary: String,
        artifacts: Vec<Artifact>,
    },
}

impl LoopEnd {
    pub fn into_answer(self) -> Option<String> {
        match self {
            LoopEnd::Answer(answer) => answer,
            LoopEnd::Finished { summary, .. } => Some(summary),
        }
    }
}

pub async fn agent_loop(messages: &mut Vec<Message>, ctx: &AgentContext) -> Result<LoopEnd> {
    let tool_definitions = tools::definitions_for(&ctx.tools);
    loop {
        let reply = api::complete(&ctx.client, &ctx.model, messages, &tool_definitions, |text| {
            ctx.reporter.report(AgentEvent::TextDelta { depth: ctx.depth, text });
        })
        .await?;

        if reply.tool_calls.is_empty() {
            let answer = reply.content.clone();
            messages.push(Message::Assistant(reply));
            return Ok(LoopEnd::Answer(answer));
        }

        // Text the model writes next to its tool calls, like "I'll check the file first".
        if let Some(text) = reply
            .content
            .as_deref()
            .filter(|text| !text.trim().is_empty())
        {
            ctx.reporter.report(AgentEvent::ModelNote {
                depth: ctx.depth,
                text: text.to_string(),
            });
        }

        let outputs = futures::future::join_all(reply.tool_calls.iter().map(|call| call.execute(ctx))).await;
        let finished = accepted_finish(&reply.tool_calls, ctx);
        let tool_call_ids: Vec<String> = reply.tool_calls.iter().map(|call| call.id.clone()).collect();
        messages.push(Message::Assistant(reply));
        add_tool_outputs(messages, tool_call_ids, outputs);
        if let Some(finished) = finished {
            return Ok(finished);
        }
    }
}

/// Tool results must come right after the call that asked for them; screenshots follow as a user message,
/// since tool results can only hold text.
fn add_tool_outputs(messages: &mut Vec<Message>, tool_call_ids: Vec<String>, outputs: Vec<ToolOutput>) {
    let mut screenshots = Vec::new();
    for (tool_call_id, output) in tool_call_ids.into_iter().zip(outputs) {
        if let Some(image) = output.image {
            screenshots.push(image);
        }
        messages.push(Message::Tool {
            tool_call_id,
            content: output.text,
        });
    }
    if let Some(newest) = screenshots.pop() {
        api::forget_old_screenshots(messages);
        messages.push(Message::screenshot("Here is the screenshot you took of the browser.".to_string(), newest));
    }
}

fn accepted_finish(calls: &[ToolCall], ctx: &AgentContext) -> Option<LoopEnd> {
    if !ctx.tools.contains(&ToolName::Finish) {
        return None;
    }
    calls.iter().find_map(|call| match ToolInput::from_call(&call.function) {
        Ok(ToolInput::Finish(finish)) => {
            let artifacts = finish.check(&ctx.workspace).ok()?;
            Some(LoopEnd::Finished {
                summary: finish.summary,
                artifacts,
            })
        }
        _ => None,
    })
}

fn build_skill_prompt(skills: &[Skill]) -> String {
    let mut prompt = String::from("You have access to the following skills:\n\n");
    for skill in skills {
        let (Some(name), Some(description)) = (skill.name(), skill.description()) else {
            continue;
        };
        prompt.push_str(&format!("- {}: {}\n", name, description));
    }

    prompt.push_str(
        "\nIf a skill matches the user's request, call the Skill tool with its name \
     and follow the instructions it returns.\n",
    );
    prompt
}
fn expand_prompt(prompt: String, skills: &[Skill]) -> Vec<String> {
    let mut remaining = prompt.as_str();
    let mut found: Vec<&Skill> = Vec::new();

    loop {
        remaining = remaining.trim_start();
        let (word, rest) = remaining
            .split_once(char::is_whitespace)
            .unwrap_or((remaining, ""));

        let Some(name) = word.strip_prefix('/') else {
            break;
        };
        let Some(skill) = skills.iter().find(|skill| skill.name() == Some(name)) else {
            break;
        };
        found.push(skill);
        remaining = rest;
    }

    if found.is_empty() {
        return vec![prompt];
    }

    let arguments = remaining.trim();
    found
        .iter()
        .map(|skill| Skill::substitute_arguments(&skill.body, arguments))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn skill(name: &str, description: &str, body: &str) -> Skill {
        Skill {
            frontmatter: HashMap::from([
                ("name".to_string(), name.to_string()),
                ("description".to_string(), description.to_string()),
            ]),
            body: body.to_string(),
            dir: PathBuf::from(format!(".claude/skills/{name}")),
        }
    }

    fn fruit_skills() -> Vec<Skill> {
        vec![
            skill(
                "apple",
                "Deploys apple",
                "Add this exact line to your response: apple-$ARGUMENTS",
            ),
            skill(
                "grape",
                "Tests grape",
                "Add this exact line to your response: grape-$ARGUMENTS",
            ),
        ]
    }

    fn expand(prompt: &str) -> Vec<String> {
        expand_prompt(prompt.to_string(), &fruit_skills())
    }

    // A slash command sends only the filled-in body, without `render`'s header.
    const APPLE: &str = "Add this exact line to your response: apple-";
    const GRAPE: &str = "Add this exact line to your response: grape-";

    const SKILL_TOOL_HINT: &str = "\nIf a skill matches the user's request, call the Skill tool \
        with its name and follow the instructions it returns.\n";

    // ---------- build_skill_prompt ----------

    #[test]
    fn skill_prompt_lists_name_and_description() {
        assert_eq!(
            build_skill_prompt(&fruit_skills()),
            format!(
                "You have access to the following skills:\n\n- apple: Deploys apple\n- grape: Tests grape\n{SKILL_TOOL_HINT}"
            )
        );
    }

    #[test]
    fn skill_prompt_skips_skill_without_description() {
        let mut skills = fruit_skills();
        skills[1].frontmatter.remove("description");

        assert_eq!(
            build_skill_prompt(&skills),
            format!(
                "You have access to the following skills:\n\n- apple: Deploys apple\n{SKILL_TOOL_HINT}"
            )
        );
    }

    // ---------- expand_prompt: not a skill ----------

    #[test]
    fn plain_prompt_is_unchanged() {
        assert_eq!(expand("fix the bug"), vec!["fix the bug"]);
    }

    #[test]
    fn slash_in_the_middle_is_unchanged() {
        assert_eq!(expand("hello /apple"), vec!["hello /apple"]);
    }

    #[test]
    fn unknown_skill_is_unchanged() {
        assert_eq!(expand("/nope 4127"), vec!["/nope 4127"]);
    }

    #[test]
    fn lone_slash_is_unchanged() {
        assert_eq!(expand("/"), vec!["/"]);
    }

    #[test]
    fn partial_skill_name_is_unchanged() {
        assert_eq!(expand("/app 4127"), vec!["/app 4127"]);
    }

    #[test]
    fn no_skills_at_all_is_unchanged() {
        assert_eq!(expand_prompt("/apple".to_string(), &[]), vec!["/apple"]);
    }

    // ---------- expand_prompt: one skill ----------

    #[test]
    fn single_skill_without_arguments() {
        assert_eq!(expand("/apple"), vec![APPLE]);
    }

    #[test]
    fn single_skill_with_arguments() {
        assert_eq!(expand("/apple 4127"), vec![format!("{APPLE}4127")]);
    }

    #[test]
    fn skill_body_without_placeholder_gets_arguments_appended() {
        let skills = vec![skill("plain", "No placeholders", "Say hello")];

        assert_eq!(
            expand_prompt("/plain to bob".to_string(), &skills),
            vec!["Say hello\n\nto bob"]
        );
    }

    // ---------- expand_prompt: several skills ----------

    #[test]
    fn consecutive_skills_each_get_the_arguments() {
        assert_eq!(
            expand("/apple /grape 4127"),
            vec![format!("{APPLE}4127"), format!("{GRAPE}4127")]
        );
    }

    #[test]
    fn skill_after_an_argument_is_not_expanded() {
        assert_eq!(
            expand("/apple 4127 /grape"),
            vec![format!("{APPLE}4127 /grape")]
        );
    }

    #[test]
    fn unknown_skill_ends_the_skill_run() {
        assert_eq!(
            expand("/apple /nope 4127"),
            vec![format!("{APPLE}/nope 4127")]
        );
    }

    #[test]
    fn extra_whitespace_between_skills_is_ignored() {
        assert_eq!(
            expand("  /apple   /grape\t4127  "),
            vec![format!("{APPLE}4127"), format!("{GRAPE}4127")]
        );
    }

    #[test]
    fn same_skill_twice_expands_twice() {
        assert_eq!(
            expand("/apple /apple 1"),
            vec![format!("{APPLE}1"), format!("{APPLE}1")]
        );
    }
}
