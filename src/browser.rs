//! The Browser tool: drives the web browser that lives inside a jelly's sandbox (`sandbox/browser.py`).

use anyhow::{Result, bail};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::machine::Machine;

const SERVICE: &str = "/opt/jelly/browser.py";
const SCREENSHOT: &str = "/workspace/.browser/look.jpg";

/// Use a real web browser that stays open between calls, like a person would. Every action returns the page: \
/// its address, everything you can click or type into (each with an id like e12), and the visible text. \
/// Read the listing before acting and only target ids from the latest one. Use `look` to see a screenshot \
/// when the text is not enough, for example to spot a captcha, a popup, or check a layout.
#[derive(Deserialize, Serialize, JsonSchema, Clone)]
pub struct BrowserInput {
    /// What to do
    pub action: BrowserAction,
    /// The web address, for open
    pub url: Option<String>,
    /// The id of an element from the latest page listing, like e12, for click and type
    pub target: Option<String>,
    /// The text to type, for type; "up" or "down", for scroll
    pub text: Option<String>,
    /// A key such as Enter, Tab, Escape or ArrowDown, for press; for type, a key pressed after typing
    pub key: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum BrowserAction {
    /// Go to a web address
    Open,
    /// Click an element by its id
    Click,
    /// Type text into a field by its id
    Type,
    /// Press a key on the keyboard
    Press,
    /// Scroll the page up or down
    Scroll,
    /// Go back to the previous page
    Back,
    /// List the current page again
    Read,
    /// Take a screenshot and see it
    Look,
}

pub struct BrowserResult {
    /// What happened and the page afterwards, for the model.
    pub text: String,
    /// The page's web address after the action.
    pub address: String,
    /// A screenshot taken after the action, as a `data:` URL.
    pub screenshot: String,
}

impl BrowserInput {
    pub fn detail(&self) -> String {
        let action = serde_json::to_value(self.action).unwrap_or_default();
        let action = action.as_str().unwrap_or("browse");
        let target = self.url.as_deref().or(self.target.as_deref()).unwrap_or("");
        match self.text.as_deref() {
            Some(text) if self.action == BrowserAction::Type => format!("{action} {target} \"{text}\""),
            _ => format!("{action} {target}").trim_end().to_string(),
        }
    }

    pub async fn run(&self, machine: &Machine) -> Result<BrowserResult> {
        let request = hex(&serde_json::to_vec(self)?);
        let output = machine.exec(&format!("python3 {SERVICE} {request}")).await?;
        if output.exit_code != Some(0) {
            let reason = if output.stdout.trim().is_empty() { output.stderr } else { output.stdout };
            bail!("{}", reason.trim());
        }
        let address = output
            .stdout
            .lines()
            .find_map(|line| line.strip_prefix("Address: "))
            .unwrap_or_default()
            .to_string();
        Ok(BrowserResult {
            text: output.stdout,
            address,
            screenshot: screenshot_url(machine).await?,
        })
    }
}

/// Hex keeps the request safe to pass on a command line, whatever text the agent types.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

async fn screenshot_url(machine: &Machine) -> Result<String> {
    let encoded = machine.exec(&format!("base64 -w0 {SCREENSHOT}")).await?;
    if encoded.exit_code != Some(0) {
        bail!("the screenshot could not be read: {}", encoded.stderr.trim());
    }
    Ok(format!("data:image/jpeg;base64,{}", encoded.stdout.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::{IMAGE, Sandbox};

    fn input(action: BrowserAction) -> BrowserInput {
        BrowserInput {
            action,
            url: None,
            target: None,
            text: None,
            key: None,
        }
    }

    #[test]
    fn hex_round_trips_any_text() {
        assert_eq!(hex("a'\"$ é".as_bytes()), "6127222420c3a9");
    }

    #[test]
    fn detail_names_the_action_and_its_target() {
        let open = BrowserInput {
            url: Some("example.com".into()),
            ..input(BrowserAction::Open)
        };
        let typing = BrowserInput {
            target: Some("e2".into()),
            text: Some("Delhi".into()),
            ..input(BrowserAction::Type)
        };
        assert_eq!(open.detail(), "open example.com");
        assert_eq!(typing.detail(), "type e2 \"Delhi\"");
        assert_eq!(input(BrowserAction::Look).detail(), "look");
    }

    #[tokio::test]
    #[ignore = "needs Docker, the shellmate-jelly image and the internet"]
    async fn the_browser_stays_open_between_actions_and_can_be_seen() {
        let sandbox = Sandbox::start(IMAGE).await.unwrap();
        let machine = sandbox.machine();
        let open = BrowserInput {
            url: Some("demo.playwright.dev/todomvc".into()),
            ..input(BrowserAction::Open)
        };
        let add = BrowserInput {
            target: Some("e2".into()),
            text: Some("buy mangoes".into()),
            key: Some("Enter".into()),
            ..input(BrowserAction::Type)
        };
        let wrong = BrowserInput {
            target: Some("e999".into()),
            ..input(BrowserAction::Click)
        };

        let page = open.run(&machine).await.unwrap();
        let after_typing = add.run(&machine).await.unwrap();
        let missing = wrong.run(&machine).await.err().map(|error| error.to_string());
        let look = input(BrowserAction::Look).run(&machine).await.unwrap();
        sandbox.remove().await.unwrap();

        assert!(page.text.starts_with("Did: Opened demo.playwright.dev"), "{}", page.text);
        assert!(page.text.contains("[e2] text field (hint: \"What needs to be done?\")"), "{}", page.text);
        assert_eq!(page.address, "https://demo.playwright.dev/todomvc/#/");
        assert!(after_typing.text.starts_with("Did: Typed “buy mangoes”"), "{}", after_typing.text);
        assert!(after_typing.text.contains("1 item left"), "{}", after_typing.text);
        assert!(missing.unwrap().contains("there is no element e999"));
        assert!(look.screenshot.starts_with("data:image/jpeg;base64,/9j/"));
    }
}
