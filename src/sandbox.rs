//! A task's own computer: a fresh container from the jelly image, started for the task and removed after it.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::process::Command;

use crate::machine::Machine;

/// Built from `sandbox/Dockerfile` with `docker build -t shellmate-jelly sandbox/`.
pub const IMAGE: &str = "shellmate-jelly";

/// Caps so one runaway task cannot slow down the server or the other tasks.
const LIMITS: &[&str] = &[
    "--memory=2g",
    "--cpus=2",
    "--pids-limit=512",
    "--security-opt=no-new-privileges",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Sandbox {
    pub container: String,
}

impl Sandbox {
    pub async fn start(image: &str) -> Result<Sandbox> {
        let mut args = vec!["run", "--detach", "--rm"];
        args.extend(LIMITS);
        args.push(image);
        let container = docker(&args)
            .await
            .with_context(|| format!("could not start a sandbox from the {image} image"))?;
        Ok(Sandbox {
            container: container.trim().to_string(),
        })
    }

    pub fn machine(&self) -> Machine {
        Machine::Docker {
            container: self.container.clone(),
        }
    }

    /// False once the container is gone, for example after Docker restarts.
    pub async fn is_running(&self) -> bool {
        docker(&["inspect", "--format", "{{.State.Running}}", &self.container])
            .await
            .is_ok_and(|state| state.trim() == "true")
    }

    /// Copies everything inside `folder` in the sandbox into `destination` on this computer.
    pub async fn copy_out(&self, folder: &str, destination: &Path) -> Result<()> {
        let source = format!("{}:{folder}/.", self.container);
        let destination = destination.to_str().context("the destination folder's name is not valid text")?;
        docker(&["cp", &source, destination])
            .await
            .with_context(|| format!("could not copy {folder} out of sandbox {}", self.container))?;
        Ok(())
    }

    pub async fn remove(self) -> Result<()> {
        docker(&["rm", "--force", &self.container])
            .await
            .with_context(|| format!("could not remove sandbox {}", self.container))?;
        Ok(())
    }
}

async fn docker(args: &[&str]) -> Result<String> {
    let output = Command::new("docker")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .context("could not run the docker command; install Docker and make sure it is running")?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// These need Docker running and the jelly image built: `cargo test -- --ignored`.
#[cfg(test)]
mod tests {
    use super::*;

    async fn container_exists(container: &str) -> bool {
        docker(&["inspect", container]).await.is_ok()
    }

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn commands_run_inside_the_sandbox_as_jelly() {
        let sandbox = Sandbox::start(IMAGE).await.unwrap();
        let machine = sandbox.machine();

        assert_eq!(machine.exec("whoami").await.unwrap().stdout, "jelly\n");
        assert_eq!(machine.exec("pwd").await.unwrap().stdout, "/workspace\n");

        sandbox.remove().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn files_stay_in_the_sandbox_between_commands() {
        let sandbox = Sandbox::start(IMAGE).await.unwrap();
        let machine = sandbox.machine();

        machine.exec("echo hello > out/note.txt").await.unwrap();
        assert_eq!(machine.exec("cat out/note.txt").await.unwrap().stdout, "hello\n");

        sandbox.remove().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn failures_keep_stderr_and_exit_code() {
        let sandbox = Sandbox::start(IMAGE).await.unwrap();
        let output = sandbox.machine().exec("echo oops >&2; exit 3").await.unwrap();

        assert_eq!(output.stderr, "oops\n");
        assert_eq!(output.exit_code, Some(3));

        sandbox.remove().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn written_files_read_back_exactly_and_belong_to_jelly() {
        let sandbox = Sandbox::start(IMAGE).await.unwrap();
        let machine = sandbox.machine();
        let path = Path::new("/workspace/out/deep/report.md");
        let content = "# It's \"quoted\"\n\n$HOME stays literal; `ls` too\n  indented\n";

        machine.write_file(path, content).await.unwrap();

        assert_eq!(machine.read_file(path).await.unwrap(), content);
        let owner = machine.exec("stat -c %U out/deep/report.md").await.unwrap().stdout;
        assert_eq!(owner, "jelly\n");
        assert!(!path.exists(), "the file must not appear on this computer");

        sandbox.remove().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn reading_a_missing_file_says_which_one() {
        let sandbox = Sandbox::start(IMAGE).await.unwrap();

        let error = sandbox.machine().read_file(Path::new("/workspace/nope.txt")).await.unwrap_err();
        assert!(error.to_string().contains("could not read /workspace/nope.txt"));

        sandbox.remove().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn removing_deletes_the_container() {
        let sandbox = Sandbox::start(IMAGE).await.unwrap();
        let container = sandbox.container.clone();
        let copy = sandbox.clone();
        assert!(container_exists(&container).await);
        assert!(copy.is_running().await);

        sandbox.remove().await.unwrap();
        assert!(!container_exists(&container).await);
        assert!(!copy.is_running().await);
    }

    #[tokio::test]
    async fn a_missing_image_is_a_clear_error() {
        let error = Sandbox::start("shellmate-no-such-image").await.unwrap_err();
        assert!(format!("{error:#}").contains("could not start a sandbox from the shellmate-no-such-image image"));
    }
}
