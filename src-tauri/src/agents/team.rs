//! The other agents that may work for the agent of a chat, as its subagents.
//! They go on after the reply that started them, and end with the chat. They can start none themselves.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    bridge::{self, Bridge},
    driver::Driver,
    protocol::{Approval, Choice, Event, Listing, Prompt, ToolKind},
    session::{Report, Session},
};

pub const LIST: &str = "list_agents";
pub const RUN: &str = "run_agents";
pub const WAIT: &str = "wait_for_agents";
/// For agents that can be told how long a tool may take. Their own limit is a bit longer.
pub const LONG_TOOL_TIME: Duration = Duration::from_secs(60 * 60);
pub const MOST_AT_WORK: usize = 8;

/// How agents write the name of a tool: "krakencode: run_agents", "mcp__krakencode__run_agents",
/// "MCP Tool run_agents".
pub fn is_own_tool(name: &str) -> bool {
    let plain = |text: &str| text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let name = plain(name);
    let name = name.strip_prefix("mcptool").or_else(|| name.strip_prefix("mcp")).unwrap_or(&name);
    let name = name.strip_suffix("mcpserver").unwrap_or(name);
    [LIST, RUN, WAIT].map(plain).iter().any(|tool| {
        name == tool || name == format!("{}{tool}", bridge::SERVER) || name == format!("{tool}{}", bridge::SERVER)
    })
}

/// Some work for another agent.
#[derive(Debug, serde::Deserialize)]
pub struct Task {
    pub agent: String,
    pub title: String,
    pub task: String,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// What became of a task.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Working,
    /// Its last message.
    Done(String),
    Failed(String),
}

pub struct Finding {
    pub id: String,
    pub title: String,
    pub outcome: Outcome,
}

pub struct Team {
    /// Starts the ids of its children. A chat can have several teams, one after the other.
    name: String,
    root: PathBuf,
    credits: bool,
    members: Vec<Driver>,
    /// How long the agent waits for one call of a tool.
    patience: Duration,
    /// To the chat.
    report: Report,
    state: Mutex<State>,
    /// A child ended, or the reply did.
    changed: Condvar,
    listings: Mutex<HashMap<String, Arc<Listing>>>,
    /// The servers of the user, for its children.
    servers: OnceLock<Bridges>,
}

/// The ways of one agent to the servers of the user.
pub type Bridges = Box<dyn Fn(&Arc<Team>, &Driver) -> Vec<Bridge> + Send + Sync>;

#[derive(Default)]
struct State {
    /// Only then can the agent start others.
    is_replying: bool,
    /// How many replies ended. Nobody hears the answer to a call from before.
    ends: u32,
    /// How often the user wrote to the agent while it worked.
    nudges: u32,
    is_risky: bool,
    /// Only looks and plans.
    is_planning: bool,
    last_child: u32,
    children: BTreeMap<String, Child>,
    /// Calls of the tools of this app. The rows of the subagents already show them.
    hidden_tools: HashSet<String>,
}

struct Child {
    /// The name of its agent.
    agent: String,
    title: String,
    /// `None` until it runs, and after its end.
    session: Option<Arc<Session>>,
    /// What it wrote since its last tool.
    answer: String,
    has_used_tool: bool,
    approvals: HashSet<String>,
    outcome: Outcome,
    /// The agent of the chat knows the outcome.
    is_told: bool,
}

/// Tells the ids of the children from those of the agent of the chat.
const PREFIX: &str = "team-";

