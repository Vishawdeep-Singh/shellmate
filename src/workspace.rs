//! The private folder one task works in, and the rule that keeps file paths inside it.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::task::{Artifact, ArtifactKind, Task, TaskInput};

const CONTAINER_ROOT: &str = "/workspace";

#[derive(Debug)]
pub struct Workspace {
    pub root: PathBuf,
    pub branch: Option<String>,
}

impl Workspace {
    pub fn at(root: PathBuf) -> Workspace {
        Workspace { root, branch: None }
    }

    pub fn create(base: &Path, task: &Task) -> Result<Workspace> {
        let root = base.join(&task.id);
        if root.exists() {
            bail!(
                "workspace {} already exists; remove it or use a new task id",
                root.display()
            );
        }
        for folder in ["inputs", "out", ".browser"] {
            fs::create_dir_all(root.join(folder))
                .with_context(|| format!("could not create {}", root.join(folder).display()))?;
        }

        let mut branch = None;
        for input in &task.inputs {
            match input {
                TaskInput::File(file) => copy_input(file, &root.join("inputs"))?,
                TaskInput::Repo(repo) => branch = Some(clone_repo(repo, &root, task)?),
            }
        }
        Ok(Workspace { root, branch })
    }

    pub fn resolve(&self, path: &str) -> Result<PathBuf> {
        let path = Path::new(path);
        let joined = match path.strip_prefix(CONTAINER_ROOT) {
            Ok(inside) => self.root.join(inside),
            Err(_) => self.root.join(path),
        };
        let normalized = normalize(&joined);
        if !normalized.starts_with(&self.root) {
            bail!(
                "{} is outside the workspace {}",
                path.display(),
                self.root.display()
            );
        }
        Ok(normalized)
    }

    pub fn commit_changes(&self, message: &str) -> Result<Option<Artifact>> {
        let Some(branch) = &self.branch else {
            return Ok(None);
        };
        let repo = self.root.join("repo");
        if run_git(&repo, &["status", "--porcelain"])?.trim().is_empty() {
            return Ok(None);
        }

        run_git(&repo, &["add", "-A"])?;
        run_git(
            &repo,
            &[
                "-c", "user.name=shellmate",
                "-c", "user.email=shellmate@localhost",
                "-c", "commit.gpgsign=false",
                "commit", "--quiet", "-m", commit_title(message),
            ],
        )?;
        let diff_stat = run_git(&repo, &["diff", "--stat", "HEAD~1", "HEAD"])?;
        Ok(Some(Artifact {
            title: "Code changes".to_string(),
            kind: ArtifactKind::CodeChanges {
                branch: branch.clone(),
                diff_stat: diff_stat.trim_end().to_string(),
            },
        }))
    }
}

fn commit_title(message: &str) -> &str {
    match message.lines().map(str::trim).find(|line| !line.is_empty()) {
        Some(line) => line,
        None => "Changes made by a shellmate bot",
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other),
        }
    }
    normalized
}

fn copy_input(file: &Path, inputs_dir: &Path) -> Result<()> {
    let name = file
        .file_name()
        .with_context(|| format!("input {} has no file name", file.display()))?;
    fs::copy(file, inputs_dir.join(name))
        .with_context(|| format!("could not copy {} into the workspace", file.display()))?;
    Ok(())
}

