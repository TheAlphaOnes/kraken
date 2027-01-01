//! Coding agents on this machine. The chat sees one kind of event, whichever
//! agent answers.

pub mod accounts;
mod acp;
pub mod added;
mod antigravity;
mod app_tasks;
mod app_tools;
mod bridge;
mod child_files;
mod claude;
mod codex;
mod credit;
mod cursor;
pub mod driver;
pub mod environment;
mod grok;
mod history;
mod iso_time;
mod opencode;
mod past;
mod pieces;
mod preview;
pub mod process;
pub mod protocol;
pub mod registry;
mod sarvam;
pub mod rpc;
pub mod session;
pub mod tasks;
pub mod team;
pub mod tool_server;
pub mod writer;

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

pub use bridge::{SERVER as OWN_NAME, run_if_asked as ran_as_bridge};
pub use driver::Driver;
use history::{Day, Spent};
use past::{PastSession, Said};
use protocol::{AppReply, Choice, Earlier, Event, Image, Limits, Listing, Offer, Prompt};
use session::Session;
use tasks::Follower;
use team::{Team, Work};
pub use team::is_own_tool;
use tool_server::ToolServer;
use tauri::{AppHandle, State, async_runtime::spawn_blocking, ipc::Channel};

use crate::{
    performance::Program,
    project::{Projects, trust::nowhere},
    servers::{self, Servers},
};

/// The app waits this long for each agent when it quits.
const QUIT_TIME: Duration = Duration::from_millis(300);

#[derive(Default)]
pub struct Agents {
    sessions: Mutex<BTreeMap<u32, Arc<Running>>>,
    last_id: AtomicU32,
    tools: Arc<ToolServer>,
}

struct Running {
    /// The id of the agent of the chat.
    agent: String,
    session: Arc<Session>,
    team: Arc<Team>,
}

impl Running {
    /// The session of the chat, or that of a subagent of another agent.
    fn session_of(&self, child: Option<&str>) -> Result<Arc<Session>, String> {
        let Some(child) = child else { return Ok(self.session.clone()) };
        self.team.session_of(child).ok_or_else(|| "This subagent has ended.".to_owned())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // A tool that waits for a child or for the user would keep it at work.
        self.team.close();
    }
}

impl Agents {
    fn get(&self, id: u32) -> Result<Arc<Running>, String> {
        self.sessions
            .lock()
            .map_err(|error| error.to_string())?
            .get(&id)
            .cloned()
            .ok_or_else(|| "This agent has ended.".to_owned())
    }

    /// What a background task prints, for a terminal.
    pub fn follow_task(&self, id: u32, of: Option<&str>, task: String) -> Result<Follower, String> {
        Ok(self.get(id)?.session_of(of)?.follow_task(task))
    }

    /// For a page that is loaded again, which cannot reach its old sessions.
    pub fn close_all(&self) {
        drop(self.take_all());
    }

    /// For the end of the app, which cannot wait long.
    pub fn quit(&self) {
        for running in self.take_all().into_values() {
            running.team.quit(QUIT_TIME);
            running.session.end(QUIT_TIME);
        }
    }

    /// The programs of all agents, with those that work for another one.
    pub fn programs(&self) -> Vec<Program> {
        let sessions: Vec<_> = self.sessions.lock().map(|sessions| sessions.iter().map(|(id, one)| (*id, one.clone())).collect()).unwrap_or_default();
        let of = |(session, running): (u32, Arc<Running>)| {
            let own = Program { process: running.session.process_id(), session, subagent: None };
            let children = running.team.programs().into_iter().map(move |(process, name)| Program { process, session, subagent: Some(name) });
            std::iter::once(own).chain(children)
        };
        sessions.into_iter().flat_map(of).collect()
    }

    fn take_all(&self) -> BTreeMap<u32, Arc<Running>> {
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
    spawn_blocking(move || work(&driver, environment::plain(&root))).await.map_err(|error| error.to_string())?
}

/// A question that is not about the project. In a folder that the user does not trust,
/// it is asked elsewhere, because the agent would also start what the folder names.
async fn ask_agent<T: Send + 'static>(
    app: &AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    work: impl FnOnce(&Driver, PathBuf) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    projects.root(&project)?;
    let root = projects.trusted_root(&project).or_else(|_| nowhere(app))?;
    let driver = added::find(app, &agent)?;
    spawn_blocking(move || work(&driver, environment::plain(&root))).await.map_err(|error| error.to_string())?
}