impl Team {
    pub fn new(root: PathBuf, credits: bool, members: Vec<Driver>, patience: Duration, report: Report) -> Arc<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Arc::new(Self {
            name: format!("{PREFIX}{:x}", now.as_millis()),
            root,
            credits,
            members,
            patience,
            report,
            state: Mutex::default(),
            changed: Condvar::new(),
            listings: Mutex::default(),
            servers: OnceLock::new(),
        })
    }

    /// Before the first reply. Without it, the children only have the servers of their own settings.
    pub fn connect(&self, servers: Bridges) {
        let _ = self.servers.set(servers);
    }

    pub fn bridges(self: &Arc<Self>, driver: &Driver) -> Vec<Bridge> {
        self.servers.get().map(|servers| servers(self, driver)).unwrap_or_default()
    }

    /// Nothing panics while it holds the lock, and a chat must always end.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin_reply(&self, prompt: &Prompt) {
        let mut state = self.state();
        state.is_replying = true;
        state.is_risky = prompt.is_risky;
        state.is_planning = prompt.mode.as_deref() == Some(PLAN);
        state.children.retain(|_, child| !child.is_told);
        state.hidden_tools.clear();
    }

    /// An event of the agent of the chat.
    pub fn pass_on(&self, event: Event) {
        let mut state = self.state();
        match &event {
            Event::ToolStart { id, kind: ToolKind::Run, target } if is_own_tool(target) => {
                state.hidden_tools.insert(id.clone());
                return;
            }
            Event::ToolStart { id, .. } | Event::ToolEnd { id, .. } if state.hidden_tools.contains(id) => return,
            Event::Done | Event::Failed { .. } => self.end_reply(&mut state),
            Event::Exited { .. } => self.end_children(&mut state),
            // It works by itself, in the way that the last message allowed.
            Event::Woke => state.is_replying = true,
            _ => {}
        }
        // Still with the lock, so that nothing of a child comes after the end.
        (self.report)(event);
    }

    /// The user stopped the reply. The children go on.
    /// The user wrote to the agent, which must not go on waiting before it reads that.
    pub fn nudge(&self) {
        self.state().nudges += 1;
        self.changed.notify_all();
    }

    pub fn stop(&self) {
        self.end_reply(&mut self.state());
    }

    /// False when there is no such child.
    pub fn stop_child(&self, id: &str) -> bool {
        let mut state = self.state();
        self.end(&mut state, id, Outcome::Failed("The user stopped it.".to_owned()));
        state.children.contains_key(id)
    }

    fn end_reply(&self, state: &mut State) {
        state.is_replying = false;
        state.ends += 1;
        self.changed.notify_all();
    }

    fn end_children(&self, state: &mut State) {
        for child in state.children.values_mut() {
            child.session = None;
            if child.outcome == Outcome::Working {
                child.outcome = Outcome::Failed("It was stopped.".to_owned());
            }
        }
        self.end_reply(state);
    }

    /// For the end of the app, which cannot wait long.
    pub fn quit(&self, grace: Duration) {
        let sessions: Vec<_> = {
            let mut state = self.state();
            let sessions = state.children.values_mut().filter_map(|child| child.session.take()).collect();
            self.end_children(&mut state);
            sessions
        };
        sessions.iter().for_each(|session| session.end(grace));
    }

    /// False when the question is not one of a child.
    pub fn answer(&self, approval: &str, choice: &Choice) -> Result<bool, String> {
        let Some((id, question)) = approval.split_once('/').filter(|(id, _)| id.starts_with(PREFIX)) else {
            return Ok(false);
        };
        let session = {
            let mut state = self.state();
            let Some(child) = state.children.get_mut(id) else { return Ok(true) };
            child.approvals.remove(approval);
            child.session.clone()
        };
        // Without the lock, because the child reports while it holds its own.
        session.map_or(Ok(()), |session| session.answer(question, choice.clone())).map(|()| true)
    }

    pub fn session_of(&self, child: &str) -> Option<Arc<Session>> {
        self.state().children.get(child)?.session.clone()
    }

    pub fn members(&self) -> &[Driver] {
        &self.members
    }

    /// Asked once, because it starts the agent.
    pub fn listing(&self, member: &Driver) -> Result<Arc<Listing>, String> {
        let known = || self.listings.lock().map_err(|error| error.to_string());
        if let Some(listing) = known()?.get(&member.id) {
            return Ok(listing.clone());
        }
        let listing = Arc::new(member.list(&self.root)?);
        if matches!(*listing, Listing::Ready { .. }) {
            known()?.insert(member.id.clone(), listing.clone());
        }
        Ok(listing)
    }

    /// Starts all of them at once. Returns their ids.
    pub fn run(self: &Arc<Self>, tasks: Vec<Task>) -> Result<Vec<String>, String> {
        let member = |id: &str| {
            let names = || self.members.iter().map(|member| member.id.as_str()).collect::<Vec<_>>().join(", ");
            let found = self.members.iter().position(|member| member.id == id);
            found.ok_or_else(|| format!("There is no agent “{id}”. There are: {}.", names()))
        };
        // None starts when one of them cannot.
        let tasks = tasks
            .into_iter()
            .map(|task| Ok((member(&task.agent)?, task)))
            .collect::<Result<Vec<_>, String>>()?;
        let mut state = self.state();
        if !state.is_replying {
            return Err("The reply is over.".to_owned());
        }
        let at_work = state.children.values().filter(|child| child.outcome == Outcome::Working).count();
        if tasks.is_empty() || at_work + tasks.len() > MOST_AT_WORK {
            return Err(format!("Give 1 to {MOST_AT_WORK} tasks. {at_work} agents work already."));
        }
        let mut ids = Vec::new();
        for (index, task) in tasks {
            state.last_child += 1;
            let (id, member) = (format!("{}-{}", self.name, state.last_child), &self.members[index]);
            state.children.insert(
                id.clone(),
                Child {
                    agent: member.name.clone(),
                    title: task.title.clone(),
                    session: None,
                    answer: String::new(),
                    has_used_tool: false,
                    approvals: HashSet::new(),
                    outcome: Outcome::Working,
                    is_told: false,
                },
            );
            (self.report)(Event::SubagentStart {
                id: id.clone(),
                agent: member.name.clone(),
                task: task.title.clone(),
                provider: Some(member.id.clone()),
            });
            let (team, child) = (self.clone(), id.clone());
            thread::spawn(move || {
                let (member, chosen) = (&team.members[index], (task.model.clone(), task.effort.clone()));
                if let Err(message) = team.start(&child, member, task) {
                    team.end(&mut team.state(), &child, Outcome::Failed(message));
                    return;
                }
                // Afterwards, because it can start the agent once more to ask it.
                if let Ok(listing) = team.listing(member) {
                    let (model, effort) = setup_of(&listing, chosen);
                    (team.report)(Event::SubagentSetup { id: child, model, effort });
                }
            });
            ids.push(id);
        }
        Ok(ids)
    }

    fn start(self: &Arc<Self>, id: &str, member: &Driver, task: Task) -> Result<(), String> {
        let (is_risky, is_planning) = {
            let state = self.state();
            (state.is_risky, state.is_planning)
        };
        // Otherwise its default mode, which asks.
        let mode = if is_risky || is_planning {
            let Listing::Ready { modes, .. } = &*self.listing(member)? else {
                return Err(format!("{} is not signed in.", member.name));
            };
            modes.iter().find(|mode| if is_planning { mode.id == PLAN } else { mode.is_risky }).map(|mode| mode.id.clone())
        } else {
            None
        };
        let (team, child) = (Arc::downgrade(self), id.to_owned());
        let report = move |event| {
            if let Some(team) = Weak::upgrade(&team) {
                team.hear(&child, event);
            }
        };
        let session = Session::open(member, &self.root, self.credits, None, &self.bridges(member), Box::new(report))?;
        match self.state().children.get_mut(id) {
            Some(child) if child.outcome == Outcome::Working => child.session = Some(session.clone()),
            _ => return Ok(()), // Stopped while it started.
        }
        let text = format!(
            "{}\n\nAnother agent gave you this task. It sees only your last message, so put the whole result in it.",
            task.task
        );
        session.prompt(Prompt { text, model: task.model, effort: task.effort, mode, is_risky, ..Prompt::default() })
    }

    /// An event of a child.
    fn hear(&self, id: &str, event: Event) {
        let mut state = self.state();
        let Some(child) = state.children.get_mut(id).filter(|child| child.outcome == Outcome::Working) else { return };
        let work = match event {
            Event::Text { ref text } => {
                if std::mem::take(&mut child.has_used_tool) {
                    child.answer.clear();
                }
                child.answer.push_str(text);
                event
            }
            Event::ToolStart { .. } => {
                child.has_used_tool = true;
                event
            }
            Event::Thinking { .. } | Event::ToolEnd { .. } => event,
            Event::Approval(approval) => {
                let approval_id = format!("{id}/{}", approval.id);
                child.approvals.insert(approval_id.clone());
                let agent = Some(child.agent.clone());
                return (self.report)(Event::Approval(Approval { id: approval_id, agent, ..approval }));
            }
            Event::ApprovalEnd { id: approval } => {
                let approval = format!("{id}/{approval}");
                child.approvals.remove(&approval);
                return (self.report)(Event::ApprovalEnd { id: approval });
            }
            Event::Done => {
                let answer = std::mem::take(&mut child.answer);
                return self.end(&mut state, id, Outcome::Done(answer));
            }
            Event::Failed { message } | Event::Exited { message } => {
                return self.end(&mut state, id, Outcome::Failed(message));
            }
            // They end with it, so they need no other word when it does.
            Event::Tasks { tasks, .. } => return (self.report)(Event::Tasks { of: Some(id.to_owned()), tasks }),
            // Its limits, its context and its session are not those of the chat, and the view has one level.
            // The browser is that of the chat, which hears of it by itself.
            Event::Woke
            | Event::Resting
            | Event::Steered
            | Event::NotSteered
            | Event::Browser { .. }
            | Event::Context { .. }
            | Event::Limits { .. }
            | Event::Session { .. }
            | Event::SubagentStart { .. }
            | Event::SubagentSetup { .. }
            | Event::SubagentWork { .. }
            | Event::SubagentEnd { .. } => return,
        };
        (self.report)(Event::SubagentWork { id: id.to_owned(), work: Box::new(work) });
    }

    fn end(&self, state: &mut State, id: &str, outcome: Outcome) {
        let Some(child) = state.children.get_mut(id).filter(|child| child.outcome == Outcome::Working) else { return };
        let failed = matches!(outcome, Outcome::Failed(_));
        if let Outcome::Failed(message) = &outcome {
            let work = Box::new(Event::Text { text: format!("\n\n{message}") });
            (self.report)(Event::SubagentWork { id: id.to_owned(), work });
        }
        child.outcome = outcome;
        child.session = None;
        child.approvals.drain().for_each(|id| (self.report)(Event::ApprovalEnd { id }));
        (self.report)(Event::SubagentEnd { id: id.to_owned(), failed });
        self.changed.notify_all();
    }

    /// Waits for these, or for all, but not longer than the agent does.
    pub fn wait(&self, ids: &[String]) -> Result<Vec<Finding>, String> {
        let deadline = Instant::now() + self.patience;
        let mut state = self.state();
        if let Some(id) = ids.iter().find(|id| !state.children.contains_key(*id)) {
            return Err(format!("There is no agent with the id “{id}”."));
        }
        let is_wanted = |id: &String| ids.is_empty() || ids.contains(id);
        let (ends, nudges) = (state.ends, state.nudges);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let is_working =
                state.children.iter().any(|(id, child)| is_wanted(id) && child.outcome == Outcome::Working);
            if state.ends != ends {
                return Err("The reply is over.".to_owned());
            }
            if !is_working || left.is_zero() || state.nudges != nudges {
                break;
            }
            state = self.changed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        let children = state.children.iter_mut().filter(|(id, _)| is_wanted(id));
        Ok(children
            .map(|(id, child)| {
                child.is_told = child.outcome != Outcome::Working;
                Finding { id: id.clone(), title: child.title.clone(), outcome: child.outcome.clone() }
            })
            .collect())
    }
}

