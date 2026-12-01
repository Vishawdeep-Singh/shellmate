use std::str::FromStr;

use anyhow::{Context, Result, bail};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    agent::{AgentContext, agent_loop},
    api::Message,
    browser::{BrowserAction, BrowserInput},
    events::AgentEvent,
    finish::FinishInput,
};

#[derive(Serialize, Deserialize, Clone)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: FunctionCall,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct FunctionCall {
    pub name: String,
    pub arguments: String,
}

/// Read and return the contents of a file
#[derive(Deserialize, JsonSchema)]
pub struct ReadInput {
    /// The path to the file to read
    pub file_path: String,
}

/// Write content to a file
#[derive(Deserialize, JsonSchema)]
pub struct WriteInput {
    /// The path of the file to write to
    pub file_path: String,
    /// The content to write to the file
    pub content: String,
}

/// Execute a shell command
#[derive(Deserialize, JsonSchema)]
pub struct BashInput {
    /// The command to execute
    pub command: String,
}

/// Execute a Skill
#[derive(Deserialize, JsonSchema)]
pub struct SkillInput {
    /// The name of the skill want to execute
    pub name: String,
    /// The optional arguments want to pass to the skill
    pub arguments: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "name", content = "arguments")]
pub enum ToolInput {
    Read(ReadInput),
    Write(WriteInput),
    Bash(BashInput),
    Skill(SkillInput),
    Finish(FinishInput),
    Browser(BrowserInput),
}

/// What a tool hands back: text for the model, and for the browser's `look`, a screenshot it should see.
#[derive(Debug)]
pub struct ToolOutput {
    pub text: String,
    pub image: Option<String>,
}

impl ToolOutput {
    fn text(text: String) -> ToolOutput {
        ToolOutput { text, image: None }
    }
}

trait Run {
    async fn run(&self, ctx: &AgentContext) -> Result<String>;
}

impl Run for ReadInput {
    async fn run(&self, ctx: &AgentContext) -> Result<String> {
        let path = ctx.workspace.resolve(&self.file_path)?;
        ctx.machine.read_file(&path).await
    }
}
impl Run for WriteInput {
    async fn run(&self, ctx: &AgentContext) -> Result<String> {
        let path = ctx.workspace.resolve(&self.file_path)?;
        ctx.machine.write_file(&path, &self.content).await?;
        Ok(format!(
            "Wrote {} bytes to {}",
            self.content.len(),
            self.file_path
        ))
    }
}
impl Run for BashInput {
    async fn run(&self, ctx: &AgentContext) -> Result<String> {
        Ok(ctx.machine.exec(&self.command).await?.to_tool_text())
    }
}

impl Run for SkillInput {
    async fn run(&self, ctx: &AgentContext) -> Result<String> {
        let name = self.name.as_str();
        let skill = ctx
            .skills
            .iter()
            .find(|skill| skill.name() == Some(name))
            .with_context(|| format!("unknown skill: {name}"))?;
        let rendered = skill.render(self.arguments.as_deref().unwrap_or(""));

        if skill.context_fork() != Some("fork") {
            return Ok(rendered);
        }

        let sub_ctx = ctx.fork();
        ctx.reporter.report(AgentEvent::Forked { depth: ctx.depth });
        let mut messages = vec![Message::User { content: rendered.into() }];
        let answer = Box::pin(agent_loop(&mut messages, &sub_ctx))
            .await?
            .into_answer()
            .unwrap_or_default();

        Ok(format!(
            "Skill {name} ran in a separate context and returned: {}",
            answer.trim()
        ))
    }
}

impl Run for FinishInput {
    async fn run(&self, ctx: &AgentContext) -> Result<String> {
        self.check(&ctx.workspace)?;
        Ok("Results received. The task is complete.".to_string())
    }
}

