//! The `shellmate` command: one-shot prompts with -p, and `shellmate task` for bots.

use anyhow::{Context, Result};
use clap::{CommandFactory, Parser, Subcommand};
use std::path::PathBuf;
use std::sync::Arc;
use std::env;

use shellmate::bots::Bot;
use shellmate::events::Reporter;
use shellmate::machine::Machine;
use shellmate::store::{self, Store};
use shellmate::task::{Task, TaskInput};
use shellmate::workspace::Workspace;
use shellmate::{agent, api, models, runner, ui};

#[derive(Parser)]
#[command(author, version, about)]
struct Args {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(short = 'p', long)]
    prompt: Option<String>,
    /// The model to use, like anthropic/claude-sonnet-4.5
    #[arg(short = 'm', long, default_value = models::DEFAULT_MODEL, global = true)]
    model: String,
}

#[derive(Subcommand)]
enum Command {
    /// Give a bot a task to do in its own workspace, and print what it brings back
    Task {
        prompt: String,
        /// A file to hand the bot; repeat for more files
        #[arg(long = "input", value_name = "FILE")]
        inputs: Vec<PathBuf>,
        /// A git repository the bot works on, in its own copy
        #[arg(long)]
        repo: Option<PathBuf>,
        /// The bot to use, as named in the Shellmate app. Its model wins over -m
        #[arg(long)]
        bot: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.command.is_none() && args.prompt.is_none() {
        Args::command().print_help()?;
        return Ok(());
    }

    let client = api::openrouter_client()?;

    if let Some(Command::Task {
        prompt,
        inputs,
        repo,
        bot,
    }) = args.command
    {
        let bot = match bot {
            Some(name) => {
                Store::open(&store::default_path()?)?
                    .find_bot(&name)?
                    .with_context(|| format!("no bot named {name}; create it in the Shellmate app"))?
                    .bot
            }
            None => Bot::default_bot(),
        };
        let inputs = repo
            .into_iter()
            .map(TaskInput::Repo)
            .chain(inputs.into_iter().map(TaskInput::File))
            .collect();
        let task = Task::new(&bot.name, prompt, inputs);
        let workspaces = runner::workspaces_dir()?;
        let result =
            runner::run_task(&client, args.model, &bot, &task, &workspaces, Reporter::Stderr).await?;
        ui::print_task_result(&result);
        return Ok(());
    }

    let Some(prompt) = args.prompt else {
        return Ok(());
    };
    let workdir = env::current_dir().context("could not read the current directory")?;
    let workspace = Arc::new(Workspace::at(workdir.clone()));
    let machine = Machine::Local { workdir };

    if let Some(answer) = agent::run(&client, args.model, prompt, workspace, machine).await? {
        ui::print_answer(&answer);
    }
    Ok(())
}