/// The model and the effort that work, with the defaults for what was not chosen.
fn setup_of(listing: &Listing, (model, effort): (Option<String>, Option<String>)) -> (Option<String>, Option<String>) {
    let Listing::Ready { models, .. } = listing else { return (model, effort) };
    let used = models.iter().find(|known| model.as_ref().map_or(known.is_default, |model| *model == known.id));
    let effort = effort.or_else(|| used?.default_effort.clone());
    (model.or_else(|| Some(used?.id.clone())), effort)
}

/// What the agents with such a mode call it.
const PLAN: &str = "plan";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_defaults_for_what_was_not_chosen() {
        let model = |id: &str, is_default| super::super::protocol::Model {
            id: id.into(),
            name: id.into(),
            detail: None,
            is_default,
            efforts: Vec::new(),
            default_effort: Some(format!("{id}-effort")),
        };
        let listing = Listing::Ready { models: vec![model("a", false), model("b", true)], modes: Vec::new() };
        let both = |model: &str, effort: &str| (Some(model.to_owned()), Some(effort.to_owned()));
        assert_eq!(setup_of(&listing, (None, None)), both("b", "b-effort"));
        assert_eq!(setup_of(&listing, (Some("a".into()), None)), both("a", "a-effort"));
        assert_eq!(setup_of(&listing, both("new", "high")), both("new", "high"));
    }

    #[test]
    fn children_go_on_after_a_stop() {
        let (sender, events) = std::sync::mpsc::channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), Duration::from_secs(5), report);
        let child = || Child {
            agent: "Codex".into(),
            title: "Look".into(),
            session: None,
            answer: String::new(),
            has_used_tool: false,
            approvals: HashSet::new(),
            outcome: Outcome::Working,
            is_told: false,
        };
        team.begin_reply(&Prompt::default());
        team.state().children.extend([("team-a".to_owned(), child()), ("team-b".to_owned(), child())]);
        let waiting = team.clone();
        let waiting = thread::spawn(move || waiting.wait(&[]));
        thread::sleep(Duration::from_millis(100));
        team.stop();
        assert!(waiting.join().unwrap().is_err(), "nobody hears the answer any more");

        team.hear("team-a", Event::Text { text: "Found it.".into() });
        team.hear("team-a", Event::Done);
        let end = |id: &str, failed| Event::SubagentEnd { id: id.into(), failed };
        assert_eq!(events.try_iter().last(), Some(end("team-a", false)), "also between two replies");

        // The next reply still gets the result, once.
        team.begin_reply(&Prompt::default());
        let found = team.wait(&["team-a".to_owned()]).unwrap();
        assert_eq!(found[0].outcome, Outcome::Done("Found it.".into()));
        team.pass_on(Event::Done);
        team.begin_reply(&Prompt::default());
        assert!(team.wait(&["team-a".to_owned()]).is_err());

        assert!(team.stop_child("team-b") && !team.stop_child("a"));
        assert_eq!(events.try_iter().last(), Some(end("team-b", true)));
        assert!(matches!(team.wait(&[]).unwrap()[..], [Finding { outcome: Outcome::Failed(_), .. }]));
    }

    #[test]
    fn knows_its_own_tools_by_every_name() {
        for name in ["krakencode: run_agents", "mcp__krakencode__list_agents", "wait_for_agents (krakencode MCP Server)", "MCP Tool run_agents"] {
            assert!(is_own_tool(name), "{name}");
        }
        for name in ["grep run_agents src", "other: run_agents", "krakencode: delete", ""] {
            assert!(!is_own_tool(name), "{name}");
        }
    }
}
