//! Coding agents on this machine. The chat sees one kind of event, whichever
//! agent answers.

mod claude;
mod codex;
mod credit;
mod driver;
mod environment;
mod opencode;
mod preview;
mod process;
mod protocol;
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

use driver::{AgentState, Driver};
use protocol::{Choice, Event, Mode, Model, Offer, Prompt};
use session::Session;
use tauri::{State, async_runtime::spawn_blocking, ipc::Channel};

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
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    work: impl FnOnce(&'static Driver, PathBuf) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let driver = Driver::find(&agent)?;
    let root = projects.root(&project)?;
    spawn_blocking(move || work(driver, root)).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn agent_state(projects: State<'_, Projects>, project: String, agent: String) -> Result<AgentState, String> {
    with_agent(projects, project, agent, |driver, root| driver.state(&root)).await
}

#[tauri::command]
pub async fn agent_models(projects: State<'_, Projects>, project: String, agent: String) -> Result<Vec<Model>, String> {
    with_agent(projects, project, agent, |driver, root| {
        (driver.models)(driver, &root)
            .map_err(|error| format!("Could not list the models of {}. {error}", driver.name))
    })
    .await
}

#[tauri::command]
pub async fn agent_modes(projects: State<'_, Projects>, project: String, agent: String) -> Result<Vec<Mode>, String> {
    with_agent(projects, project, agent, |driver, root| {
        (driver.modes)(driver, &root)
            .map_err(|error| format!("Could not list the permissions of {}. {error}", driver.name))
    })
    .await
}

/// The skills and the commands.
#[tauri::command]
pub async fn agent_offer(projects: State<'_, Projects>, project: String, agent: String) -> Result<Offer, String> {
    with_agent(projects, project, agent, |driver, root| {
        (driver.offer)(driver, &root)
            .map_err(|error| format!("Could not list the skills and commands of {}. {error}", driver.name))
    })
    .await
}

/// Starts an agent in the project folder. `credits` names KrakenCode in its commits.
#[tauri::command]
pub async fn agent_open(
    agents: State<'_, Agents>,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    credits: bool,
    events: Channel<Event>,
) -> Result<u32, String> {
    let session = with_agent(projects, project, agent, move |driver, root| {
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
