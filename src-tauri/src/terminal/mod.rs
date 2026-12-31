//! Terminal tabs. The webview draws them; the shells and their state live here,
//! so they keep running when the view is hidden or reloaded.

mod follow;
mod frame;
mod images;
mod input;
mod logo;
mod protocol;
mod session;
mod shell;
mod sixel;
mod text;

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use protocol::{FindResult, FindStep, Input, Link, PasteResult, SessionInfo, Size, Theme};
use crate::{agents::Agents, project::Projects};
pub use session::FrameChannel;
use session::Session;
use tauri::{AppHandle, Emitter, State, async_runtime::spawn_blocking};

const EVENT: &str = "terminal";

struct Tab {
    /// The project it belongs to. Without one it starts in the home folder.
    project: Option<String>,
    session: Arc<Session>,
    /// It shows a background task of an agent, and has no shell.
    is_task: bool,
}

#[derive(Default)]
pub struct Terminals {
    tabs: Mutex<BTreeMap<u32, Tab>>,
    last_id: AtomicU32,
}

impl Terminals {
    fn get(&self, id: u32) -> Result<Arc<Session>, String> {
        self.tabs
            .lock()
            .map_err(|error| error.to_string())?
            .get(&id)
            .map(|tab| tab.session.clone())
            .ok_or_else(|| "This terminal has ended.".to_owned())
    }
}

/// Runs work that can wait for the engine away from the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn terminal_open(
    app: AppHandle,
    terminals: State<'_, Terminals>,
    projects: State<'_, Projects>,
    project: Option<String>,
    size: Size,
    theme: Theme,
) -> Result<u32, String> {
    let id = terminals.last_id.fetch_add(1, Ordering::Relaxed) + 1;
    let folder = project.as_deref().map(|project| projects.root(project)).transpose()?;
    let places = folder.as_deref().map(|folder| projects.places(folder)).transpose()?.unwrap_or_default();
    let session = blocking(move || {
        Session::open(
            id,
            size,
            theme,
            folder,
            places,
            Arc::new(move |event| {
                if let Err(error) = app.emit(EVENT, event) {
                    eprintln!("could not report a terminal event: {error}");
                }
            }),
        )
    })
    .await?;
    terminals
        .tabs
        .lock()
        .map_err(|error| error.to_string())?
        .insert(id, Tab { project, session: Arc::new(session), is_task: false });
    Ok(id)
}

/// Opens a terminal that shows a background task: `task` of the session `agent`,
/// or of its subagent `of`. Closing it does not stop the task.
#[tauri::command]
pub async fn terminal_follow(
    terminals: State<'_, Terminals>,
    agents: State<'_, Agents>,
    agent: u32,
    of: Option<String>,
    task: String,
    size: Size,
    theme: Theme,
) -> Result<u32, String> {
    let follower = agents.follow_task(agent, of.as_deref(), task)?;
    let id = terminals.last_id.fetch_add(1, Ordering::Relaxed) + 1;
    let session = blocking(move || Session::follow(id, size, theme, follower)).await?;
    let tab = Tab { project: None, session: Arc::new(session), is_task: true };
    terminals.tabs.lock().map_err(|error| error.to_string())?.insert(id, tab);
    Ok(id)
}

/// The shells, for a page that was just loaded. Its agents have ended, and so have their tasks.
#[tauri::command]
pub async fn terminal_list(terminals: State<'_, Terminals>) -> Result<Vec<SessionInfo>, String> {
    let mut tabs = terminals.tabs.lock().map_err(|error| error.to_string())?;
    tabs.retain(|_, tab| !tab.is_task);
    Ok(tabs
        .iter()
        .map(|(id, tab)| SessionInfo {
            id: *id,
            title: tab.session.title(),
            project: tab.project.clone(),
        })
        .collect())
}

#[tauri::command]
pub async fn terminal_close(terminals: State<'_, Terminals>, id: u32) -> Result<(), String> {
    terminals.tabs.lock().map_err(|error| error.to_string())?.remove(&id);
    Ok(())
}

#[tauri::command]
pub async fn terminal_attach(
    terminals: State<'_, Terminals>,
    id: u32,
    frames: FrameChannel,
) -> Result<(), String> {
    let session = terminals.get(id)?;
    blocking(move || Ok(session.attach(frames))).await
}

#[tauri::command]
pub async fn terminal_detach(
    terminals: State<'_, Terminals>,
    id: u32,
    frames: u32,
) -> Result<(), String> {
    let session = terminals.get(id)?;
    blocking(move || Ok(session.detach(frames))).await
}

// Not async: Tauri runs these in the order they were sent, so typed keys
// cannot overtake each other. The engine queue is short, so they return fast.
#[tauri::command]
pub fn terminal_input(terminals: State<'_, Terminals>, id: u32, input: Input) -> Result<(), String> {
    terminals.get(id)?.input(input);
    Ok(())
}

#[tauri::command]
pub fn terminal_drawn(terminals: State<'_, Terminals>, id: u32) -> Result<(), String> {
    terminals.get(id)?.drawn();
    Ok(())
}

#[tauri::command]
pub async fn terminal_paste(
    terminals: State<'_, Terminals>,
    id: u32,
    text: String,
    confirmed: bool,
) -> Result<PasteResult, String> {
    let session = terminals.get(id)?;
    blocking(move || session.paste(text, confirmed)).await
}

#[tauri::command]
pub async fn terminal_copy(terminals: State<'_, Terminals>, id: u32) -> Result<bool, String> {
    let session = terminals.get(id)?;
    blocking(move || session.copy()).await
}

#[tauri::command]
pub async fn terminal_find(
    terminals: State<'_, Terminals>,
    id: u32,
    query: String,
    step: FindStep,
) -> Result<FindResult, String> {
    let session = terminals.get(id)?;
    blocking(move || session.find(query, step)).await
}

#[tauri::command]
pub async fn terminal_link_at(
    terminals: State<'_, Terminals>,
    id: u32,
    x: u16,
    y: u16,
) -> Result<Option<Link>, String> {
    let session = terminals.get(id)?;
    blocking(move || session.link_at(x, y)).await
}

/// The newest output, for an agent that has to look at it.
#[tauri::command]
pub async fn terminal_text(terminals: State<'_, Terminals>, id: u32) -> Result<String, String> {
    let session = terminals.get(id)?;
    blocking(move || session.text()).await
}

#[tauri::command]
pub async fn terminal_is_busy(terminals: State<'_, Terminals>, id: u32) -> Result<bool, String> {
    let session = terminals.get(id)?;
    blocking(move || session.is_busy()).await
}

// Not async, so that the last of several themes is also the last one to arrive.
#[tauri::command]
pub fn terminal_set_theme(
    terminals: State<'_, Terminals>,
    id: u32,
    theme: Theme,
) -> Result<(), String> {
    terminals.get(id)?.set_theme(theme);
    Ok(())
}
