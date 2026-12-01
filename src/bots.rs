//! Bots: named helpers with their own model, instructions, tools and face. They are stored by `store`.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::tools::{CHAT_TOOLS, ToolName};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bot {
    pub name: String,
    pub description: String,
    pub model: Option<String>,
    pub tools: Vec<ToolName>,
    pub instructions: String,
    pub face_seed: u32,
}

impl Bot {
    pub fn default_bot() -> Bot {
        Bot {
            name: "default".to_string(),
            description: String::new(),
            model: None,
            tools: CHAT_TOOLS.to_vec(),
            instructions: String::new(),
            face_seed: 0,
        }
    }

    pub fn validate(&self) -> Result<()> {
        let is_valid_name = !self.name.is_empty()
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !is_valid_name {
            bail!("bot name {:?} may only contain letters, digits, - and _", self.name);
        }
        for (field, value) in [
            ("description", self.description.as_str()),
            ("model", self.model.as_deref().unwrap_or("")),
        ] {
            if value.contains('\n') {
                bail!("the {field} must be a single line");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Bot {
        Bot {
            name: name.to_string(),
            ..Bot::default_bot()
        }
    }

    #[test]
    fn simple_names_are_valid() {
        for name in ["reviewer", "release-bot", "bot_2"] {
            assert!(named(name).validate().is_ok(), "{name:?} should be valid");
        }
    }

    #[test]
    fn names_that_break_branches_or_commands_are_refused() {
        for name in ["../secrets", "a/b", "", "has space", "émoji"] {
            assert!(named(name).validate().is_err(), "{name:?} should be refused");
        }
    }

    #[test]
    fn multi_line_description_or_model_is_refused() {
        let description = Bot {
            description: "two\nlines".to_string(),
            ..named("b")
        };
        let model = Bot {
            model: Some("a/b\nc".to_string()),
            ..named("b")
        };
        assert!(description.validate().is_err());
        assert!(model.validate().is_err());
    }

    #[test]
    fn multi_line_instructions_are_fine() {
        let bot = Bot {
            instructions: "Line one.\n---\nLine three.".to_string(),
            ..named("b")
        };
        assert!(bot.validate().is_ok());
    }
}