impl ToolInput {
    pub fn from_call(call: &FunctionCall) -> Result<ToolInput> {
        let arguments: Value = serde_json::from_str(&call.arguments)?;
        Ok(serde_json::from_value(
            json!({ "name": call.name, "arguments": arguments }),
        )?)
    }
    pub async fn dispatch(&self, ctx: &AgentContext) -> Result<ToolOutput> {
        let tool = self.tool_name();
        if !ctx.tools.contains(&tool) {
            bail!(
                "the {} tool is not allowed for this bot; use only the tools you were given",
                tool.as_str()
            );
        }
        match self {
            ToolInput::Read(args) => args.run(ctx).await.map(ToolOutput::text),
            ToolInput::Write(args) => args.run(ctx).await.map(ToolOutput::text),
            ToolInput::Bash(args) => args.run(ctx).await.map(ToolOutput::text),
            ToolInput::Skill(args) => args.run(ctx).await.map(ToolOutput::text),
            ToolInput::Finish(args) => args.run(ctx).await.map(ToolOutput::text),
            ToolInput::Browser(args) => {
                let result = args.run(&ctx.machine).await?;
                ctx.reporter.report(AgentEvent::Screen {
                    depth: ctx.depth,
                    address: result.address,
                    image: result.screenshot.clone(),
                });
                let is_look = args.action == BrowserAction::Look;
                Ok(ToolOutput {
                    text: result.text,
                    image: is_look.then_some(result.screenshot),
                })
            }
        }
    }

    pub fn tool_name(&self) -> ToolName {
        match self {
            ToolInput::Read(_) => ToolName::Read,
            ToolInput::Write(_) => ToolName::Write,
            ToolInput::Bash(_) => ToolName::Bash,
            ToolInput::Skill(_) => ToolName::Skill,
            ToolInput::Finish(_) => ToolName::Finish,
            ToolInput::Browser(_) => ToolName::Browser,
        }
    }

    /// The main argument of the call, shown next to the tool name in the trace.
    pub fn detail(&self) -> String {
        match self {
            ToolInput::Read(args) => args.file_path.clone(),
            ToolInput::Write(args) => {
                format!("{} ({} bytes)", args.file_path, args.content.len())
            }
            ToolInput::Bash(args) => args.command.clone(),
            ToolInput::Skill(args) => match args.arguments.as_deref() {
                Some(arguments) if !arguments.trim().is_empty() => {
                    format!("{} {arguments}", args.name)
                }
                _ => args.name.clone(),
            },
            ToolInput::Finish(args) => format!("{} deliverable(s)", args.deliverables.len()),
            ToolInput::Browser(args) => args.detail(),
        }
    }
}

impl ToolCall {
    /// Runs the call and returns what goes back to the model.
    /// Reports when it starts and how it ended, so the user can follow along.
    pub async fn execute(&self, ctx: &AgentContext) -> ToolOutput {
        let tool = self.function.name.clone();
        let depth = ctx.depth;

        let result = match ToolInput::from_call(&self.function) {
            Ok(input) => {
                ctx.reporter.report(AgentEvent::ToolStarted {
                    depth,
                    tool: tool.clone(),
                    detail: input.detail(),
                });
                input.dispatch(ctx).await
            }
            Err(e) => {
                ctx.reporter.report(AgentEvent::ToolStarted {
                    depth,
                    tool: tool.clone(),
                    detail: "(could not parse its arguments)".to_string(),
                });
                Err(e)
            }
        };

        match result {
            Ok(output) => {
                ctx.reporter.report(AgentEvent::ToolFinished {
                    depth,
                    tool,
                    output: output.text.clone(),
                });
                output
            }
            Err(e) => {
                let error = format!("error: {e:#}");
                ctx.reporter.report(AgentEvent::ToolFailed {
                    depth,
                    tool,
                    error: error.clone(),
                });
                ToolOutput::text(error)
            }
        }
    }
}

pub fn tool_definition<T: JsonSchema>(name: &str) -> Value {
    let schema = serde_json::to_value(schema_for!(T)).expect("schema serializes");
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": schema["description"],
            "parameters":schema
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolName {
    Read,
    Write,
    Bash,
    Skill,
    Finish,
    Browser,
}

pub const CHAT_TOOLS: &[ToolName] = &[ToolName::Read, ToolName::Write, ToolName::Bash, ToolName::Skill];
pub const SUBAGENT_TOOLS: &[ToolName] = &[ToolName::Read, ToolName::Write, ToolName::Bash];
/// For a jelly working in its sandbox, where the browser service lives.
pub const SANDBOX_TOOLS: &[ToolName] = &[ToolName::Read, ToolName::Write, ToolName::Bash, ToolName::Browser];

impl ToolName {
    pub const ALL: [ToolName; 6] = [
        ToolName::Read,
        ToolName::Write,
        ToolName::Bash,
        ToolName::Skill,
        ToolName::Finish,
        ToolName::Browser,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ToolName::Read => "Read",
            ToolName::Write => "Write",
            ToolName::Bash => "Bash",
            ToolName::Skill => "Skill",
            ToolName::Finish => "Finish",
            ToolName::Browser => "Browser",
        }
    }

    fn definition(self) -> Value {
        let name = self.as_str();
        match self {
            ToolName::Read => tool_definition::<ReadInput>(name),
            ToolName::Write => tool_definition::<WriteInput>(name),
            ToolName::Bash => tool_definition::<BashInput>(name),
            ToolName::Skill => tool_definition::<SkillInput>(name),
            ToolName::Finish => tool_definition::<FinishInput>(name),
            ToolName::Browser => tool_definition::<BrowserInput>(name),
        }
    }
}