fn clone_repo(repo: &Path, root: &Path, task: &Task) -> Result<String> {
    let repo_path = std::path::absolute(repo)?;
    let repo_str = repo_path
        .to_str()
        .with_context(|| format!("repo path {} is not valid UTF-8", repo_path.display()))?;
    run_git(root, &["clone", "--local", "--quiet", repo_str, "repo"])?;

    let branch = format!("bot/{}/{}", task.bot, task.id);
    run_git(&root.join("repo"), &["switch", "--quiet", "-c", &branch])?;
    Ok(branch)
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .context("could not run git; is it installed and on PATH?")?;
    if !output.status.success() {
        bail!(
            "git {} failed in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::TaskStatus;

    fn fresh_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("shellmate-ws-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn task(inputs: Vec<TaskInput>) -> Task {
        Task {
            id: "task-1".to_string(),
            bot: "tester".to_string(),
            prompt: "do the thing".to_string(),
            inputs,
            status: TaskStatus::Queued,
        }
    }

    fn resolved(path: &str) -> Result<PathBuf> {
        Workspace::at(PathBuf::from("/tmp/ws")).resolve(path)
    }

    #[test]
    fn relative_path_lands_in_the_workspace() {
        assert_eq!(resolved("src/main.rs").unwrap(), PathBuf::from("/tmp/ws/src/main.rs"));
    }

    #[test]
    fn container_path_maps_to_the_workspace() {
        assert_eq!(resolved("/workspace/out/report.md").unwrap(), PathBuf::from("/tmp/ws/out/report.md"));
    }

    #[test]
    fn absolute_path_inside_the_workspace_is_allowed() {
        assert_eq!(resolved("/tmp/ws/inputs/a.csv").unwrap(), PathBuf::from("/tmp/ws/inputs/a.csv"));
    }

    #[test]
    fn parent_dir_that_stays_inside_is_allowed() {
        assert_eq!(resolved("out/../src/lib.rs").unwrap(), PathBuf::from("/tmp/ws/src/lib.rs"));
    }

    #[test]
    fn parent_dir_escape_is_refused() {
        assert!(resolved("../secret").is_err());
    }

    #[test]
    fn hidden_parent_dir_escape_is_refused() {
        assert!(resolved("a/../../b").is_err());
    }

    #[test]
    fn absolute_path_outside_is_refused() {
        assert!(resolved("/etc/passwd").is_err());
    }

    #[test]
    fn sibling_folder_with_same_prefix_is_refused() {
        assert!(resolved("/tmp/ws-other/file").is_err());
    }

    #[test]
    fn create_makes_the_standard_folders() {
        let base = fresh_dir("folders");
        let workspace = Workspace::create(&base, &task(vec![])).unwrap();
        for folder in ["inputs", "out", ".browser"] {
            assert!(workspace.root.join(folder).is_dir(), "{folder} is missing");
        }
        assert_eq!(workspace.branch, None);
    }

    #[test]
    fn create_copies_file_inputs() {
        let base = fresh_dir("inputs");
        let file = base.join("invoice.csv");
        fs::write(&file, "id,amount\n1,20\n").unwrap();

        let workspace = Workspace::create(&base.join("ws"), &task(vec![TaskInput::File(file)])).unwrap();

        let copied = fs::read_to_string(workspace.root.join("inputs/invoice.csv")).unwrap();
        assert_eq!(copied, "id,amount\n1,20\n");
    }

    #[test]
    fn create_fails_for_a_missing_input() {
        let base = fresh_dir("missing-input");
        let missing = TaskInput::File(base.join("nope.csv"));
        assert!(Workspace::create(&base.join("ws"), &task(vec![missing])).is_err());
    }

    #[test]
    fn create_refuses_an_existing_workspace() {
        let base = fresh_dir("existing");
        Workspace::create(&base, &task(vec![])).unwrap();
        assert!(Workspace::create(&base, &task(vec![])).is_err());
    }

    fn project_repo(base: &Path) -> PathBuf {
        let repo = base.join("project");
        fs::create_dir_all(&repo).unwrap();
        run_git(&repo, &["init", "--quiet"]).unwrap();
        fs::write(repo.join("README.md"), "hello").unwrap();
        run_git(&repo, &["add", "."]).unwrap();
        run_git(
            &repo,
            &[
                "-c", "user.name=test",
                "-c", "user.email=test@example.com",
                "-c", "commit.gpgsign=false",
                "commit", "--quiet", "-m", "init",
            ],
        )
        .unwrap();
        repo
    }

    fn workspace_with_repo(name: &str) -> Workspace {
        let base = fresh_dir(name);
        let repo = project_repo(&base);
        Workspace::create(&base.join("ws"), &task(vec![TaskInput::Repo(repo)])).unwrap()
    }

    #[test]
    fn commit_changes_without_a_repo_is_nothing() {
        let workspace = Workspace::create(&fresh_dir("no-repo"), &task(vec![])).unwrap();
        assert!(workspace.commit_changes("summary").unwrap().is_none());
    }

    #[test]
    fn commit_changes_with_an_untouched_repo_is_nothing() {
        let workspace = workspace_with_repo("untouched");
        assert!(workspace.commit_changes("summary").unwrap().is_none());
    }

    #[test]
    fn commit_changes_commits_edits_and_new_files_on_the_bot_branch() {
        let workspace = workspace_with_repo("edited");
        let clone = workspace.root.join("repo");
        fs::write(clone.join("README.md"), "hello, edited").unwrap();
        fs::write(clone.join("NEW.md"), "brand new").unwrap();

        let artifact = workspace
            .commit_changes("Fixed the readme\n\nLonger details here.")
            .unwrap()
            .unwrap();

        let ArtifactKind::CodeChanges { branch, diff_stat } = artifact.kind else {
            panic!("expected code changes, got {:?}", artifact.kind);
        };
        assert_eq!(branch, "bot/tester/task-1");
        assert!(diff_stat.contains("README.md"));
        assert!(diff_stat.contains("NEW.md"));
        assert!(diff_stat.contains("2 files changed"));
        let subject = run_git(&clone, &["log", "-1", "--format=%s"]).unwrap();
        assert_eq!(subject.trim(), "Fixed the readme");
        assert!(run_git(&clone, &["status", "--porcelain"]).unwrap().trim().is_empty());
    }

    #[test]
    fn create_clones_the_repo_onto_a_bot_branch() {
        let base = fresh_dir("repo");
        let repo = project_repo(&base);

        let workspace = Workspace::create(&base.join("ws"), &task(vec![TaskInput::Repo(repo)])).unwrap();

        let clone = workspace.root.join("repo");
        assert!(clone.join(".git").is_dir());
        assert_eq!(fs::read_to_string(clone.join("README.md")).unwrap(), "hello");
        let current = run_git(&clone, &["branch", "--show-current"]).unwrap();
        assert_eq!(current.trim(), "bot/tester/task-1");
        assert_eq!(workspace.branch.as_deref(), Some("bot/tester/task-1"));
    }
}
