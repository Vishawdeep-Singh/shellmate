//! The SQLite database the app and the CLI share: bots here, conversations in `conversations`. Migrations run when it opens.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::bots::Bot;

mod conversations;

pub use conversations::Conversation;

const MIGRATIONS: &[&str] = &["CREATE TABLE bots (
        id           INTEGER PRIMARY KEY,
        name         TEXT NOT NULL UNIQUE,
        description  TEXT NOT NULL DEFAULT '',
        model        TEXT,
        tools        TEXT NOT NULL,
        instructions TEXT NOT NULL DEFAULT '',
        face_seed    INTEGER NOT NULL,
        created_at   TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at   TEXT NOT NULL DEFAULT (datetime('now'))
    );",
    "CREATE TABLE conversations (
        id         INTEGER PRIMARY KEY,
        title      TEXT NOT NULL DEFAULT '',
        face_seed  INTEGER NOT NULL,
        messages   TEXT NOT NULL DEFAULT '[]',
        created_at TEXT NOT NULL DEFAULT (datetime('now')),
        updated_at TEXT NOT NULL DEFAULT (datetime('now'))
    );",
];

const BOT_COLUMNS: &str = "id, name, description, model, tools, instructions, face_seed";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedBot {
    pub id: i64,
    #[serde(flatten)]
    pub bot: Bot,
}

pub struct Store {
    connection: Connection,
}

pub fn default_path() -> Result<PathBuf> {
    let data_dir = dirs::data_dir().context("could not find this computer's application data folder")?;
    Ok(data_dir.join("Shellmate").join("shellmate.db"))
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
        }
        let connection = Connection::open(path)
            .with_context(|| format!("could not open the database at {}", path.display()))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Store::with_connection(connection)
    }

    fn with_connection(connection: Connection) -> Result<Store> {
        connection.pragma_update(None, "foreign_keys", true)?;
        let store = Store { connection };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let applied: i64 = self
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (version, migration) in (1..).zip(MIGRATIONS).skip(applied as usize) {
            let transaction = self.connection.unchecked_transaction()?;
            transaction
                .execute_batch(migration)
                .with_context(|| format!("database migration {version} failed"))?;
            transaction.pragma_update(None, "user_version", version as i64)?;
            transaction.commit()?;
        }
        Ok(())
    }

    pub fn list_bots(&self) -> Result<Vec<SavedBot>> {
        let mut statement = self
            .connection
            .prepare(&format!("SELECT {BOT_COLUMNS} FROM bots ORDER BY name COLLATE NOCASE"))?;
        let rows = statement.query_map([], saved_bot_from_row)?;
        rows.map(|row| row?).collect()
    }

    pub fn find_bot(&self, name: &str) -> Result<Option<SavedBot>> {
        self.connection
            .query_row(
                &format!("SELECT {BOT_COLUMNS} FROM bots WHERE name = ?1"),
                [name],
                saved_bot_from_row,
            )
            .optional()?
            .transpose()
    }

    pub fn create_bot(&self, bot: &Bot) -> Result<SavedBot> {
        bot.validate()?;
        let result = self.connection.execute(
            "INSERT INTO bots (name, description, model, tools, instructions, face_seed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                bot.name,
                bot.description,
                bot.model,
                serde_json::to_string(&bot.tools)?,
                bot.instructions,
                bot.face_seed
            ],
        );
        explain_duplicate_name(result, &bot.name)?;
        Ok(SavedBot {
            id: self.connection.last_insert_rowid(),
            bot: bot.clone(),
        })
    }

    pub fn update_bot(&self, id: i64, bot: &Bot) -> Result<SavedBot> {
        bot.validate()?;
        let result = self.connection.execute(
            "UPDATE bots
             SET name = ?2, description = ?3, model = ?4, tools = ?5, instructions = ?6,
                 face_seed = ?7, updated_at = datetime('now')
             WHERE id = ?1",
            params![
                id,
                bot.name,
                bot.description,
                bot.model,
                serde_json::to_string(&bot.tools)?,
                bot.instructions,
                bot.face_seed
            ],
        );
        if explain_duplicate_name(result, &bot.name)? == 0 {
            bail!("there is no bot with id {id}; it may have been deleted");
        }
        Ok(SavedBot { id, bot: bot.clone() })
    }

    pub fn delete_bot(&self, id: i64) -> Result<()> {
        if self.connection.execute("DELETE FROM bots WHERE id = ?1", [id])? == 0 {
            bail!("there is no bot with id {id}; it may have been deleted");
        }
        Ok(())
    }
}

fn saved_bot_from_row(row: &Row) -> rusqlite::Result<Result<SavedBot>> {
    let tools_json: String = row.get("tools")?;
    let name: String = row.get("name")?;
    let tools = match serde_json::from_str(&tools_json) {
        Ok(tools) => tools,
        Err(error) => {
            return Ok(Err(anyhow::Error::new(error)
                .context(format!("bot {name} has an unreadable tool list in the database"))));
        }
    };
    Ok(Ok(SavedBot {
        id: row.get("id")?,
        bot: Bot {
            name,
            description: row.get("description")?,
            model: row.get("model")?,
            tools,
            instructions: row.get("instructions")?,
            face_seed: row.get("face_seed")?,
        },
    }))
}

