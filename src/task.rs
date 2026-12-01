//! A piece of work given to one bot, and the results it brings back.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct Task {
    pub id: String,
    pub bot: String,
    pub prompt: String,
    pub inputs: Vec<TaskInput>,
    pub status: TaskStatus,
}

impl Task {
    pub fn new(bot: &str, prompt: String, inputs: Vec<TaskInput>) -> Task {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis())
            .unwrap_or_default();
        Task {
            id: format!("task-{millis}"),
            bot: bot.to_string(),
            prompt,
            inputs,
            status: TaskStatus::Queued,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TaskInput {
    Repo(PathBuf),
    File(PathBuf),
}

#[derive(Debug, Clone)]
pub enum TaskStatus {
    Queued,
    Running,
    NeedsYou(String),
    Done(TaskResult),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct TaskResult {
    pub workspace: PathBuf,
    pub summary: String,
    pub artifacts: Vec<Artifact>,
    pub sources: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Artifact {
    pub title: String,
    pub kind: ArtifactKind,
}

#[derive(Debug, Clone)]
pub enum ArtifactKind {
    File(PathBuf),
    Screenshot(PathBuf),
    CodeChanges { branch: String, diff_stat: String },
}
