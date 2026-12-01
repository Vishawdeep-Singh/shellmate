//! Prints what a task brought back: the summary, then each result and where to find it.

use crate::task::{ArtifactKind, TaskResult};

use super::markdown::print_answer;

pub fn print_task_result(result: &TaskResult) {
    print_answer(&result.summary);
    println!();
    for artifact in &result.artifacts {
        match &artifact.kind {
            ArtifactKind::File(path) | ArtifactKind::Screenshot(path) => {
                println!("• {}: {}", artifact.title, path.display());
            }
            ArtifactKind::CodeChanges { branch, diff_stat } => {
                println!("• {} on branch {branch}", artifact.title);
                for line in diff_stat.lines() {
                    println!("    {line}");
                }
                println!(
                    "  To bring them into your project: git fetch {} {branch} && git merge FETCH_HEAD",
                    result.workspace.join("repo").display()
                );
            }
        }
    }
    println!("Workspace: {}", result.workspace.display());
}
