//! Runs one task from start to finish: make its workspace, run the bot, collect the results.

use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use async_openai::{Client, config::OpenAIConfig};

use crate::agent::{AgentContext, LoopEnd, agent_loop};
use crate::api::Message;
use crate::bots::Bot;
use crate::events::Reporter;
use crate::machine::Machine;
use crate::task::{Artifact, Task, TaskResult};
use crate::tools::ToolName;
use crate::workspace::Workspace;

pub fn workspaces_dir() -> Result<PathBuf> {
    let home = env::var("HOME")
        .context("HOME is not set; shellmate keeps task workspaces in ~/.shellmate/workspaces")?;
    Ok(Path::new(&home).join(".shellmate/workspaces"))
}

pub async fn run_task(
    client: &Client<OpenAIConfig>,
    model: String,
    bot: &Bot,
    task: &Task,
    workspaces: &Path,
    reporter: Reporter,
) -> Result<TaskResult> {
    let workspace = Arc::new(Workspace::create(workspaces, task)?);
    let machine = Machine::Local {
        workdir: workspace.root.clone(),
    };
    let model = bot.model.clone().unwrap_or(model);
    let mut ctx = AgentContext::new(client, model, reporter, workspace.clone(), machine);
    ctx.tools = task_tools(bot);

    let mut messages = vec![Message::System {
        content: task_instructions(&workspace, bot),
    }];
    messages.extend(ctx.initial_messages());
    ctx.push_prompt(&mut messages, task.prompt.clone());

    let (summary, artifacts) = match agent_loop(&mut messages, &ctx).await? {
        LoopEnd::Finished { summary, artifacts } => (summary, artifacts),
        LoopEnd::Answer(answer) => (answer.unwrap_or_default(), Vec::new()),
    };
    collect(&workspace, summary, artifacts)
}

fn collect(workspace: &Workspace, summary: String, mut artifacts: Vec<Artifact>) -> Result<TaskResult> {
    if let Some(code_changes) = workspace.commit_changes(&summary)? {
        artifacts.push(code_changes);
    }
    Ok(TaskResult {
        workspace: workspace.root.clone(),
        summary,
        artifacts,
        sources: Vec::new(),
    })
}

fn task_tools(bot: &Bot) -> Vec<ToolName> {
    let mut tools = bot.tools.clone();
    if !tools.contains(&ToolName::Finish) {
        tools.push(ToolName::Finish);
    }
    tools
}

fn task_instructions(workspace: &Workspace, bot: &Bot) -> String {
    let mut instructions = String::from(
        "You are working on a task in your own private workspace. \
         Your shell starts in the workspace folder; use paths relative to it.\n\
         - inputs/ holds the files you were given. Do not change them.\n",
    );
    if workspace.branch.is_some() {
        instructions.push_str(
            "- repo/ is your own copy of the project. Edit it freely; your changes are handed back automatically.\n",
        );
    }
    instructions.push_str(
        "- Save everything you deliver (reports, tables, images) in out/.\n\
         When you are done, call the Finish tool with a short summary and the files in out/ to hand back. \
         If Finish returns an error, fix the problem and call it again.",
    );
    if !bot.instructions.is_empty() {
        instructions.push_str("\n\nYour role:\n");
        instructions.push_str(&bot.instructions);
    }
    instructions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_mention_repo_only_when_there_is_one() {
        let without_repo = Workspace::at(PathBuf::from("/tmp/ws"));
        let with_repo = Workspace {
            root: PathBuf::from("/tmp/ws"),
            branch: Some("bot/tester/task-1".to_string()),
        };

        let bot = Bot::default_bot();
        assert!(!task_instructions(&without_repo, &bot).contains("repo/"));
        assert!(task_instructions(&with_repo, &bot).contains("repo/"));
    }

    #[test]
    fn instructions_explain_out_and_finish() {
        let instructions = task_instructions(&Workspace::at(PathBuf::from("/tmp/ws")), &Bot::default_bot());
        assert!(instructions.contains("out/"));
        assert!(instructions.contains("Finish"));
        assert!(!instructions.contains("Your role"));
    }

    #[test]
    fn instructions_end_with_the_bots_role() {
        let bot = Bot {
            instructions: "You review diffs.".to_string(),
            ..Bot::default_bot()
        };
        let instructions = task_instructions(&Workspace::at(PathBuf::from("/tmp/ws")), &bot);
        assert!(instructions.ends_with("Your role:\nYou review diffs."));
    }

    #[test]
    fn tasks_can_always_finish_but_gain_nothing_else() {
        let bot = Bot {
            tools: vec![ToolName::Read],
            ..Bot::default_bot()
        };
        assert_eq!(task_tools(&bot), [ToolName::Read, ToolName::Finish]);

        let already_has_finish = Bot {
            tools: vec![ToolName::Finish, ToolName::Bash],
            ..Bot::default_bot()
        };
        assert_eq!(task_tools(&already_has_finish), [ToolName::Finish, ToolName::Bash]);
    }
}
