use std::env;

use anyhow::{Context, Result};
use futures::StreamExt;
use async_openai::{Client, config::OpenAIConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::{FunctionCall, ToolCall};

#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "role", rename_all = "lowercase")]
pub enum Message {
    User {
        content: UserContent,
    },
    System {
        content: String,
    },
    Assistant(AssistantMessage),
    Tool {
        tool_call_id: String,
        content: String,
    },
}

/// What a user message holds: plain text, or parts such as a screenshot the agent took, sent so the model can see it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(untagged)]
pub enum UserContent {
    Text(String),
    Parts(Vec<ContentPart>),
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentPart {
    Text { text: String },
    ImageUrl { image_url: ImageUrl },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ImageUrl {
    /// A `data:image/jpeg;base64,...` URL, so the picture travels inside the request.
    pub url: String,
}

impl From<String> for UserContent {
    fn from(text: String) -> Self {
        UserContent::Text(text)
    }
}

impl Message {
    pub fn screenshot(caption: String, data_url: String) -> Message {
        Message::User {
            content: UserContent::Parts(vec![
                ContentPart::Text { text: caption },
                ContentPart::ImageUrl {
                    image_url: ImageUrl { url: data_url },
                },
            ]),
        }
    }
}

/// Keeps only the newest screenshot: older ones become a short note, so requests and the saved chat stay small.
pub fn forget_old_screenshots(messages: &mut [Message]) {
    for message in messages {
        if let Message::User {
            content: UserContent::Parts(parts),
        } = message
        {
            for part in parts.iter_mut() {
                if matches!(part, ContentPart::ImageUrl { .. }) {
                    *part = ContentPart::Text {
                        text: "(an older screenshot was removed to save space)".to_string(),
                    };
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AssistantMessage {
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
}

pub fn openrouter_client() -> Result<Client<OpenAIConfig>> {
    let base_url = env::var("OPENROUTER_BASE_URL").unwrap_or_else(|_| "https://openrouter.ai/api/v1".to_string());
    let api_key = env::var("OPENROUTER_API_KEY")
        .context("OPENROUTER_API_KEY is not set; export it in the shell that starts shellmate")?;
    let config = OpenAIConfig::new().with_api_base(base_url).with_api_key(api_key);
    Ok(Client::with_config(config))
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [Message],
    tools: &'a Value,
    stream: bool,
}

#[derive(Deserialize)]
struct ReplyChunk {
    #[serde(default)]
    choices: Vec<ChunkChoice>,
}

#[derive(Deserialize)]
struct ChunkChoice {
    #[serde(default)]
    delta: Delta,
}

#[derive(Deserialize, Default)]
struct Delta {
    content: Option<String>,
    tool_calls: Option<Vec<ToolCallDelta>>,
}

#[derive(Deserialize)]
struct ToolCallDelta {
    index: usize,
    id: Option<String>,
    function: Option<FunctionDelta>,
}

#[derive(Deserialize)]
struct FunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

/// Builds one reply from the pieces a streamed response arrives in; tool calls come split by `index`.
#[derive(Default)]
struct ReplyBuilder {
    content: String,
    tool_calls: Vec<ToolCall>,
}

impl ReplyBuilder {
    /// Adds a chunk and returns the new text in it, if any.
    fn add(&mut self, chunk: ReplyChunk) -> Option<String> {
        let delta = chunk.choices.into_iter().next()?.delta;
        for call in delta.tool_calls.unwrap_or_default() {
            self.add_tool_call(call);
        }
        let text = delta.content.filter(|text| !text.is_empty())?;
        self.content.push_str(&text);
        Some(text)
    }

    fn add_tool_call(&mut self, delta: ToolCallDelta) {
        while self.tool_calls.len() <= delta.index {
            self.tool_calls.push(ToolCall {
                id: String::new(),
                kind: "function".to_string(),
                function: FunctionCall {
                    name: String::new(),
                    arguments: String::new(),
                },
            });
        }
        let call = &mut self.tool_calls[delta.index];
        if let Some(id) = delta.id {
            call.id = id;
        }
        if let Some(function) = delta.function {
            call.function.name.push_str(&function.name.unwrap_or_default());
            call.function.arguments.push_str(&function.arguments.unwrap_or_default());
        }
    }

    fn finish(self) -> AssistantMessage {
        AssistantMessage {
            content: Some(self.content).filter(|content| !content.is_empty()),
            tool_calls: self.tool_calls,
        }
    }
}

/// Streams the model's reply, handing each new piece of text to `on_text` as it arrives.
pub async fn complete(
    client: &Client<OpenAIConfig>,
    model: &str,
    messages: &[Message],
    tools: &Value,
    mut on_text: impl FnMut(String),
) -> Result<AssistantMessage> {
    let mut stream = client
        .chat()
        .create_stream_byot::<_, ReplyChunk>(ChatRequest {
            model,
            messages,
            tools,
            stream: true,
        })
        .await?;
    let mut reply = ReplyBuilder::default();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("the model's reply stream broke off")?;
        if let Some(text) = reply.add(chunk) {
            on_text(text);
        }
    }
    Ok(reply.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(json: &str) -> ReplyChunk {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn text_pieces_join_into_one_answer() {
        let mut reply = ReplyBuilder::default();
        assert_eq!(reply.add(chunk(r#"{"choices":[{"delta":{"role":"assistant","content":"Hel"}}]}"#)), Some("Hel".into()));
        assert_eq!(reply.add(chunk(r#"{"choices":[{"delta":{"content":"lo"}}]}"#)), Some("lo".into()));
        assert_eq!(reply.add(chunk(r#"{"choices":[{"delta":{},"finish_reason":"stop"}]}"#)), None);
        let message = reply.finish();
        assert_eq!(message.content.as_deref(), Some("Hello"));
        assert!(message.tool_calls.is_empty());
    }

    #[test]
    fn tool_call_pieces_join_by_index() {
        let mut reply = ReplyBuilder::default();
        reply.add(chunk(r#"{"choices":[{"delta":{"content":null,"tool_calls":[{"index":0,"id":"a","type":"function","function":{"name":"Bash","arguments":"{\"comm"}}]}}]}"#));
        reply.add(chunk(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"and\": \"ls\"}"}}]}}]}"#));
        reply.add(chunk(r#"{"choices":[{"delta":{"tool_calls":[{"index":1,"id":"b","function":{"name":"Read","arguments":"{}"}}]}}]}"#));
        let message = reply.finish();
        assert_eq!(message.content, None);
        let calls: Vec<_> = message.tool_calls.iter().map(|call| (call.id.as_str(), call.function.name.as_str(), call.function.arguments.as_str())).collect();
        assert_eq!(calls, vec![("a", "Bash", r#"{"command": "ls"}"#), ("b", "Read", "{}")]);
    }

    #[test]
    fn chunks_without_choices_are_ignored() {
        let mut reply = ReplyBuilder::default();
        assert_eq!(reply.add(chunk(r#"{"choices":[],"usage":{"total_tokens":5}}"#)), None);
        assert_eq!(reply.finish().content, None);
    }
}
