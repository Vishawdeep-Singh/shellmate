//! Saved chats: each conversation's title, the seed for its jelly's color, and its full message history.

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::Store;
use crate::api::Message;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conversation {
    pub id: i64,
    pub title: String,
    pub face_seed: u32,
}

impl Store {
    pub fn list_conversations(&self) -> Result<Vec<Conversation>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, title, face_seed FROM conversations ORDER BY updated_at DESC, id DESC")?;
        let rows = statement.query_map([], |row| {
            Ok(Conversation {
                id: row.get(0)?,
                title: row.get(1)?,
                face_seed: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_conversation(&self, face_seed: u32) -> Result<Conversation> {
        self.connection
            .execute("INSERT INTO conversations (face_seed) VALUES (?1)", params![face_seed])?;
        Ok(Conversation {
            id: self.connection.last_insert_rowid(),
            title: String::new(),
            face_seed,
        })
    }

    pub fn conversation_messages(&self, id: i64) -> Result<Vec<Message>> {
        let json: String = self
            .connection
            .query_row("SELECT messages FROM conversations WHERE id = ?1", params![id], |row| row.get(0))
            .optional()?
            .with_context(|| format!("there is no conversation {id}; it may have been deleted"))?;
        serde_json::from_str(&json).with_context(|| format!("conversation {id} has messages that could not be read"))
    }

    /// The title is only used while the conversation has none, so it stays named after its first message.
    pub fn save_conversation(&self, id: i64, messages: &[Message], title: &str) -> Result<()> {
        let changed = self.connection.execute(
            "UPDATE conversations
             SET messages = ?1,
                 title = CASE WHEN title = '' THEN ?2 ELSE title END,
                 updated_at = datetime('now')
             WHERE id = ?3",
            params![serde_json::to_string(messages)?, title, id],
        )?;
        if changed == 0 {
            bail!("there is no conversation {id}; it may have been deleted");
        }
        Ok(())
    }

    pub fn delete_conversation(&self, id: i64) -> Result<()> {
        let changed = self
            .connection
            .execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
        if changed == 0 {
            bail!("there is no conversation {id}; it may have been deleted");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    fn store() -> Store {
        Store::with_connection(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn said(text: &str) -> Message {
        Message::User {
            content: text.to_string().into(),
        }
    }

    #[test]
    fn a_new_conversation_is_untitled_and_empty() {
        let store = store();
        let conversation = store.create_conversation(7).unwrap();
        assert_eq!(store.list_conversations().unwrap(), vec![conversation.clone()]);
        assert_eq!(conversation.title, "");
        assert!(store.conversation_messages(conversation.id).unwrap().is_empty());
    }

    #[test]
    fn saved_messages_read_back_and_the_first_title_sticks() {
        let store = store();
        let id = store.create_conversation(7).unwrap().id;
        store.save_conversation(id, &[said("hi")], "hi").unwrap();
        store.save_conversation(id, &[said("hi"), said("again")], "again").unwrap();

        let messages = store.conversation_messages(id).unwrap();
        assert_eq!(serde_json::to_string(&messages).unwrap(), serde_json::to_string(&[said("hi"), said("again")]).unwrap());
        assert_eq!(store.list_conversations().unwrap()[0].title, "hi");
    }

    #[test]
    fn a_missing_conversation_is_a_clear_error() {
        let store = store();
        let error = store.conversation_messages(99).err().expect("reading a missing conversation should fail").to_string();
        assert!(error.contains("no conversation 99"));
        assert!(store.save_conversation(99, &[], "x").is_err());
        assert!(store.delete_conversation(99).is_err());
    }

    #[test]
    fn delete_removes_only_that_conversation() {
        let store = store();
        let kept = store.create_conversation(1).unwrap();
        let gone = store.create_conversation(2).unwrap();
        store.delete_conversation(gone.id).unwrap();
        assert_eq!(store.list_conversations().unwrap(), vec![kept]);
    }
}
