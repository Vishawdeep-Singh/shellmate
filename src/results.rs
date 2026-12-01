//! The files a jelly makes for the user: copied out of its sandbox into Documents/Shellmate, listed with a preview.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::sandbox::Sandbox;

/// Where the jelly is told to save what it makes.
const SANDBOX_OUT: &str = "/workspace/out";
const PREVIEW_ROWS: usize = 50;
const PREVIEW_BYTES: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResultFile {
    pub name: String,
    pub bytes: u64,
    pub preview: Option<Preview>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Preview {
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
        total_rows: usize,
    },
    /// Markdown or plain text, cut to a readable length.
    Text { text: String },
}

/// `~/Documents/Shellmate/<chat title>`, named so a person finds it in Finder.
pub fn folder_for(conversation_id: i64, title: &str) -> Result<PathBuf> {
    let documents = dirs::document_dir().context("could not find your Documents folder")?;
    Ok(documents.join("Shellmate").join(folder_name(conversation_id, title)))
}

fn folder_name(conversation_id: i64, title: &str) -> String {
    let cleaned: String = title
        .chars()
        .filter(|character| !matches!(character, '/' | '\\' | ':' | '…'))
        .collect();
    match cleaned.trim() {
        "" => format!("Chat {conversation_id}"),
        name => format!("{name} ({conversation_id})"),
    }
}

/// Copies the sandbox's out folder into `folder`, replacing older copies of the same files.
pub async fn collect(sandbox: &Sandbox, folder: &Path) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    sandbox.copy_out(SANDBOX_OUT, folder).await
}

/// The files in `folder`, newest first; an empty list when nothing was made yet.
pub fn list(folder: &Path) -> Result<Vec<ResultFile>> {
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).with_context(|| format!("could not read {}", folder.display()))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let metadata = entry.metadata()?;
        if name.starts_with('.') || !metadata.is_file() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let file = ResultFile {
            preview: preview(&entry.path()),
            name,
            bytes: metadata.len(),
        };
        found.push((modified, file));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    Ok(found.into_iter().map(|(_, file)| file).collect())
}

/// The path of `name` inside `folder`, refusing names that would reach outside it.
pub fn file_in(folder: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.starts_with('.') {
        bail!("{name:?} is not a file the jelly made");
    }
    let path = folder.join(name);
    if !path.is_file() {
        bail!("{name} is no longer in {}", folder.display());
    }
    Ok(path)
}

fn preview(path: &Path) -> Option<Preview> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "csv" => table_preview(path).ok(),
        "md" | "txt" => {
            let text = fs::read_to_string(path).ok()?;
            Some(Preview::Text {
                text: text.chars().take(PREVIEW_BYTES).collect(),
            })
        }
        _ => None,
    }
}

fn table_preview(path: &Path) -> Result<Preview> {
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_path(path)?;
    let header = reader.headers()?.iter().map(str::to_string).collect();
    let mut rows = Vec::new();
    let mut total_rows = 0;
    for record in reader.records() {
        let record = record?;
        if rows.len() < PREVIEW_ROWS {
            rows.push(record.iter().map(str::to_string).collect());
        }
        total_rows += 1;
    }
    Ok(Preview::Table {
        header,
        rows,
        total_rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("shellmate-results-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn folder_names_are_readable_and_safe() {
        assert_eq!(folder_name(4, "Find AI people in India"), "Find AI people in India (4)");
        assert_eq!(folder_name(5, "a/b: c…"), "ab c (5)");
        assert_eq!(folder_name(6, ""), "Chat 6");
    }

    #[test]
    fn tables_and_reports_get_previews() {
        let folder = temp_folder("previews");
        fs::write(folder.join("people.csv"), "name,why\nAda,\"first, programmer\"\nGrace,COBOL\n").unwrap();
        fs::write(folder.join("brief.md"), "# Brief\nAll good.").unwrap();
        fs::write(folder.join("photo.png"), [0u8, 1, 2]).unwrap();
        fs::write(folder.join(".hidden"), "x").unwrap();

        let mut files = list(&folder).unwrap();
        files.sort_by(|a, b| a.name.cmp(&b.name));

        assert_eq!(files.len(), 3);
        assert_eq!(files[0].preview, Some(Preview::Text { text: "# Brief\nAll good.".into() }));
        assert_eq!(
            files[1].preview,
            Some(Preview::Table {
                header: vec!["name".into(), "why".into()],
                rows: vec![
                    vec!["Ada".into(), "first, programmer".into()],
                    vec!["Grace".into(), "COBOL".into()]
                ],
                total_rows: 2,
            })
        );
        assert_eq!((files[2].name.as_str(), files[2].bytes, &files[2].preview), ("photo.png", 3, &None));
    }

    #[test]
    fn a_chat_without_results_has_an_empty_list() {
        assert!(list(Path::new("/no/such/shellmate/folder")).unwrap().is_empty());
    }

    #[test]
    fn only_files_inside_the_folder_can_be_opened() {
        let folder = temp_folder("open");
        fs::write(folder.join("people.csv"), "a\n").unwrap();

        assert_eq!(file_in(&folder, "people.csv").unwrap(), folder.join("people.csv"));
        assert!(file_in(&folder, "../secret").is_err());
        assert!(file_in(&folder, "missing.csv").unwrap_err().to_string().contains("no longer"));
    }

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn what_the_jelly_saves_reaches_this_computer() {
        let sandbox = Sandbox::start(crate::sandbox::IMAGE).await.unwrap();
        sandbox
            .machine()
            .exec("printf 'name\\nAda\\n' > out/people.csv")
            .await
            .unwrap();
        let folder = temp_folder("collect");

        collect(&sandbox, &folder).await.unwrap();
        sandbox.remove().await.unwrap();

        assert_eq!(fs::read_to_string(folder.join("people.csv")).unwrap(), "name\nAda\n");
    }
}