/// Whether an agent can work, with its models and its modes.
#[tauri::command]
pub async fn agent_listing(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
) -> Result<Listing, String> {
    ask_agent(&app, projects, project, agent, |driver, root| driver.list(&root)).await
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
    ask_agent(&app, projects, project, agent, move |driver, root| acp::sign_in(driver, &root, &method)).await
}

/// The skills and the commands.
#[tauri::command]
pub async fn agent_offer(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
) -> Result<Offer, String> {
    ask_agent(&app, projects, project, agent, |driver, root| {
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
    ask_agent(&app, projects, project, agent, |driver, root| {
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

/// The sessions that an agent already has for the project, also from outside the app.
#[tauri::command]
pub async fn agent_past_sessions(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
) -> Result<Vec<PastSession>, String> {
    projects.trusted_root(&project)?;
    with_agent(&app, projects, project, agent, |driver, root| {
        // One that is not installed has none to go on with.
        if driver.is_installed() { (driver.past)(driver, &root) } else { Ok(Vec::new()) }
    })
    .await
}

/// What was said in one of them.
#[tauri::command]
pub async fn agent_recall(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agent: String,
    session: String,
) -> Result<Vec<Said>, String> {
    projects.trusted_root(&project)?;
    with_agent(&app, projects, project, agent, move |driver, root| (driver.recall)(driver, &root, &session)).await
}

/// Starts an agent in the project folder. `credits` names KrakenCode in its commits.
/// `earlier` is the id of a session to go on with, or in a copy of it with `is_copy`. `others` are the agents that may work for it, see `team.rs`,
/// and `retired` are those that did so before and can go on.
#[tauri::command]
pub async fn agent_open(
    app: AppHandle,
    agents: State<'_, Agents>,
    projects: State<'_, Projects>,
    servers: State<'_, Servers>,
    project: String,
    agent: String,
    credits: bool,
    earlier: Option<String>,
    is_copy: bool,
    others: Vec<String>,
    retired: Vec<team::Retired>,
    events: Channel<Event>,
) -> Result<u32, String> {
    projects.trusted_root(&project)?;
    // One that was removed meanwhile is left out.
    let others: Vec<_> = accounts::others_of(&agent, &others).filter_map(|other| added::find(&app, other).ok()).collect();
    let tools = agents.tools.clone();
    let screen = events.clone();
    let offered = servers.offered(&app, projects.owner(&projects.root(&project)?)?, move |port| {
        if let Err(error) = screen.send(Event::Browser { port }) {
            eprintln!("could not report the browser of a chat: {error}");
        }
    })?;
    let own = agent.clone();
    let running = with_agent(&app, projects, project, agent, move |driver, root| {
        let report = pieces::gathered(move |event| {
            if let Err(error) = events.send(event) {
                eprintln!("could not report an agent event: {error}");
            }
        });
        let others: Vec<_> = others.into_iter().filter(Driver::is_installed).collect();
        let team = Team::new(root.clone(), credits, others, driver.tool_time, Box::new(report));
        team.remember(retired);
        let (server, folder) = (tools.clone(), root.clone());
        team.connect(Box::new(move |team, driver| {
            let bridges = offered.relays(driver, &folder).into_iter().map(|(name, relay)| server.bridge_to(team, name, relay));
            bridges.filter_map(|bridge| bridge.inspect_err(|error| eprintln!("could not offer a tool server: {error}")).ok()).collect()
        }));
        let mut bridges = team.bridges(driver);
        if !servers::is_managed(driver) {
            bridges.push(tools.bridge(&team)?);
        }
        let listener = team.clone();
        let earlier = earlier.as_deref().map(|session| Earlier { session, is_copy });
        let session =
            Session::open(driver, &root, credits, earlier, &bridges, Box::new(move |event| listener.pass_on(event)))?;
        team.attach(&session);
        Ok(Arc::new(Running { agent: own, session, team }))
    })
    .await?;
    let id = agents.last_id.fetch_add(1, Ordering::Relaxed) + 1;
    agents.sessions.lock().map_err(|error| error.to_string())?.insert(id, running);
    Ok(id)
}

// Not async: Tauri runs these in the order they were sent, so a stop cannot
// overtake its prompt. They only hand a message over, so they return fast.
#[tauri::command]
pub fn agent_prompt(agents: State<'_, Agents>, id: u32, prompt: Prompt) -> Result<(), String> {
    agents.get(id)?.team.prompt(prompt)
}

/// Gives a message to the agent while it works. False when it has to stop for that.
#[tauri::command]
pub fn agent_steer(agents: State<'_, Agents>, id: u32, prompt: Prompt) -> Result<bool, String> {
    let running = agents.get(id)?;
    // One that waits for its turn must be read first.
    if running.team.holds_a_prompt() {
        return Ok(false);
    }
    let is_taken = running.session.steer(&prompt)?;
    if is_taken {
        running.team.nudge();
    }
    Ok(is_taken)
}

/// Asks for a message of `agent_steer` that was not read yet, by how many came after it. False when the agent cannot.
#[tauri::command]
pub fn agent_take_back(agents: State<'_, Agents>, id: u32, later: usize) -> Result<bool, String> {
    agents.get(id)?.session.take_back(later)
}

/// Gives a message of the user to another agent, or to one more of the same kind. `earlier` is the id of a session to go on with.
#[tauri::command]
pub fn agent_assign(
    app: AppHandle,
    agents: State<'_, Agents>,
    id: u32,
    agent: String,
    title: String,
    earlier: Option<String>,
    prompt: Prompt,
) -> Result<(), String> {
    let running = agents.get(id)?;
    let knows_mode = agent == running.agent;
    if !knows_mode && accounts::others_of(&running.agent, std::slice::from_ref(&agent)).next().is_none() {
        return Err("Another account cannot work for this chat.".to_owned());
    }
    let member = added::find(&app, &agent)?;
    running.team.assign(member, Work { title, prompt, earlier, knows_mode })
}

/// Writes to a subagent of another agent that works. False when it does not, so that `agent_assign` lets it go on.
#[tauri::command]
pub fn agent_write_to_subagent(agents: State<'_, Agents>, id: u32, subagent: String, title: String, prompt: Prompt) -> Result<bool, String> {
    agents.get(id)?.team.write_to(&subagent, title, prompt, protocol::Author::User)
}

#[tauri::command]
pub fn agent_answer(
    agents: State<'_, Agents>,
    id: u32,
    approval: String,
    choice: Choice,
) -> Result<(), String> {
    let running = agents.get(id)?;
    if running.team.answer(&approval, &choice)? {
        return Ok(());
    }
    running.session.answer(&approval, choice)
}

/// What the page did for a tool of the app. Later than the agent waits, it means nothing.
#[tauri::command]
pub fn agent_app_answer(
    agents: State<'_, Agents>,
    id: u32,
    call: String,
    text: String,
    failed: bool,
    pictures: Vec<Image>,
) -> Result<(), String> {
    let reply = AppReply { text, pictures };
    agents.get(id)?.team.answer_call(&call, if failed { Err(reply.text) } else { Ok(reply) });
    Ok(())
}

#[tauri::command]
pub fn agent_stop(agents: State<'_, Agents>, id: u32) -> Result<(), String> {
    let running = agents.get(id)?;
    let _sending = running.team.sending();
    running.team.stop();
    running.session.stop()
}

/// Stops one subagent. A stop of the reply leaves them at work.
#[tauri::command]
pub fn agent_stop_subagent(agents: State<'_, Agents>, id: u32, subagent: String) -> Result<(), String> {
    let running = agents.get(id)?;
    if running.team.stop_child(&subagent) { Ok(()) } else { running.session.stop_subagent(&subagent) }
}

/// Stops one background task. The page only knows its id.
#[tauri::command]
pub fn agent_stop_task(agents: State<'_, Agents>, id: u32, of: Option<String>, task: String) -> Result<(), String> {
    agents.get(id)?.session_of(of.as_deref())?.stop_task(&task)
}

/// The last lines that a background task printed.
#[tauri::command]
pub async fn agent_task_output(agents: State<'_, Agents>, id: u32, of: Option<String>, task: String) -> Result<String, String> {
    let session = agents.get(id)?.session_of(of.as_deref())?;
    spawn_blocking(move || session.task_output(&task)).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn agent_close(agents: State<'_, Agents>, id: u32) -> Result<(), String> {
    agents.sessions.lock().map_err(|error| error.to_string())?.remove(&id);
    Ok(())
}
