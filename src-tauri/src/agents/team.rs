//! The other agents that may work for the agent of a chat, as its subagents.
//! They go on after the reply that started them, and end with the chat. They can start none themselves.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    app_tools,
    bridge::{self, Bridge},
    driver::Driver,
    process::GRACE,
    protocol::{Approval, Choice, Event, Listing, Prompt, ToolKind},
    session::{Report, Session},
};

pub const LIST: &str = "list_agents";
pub const RUN: &str = "run_agents";
pub const WAIT: &str = "wait_for_agents";
/// For agents that can be told how long a tool may take. Their own limit is a bit longer.
pub const LONG_TOOL_TIME: Duration = Duration::from_secs(60 * 60);
pub const MOST_AT_WORK: usize = 8;

/// Whether the tool is one of the app, which needs no question.
pub fn is_own_tool(name: &str) -> bool {
    is_team_tool(name) || is_one_of(name, &app_tools::ALL)
}

/// One that works with other agents. Their rows in the chat already show what it does.
fn is_team_tool(name: &str) -> bool {
    is_one_of(name, &[LIST, RUN, WAIT])
}

/// How agents write the name of a tool: "krakencode: run_agents", "mcp__krakencode__run_agents",
/// "MCP Tool run_agents".
fn is_one_of(name: &str, tools: &[&str]) -> bool {
    let plain = |text: &str| text.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let name = plain(name);
    let name = name.strip_prefix("mcptool").or_else(|| name.strip_prefix("mcp")).unwrap_or(&name);
    let name = name.strip_suffix("mcpserver").unwrap_or(name);
    tools.iter().map(|tool| plain(tool)).any(|tool| {
        name == tool || name == format!("{}{tool}", bridge::SERVER) || name == format!("{tool}{}", bridge::SERVER)
    })
}

/// Some work for another agent.
#[derive(Debug, serde::Deserialize)]
pub struct Task {
    /// Not needed for one that goes on.
    #[serde(default)]
    pub agent: String,
    /// The id of an earlier subagent, which knows what it did.
    #[serde(rename = "continue")]
    pub earlier: Option<String>,
    pub title: String,
    pub task: String,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// What an agent begins with.
pub struct Work {
    pub title: String,
    pub prompt: Prompt,
    /// The id of a session to go on with.
    pub earlier: Option<String>,
    /// The mode of the prompt is one of this agent. Otherwise one like it is looked up.
    pub knows_mode: bool,
}

/// A subagent that is done. Its program has ended and uses nothing, but its session can go on.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Retired {
    /// The id that the agent of the chat knows.
    pub id: String,
    /// The id of its agent.
    pub agent: String,
    pub session: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Missing for one from before the agent of the chat started.
    #[serde(skip)]
    ended: Option<Instant>,
}

/// What became of a task.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Working,
    /// Its last message.
    Done(String),
    Failed(String),
}

#[derive(Debug)]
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
    /// What the page was asked to do and has not answered.
    calls: Mutex<HashMap<String, Sender<Result<String, String>>>>,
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
    /// Those that can go on, by their id.
    retired: HashMap<String, Retired>,
    /// Calls of the tools of this app. The rows of the subagents already show them.
    hidden_tools: HashSet<String>,
}

impl State {
    /// One that is done and can go on.
    fn resting(&self, id: &str) -> Result<Retired, String> {
        let works = |session: &str| {
            self.children.values().any(|child| child.outcome == Outcome::Working && child.retires.session == session)
        };
        match self.retired.get(id) {
            Some(one) if works(&one.session) => Err(format!("“{id}” still works. Call {WAIT} first.")),
            Some(one) => Ok(one.clone()),
            None if self.children.get(id).is_some_and(|child| child.outcome == Outcome::Working) => {
                Err(format!("“{id}” still works. Call {WAIT} first."))
            }
            None => Err(format!("“{id}” cannot go on. Give the task to a new agent.")),
        }
    }

