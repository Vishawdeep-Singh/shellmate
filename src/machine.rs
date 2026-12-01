//! Where a task's shell commands run: on this computer, or inside a task's own sandbox container.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

#[derive(Debug, Clone)]
pub enum Machine {
    Local { workdir: PathBuf },
    /// Commands start in the container's /workspace, set by the image.
    Docker { container: String },
}

#[derive(Debug, PartialEq)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

impl CommandOutput {
    pub fn to_tool_text(&self) -> String {
        let mut text = format!("{}{}", self.stdout, self.stderr);
        if self.exit_code != Some(0) {
            text.push_str(&format!("\n(exit code: {:?})", self.exit_code));
        }
        text
    }
}

impl Machine {
    pub async fn exec(&self, command: &str) -> Result<CommandOutput> {
        match self {
            Machine::Local { workdir } => exec_local(workdir, command).await,
            Machine::Docker { container } => exec_in_container(container, command).await,
        }
    }

    pub async fn read_file(&self, path: &Path) -> Result<String> {
        match self {
            Machine::Local { .. } => Ok(tokio::fs::read_to_string(path).await?),
            Machine::Docker { container } => read_in_container(container, path).await,
        }
    }

    /// Creates any missing parent folders first.
    pub async fn write_file(&self, path: &Path, content: &str) -> Result<()> {
        match self {
            Machine::Local { .. } => {
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                Ok(tokio::fs::write(path, content).await?)
            }
            Machine::Docker { container } => write_in_container(container, path, content).await,
        }
    }
}

fn container_path(path: &Path) -> Result<&str> {
    path.to_str()
        .with_context(|| format!("{} is not a valid path inside the sandbox", path.display()))
}

async fn read_in_container(container: &str, path: &Path) -> Result<String> {
    let path = container_path(path)?;
    let output = Command::new("docker")
        .args(["exec", container, "cat", "--", path])
        .stdin(Stdio::null())
        .output()
        .await
        .with_context(|| format!("could not reach sandbox {container}"))?;
    if !output.status.success() {
        bail!("could not read {path}: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    String::from_utf8(output.stdout).with_context(|| format!("{path} is not a text file"))
}

/// The content goes in on stdin, so quotes and newlines in it never meet the shell.
async fn write_in_container(container: &str, path: &Path, content: &str) -> Result<()> {
    let path = container_path(path)?;
    let mut docker = Command::new("docker")
        .args(["exec", "--interactive", container, "sh", "-c", r#"mkdir -p "$(dirname "$1")" && cat > "$1""#, "sh", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("could not reach sandbox {container}"))?;
    let mut stdin = docker.stdin.take().context("the sandbox did not accept the file contents")?;
    stdin.write_all(content.as_bytes()).await?;
    drop(stdin);
    let output = docker.wait_with_output().await?;
    if !output.status.success() {
        bail!("could not write {path}: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}

async fn exec_local(workdir: &Path, command: &str) -> Result<CommandOutput> {
    let mut shell = Command::new("sh");
    shell.arg("-c").arg(command).current_dir(workdir);
    run(shell)
        .await
        .with_context(|| format!("could not start sh in {}", workdir.display()))
}

async fn exec_in_container(container: &str, command: &str) -> Result<CommandOutput> {
    let mut docker = Command::new("docker");
    docker.args(["exec", container, "sh", "-c", command]);
    run(docker)
        .await
        .with_context(|| format!("could not run a command in sandbox {container}"))
}

async fn run(mut command: Command) -> Result<CommandOutput> {
    let output = command.stdin(Stdio::null()).output().await?;
    Ok(CommandOutput {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        exit_code: output.status.code(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn local_machine(name: &str) -> (Machine, PathBuf) {
        let dir = std::env::temp_dir().join(format!("shellmate-machine-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (Machine::Local { workdir: dir.clone() }, dir)
    }

    #[tokio::test]
    async fn echo_returns_its_output() {
        let (machine, _) = local_machine("echo");
        let output = machine.exec("echo hi").await.unwrap();
        assert_eq!(
            output,
            CommandOutput {
                stdout: "hi\n".to_string(),
                stderr: String::new(),
                exit_code: Some(0),
            }
        );
    }

    #[tokio::test]
    async fn runs_in_the_workdir() {
        let (machine, dir) = local_machine("workdir");
        fs::write(dir.join("marker.txt"), "found me").unwrap();
        let output = machine.exec("cat marker.txt").await.unwrap();
        assert_eq!(output.stdout, "found me");
    }

    #[tokio::test]
    async fn failure_keeps_stderr_and_exit_code() {
        let (machine, _) = local_machine("failure");
        let output = machine.exec("echo oops >&2; exit 3").await.unwrap();
        assert_eq!(output.stderr, "oops\n");
        assert_eq!(output.exit_code, Some(3));
    }
}