impl FromStr for ToolName {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> Result<ToolName> {
        ToolName::ALL
            .into_iter()
            .find(|tool| tool.as_str() == name)
            .with_context(|| {
                format!(
                    "unknown tool {name}; the tools are {}",
                    ToolName::ALL.map(ToolName::as_str).join(", ")
                )
            })
    }
}

pub fn definitions_for(tools: &[ToolName]) -> Value {
    Value::Array(tools.iter().map(|tool| tool.definition()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Reporter;
    use crate::machine::Machine;
    use crate::skills::Skill;
    use crate::workspace::Workspace;
    use async_openai::{Client, config::OpenAIConfig};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    fn ctx_in(dir: &Path, skills: Vec<Skill>) -> AgentContext {
        AgentContext {
            tools: ToolName::ALL.to_vec(),
            skills,
            client: Client::with_config(OpenAIConfig::new()),
            model: "test-model".to_string(),
            depth: 0,
            reporter: Reporter::Stderr,
            workspace: Arc::new(Workspace::at(dir.to_path_buf())),
            machine: Machine::Local {
                workdir: dir.to_path_buf(),
            },
        }
    }

    fn ctx_with(skills: Vec<Skill>) -> AgentContext {
        ctx_in(&std::env::temp_dir(), skills)
    }

    fn ctx() -> AgentContext {
        ctx_with(Vec::new())
    }

    // Each test gets its own empty folder, so tests running in parallel never collide.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tools-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn path_str(path: &Path) -> String {
        path.to_str().unwrap().to_string()
    }

    async fn bash(command: &str) -> String {
        ToolInput::Bash(BashInput {
            command: command.to_string(),
        })
        .dispatch(&ctx())
        .await
        .unwrap()
        .text
    }

    fn call(name: &str, arguments: &str) -> FunctionCall {
        FunctionCall {
            name: name.to_string(),
            arguments: arguments.to_string(),
        }
    }

    // ---------- Read ----------

    #[tokio::test]
    async fn read_returns_exact_contents() {
        let file = temp_dir("read").join("apple.py");
        std::fs::write(&file, "print('hi')\n\n  indented\n").unwrap();

        let output = ToolInput::Read(ReadInput {
            file_path: path_str(&file),
        })
        .dispatch(&ctx())
        .await
        .unwrap()
        .text;

        assert_eq!(output, "print('hi')\n\n  indented\n");
    }

    #[tokio::test]
    async fn read_missing_file_is_an_error() {
        let file = temp_dir("read-missing").join("nope.txt");

        assert!(
            ToolInput::Read(ReadInput {
                file_path: path_str(&file)
            })
            .dispatch(&ctx())
            .await
            .is_err()
        );
    }

    // ---------- Write ----------

    #[tokio::test]
    async fn write_creates_new_file() {
        let file = temp_dir("write-new").join("hello.txt");

        let output = ToolInput::Write(WriteInput {
            file_path: path_str(&file),
            content: "hi there".to_string(),
        })
        .dispatch(&ctx())
        .await
        .unwrap()
        .text;

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hi there");
        assert!(output.contains("8 bytes"));
    }

    #[tokio::test]
    async fn write_overwrites_existing_file() {
        let file = temp_dir("write-overwrite").join("hello.txt");
        std::fs::write(&file, "old contents that are longer").unwrap();

        ToolInput::Write(WriteInput {
            file_path: path_str(&file),
            content: "new".to_string(),
        })
        .dispatch(&ctx())
        .await
        .unwrap()
        .text;

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
    }

    #[tokio::test]
    async fn write_creates_missing_parent_dirs() {
        let file = temp_dir("write-nested").join("a/b/c/deep.txt");

        ToolInput::Write(WriteInput {
            file_path: path_str(&file),
            content: "deep".to_string(),
        })
        .dispatch(&ctx())
        .await
        .unwrap()
        .text;

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "deep");
    }

    // ---------- Sandbox ----------

    #[tokio::test]
    #[ignore = "needs Docker and the shellmate-jelly image"]
    async fn read_and_write_tools_work_inside_the_sandbox() {
        let sandbox = crate::sandbox::Sandbox::start(crate::sandbox::IMAGE).await.unwrap();
        let ctx = AgentContext {
            workspace: Arc::new(Workspace::at(PathBuf::from("/workspace"))),
            machine: sandbox.machine(),
            ..ctx()
        };
        let write = ToolInput::Write(WriteInput {
            file_path: "out/top-20.csv".to_string(),
            content: "name,why\nAda,first programmer\n".to_string(),
        });
        let read = ToolInput::Read(ReadInput {
            file_path: "/workspace/out/top-20.csv".to_string(),
        });
        let escape = ToolInput::Read(ReadInput {
            file_path: "/etc/passwd".to_string(),
        });

        write.dispatch(&ctx).await.unwrap().text;
        let seen_by_bash = ctx.machine.exec("cat out/top-20.csv").await.unwrap().stdout;
        let read_back = read.dispatch(&ctx).await.unwrap().text;
        let escaped = escape.dispatch(&ctx).await;
        sandbox.remove().await.unwrap();

        assert_eq!(seen_by_bash, "name,why\nAda,first programmer\n");
        assert_eq!(read_back, seen_by_bash);
        assert!(escaped.unwrap_err().to_string().contains("outside the workspace"));
    }

    // ---------- Workspace ----------

    #[tokio::test]
    async fn relative_paths_are_inside_the_workspace() {
        let dir = temp_dir("relative");
        let ctx = ctx_in(&dir, Vec::new());

        ToolInput::Write(WriteInput {
            file_path: "out/report.md".to_string(),
            content: "# Report".to_string(),
        })
        .dispatch(&ctx)
        .await
        .unwrap()
        .text;

        assert_eq!(std::fs::read_to_string(dir.join("out/report.md")).unwrap(), "# Report");
    }

    #[tokio::test]
    async fn read_outside_the_workspace_is_refused() {
        let dir = temp_dir("read-escape");
        std::fs::write(dir.join("secret.txt"), "top secret").unwrap();
        let ctx = ctx_in(&dir.join("inner"), Vec::new());

        let result = ToolInput::Read(ReadInput {
            file_path: "../secret.txt".to_string(),
        })
        .dispatch(&ctx)
        .await;

        assert!(result.unwrap_err().to_string().contains("outside the workspace"));
    }

    #[tokio::test]
    async fn write_outside_the_workspace_is_refused_and_writes_nothing() {
        let dir = temp_dir("write-escape");
        let ctx = ctx_in(&dir.join("inner"), Vec::new());

        let result = ToolInput::Write(WriteInput {
            file_path: "../escaped.txt".to_string(),
            content: "should not exist".to_string(),
        })
        .dispatch(&ctx)
        .await;

        assert!(result.is_err());
        assert!(!dir.join("escaped.txt").exists());
    }

    #[tokio::test]
    async fn bash_runs_in_the_workspace() {
        let dir = temp_dir("bash-workdir");
        std::fs::write(dir.join("marker.txt"), "here").unwrap();

        let output = ToolInput::Bash(BashInput {
            command: "cat marker.txt".to_string(),
        })
        .dispatch(&ctx_in(&dir, Vec::new()))
        .await
        .unwrap()
        .text;

        assert_eq!(output, "here");
    }

    #[tokio::test]
    async fn forked_subagent_shares_the_workspace() {
        let dir = temp_dir("fork");
        let parent = ctx_in(&dir, Vec::new());
        let subagent = parent.fork();

        ToolInput::Write(WriteInput {
            file_path: "notes.txt".to_string(),
            content: "from the subagent".to_string(),
        })
        .dispatch(&subagent)
        .await
        .unwrap()
        .text;

        let seen_by_parent = ToolInput::Read(ReadInput {
            file_path: "notes.txt".to_string(),
        })
        .dispatch(&parent)
        .await
        .unwrap()
        .text;

        assert_eq!(seen_by_parent, "from the subagent");
        assert_eq!(subagent.depth, 1);
    }

    // ---------- Bash ----------

    #[tokio::test]
    async fn bash_runs_simple_command() {
        assert_eq!(bash("echo hello").await, "hello\n");
    }

    #[tokio::test]
    async fn bash_supports_pipes() {
        assert_eq!(bash("printf 'b\\na\\n' | sort").await, "a\nb\n");
    }

    #[tokio::test]
    async fn bash_includes_stderr() {
        let output = bash("echo out; echo oops >&2").await;

        assert!(output.contains("out"));
        assert!(output.contains("oops"));
    }

    #[tokio::test]
    async fn bash_reports_failure_exit_code() {
        assert!(bash("exit 3").await.contains("(exit code: Some(3))"));
    }

    #[tokio::test]
    async fn bash_success_has_no_exit_code() {
        assert!(!bash("true").await.contains("exit code"));
    }

    // ---------- parse ----------

    #[test]
    fn parse_finish_without_deliverables() {
        let tool = ToolInput::from_call(&call("Finish", r#"{"summary": "All done"}"#));

        assert!(matches!(tool, Ok(ToolInput::Finish(args)) if args.summary == "All done" && args.deliverables.is_empty()));
    }

    fn tool_names(definitions: Value) -> Vec<String> {
        definitions
            .as_array()
            .unwrap()
            .iter()
            .map(|definition| definition["function"]["name"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn definitions_list_exactly_the_given_tools_in_order() {
        assert_eq!(tool_names(definitions_for(&[ToolName::Bash, ToolName::Finish])), ["Bash", "Finish"]);
        assert!(!tool_names(definitions_for(CHAT_TOOLS)).contains(&"Finish".to_string()));
    }

    #[test]
    fn tool_names_parse_from_text() {
        assert_eq!("Bash".parse::<ToolName>().unwrap(), ToolName::Bash);
        let error = "Teleport".parse::<ToolName>().unwrap_err().to_string();
        assert!(error.contains("unknown tool Teleport"));
        assert!(error.contains("Read, Write, Bash, Skill, Finish, Browser"));
    }

    #[tokio::test]
    async fn tool_the_bot_was_not_given_is_refused() {
        let dir = temp_dir("not-allowed");
        std::fs::write(dir.join("marker.txt"), "untouched").unwrap();
        let ctx = AgentContext {
            tools: vec![ToolName::Read],
            ..ctx_in(&dir, Vec::new())
        };

        let result = ToolInput::Bash(BashInput {
            command: "rm marker.txt".to_string(),
        })
        .dispatch(&ctx)
        .await;

        assert!(result.unwrap_err().to_string().contains("Bash tool is not allowed"));
        assert!(dir.join("marker.txt").exists());
    }

    #[test]
    fn forked_subagent_never_gains_tools() {
        let parent = AgentContext {
            tools: vec![ToolName::Read, ToolName::Skill],
            ..ctx()
        };
        assert_eq!(parent.fork().tools, [ToolName::Read]);
        assert_eq!(ctx().fork().tools, SUBAGENT_TOOLS);
    }

    #[test]
    fn parse_read() {
        let tool = ToolInput::from_call(&call("Read", r#"{"file_path": "a.txt"}"#));

        assert!(matches!(tool, Ok(ToolInput::Read(args)) if args.file_path == "a.txt"));
    }

    #[test]
    fn parse_write() {
        let tool =
            ToolInput::from_call(&call("Write", r#"{"file_path": "a.txt", "content": "hi"}"#));

        assert!(matches!(
            tool,
            Ok(ToolInput::Write(args)) if args.file_path == "a.txt" && args.content == "hi"
        ));
    }

    #[test]
    fn parse_bash() {
        let tool = ToolInput::from_call(&call("Bash", r#"{"command": "ls"}"#));

        assert!(matches!(tool, Ok(ToolInput::Bash(args)) if args.command == "ls"));
    }

    #[test]
    fn parse_unknown_tool_is_an_error() {
        let error = ToolInput::from_call(&call("Delete", "{}"))
            .err()
            .expect("should fail");

        assert!(error.to_string().contains("Delete"));
    }

    #[test]
    fn parse_missing_field_is_an_error() {
        let error = ToolInput::from_call(&call("Read", r#"{"path": "a.txt"}"#))
            .err()
            .expect("should fail");

        assert!(error.to_string().contains("missing field"));
    }

    // ---------- execute ----------

    #[tokio::test]
    async fn execute_turns_errors_into_text() {
        let tool_call = ToolCall {
            id: "call_1".to_string(),
            kind: "function".to_string(),
            function: call("Delete", "{}"),
        };

        assert!(tool_call.execute(&ctx()).await.text.starts_with("error"));
    }

    // ---------- Skill ----------

    fn skill(name: &str, body: &str) -> Skill {
        Skill {
            frontmatter: HashMap::from([
                ("name".to_string(), name.to_string()),
                ("description".to_string(), format!("The {name} skill")),
            ]),
            body: body.to_string(),
            dir: PathBuf::from(format!(".claude/skills/{name}")),
        }
    }

    fn skill_args(name: &str, arguments: Option<&str>) -> SkillInput {
        SkillInput {
            name: name.to_string(),
            arguments: arguments.map(str::to_string),
        }
    }

    #[test]
    fn parse_skill_with_arguments() {
        let tool =
            ToolInput::from_call(&call("Skill", r#"{"name": "apple", "arguments": "4127"}"#));

        assert!(matches!(
            tool,
            Ok(ToolInput::Skill(args)) if args.name == "apple" && args.arguments.as_deref() == Some("4127")
        ));
    }

    #[test]
    fn parse_skill_without_arguments() {
        let tool = ToolInput::from_call(&call("Skill", r#"{"name": "apple"}"#));

        assert!(matches!(
            tool,
            Ok(ToolInput::Skill(args)) if args.name == "apple" && args.arguments.is_none()
        ));
    }

    #[tokio::test]
    async fn skill_renders_header_and_body_with_arguments() {
        let ctx = ctx_with(vec![skill("apple", "Deploy apple to $ARGUMENTS")]);

        let output = skill_args("apple", Some("4127")).run(&ctx).await.unwrap();

        assert_eq!(
            output,
            "Skill: apple (located at .claude/skills/apple)\n\nDeploy apple to 4127"
        );
    }

    #[tokio::test]
    async fn skill_without_arguments_leaves_placeholder_empty() {
        let ctx = ctx_with(vec![skill("apple", "Deploy apple to $ARGUMENTS")]);

        let output = skill_args("apple", None).run(&ctx).await.unwrap();

        assert!(output.ends_with("\n\nDeploy apple to "));
    }

    #[tokio::test]
    async fn skill_body_without_placeholder_gets_arguments_appended() {
        let ctx = ctx_with(vec![skill("plain", "Say hello")]);

        let output = skill_args("plain", Some("to bob")).run(&ctx).await.unwrap();

        assert!(output.ends_with("\n\nSay hello\n\nto bob"));
    }

    #[tokio::test]
    async fn unknown_skill_is_an_error_naming_it() {
        let error = skill_args("definitely-not-a-skill", None)
            .run(&ctx())
            .await
            .unwrap_err();

        assert!(error.to_string().contains("definitely-not-a-skill"));
    }

    #[tokio::test]
    async fn execute_turns_unknown_skill_into_error_text() {
        let tool_call = ToolCall {
            id: "call_1".to_string(),
            kind: "function".to_string(),
            function: call("Skill", r#"{"name": "definitely-not-a-skill"}"#),
        };

        assert!(tool_call.execute(&ctx()).await.text.starts_with("error"));
    }

    // ---------- detail ----------

    #[test]
    fn detail_is_the_main_argument() {
        let bash = ToolInput::Bash(BashInput {
            command: "ls -la".to_string(),
        });
        let skill = ToolInput::Skill(skill_args("loc", Some("src rs 3")));
        let bare_skill = ToolInput::Skill(skill_args("loc", Some("")));

        assert_eq!(bash.detail(), "ls -la");
        assert_eq!(skill.detail(), "loc src rs 3");
        assert_eq!(bare_skill.detail(), "loc");
    }

    #[test]
    fn tool_definitions_snapshot() {
        insta::assert_json_snapshot!(definitions_for(CHAT_TOOLS));
    }
}