    fn at_work(&self) -> usize {
        self.children.values().filter(|child| child.outcome == Outcome::Working).count()
    }
}

struct Child {
    /// The name of its agent.
    agent: String,
    /// Without `ended`, until it is done. The session is empty until its agent tells it.
    retires: Retired,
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
    /// The user gave it the work, and the agent of the chat knows nothing of it.
    is_of_user: bool,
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
            calls: Mutex::default(),
            servers: OnceLock::new(),
        })
    }

    /// Before the first reply. Without it, the children only have the servers of their own settings.
    pub fn connect(&self, servers: Bridges) {
        let _ = self.servers.set(servers);
    }

    /// Those from before the agent of the chat started, such as before a restart of the app.
    pub fn remember(&self, retired: Vec<Retired>) {
        self.state().retired.extend(retired.into_iter().map(|one| (one.id.clone(), one)));
    }

    pub fn bridges(self: &Arc<Self>, driver: &Driver) -> Vec<Bridge> {
        self.servers.get().map(|servers| servers(self, driver)).unwrap_or_default()
    }

    /// Nothing panics while it holds the lock, and a chat must always end.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Belongs to a reply, so that the app does nothing that nobody asked for.
    pub fn open_call(&self) -> Result<(String, Receiver<Result<String, String>>), String> {
        if !self.state().is_replying {
            return Err("The reply is over.".to_owned());
        }
        let mut id = [0; 8];
        getrandom::fill(&mut id).map_err(|error| error.to_string())?;
        let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
        let (sender, answer) = channel();
        self.calls.lock().map_err(|error| error.to_string())?.insert(id.clone(), sender);
        Ok((id, answer))
    }

    pub fn close_call(&self, id: &str) {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }

    /// False when nobody waits for it any more.
    pub fn answer_call(&self, id: &str, result: Result<String, String>) -> bool {
        let sender = self.calls.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        sender.is_some_and(|sender| sender.send(result).is_ok())
    }

    pub fn tell(&self, event: Event) {
        (self.report)(event);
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
            Event::ToolStart { id, kind: ToolKind::Run, target } if is_team_tool(target) => {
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

    /// The user wrote to the agent, which must not go on waiting before it reads that.
    pub fn nudge(&self) {
        self.state().nudges += 1;
        self.changed.notify_all();
    }

    /// The user stopped the reply. The children go on.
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
        let mut state = self.state();
        let member = |id: &str| {
            let names = || self.members.iter().map(|member| member.id.as_str()).collect::<Vec<_>>().join(", ");
            let found = self.members.iter().position(|member| member.id == id);
            found.ok_or_else(|| format!("There is no agent “{id}”. There are: {}.", names()))
        };
        // None starts when one of them cannot.
        let tasks = tasks
            .into_iter()
            .map(|task| {
                let earlier = task.earlier.as_deref().map(|id| state.resting(id)).transpose()?;
                let agent = earlier.as_ref().map_or(&task.agent, |earlier| &earlier.agent);
                Ok((member(agent)?, earlier, task))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let sessions: Vec<_> = tasks.iter().filter_map(|(_, earlier, _)| Some(&earlier.as_ref()?.session)).collect();
        if sessions.iter().collect::<HashSet<_>>().len() < sessions.len() {
            return Err("Give an earlier agent one task at a time.".to_owned());
        }
        if !state.is_replying {
            return Err("The reply is over.".to_owned());
        }
        let at_work = state.at_work();
        if tasks.is_empty() || at_work + tasks.len() > MOST_AT_WORK {
            return Err(format!("Give 1 to {MOST_AT_WORK} tasks. {at_work} agents work already."));
        }
        let ids = tasks.into_iter().map(|(index, earlier, Task { title, task, model, effort, .. })| {
            let member = self.members[index].clone();
            let text = format!("{task}\n\nAnother agent gave you this task. {LAST_WORD}");
            let mode = state.is_planning.then(|| PLAN.to_owned());
            // As before, unless the agent chose something else. An effort belongs to its model.
            let effort = effort.or_else(|| earlier.as_ref().filter(|_| model.is_none())?.effort.clone());
            let model = model.or_else(|| earlier.as_ref()?.model.clone());
            let prompt = Prompt { text, model, effort, mode, is_risky: state.is_risky, ..Prompt::default() };
            let earlier = earlier.map(|earlier| earlier.session);
            let work = Work { title: title.clone(), prompt, earlier, knows_mode: false };
            let id = self.add(&mut state, member.clone(), work, false);
            (self.report)(Event::SubagentStart { id: id.clone(), agent: member.name, task: title, provider: Some(member.id) });
            id
        });
        Ok(ids.collect())
    }

    /// The caller reports it while it still has the lock, so that nothing of the child comes before.
    fn add(self: &Arc<Self>, state: &mut State, member: Driver, work: Work, is_of_user: bool) -> String {
        state.last_child += 1;
        let id = format!("{}-{}", self.name, state.last_child);
        state.children.insert(
            id.clone(),
            Child {
                agent: member.name.clone(),
                retires: Retired {
                    id: id.clone(),
                    agent: member.id.clone(),
                    session: work.earlier.clone().unwrap_or_default(),
                    model: work.prompt.model.clone(),
                    effort: work.prompt.effort.clone(),
                    ended: None,
                },
                title: work.title.clone(),
                session: None,
                answer: String::new(),
                has_used_tool: false,
                approvals: HashSet::new(),
                outcome: Outcome::Working,
                is_told: false,
                is_of_user,
            },
        );
        let (team, child) = (self.clone(), id.clone());
        thread::spawn(move || {
            drop(team.state());
            let chosen = (work.prompt.model.clone(), work.prompt.effort.clone());
            if let Err(message) = team.start(&child, &member, work) {
                team.end(&mut team.state(), &child, Outcome::Failed(message));
                return;
            }
            // Afterwards, because it can start the agent once more to ask it.
            if let Ok(listing) = team.listing(&member) {
                let (model, effort) = setup_of(&listing, chosen);
                (team.report)(Event::SubagentSetup { id: child, model, effort });
            }
        });
        id
    }

    /// Work that the user gives to an agent, also between two replies.
    pub fn assign(self: &Arc<Self>, member: Driver, mut work: Work) -> Result<(), String> {
        work.prompt.text = format!(
            "{}\n\nThis is a task for you alone. The agent of the chat works in the same folder and may do so now, \
             so leave changes that are not yours as they are. {LAST_WORD}",
            work.prompt.text
        );
        let mut state = self.state();
        if state.at_work() >= MOST_AT_WORK {
            return Err(format!("{MOST_AT_WORK} subagents work already. Wait until one is done, or stop one."));
        }
        let (agent, provider, task) = (member.name.clone(), member.id.clone(), work.title.clone());
        let id = self.add(&mut state, member, work, true);
        (self.report)(Event::SubagentAssigned { id, agent, task, provider });
        Ok(())
    }

    /// What came of the work that the user gave, for the next message to the agent of the chat. Tells it once.
    pub fn news(&self) -> Option<String> {
        let mut state = self.state();
        let news: Vec<_> = state
            .children
            .values_mut()
            .filter(|child| child.is_of_user && !child.is_told)
            .filter_map(|child| {
                let (Outcome::Done(result) | Outcome::Failed(result)) = &child.outcome else { return None };
                child.is_told = true;
                Some(format!("The task for {}:\n{}\n\nIts last message:\n{}", child.agent, child.title, result.trim()))
            })
            .collect();
        (!news.is_empty()).then(|| {
            format!("For your information, the user gave this work to other agents in the same folder:\n\n{}", news.join("\n\n"))
        })
    }

    fn start(self: &Arc<Self>, id: &str, member: &Driver, work: Work) -> Result<(), String> {
        let Work { prompt, earlier, knows_mode, .. } = work;
        let (is_risky, is_planning) = (prompt.is_risky, prompt.mode.as_deref() == Some(PLAN));
        // Otherwise its default mode, which asks.
        let mode = if knows_mode {
            prompt.mode.clone()
        } else if is_risky || is_planning {
            let Listing::Ready { modes, .. } = &*self.listing(member)? else {
                return Err(format!("{} is not signed in.", member.name));
            };
            modes.iter().find(|mode| if is_planning { mode.id == PLAN } else { mode.is_risky }).map(|mode| mode.id.clone())
        } else {
            None
        };
        if let Some(session) = &earlier {
            // Its last program may still write down what was said.
            let ended = self.state().retired.values().filter(|one| one.session == *session).filter_map(|one| one.ended).max();
            thread::sleep(ended.map_or(Duration::ZERO, |ended| GRACE.saturating_sub(ended.elapsed())));
        }
        let (team, child) = (Arc::downgrade(self), id.to_owned());
        let report = move |event| {
            if let Some(team) = Weak::upgrade(&team) {
                team.hear(&child, event);
            }
        };
        let session = Session::open(member, &self.root, self.credits, earlier.as_deref(), &self.bridges(member), Box::new(report))?;
        match self.state().children.get_mut(id) {
            Some(child) if child.outcome == Outcome::Working => child.session = Some(session.clone()),
            _ => return Ok(()), // Stopped while it started.
        }
        session.prompt(Prompt { mode, ..prompt })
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
            Event::Session { id: session } => {
                child.retires.session.clone_from(&session);
                return (self.report)(Event::SubagentSession { id: id.to_owned(), session });
            }
            // They end with it, so they need no other word when it does.
            Event::Tasks { tasks, .. } => return (self.report)(Event::Tasks { of: Some(id.to_owned()), tasks }),
            // Its limits and its context are not those of the chat, and the view has one level.
            // The browser is that of the chat, which hears of it by itself.
            Event::Woke
            | Event::Plan { .. }
            | Event::Resting
            | Event::Steered
            | Event::NotSteered
            | Event::TakenBack
            | Event::Browser { .. }
            | Event::AppCall { .. }
            | Event::Context { .. }
            | Event::Limits { .. }
            | Event::SubagentStart { .. }
            | Event::SubagentSetup { .. }
            | Event::SubagentAssigned { .. }
            | Event::SubagentSession { .. }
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
        // Its program ends here, and gives back its memory.
        child.session = None;
        let retired = Retired { ended: Some(Instant::now()), ..child.retires.clone() };
        child.approvals.drain().for_each(|id| (self.report)(Event::ApprovalEnd { id }));
        if !retired.session.is_empty() {
            state.retired.insert(id.to_owned(), retired);
        }
        (self.report)(Event::SubagentEnd { id: id.to_owned(), failed });
        self.changed.notify_all();
    }

    /// Waits for these, or for all, but not longer than the agent does.
    pub fn wait(&self, ids: &[String]) -> Result<Vec<Finding>, String> {
        let deadline = Instant::now() + self.patience;
        let mut state = self.state();
        if let Some(id) = ids.iter().find(|id| !state.children.contains_key(*id)) {
            return Err(if state.retired.contains_key(id) {
                format!("“{id}” is done, and you had its result. Give it more work with “continue” in {RUN}.")
            } else {
                format!("There is no agent with the id “{id}”.")
            });
        }
        // A result that was told once only fills the memory of the agent.
        let new: HashSet<_> =
            state.children.iter().filter(|(_, child)| !child.is_of_user && !child.is_told).map(|(id, _)| id.clone()).collect();
        let is_wanted = |id: &String| if ids.is_empty() { new.contains(id) } else { ids.contains(id) };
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

const LAST_WORD: &str = "Only your last message is passed on, so put the whole result in it.";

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

    fn retired(id: &str, session: &str) -> Retired {
        Retired { id: id.into(), agent: "claude".into(), session: session.into(), model: Some("m".into()), effort: None, ended: None }
    }

    #[test]
    fn one_that_is_done_can_go_on() {
        let (sender, events) = std::sync::mpsc::channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let mut missing = super::super::driver::built_in()[0].clone();
        missing.program = "kraken-no-such-program".into();
        let team = Team::new(std::env::temp_dir(), false, vec![missing], Duration::from_secs(5), report);
        // Also after a restart.
        team.remember(vec![retired("old", "S")]);
        team.begin_reply(&Prompt::default());
        let task = |id: &str| Task {
            agent: String::new(), earlier: Some(id.into()), title: "More".into(), task: "Go on".into(), model: None, effort: None,
        };
        assert!(team.run(vec![task("nobody")]).unwrap_err().contains("new agent"));
        assert!(team.run(vec![task("old"), task("old")]).unwrap_err().contains("one task at a time"));
        let ids = team.run(vec![task("old")]).unwrap();
        assert!(matches!(events.recv().unwrap(), Event::SubagentStart { provider: Some(agent), .. } if agent == "claude"));
        team.wait(&ids).unwrap();
        assert_eq!(team.state().retired[&ids[0]].session, "S", "the new id leads to the same session");
        assert_eq!(team.state().retired[&ids[0]].model.as_deref(), Some("m"));
        assert!(team.wait(&[]).unwrap().is_empty(), "it was told");

        // Two programs must never write to one session.
        let mut state = team.state();
        let child = state.children.get_mut(&ids[0]).unwrap();
        child.outcome = Outcome::Working;
        assert!(state.resting("old").unwrap_err().contains("still works"));
        drop(state);
        team.end(&mut team.state(), &ids[0], Outcome::Done("Done".into()));
        team.wait(&ids).unwrap();
        team.begin_reply(&Prompt::default());
        assert!(team.wait(&ids).unwrap_err().contains("continue"));
    }

    #[test]
    fn children_go_on_after_a_stop() {
        let (sender, events) = std::sync::mpsc::channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), Duration::from_secs(5), report);
        let child = || Child {
            agent: "Codex".into(),
            retires: retired("", ""),
            title: "Look".into(),
            session: None,
            answer: String::new(),
            has_used_tool: false,
            approvals: HashSet::new(),
            outcome: Outcome::Working,
            is_told: false,
            is_of_user: false,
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
    fn the_user_gives_work_that_the_agent_hears_of_once() {
        let (sender, events) = std::sync::mpsc::channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), Duration::from_secs(5), report);
        let mut missing = super::super::driver::built_in()[0].clone();
        missing.program = "kraken-no-such-program".into();
        let work = || Work { title: "Look".into(), prompt: Prompt::default(), earlier: None, knows_mode: true };
        // Also without a reply.
        team.assign(missing.clone(), work()).unwrap();
        let next = || events.recv_timeout(Duration::from_secs(5)).unwrap();
        let Event::SubagentAssigned { id, provider, .. } = next() else { panic!("the row comes first") };
        assert_eq!(provider, "claude");
        assert!(matches!(next(), Event::SubagentWork { .. }), "it tells why it could not start");
        assert_eq!(next(), Event::SubagentEnd { id, failed: true });

        team.begin_reply(&Prompt::default());
        assert!(team.wait(&[]).unwrap().is_empty(), "the agent of the chat does not wait for it");
        assert!(team.news().unwrap().contains("not installed"));
        assert_eq!(team.news(), None);
    }

    #[test]
    fn knows_its_own_tools_by_every_name() {
        for name in ["krakencode: run_agents", "mcp__krakencode__list_agents", "wait_for_agents (krakencode MCP Server)", "MCP Tool run_agents", "krakencode: app_draw"] {
            assert!(is_own_tool(name), "{name}");
        }
        assert!(is_team_tool("krakencode: run_agents") && !is_team_tool("krakencode: app_draw"));
        for name in ["grep run_agents src", "figma: draw", "other: run_agents", "krakencode: delete", ""] {
            assert!(!is_own_tool(name), "{name}");
        }
    }
}
