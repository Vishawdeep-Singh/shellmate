//! The Finish tool: how a bot hands back the results of a task.

use std::path::PathBuf;

use anyhow::{Result, bail};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::task::{Artifact, ArtifactKind};
use crate::workspace::Workspace;

/// Call this once the task is done, to hand back your summary and the files you made
#[derive(Deserialize, JsonSchema)]
pub struct FinishInput {
    /// What you did and what you found, in a few sentences
    pub summary: String,
    /// The files you saved in out/ to hand back
    #[serde(default)]
    pub deliverables: Vec<Deliverable>,
}

/// A file you saved in out/
#[derive(Deserialize, JsonSchema)]
pub struct Deliverable {
    /// The path of the file, like out/report.md
    pub path: String,
    /// A short title, like "Pricing comparison"
    pub title: String,
}

impl FinishInput {
    pub fn check(&self, workspace: &Workspace) -> Result<Vec<Artifact>> {
        let out_dir = workspace.root.join("out");
        self.deliverables
            .iter()
            .map(|deliverable| {
                let path = workspace.resolve(&deliverable.path)?;
                if !path.starts_with(&out_dir) {
                    bail!(
                        "{} is not in out/; save deliverables in out/ before calling Finish",
                        deliverable.path
                    );
                }
                if !path.is_file() {
                    bail!(
                        "{} does not exist; save it before calling Finish",
                        deliverable.path
                    );
                }
                Ok(Artifact {
                    title: deliverable.title.clone(),
                    kind: artifact_kind(path),
                })
            })
            .collect()
    }
}

fn artifact_kind(path: PathBuf) -> ArtifactKind {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("png" | "jpg" | "jpeg" | "webp") => ArtifactKind::Screenshot(path),
        _ => ArtifactKind::File(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn workspace(name: &str) -> Workspace {
        let root = std::env::temp_dir().join(format!("shellmate-finish-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("out")).unwrap();
        fs::create_dir_all(root.join("inputs")).unwrap();
        Workspace::at(root)
    }

    fn finish(paths: &[&str]) -> FinishInput {
        FinishInput {
            summary: "done".to_string(),
            deliverables: paths
                .iter()
                .map(|path| Deliverable {
                    path: path.to_string(),
                    title: format!("title of {path}"),
                })
                .collect(),
        }
    }

    fn write(root: &Path, path: &str) {
        fs::write(root.join(path), "contents").unwrap();
    }

    #[test]
    fn file_in_out_becomes_a_file_artifact() {
        let workspace = workspace("file");
        write(&workspace.root, "out/report.md");

        let artifacts = finish(&["out/report.md"]).check(&workspace).unwrap();

        assert_eq!(artifacts.len(), 1);
        assert_eq!(artifacts[0].title, "title of out/report.md");
        assert!(matches!(&artifacts[0].kind, ArtifactKind::File(path) if path.ends_with("out/report.md")));
    }

    #[test]
    fn image_becomes_a_screenshot_artifact() {
        let workspace = workspace("image");
        write(&workspace.root, "out/page.png");

        let artifacts = finish(&["/workspace/out/page.png"]).check(&workspace).unwrap();

        assert!(matches!(&artifacts[0].kind, ArtifactKind::Screenshot(_)));
    }

    #[test]
    fn no_deliverables_is_fine() {
        assert!(finish(&[]).check(&workspace("none")).unwrap().is_empty());
    }

    #[test]
    fn missing_file_is_refused() {
        let error = finish(&["out/missing.csv"]).check(&workspace("missing")).unwrap_err();
        assert!(error.to_string().contains("does not exist"));
    }

    #[test]
    fn file_outside_out_is_refused() {
        let workspace = workspace("outside-out");
        write(&workspace.root, "inputs/given.csv");

        let error = finish(&["inputs/given.csv"]).check(&workspace).unwrap_err();

        assert!(error.to_string().contains("not in out/"));
    }

    #[test]
    fn path_escaping_the_workspace_is_refused() {
        assert!(finish(&["../../etc/passwd"]).check(&workspace("escape")).is_err());
    }
}