fn explain_duplicate_name(result: rusqlite::Result<usize>, name: &str) -> Result<usize> {
    match result {
        Err(rusqlite::Error::SqliteFailure(error, _)) if error.code == ErrorCode::ConstraintViolation => {
            bail!("a bot named {name} already exists")
        }
        other => Ok(other?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::ToolName;

    fn store() -> Store {
        Store::with_connection(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn reviewer() -> Bot {
        Bot {
            name: "reviewer".to_string(),
            description: "Reviews diffs".to_string(),
            model: Some("anthropic/claude-sonnet-4.5".to_string()),
            tools: vec![ToolName::Read, ToolName::Bash],
            instructions: "You review diffs.\nNever edit files.".to_string(),
            face_seed: 4_000_000_000,
        }
    }

    fn named(name: &str) -> Bot {
        Bot {
            name: name.to_string(),
            ..reviewer()
        }
    }

    #[test]
    fn a_new_database_has_no_bots() {
        assert!(store().list_bots().unwrap().is_empty());
    }

    #[test]
    fn created_bot_reads_back_exactly() {
        let store = store();
        let created = store.create_bot(&reviewer()).unwrap();

        assert_eq!(store.list_bots().unwrap(), [created.clone()]);
        assert_eq!(store.find_bot("reviewer").unwrap(), Some(created));
    }

    #[test]
    fn find_of_an_unknown_name_is_none() {
        assert_eq!(store().find_bot("ghost").unwrap(), None);
    }

    #[test]
    fn bots_are_listed_by_name_ignoring_case() {
        let store = store();
        for name in ["zed", "Alpha", "beta"] {
            store.create_bot(&named(name)).unwrap();
        }
        let names: Vec<String> = store.list_bots().unwrap().into_iter().map(|saved| saved.bot.name).collect();
        assert_eq!(names, ["Alpha", "beta", "zed"]);
    }

    #[test]
    fn duplicate_name_is_refused_with_a_clear_message() {
        let store = store();
        store.create_bot(&reviewer()).unwrap();

        let error = store.create_bot(&reviewer()).unwrap_err();

        assert_eq!(error.to_string(), "a bot named reviewer already exists");
    }

    #[test]
    fn invalid_bot_is_refused_before_it_reaches_the_database() {
        let store = store();
        assert!(store.create_bot(&named("../escape")).is_err());
        assert!(store.list_bots().unwrap().is_empty());
    }

    #[test]
    fn update_changes_every_field_and_keeps_the_id() {
        let store = store();
        let created = store.create_bot(&reviewer()).unwrap();
        let edited = Bot {
            name: "critic".to_string(),
            description: String::new(),
            model: None,
            tools: vec![],
            instructions: "Be stricter.".to_string(),
            face_seed: 7,
        };

        store.update_bot(created.id, &edited).unwrap();

        assert_eq!(
            store.list_bots().unwrap(),
            [SavedBot {
                id: created.id,
                bot: edited
            }]
        );
    }

    #[test]
    fn rename_onto_another_bots_name_is_refused() {
        let store = store();
        store.create_bot(&named("first")).unwrap();
        let second = store.create_bot(&named("second")).unwrap();

        let error = store.update_bot(second.id, &named("first")).unwrap_err();

        assert_eq!(error.to_string(), "a bot named first already exists");
    }

    #[test]
    fn update_or_delete_of_a_missing_bot_is_an_error() {
        let store = store();
        assert!(store.update_bot(99, &reviewer()).is_err());
        assert!(store.delete_bot(99).is_err());
    }

    #[test]
    fn delete_removes_only_that_bot() {
        let store = store();
        let first = store.create_bot(&named("first")).unwrap();
        let second = store.create_bot(&named("second")).unwrap();

        store.delete_bot(first.id).unwrap();

        assert_eq!(store.list_bots().unwrap(), [second]);
    }

    #[test]
    fn data_survives_reopening_the_file() {
        let path = std::env::temp_dir().join(format!("shellmate-store-{}/test.db", std::process::id()));
        let _ = fs::remove_dir_all(path.parent().unwrap());

        let created = Store::open(&path).unwrap().create_bot(&reviewer()).unwrap();
        let reopened = Store::open(&path).unwrap();

        assert_eq!(reopened.list_bots().unwrap(), [created]);
    }

    #[test]
    fn bot_serializes_flat_for_the_app() {
        let saved = SavedBot { id: 3, bot: reviewer() };
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json["id"], 3);
        assert_eq!(json["name"], "reviewer");
        assert_eq!(json["tools"], serde_json::json!(["Read", "Bash"]));
    }
}
