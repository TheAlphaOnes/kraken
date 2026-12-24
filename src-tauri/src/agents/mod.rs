//! Coding agents on this machine. The chat sees one kind of event, whichever
//! agent answers.

mod acp;
pub mod added;
mod antigravity;
mod claude;
mod codex;
mod credit;
mod cursor;
mod driver;
mod environment;
mod grok;
mod history;
mod iso_time;
mod opencode;
mod preview;
mod process;
mod protocol;
pub mod registry;
mod sarvam;
mod rpc;
mod session;

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use driver::Driver;
use history::{Day, Spent};
use protocol::{Choice, Event, Limits, Listing, Offer, Prompt};
use session::Session;
use tauri::{AppHandle, State, async_runtime::spawn_blocking, ipc::Channel};

use crate::project::Projects;

/// The app waits this long for each agent when it quits.
const QUIT_TIME: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Agents {
    sessions: Mutex<BTreeMap<u32, Arc<Session>>>,
    last_id: AtomicU32,
}

impl Agents {
    fn get(&self, id: u32) -> Result<Arc<Session>, String> {
        self.sessions
            .lock()
            .map_err(|error| error.to_string())?
            .get(&id)
            .cloned()
            .ok_or_else(|| "This agent has ended.".to_owned())
    }

    /// For a page that is loaded again, which cannot reach its old sessions.
    pub fn close_all(&self) {
        drop(self.take_all());
    }

    /// For the end of the app, which cannot wait long.
    pub fn quit(&self) {
        for session in self.take_all().into_values() {
            session.end(QUIT_TIME);
        }
    }

    fn take_all(&self) -> BTreeMap<u32, Arc<Session>> {
        self.sessions.lock().map(|mut sessions| std::mem::take(&mut *sessions)).unwrap_or_default()
    }
}

/// Runs slow work for one agent away from the async threads.
async fn with_agent<T: Send + 'static>(
    app: &AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    work: impl FnOnce(&Driver, PathBuf) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let driver = added::find(app, &agent)?;
    let root = projects.root(&project)?;
    spawn_blocking(move || work(&driver, root)).await.map_err(|error| error.to_string())?
}

/// Whether an agent can work, with its models and its modes.
#[tauri::command]
pub async fn agent_listing(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
) -> Result<Listing, String> {
    with_agent(&app, projects, project, agent, |driver, root| driver.list(&root)).await
}

/// Ends when the user has signed in, with a method that the listing named.
#[tauri::command]
pub async fn agent_sign_in(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    method: String,
) -> Result<(), String> {
    with_agent(&app, projects, project, agent, move |driver, root| acp::sign_in(driver, &root, &method)).await
}

/// The skills and the commands.
#[tauri::command]
pub async fn agent_offer(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
) -> Result<Offer, String> {
    with_agent(&app, projects, project, agent, |driver, root| {
        (driver.offer)(driver, &root)
            .map_err(|error| format!("Could not list the skills and commands of {}. {error}", driver.name))
    })
    .await
}

/// How much of the plan is used. Nothing when the agent does not tell.
#[tauri::command]
pub async fn agent_limits(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
) -> Result<Option<Limits>, String> {
    with_agent(&app, projects, project, agent, |driver, root| {
        // One that is not installed has no limits to show, and that is no problem.
        let Some(limits) = driver.limits.filter(|_| driver.is_installed()) else { return Ok(None) };
        limits(driver, &root).map(Some).map_err(|error| format!("Could not read the limits of {}. {error}", driver.name))
    })
    .await
}

/// The tokens used on each day. Nothing when the agent keeps no history.
#[tauri::command]
pub async fn agent_history(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    days: Vec<Day>,
) -> Result<Option<Vec<Spent>>, String> {
    with_agent(&app, projects, project, agent, move |driver, root| {
        let Some(history) = driver.history.filter(|_| driver.is_installed()) else { return Ok(None) };
        history(driver, &root, &days)
            .map(Some)
            .map_err(|error| format!("Could not read the history of {}. {error}", driver.name))
    })
    .await
}

/// Starts an agent in the project folder. `credits` names KrakenCode in its commits.
#[tauri::command]
pub async fn agent_open(
    app: AppHandle,
    agents: State<'_, Agents>,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    credits: bool,
    events: Channel<Event>,
) -> Result<u32, String> {
    let session = with_agent(&app, projects, project, agent, move |driver, root| {
        let report = move |event| {
            if let Err(error) = events.send(event) {
                eprintln!("could not report an agent event: {error}");
            }
        };
        Session::open(driver, &root, credits, Box::new(report))
    })
    .await?;
    let id = agents.last_id.fetch_add(1, Ordering::Relaxed) + 1;
    agents.sessions.lock().map_err(|error| error.to_string())?.insert(id, session);
    Ok(id)
}

// Not async: Tauri runs these in the order they were sent, so a stop cannot
// overtake its prompt. They only hand a message over, so they return fast.
#[tauri::command]
pub fn agent_prompt(agents: State<'_, Agents>, id: u32, prompt: Prompt) -> Result<(), String> {
    agents.get(id)?.prompt(prompt)
}

#[tauri::command]
pub fn agent_answer(
    agents: State<'_, Agents>,
    id: u32,
    approval: String,
    choice: Choice,
) -> Result<(), String> {
    agents.get(id)?.answer(&approval, choice)
}

#[tauri::command]
pub fn agent_stop(agents: State<'_, Agents>, id: u32) -> Result<(), String> {
    agents.get(id)?.stop()
}

#[tauri::command]
pub fn agent_close(agents: State<'_, Agents>, id: u32) -> Result<(), String> {
    agents.sessions.lock().map_err(|error| error.to_string())?.remove(&id);
    Ok(())
}
