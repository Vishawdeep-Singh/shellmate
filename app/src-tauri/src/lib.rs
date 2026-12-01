//! The desktop app's Rust side: the commands its window calls to start conversations and chat with their jellies,
//! each working in its own sandbox computer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use serde::Serialize;
use shellmate::chat::{self, ChatEntry};
use shellmate::events::{AgentEvent, Reporter};
use shellmate::sandbox::{self, Sandbox};
use shellmate::results::{self, ResultFile};
use shellmate::store::{self, Conversation, Store};
use shellmate::{api, models};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::mpsc;

type CommandResult<T> = Result<T, String>;

const LOCK_POISONED: &str = "Shellmate hit an internal error earlier; please restart it";

struct AppState {
    store: Mutex<Store>,
    /// One sandbox per conversation, kept while the app runs so files survive between messages.
    sandboxes: Mutex<HashMap<i64, Sandbox>>,
}

#[derive(Clone, Serialize)]
struct AgentActivity {
    conversation_id: i64,
    event: AgentEvent,
}

fn readable(error: anyhow::Error) -> String {
    format!("{error:#}")
}

fn with_store<T>(state: &State<AppState>, query: impl FnOnce(&Store) -> anyhow::Result<T>) -> CommandResult<T> {
    let store = state.store.lock().map_err(|_| LOCK_POISONED.to_string())?;
    query(&store).map_err(readable)
}

fn take_sandbox(state: &AppState, id: i64) -> CommandResult<Option<Sandbox>> {
    Ok(state.sandboxes.lock().map_err(|_| LOCK_POISONED.to_string())?.remove(&id))
}

async fn sandbox_for(state: &AppState, id: i64) -> CommandResult<Sandbox> {
    let existing = state.sandboxes.lock().map_err(|_| LOCK_POISONED.to_string())?.get(&id).cloned();
    if let Some(sandbox) = existing {
        if sandbox.is_running().await {
            return Ok(sandbox);
        }
    }
    let sandbox = Sandbox::start(sandbox::IMAGE)
        .await
        .map_err(|error| format!("Your jelly couldn't get its computer ready. Please try again in a moment. ({error:#})"))?;
    state
        .sandboxes
        .lock()
        .map_err(|_| LOCK_POISONED.to_string())?
        .insert(id, sandbox.clone());
    Ok(sandbox)
}

#[tauri::command]
fn list_conversations(state: State<AppState>) -> CommandResult<Vec<Conversation>> {
    with_store(&state, |store| store.list_conversations())
}

#[tauri::command]
fn new_conversation(state: State<AppState>, face_seed: u32) -> CommandResult<Conversation> {
    with_store(&state, |store| store.create_conversation(face_seed))
}

#[tauri::command]
fn conversation_transcript(state: State<AppState>, id: i64) -> CommandResult<Vec<ChatEntry>> {
    with_store(&state, |store| store.conversation_messages(id)).map(|messages| chat::transcript(&messages))
}

#[tauri::command]
async fn delete_conversation(state: State<'_, AppState>, id: i64) -> CommandResult<()> {
    with_store(&state, |store| store.delete_conversation(id))?;
    if let Some(sandbox) = take_sandbox(&state, id)? {
        sandbox.remove().await.map_err(readable)?;
    }
    Ok(())
}

fn forward_activity(app: AppHandle, conversation_id: i64) -> Reporter {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    tauri::async_runtime::spawn(async move {
        while let Some(event) = receiver.recv().await {
            if let Err(error) = app.emit("agent-activity", AgentActivity { conversation_id, event }) {
                eprintln!("could not show agent activity in the window: {error}");
            }
        }
    });
    Reporter::Channel(sender)
}

#[tauri::command]
async fn send_message(app: AppHandle, state: State<'_, AppState>, id: i64, text: String) -> CommandResult<Vec<ChatEntry>> {
    let client = api::openrouter_client().map_err(readable)?;
    let mut messages = with_store(&state, |store| store.conversation_messages(id))?;
    let sandbox = sandbox_for(&state, id).await?;
    let title = chat::title_for(&text);
    let outcome = chat::reply(
        &client,
        models::DEFAULT_MODEL.to_string(),
        &mut messages,
        text,
        &sandbox,
        forward_activity(app, id),
    )
    .await;
    with_store(&state, |store| store.save_conversation(id, &messages, &title))?;
    let collected = results::collect(&sandbox, &results_folder(&state, id)?).await;
    outcome.map_err(readable)?;
    collected.map_err(|error| format!("Your jelly finished, but its files couldn't be saved to Documents. ({error:#})"))?;
    Ok(chat::transcript(&messages))
}

fn results_folder(state: &State<AppState>, id: i64) -> CommandResult<PathBuf> {
    let conversations = with_store(state, |store| store.list_conversations())?;
    let title = conversations
        .iter()
        .find(|conversation| conversation.id == id)
        .map(|conversation| conversation.title.clone())
        .unwrap_or_default();
    results::folder_for(id, &title).map_err(readable)
}

#[tauri::command]
fn conversation_files(state: State<AppState>, id: i64) -> CommandResult<Vec<ResultFile>> {
    results::list(&results_folder(&state, id)?).map_err(readable)
}

#[tauri::command]
fn open_file(state: State<AppState>, id: i64, name: String) -> CommandResult<()> {
    let path = results::file_in(&results_folder(&state, id)?, &name).map_err(readable)?;
    open_with_finder(&["--", path.as_os_str().to_str().unwrap_or_default()], &path)
}

#[tauri::command]
fn show_file(state: State<AppState>, id: i64, name: String) -> CommandResult<()> {
    let path = results::file_in(&results_folder(&state, id)?, &name).map_err(readable)?;
    open_with_finder(&["-R", "--", path.as_os_str().to_str().unwrap_or_default()], &path)
}

/// macOS's `open`: opens a file in its usual app, or with `-R` shows it in Finder.
fn open_with_finder(args: &[&str], path: &Path) -> CommandResult<()> {
    let status = Command::new("open").args(args).status().map_err(|error| error.to_string())?;
    if !status.success() {
        return Err(format!("Couldn't open {}", path.display()));
    }
    Ok(())
}

fn remove_all_sandboxes(state: &AppState) {
    let Ok(mut sandboxes) = state.sandboxes.lock() else {
        eprintln!("{LOCK_POISONED}; leftover sandboxes may still be running");
        return;
    };
    for (_, sandbox) in sandboxes.drain() {
        let container = sandbox.container.clone();
        if let Err(error) = tauri::async_runtime::block_on(sandbox.remove()) {
            eprintln!("could not remove sandbox {container}: {error:#}");
        }
    }
}

fn open_store() -> anyhow::Result<Store> {
    Store::open(&store::default_path()?)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let store = match open_store() {
        Ok(store) => store,
        Err(error) => {
            eprintln!("Shellmate could not open its database: {error:#}");
            std::process::exit(1);
        }
    };
    let app = tauri::Builder::default()
        .manage(AppState {
            store: Mutex::new(store),
            sandboxes: Mutex::new(HashMap::new()),
        })
        .invoke_handler(tauri::generate_handler![
            list_conversations,
            new_conversation,
            conversation_transcript,
            delete_conversation,
            send_message,
            conversation_files,
            open_file,
            show_file
        ])
        .build(tauri::generate_context!())
        .expect("error while building the shellmate app");
    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            remove_all_sandboxes(&handle.state::<AppState>());
        }
    });
}
