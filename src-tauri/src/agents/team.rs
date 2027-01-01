//! The other agents that may work for the agent of a chat, as its subagents.
//! They go on after the reply that started them, and end with the chat. They can start none themselves.

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    app_tasks, app_tools,
    bridge::{self, Bridge},
    driver::Driver,
    process::GRACE,
    protocol::{AppReply, Approval, Author, Choice, Earlier, Event, Listing, Prompt, ToolKind},
    session::{Report, Session},
    tasks::Tasks,
};

pub const LIST: &str = "list_agents";
pub const RUN: &str = "run_agents";
pub const WAIT: &str = "wait_for_agents";
pub const MESSAGE: &str = "message_agent";
pub const STOP: &str = "stop_agents";
pub const ALL: [&str; 5] = [LIST, RUN, WAIT, MESSAGE, STOP];
/// For agents that can be told how long a tool may take. Their own limit is a bit longer.
pub const LONG_TOOL_TIME: Duration = Duration::from_secs(60 * 60);
pub const MOST_AT_WORK: usize = 8;

/// Whether the tool is one of the app, which needs no question of its agent. Running a command asks by itself.
pub fn is_own_tool(name: &str) -> bool {
    is_team_tool(name) || is_one_of(name, &app_tools::ALL) || is_one_of(name, &app_tasks::ALL)
}

/// One that works with other agents. Their rows in the chat already show what it does.
fn is_team_tool(name: &str) -> bool {
    is_one_of(name, &ALL)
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
    #[serde(default)]
    pub title: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// It failed or was stopped.
    #[serde(default)]
    failed: bool,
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
    /// What the user wrote to it meanwhile. The agent of the chat did not see that.
    pub user_words: Vec<String>,
    /// How far one that still works has come.
    pub progress: String,
    /// It has a session, so more work can go to it.
    pub can_go_on: bool,
}

/// A message to a child that works.
#[derive(Clone)]
struct Word {
    /// As the user sees it.
    shown: String,
    prompt: Prompt,
    by: Author,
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
    calls: Mutex<HashMap<String, Sender<Result<AppReply, String>>>>,
    /// The servers of the user, for its children.
    servers: OnceLock<Bridges>,
    /// Those of the session of the agent of the chat.
    tasks: OnceLock<Arc<Tasks>>,
    /// That of the agent of the chat.
    session: OnceLock<Weak<Session>>,
    /// Held while a prompt or a stop goes to that agent, so that neither overtakes the other.
    sending: Mutex<()>,
}

/// The ways of one agent to the servers of the user.
pub type Bridges = Box<dyn Fn(&Arc<Team>, &Driver) -> Vec<Bridge> + Send + Sync>;

#[derive(Default)]
pub(super) struct State {
    /// Only then can the agent start others.
    pub(super) is_replying: bool,
    /// How many replies ended. Nobody hears the answer to a call from before.
    pub(super) ends: u32,
    /// How often the user wrote to the agent while it worked.
    nudges: u32,
    pub(super) is_risky: bool,
    /// Only looks and plans.
    pub(super) is_planning: bool,
    last_child: u32,
    children: BTreeMap<String, Child>,
    /// Those that can go on, by their id.
    retired: HashMap<String, Retired>,
    /// The sessions of those that the last list in a prompt named, so that it is not said again and again.
    told: HashSet<String>,
    /// The tokens in the memory of the agent of the chat. Much less of them means that it was summarized.
    context: u64,
    /// Calls of the tools of this app. The rows of the subagents already show them.
    hidden_tools: HashSet<String>,
    pub(super) gate: app_tasks::Gate,
}

impl State {
    /// The child that works in this session now. A session that goes on has a new id each time.
    fn at_work_as(&self, id: &str) -> Option<String> {
        let is_at_work = |child: &Child| child.outcome == Outcome::Working;
        if self.children.get(id).is_some_and(is_at_work) {
            return Some(id.to_owned());
        }
        let session = &self.retired.get(id)?.session;
        self.children.iter().find(|(_, child)| is_at_work(child) && child.retires.session == *session).map(|(id, _)| id.clone())
    }

    /// Every subagent of the chat once, the newest first.
    fn known(&self) -> Vec<Known<'_>> {
        let retired = self.retired.values().map(|one| (one.id.as_str(), (one, false)));
        let children = self.children.iter().map(|(id, child)| (id.as_str(), (&child.retires, child.outcome == Outcome::Working)));
        let turns: HashMap<_, _> = retired.chain(children).collect();
        let mut turns: Vec<_> = turns.into_iter().collect();
        turns.sort_by_key(|(id, _)| age(id));
        // The turns of one session are one subagent: its newest id, under the title of its first work.
        let mut known: Vec<Known> = Vec::new();
        let mut places = HashMap::new();
        for (id, (one, is_working)) in turns {
            let session = if one.session.is_empty() { id } else { &one.session };
            let place = *places.entry(session).or_insert(known.len());
            match known.get_mut(place) {
                Some(subagent) => {
                    subagent.titles.push(&one.title);
                    (subagent.id, subagent.one, subagent.is_working) = (id, one, is_working);
                }
                None => known.push(Known { id, one, titles: vec![&one.title], is_working }),
            }
        }
        known.sort_by_key(|subagent| std::cmp::Reverse(age(subagent.id)));
        known
    }

    /// One that is done and can go on.
    fn resting(&self, id: &str) -> Result<Retired, String> {
        let works = |session: &str| {
            self.children.values().any(|child| child.outcome == Outcome::Working && child.retires.session == session)
        };
        match self.retired.get(id) {
            Some(one) if works(&one.session) => Err(still_works(id)),
            Some(one) => Ok(one.clone()),
            None if self.children.get(id).is_some_and(|child| child.outcome == Outcome::Working) => Err(still_works(id)),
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
    /// Its mode, for the next turn of the same program.
    mode: Option<String>,
    /// Given to it in the middle of its turn, and not read yet.
    sent: VecDeque<Word>,
    /// For its next turn, because it could not take them.
    waiting: VecDeque<Word>,
    user_words: Vec<String>,
    /// The agent of the chat knows the outcome.
    is_told: bool,
    began: Instant,
    /// When it last did something, and what that was.
    last: (Instant, String),
    /// The ids of its tools.
    steps: HashSet<String>,
    /// The user gave it the work, and the agent of the chat knows nothing of it.
    is_of_user: bool,
}

impl Child {
    fn did(&mut self, what: impl FnOnce() -> String) {
        self.last = (Instant::now(), what());
    }

    /// In words, so that the agent of the chat can tell a slow one from one that is stuck.
    fn progress(&self) -> String {
        let time = span(self.began.elapsed());
        if !self.approvals.is_empty() {
            return format!("Still works, for {time}. It waits for the user to answer its question.");
        }
        let (quiet, what) = (self.last.0.elapsed(), &self.last.1);
        let steps = match self.steps.len() {
            1 => "1 step".to_owned(),
            count => format!("{count} steps"),
        };
        if quiet >= QUIET {
            format!("Still works, for {time}, {steps}. Nothing new for {}; the last was {what}.", span(quiet))
        } else {
            format!("Still works, for {time}, {steps}, the last {} ago: {what}. Long work is normal.", span(quiet))
        }
    }
}

fn span(time: Duration) -> String {
    match time.as_secs() {
        seconds @ ..60 => format!("{seconds} s"),
        seconds @ ..3600 => format!("{} min", seconds / 60),
        seconds => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
    }
}

/// A subagent with all its turns, see `State::known`.
struct Known<'a> {
    id: &'a str,
    /// Of its newest turn.
    one: &'a Retired,
    /// Of all its turns, the first one first.
    titles: Vec<&'a str>,
    is_working: bool,
}

impl Known<'_> {
    fn can_go_on(&self) -> bool {
        !self.is_working && !self.one.session.is_empty()
    }

    /// Titles are words of a model or of the user, so they must not look like a part of a note.
    fn title(&self) -> String {
        let line = self.titles.first().and_then(|title| title.trim().lines().next()).unwrap_or_default();
        line.replace("krakencode_note", "krakencode-note").chars().take(LONGEST_TITLE).collect()
    }
}

/// The ids of a team count up, and a later team has a later name. As text, 10 would come before 2.
fn age(id: &str) -> (&str, u32) {
    id.rsplit_once('-').and_then(|(team, number)| Some((team, number.parse().ok()?))).unwrap_or((id, 0))
}

fn still_works(id: &str) -> String {
    format!("“{id}” still works. Write to it with {MESSAGE}, or call {WAIT} first.")
}

/// Ends every result, so that the agent of the chat still knows the way at the next task.
pub fn how_to_go_on(id: &str) -> String {
    format!("Go on with this agent: {MESSAGE} with id “{id}” (several at once: “continue” in {RUN}).")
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
            tasks: OnceLock::new(),
            session: OnceLock::new(),
            sending: Mutex::default(),
        })
    }

    /// Before the first reply. Without it, the children only have the servers of their own settings.
    pub fn connect(&self, servers: Bridges) {
        let _ = self.servers.set(servers);
    }

    /// The session of the agent of the chat, before its first reply. Neither keeps it alive.
    pub fn attach(&self, session: &Arc<Session>) {
        self.use_tasks(session.tasks());
        let _ = self.session.set(Arc::downgrade(session));
    }

    pub(super) fn session(&self) -> Option<Arc<Session>> {
        self.session.get().and_then(Weak::upgrade)
    }

    /// Never taken while another lock is held.
    pub fn sending(&self) -> MutexGuard<'_, ()> {
        self.sending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn use_tasks(&self, tasks: Arc<Tasks>) {
        let _ = self.tasks.set(tasks);
    }

    pub(super) fn tasks(&self) -> Result<Arc<Tasks>, String> {
        self.tasks.get().cloned().ok_or_else(|| "The agent is not ready yet.".to_owned())
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn patience(&self) -> Duration {
        self.patience
    }

    /// Those from before the agent of the chat started, such as before a restart of the app.
    pub fn remember(&self, retired: Vec<Retired>) {
        self.state().retired.extend(retired.into_iter().map(|one| (one.id.clone(), one)));
    }

    pub fn bridges(self: &Arc<Self>, driver: &Driver) -> Vec<Bridge> {
        self.servers.get().map(|servers| servers(self, driver)).unwrap_or_default()
    }

    /// Nothing panics while it holds the lock, and a chat must always end.
    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Belongs to a reply, so that the app does nothing that nobody asked for.
    pub fn open_call(&self) -> Result<(String, Receiver<Result<AppReply, String>>), String> {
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
    pub fn answer_call(&self, id: &str, result: Result<AppReply, String>) -> bool {
        let sender = self.calls.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        sender.is_some_and(|sender| sender.send(result).is_ok())
    }

    pub fn tell(&self, event: Event) {
        (self.report)(event);
    }

    pub fn begin_reply(&self, prompt: &Prompt) {
        let mut state = self.state();
        let is_replying = state.is_replying;
        state.gate.begin(prompt, is_replying);
        state.is_replying = true;
        state.is_risky = prompt.is_risky;
        state.is_planning = prompt.mode.as_deref() == Some(PLAN);
        state.children.retain(|_, child| !child.is_told);
        state.hidden_tools.clear();
    }

    /// An event of the agent of the chat.
    pub fn pass_on(self: &Arc<Self>, event: Event) {
        // A task can start while the lock is held, and tells the list at once.
        if let Event::Tasks { .. } = event {
            return (self.report)(event);
        }
        let mut state = self.state();
        match &event {
            Event::ToolStart { id, kind: ToolKind::Run, target } if is_team_tool(target) => {
                state.hidden_tools.insert(id.clone());
                return;
            }
            Event::ToolStart { id, .. } | Event::ToolEnd { id, .. } if state.hidden_tools.contains(id) => return,
            Event::Done | Event::Failed { .. } => {
                let failed = state.gate.end_turn(matches!(event, Event::Failed { .. }));
                // The list of subagents in the prompt may be lost with it.
                if matches!(event, Event::Failed { .. }) {
                    state.told.clear();
                }
                if let Some(tasks) = self.tasks.get().filter(|_| !failed.is_empty()) {
                    tasks.untell(&failed);
                }
                self.end_reply(&mut state);
            }
            Event::Exited { .. } => self.end_children(&mut state),
            Event::Context { used, .. } => {
                if *used < state.context / 2 {
                    state.told.clear();
                }
                state.context = *used;
            }
            // It works by itself, in the way that the last message allowed.
            Event::Woke => {
                state.gate.turns += 1;
                state.is_replying = true;
            }
            _ => {}
        }
        let is_free = matches!(event, Event::Done | Event::Failed { .. }) && state.gate.can_go_on();
        // Still with the lock, so that nothing of a child comes after the end.
        (self.report)(event);
        if is_free {
            let team = self.clone();
            // Not here, because the session holds its lock while it reports.
            thread::spawn(move || team.go_on());
        }
    }

    /// The user wrote to the agent, which must not go on waiting before it reads that.
    pub fn nudge(&self) {
        self.state().nudges += 1;
        self.changed.notify_all();
    }

    /// The user stopped the reply. The children go on.
    pub fn stop(&self) {
        let mut state = self.state();
        // A message that still waited gets an end of its own.
        if state.gate.stop() {
            (self.report)(Event::Done);
        }
        self.end_reply(&mut state);
    }

    /// False when there is no such child.
    pub fn stop_child(&self, id: &str) -> bool {
        let mut state = self.state();
        self.end(&mut state, id, Outcome::Failed(USER_STOPPED.to_owned()));
        state.children.contains_key(id)
    }

    /// Writes to a child that works. It reads that in the middle of its turn, or in one more turn.
    /// False when it does not work, so that its session has to go on instead.
    pub fn write_to(&self, id: &str, shown: String, prompt: Prompt, by: Author) -> Result<bool, String> {
        let word = Word { shown, prompt, by };
        let (id, session) = {
            let mut state = self.state();
            let Some(id) = state.at_work_as(id) else { return Ok(false) };
            let Some(child) = state.children.get_mut(&id) else { return Ok(false) };
            let Some(session) = child.session.clone() else {
                // It still starts.
                child.waiting.push_back(word);
                return Ok(true);
            };
            (id, session)
        };
        let mut is_there = false;
        let prompt = word.prompt.clone();
        // Without the lock, because the child reports while it holds its own. `then` runs before it can end its turn.
        session.steer_then(&prompt, |is_taken| {
            let mut state = self.state();
            let Some(child) = state.children.get_mut(&id).filter(|child| child.outcome == Outcome::Working) else { return };
            is_there = true;
            if is_taken { child.sent.push_back(word) } else { child.waiting.push_back(word) }
        })?;
        Ok(is_there)
    }

    /// The agent of the chat writes to one of its children, at work or done.
    pub fn message(self: &Arc<Self>, id: &str, text: &str) -> Result<String, String> {
        if text.trim().is_empty() {
            return Err("There is no message.".to_owned());
        }
        if !self.state().is_replying {
            return Err("The reply is over.".to_owned());
        }
        let prompt = Prompt { text: text.to_owned(), ..Prompt::default() };
        if self.write_to(id, text.to_owned(), prompt, Author::Agent)? {
            return Ok(format!("It works, and reads this as soon as it can. Call {WAIT} for its result."));
        }
        let title = text.trim().lines().next().unwrap_or_default().chars().take(LONGEST_TITLE).collect();
        let task =
            Task { agent: String::new(), earlier: Some(id.to_owned()), title, task: text.to_owned(), model: None, effort: None };
        let ids = self.run(vec![task])?;
        Ok(format!("It did not work any more, and goes on with this under the id “{}”. Call {WAIT} for its result.", ids.join(", ")))
    }

    /// For the agent of the chat, which must not end what the user asked for. The user reads the reason.
    pub fn stop_own(&self, ids: &[String], reason: &str) -> Result<String, String> {
        let reason: String = reason.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_REASON).collect();
        if reason.is_empty() {
            return Err(format!(
                "Say why in “reason”. Stop one only when the user wants it, or it goes the wrong way in a manner that a \
                 message with {MESSAGE} cannot fix. Never because it is slow."
            ));
        }
        let mut state = self.state();
        let found = ids.iter().map(|id| {
            let id = state.at_work_as(id).ok_or_else(|| format!("“{id}” does not work."))?;
            if state.children[&id].is_of_user { Err(format!("The user gave “{id}” its work, so only the user stops it.")) } else { Ok(id) }
        });
        let found = found.collect::<Result<Vec<_>, _>>()?;
        if found.is_empty() {
            return Err("Name at least one id.".to_owned());
        }
        let answers = found.iter().map(|id| {
            self.end(&mut state, id, Outcome::Failed(format!("{AGENT_STOPPED}: {reason}")));
            if let Some(child) = state.children.get_mut(id) {
                child.is_told = true;
            }
            if state.retired.contains_key(id) {
                format!("Stopped “{id}”, which keeps its work. {}", how_to_go_on(id))
            } else {
                format!("Stopped “{id}” before it had a session, so it cannot go on.")
            }
        });
        Ok(answers.collect::<Vec<_>>().join("\n"))
    }

    /// The subagents of the chat, one line each. Those that broke off come first, to go on with.
    pub fn own(&self) -> String {
        let state = self.state();
        let mut known = state.known();
        let broke_off = |one: &Known| one.can_go_on() && one.one.failed;
        known.sort_by_key(|one| !broke_off(one));
        let lines = known.iter().take(MOST_LISTED).map(|one| {
            let status = match () {
                _ if one.is_working => "works",
                _ if broke_off(one) => "stopped or failed, go on with it",
                _ if one.can_go_on() => "done, can go on",
                _ => "failed",
            };
            format!("- {} (id: {}, agent: {}): {status}", one.title(), one.id, one.one.agent)
        });
        let lines: Vec<_> = lines.collect();
        if lines.is_empty() { "You have no subagents here yet.".to_owned() } else { lines.join("\n") }
    }

    /// Those that wait for more work. An agent that the chat no longer has cannot.
    fn idle<'a>(&self, state: &'a State) -> impl Iterator<Item = Known<'a>> {
        let known = state.known().into_iter();
        known.filter(|one| one.can_go_on() && self.members.iter().any(|member| member.id == one.one.agent))
    }

    /// Those that could have done some of the new tasks, so that the agent of the chat can choose one next time.
    pub fn idle_beside(&self, tasks: &[Task]) -> Option<String> {
        let state = self.state();
        let kinds: HashSet<_> = tasks.iter().filter(|task| task.earlier.is_none()).map(|task| task.agent.as_str()).collect();
        let continued: HashSet<_> =
            tasks.iter().filter_map(|task| Some(state.retired.get(task.earlier.as_deref()?)?.session.as_str())).collect();
        let mut idle: Vec<_> = self
            .idle(&state)
            .filter(|one| kinds.contains(one.one.agent.as_str()) && !continued.contains(one.one.session.as_str()))
            .collect();
        idle.sort_by_key(|one| !one.one.failed);
        let names = idle.iter().take(MOST_NAMED).map(|one| {
            let failed = if one.one.failed { ", broke off" } else { "" };
            format!("{} (id: {}{failed})", one.title(), one.id)
        });
        let names: Vec<_> = names.collect();
        (!names.is_empty()).then(|| format!("Idle agents of this kind that still know their work: {}.", names.join(", ")))
    }

    /// The idle ones, for a prompt, when the session has not heard of one of them: in a new reply, after a restart,
    /// and after its memory was summarized. With the sessions, for `heard_of` once the prompt is out.
    pub(super) fn roster(&self) -> Option<(String, Vec<String>)> {
        let state = self.state();
        let idle: Vec<_> = self.idle(&state).take(MOST_NAMED).collect();
        if idle.iter().all(|one| state.told.contains(&one.one.session)) {
            return None;
        }
        let names: Vec<_> = idle.iter().map(|one| format!("{} ({}, {})", one.title(), one.id, one.one.agent)).collect();
        let line = format!(
            "<krakencode_note>\nThis note is from the app, not from the user. Do not mention it.\n\
             Your subagents here: {}. More work on their topics goes to them, with {MESSAGE}.\n</krakencode_note>",
            names.join(", ")
        );
        Some((line, idle.iter().map(|one| one.one.session.clone()).collect()))
    }

    pub(super) fn heard_of(&self, sessions: Vec<String>) {
        self.state().told.extend(sessions);
    }

    /// The agent of the chat summarizes its memory, and may forget them.
    pub(super) fn forget_told(&self) {
        self.state().told.clear();
    }

    /// The chat is closed, so that no command of the app starts any more.
    pub fn close(&self) {
        let mut state = self.state();
        state.gate.close();
        self.end_reply(&mut state);
    }

    fn end_reply(&self, state: &mut State) {
        state.is_replying = false;
        state.ends += 1;
        state.gate.end_questions().for_each(|id| (self.report)(Event::ApprovalEnd { id }));
        self.changed.notify_all();
    }

    fn end_children(&self, state: &mut State) {
        for child in state.children.values_mut() {
            child.session = None;
            if child.outcome == Outcome::Working {
                child.outcome = Outcome::Failed("It was stopped.".to_owned());
            }
        }
        state.gate.close();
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

    /// False when the question is not one of a child, or about a command of the app.
    pub fn answer(&self, approval: &str, choice: &Choice) -> Result<bool, String> {
        if self.answer_task(approval, choice) {
            return Ok(true);
        }
        let Some((id, question)) = approval.split_once('/').filter(|(id, _)| id.starts_with(PREFIX)) else {
            return Ok(false);
        };
        let session = {
            let mut state = self.state();
            let Some(child) = state.children.get_mut(id) else { return Ok(true) };
            child.approvals.remove(approval);
            // The wait for the user was no silence of its own.
            child.last.0 = Instant::now();
            child.session.clone()
        };
        // Without the lock, because the child reports while it holds its own.
        session.map_or(Ok(()), |session| session.answer(question, choice.clone())).map(|()| true)
    }

    pub fn session_of(&self, child: &str) -> Option<Arc<Session>> {
        self.state().children.get(child)?.session.clone()
    }

    /// The process and the agent of each child that runs.
    pub fn programs(&self) -> Vec<(u32, String)> {
        let state = self.state();
        let running = |child: &Child| Some((child.session.as_ref()?.process_id(), child.agent.clone()));
        state.children.values().filter_map(running).collect()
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
        for (_, _, task) in tasks.iter().filter(|(_, earlier, _)| earlier.is_none()) {
            let title = task.title.trim();
            let known = state.known();
            let same = known.iter().filter(|one| one.titles.iter().any(|known| known.trim() == title));
            // One that works wins, and then one that can go on.
            if let Some(one) = same.clone().find(|one| one.is_working) {
                let id = one.id;
                return Err(format!(
                    "“{title}” works already, as “{id}”: write to it with {MESSAGE}. To start a second one anyway, \
                     give it another title."
                ));
            }
            if let Some(one) = self.idle(&state).find(|one| one.titles.iter().any(|known| known.trim() == title)) {
                let id = one.id;
                return Err(format!(
                    "“{title}” is idle and still knows its work: go on with {MESSAGE} and id “{id}”, or with \
                     “continue”: “{id}” in {RUN}. To start a second one anyway, give it another title."
                ));
            }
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
            let session = work.earlier.clone();
            let id = self.add(&mut state, member.clone(), work, false);
            (self.report)(Event::SubagentStart { id: id.clone(), agent: member.name, task: title, provider: Some(member.id) });
            self.tell_session(&id, session);
            id
        });
        Ok(ids.collect())
    }

    /// At once for one that goes on, so that the page shows its work as one thread.
    fn tell_session(&self, id: &str, session: Option<String>) {
        if let Some(session) = session {
            (self.report)(Event::SubagentSession { id: id.to_owned(), session });
        }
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
                    title: work.title.clone(),
                    model: work.prompt.model.clone(),
                    effort: work.prompt.effort.clone(),
                    failed: false,
                    ended: None,
                },
                title: work.title.clone(),
                session: None,
                answer: String::new(),
                has_used_tool: false,
                approvals: HashSet::new(),
                outcome: Outcome::Working,
                mode: None,
                sent: VecDeque::new(),
                waiting: VecDeque::new(),
                user_words: Vec::new(),
                is_told: false,
                began: Instant::now(),
                last: (Instant::now(), "its start".to_owned()),
                steps: HashSet::new(),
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
        let session = work.earlier.clone();
        let id = self.add(&mut state, member, work, true);
        (self.report)(Event::SubagentAssigned { id: id.clone(), agent, task, provider });
        self.tell_session(&id, session);
        Ok(())
    }

    /// What came of the work that the user gave, for the next message to the agent of the chat. Tells it once.
    pub fn news(&self) -> Option<String> {
        let mut state = self.state();
        let news: Vec<_> = state
            .children
            .iter_mut()
            .filter(|(_, child)| child.is_of_user && !child.is_told)
            .filter_map(|(id, child)| {
                let (Outcome::Done(result) | Outcome::Failed(result)) = &child.outcome else { return None };
                child.is_told = true;
                let words: String = child.user_words.drain(..).map(|word| format!("\n\nThen the user wrote to it:\n{word}")).collect();
                let go_on = if child.retires.session.is_empty() { String::new() } else { format!("\n{}", how_to_go_on(id)) };
                Some(format!("The task for {}:\n{}{words}\n\nIts last message:\n{}{go_on}", child.agent, child.title, result.trim()))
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
        let session = Session::open(member, &self.root, self.credits, earlier.as_deref().map(Earlier::from), &self.bridges(member), Box::new(report))?;
        match self.state().children.get_mut(id) {
            Some(child) if child.outcome == Outcome::Working => {
                child.session = Some(session.clone());
                child.mode.clone_from(&mode);
            }
            _ => return Ok(()), // Stopped while it started.
        }
        session.prompt(Prompt { mode, ..prompt })
    }

    /// An event of a child.
    fn hear(self: &Arc<Self>, id: &str, event: Event) {
        let mut state = self.state();
        let Some(child) = state.children.get_mut(id).filter(|child| child.outcome == Outcome::Working) else { return };
        let work = match event {
            Event::Text { ref text } => {
                if std::mem::take(&mut child.has_used_tool) {
                    child.answer.clear();
                }
                child.answer.push_str(text);
                child.did(|| "writing".to_owned());
                event
            }
            Event::ToolStart { id: ref tool, kind, ref target } => {
                child.has_used_tool = true;
                child.steps.insert(tool.clone());
                child.did(|| {
                    let kind = match kind {
                        ToolKind::Read => "read",
                        ToolKind::Edit => "edit",
                        ToolKind::Search => "search",
                        ToolKind::Run => "command",
                        ToolKind::Ask => "question",
                    };
                    let target: String = target.lines().next().unwrap_or_default().chars().take(LONGEST_TITLE).collect();
                    format!("{kind} “{target}”")
                });
                event
            }
            Event::Thinking { .. } => {
                child.did(|| "thinking".to_owned());
                event
            }
            // A long one was just at work.
            Event::ToolEnd { .. } => {
                child.last.0 = Instant::now();
                event
            }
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
            Event::Steered => {
                if let Some(word) = child.sent.pop_front() {
                    self.note(id, child, word);
                }
                return;
            }
            Event::NotSteered => return child.waiting.extend(child.sent.pop_front()),
            Event::Done if !(child.sent.is_empty() && child.waiting.is_empty()) => return self.one_more_turn(id, child),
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
            // Not shown, because the view has one level, but it is at work.
            Event::SubagentStart { .. } | Event::SubagentWork { .. } => return child.did(|| "work of its own subagents".to_owned()),
            // Its limits and its context are not those of the chat.
            // The browser is that of the chat, which hears of it by itself.
            Event::Woke
            | Event::Plan { .. }
            | Event::Resting
            | Event::Summarizing { .. }
            | Event::Summarized { .. }
            | Event::TakenBack
            | Event::Message { .. }
            | Event::Browser { .. }
            | Event::AppCall { .. }
            | Event::Context { .. }
            | Event::Limits { .. }
            | Event::SubagentSetup { .. }
            | Event::SubagentAssigned { .. }
            | Event::SubagentSession { .. }
            | Event::SubagentEnd { .. } => return,
        };
        (self.report)(Event::SubagentWork { id: id.to_owned(), work: Box::new(work) });
    }

    /// The child reads it now. What it says from here on answers that.
    fn note(&self, id: &str, child: &mut Child, Word { shown, by, .. }: Word) {
        child.has_used_tool = true;
        if by == Author::User {
            child.user_words.push(shown.clone());
        }
        (self.report)(Event::SubagentWork { id: id.to_owned(), work: Box::new(Event::Message { text: shown, by }) });
    }

    /// Its turn is over, and the same program goes on with what it did not read.
    fn one_more_turn(self: &Arc<Self>, id: &str, child: &mut Child) {
        let words: Vec<_> = child.sent.drain(..).chain(child.waiting.drain(..)).collect();
        let mut prompt =
            Prompt { model: child.retires.model.clone(), effort: child.retires.effort.clone(), mode: child.mode.clone(), ..Prompt::default() };
        for word in words {
            prompt.text = [prompt.text.as_str(), word.prompt.text.as_str()].join("\n\n").trim().to_owned();
            prompt.images.extend(word.prompt.images.iter().cloned());
            prompt.skills.extend(word.prompt.skills.iter().cloned());
            self.note(id, child, word);
        }
        let (team, id, session) = (self.clone(), id.to_owned(), child.session.clone());
        // Not here, because the child holds its own lock while it reports.
        thread::spawn(move || {
            if let Some(Err(message)) = session.map(|session| session.prompt(prompt)) {
                team.end(&mut team.state(), &id, Outcome::Failed(message));
            }
        });
    }

    fn end(&self, state: &mut State, id: &str, outcome: Outcome) {
        let Some(child) = state.children.get_mut(id).filter(|child| child.outcome == Outcome::Working) else { return };
        let failed = matches!(outcome, Outcome::Failed(_));
        if let Outcome::Failed(message) = &outcome {
            let unread: String =
                child.sent.drain(..).chain(child.waiting.drain(..)).map(|word| format!("\n\nIt did not read this: “{}”", word.shown)).collect();
            let work = Box::new(Event::Text { text: format!("\n\n{message}{unread}") });
            (self.report)(Event::SubagentWork { id: id.to_owned(), work });
        }
        child.outcome = outcome;
        // Its program ends here, and gives back its memory.
        child.session = None;
        child.retires.failed = failed;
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
        // An earlier id of one that went on stands for its work of now.
        let ids: Vec<_> = ids
            .iter()
            .map(|id| if state.children.contains_key(id) { None } else { state.at_work_as(id) }.unwrap_or_else(|| id.clone()))
            .collect();
        if let Some(id) = ids.iter().find(|id| !state.children.contains_key(*id)) {
            return Err(if state.retired.contains_key(id) {
                format!("“{id}” is done, and you had its result. Give it more work with {MESSAGE}, or “continue” in {RUN}.")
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
                let user_words = if child.is_told { std::mem::take(&mut child.user_words) } else { Vec::new() };
                let progress = if child.is_told { String::new() } else { child.progress() };
                let can_go_on = !child.retires.session.is_empty();
                let (title, outcome) = (child.title.clone(), child.outcome.clone());
                Finding { id: id.clone(), title, outcome, user_words, progress, can_go_on }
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

const LONGEST_TITLE: usize = 80;
const MOST_LISTED: usize = 20;
/// In a line of a prompt or of an answer.
const MOST_NAMED: usize = 5;
const LONGEST_REASON: usize = 200;
/// Longer than this without a step is worth a word.
const QUIET: Duration = Duration::from_secs(5 * 60);
pub const USER_STOPPED: &str = "The user stopped it.";
pub const AGENT_STOPPED: &str = "The agent of the chat stopped it";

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
        Retired { id: id.into(), agent: "claude".into(), session: session.into(), title: "Before".into(), model: Some("m".into()), effort: None, failed: false, ended: None }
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

    fn child() -> Child {
        Child {
            agent: "Codex".into(),
            retires: retired("", ""),
            title: "Look".into(),
            session: None,
            answer: String::new(),
            has_used_tool: false,
            approvals: HashSet::new(),
            outcome: Outcome::Working,
            mode: None,
            sent: VecDeque::new(),
            waiting: VecDeque::new(),
            user_words: Vec::new(),
            is_told: false,
            began: Instant::now(),
            last: (Instant::now(), "its start".into()),
            steps: HashSet::new(),
            is_of_user: false,
        }
    }

    #[test]
    fn a_child_at_work_reads_what_is_written_to_it() {
        let (sender, events) = std::sync::mpsc::channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), Duration::from_secs(5), report);
        let write = |id: &str, text: &str| team.write_to(id, text.into(), Prompt { text: text.into(), ..Prompt::default() }, Author::User);
        assert_eq!(write("team-a", "Hi"), Ok(false));
        team.begin_reply(&Prompt::default());
        let mut one = child();
        one.retires = retired("team-a", "S");
        team.state().children.insert("team-a".into(), one);
        team.state().retired.insert("old".into(), retired("old", "S"));
        assert_eq!(write("old", "Also the tests"), Ok(true), "an earlier id leads to the same session");
        assert_eq!(team.own(), "- Before (id: team-a, agent: claude): works");

        // It was busy, so it gets one more turn, and the result is the answer to that.
        team.hear("team-a", Event::Text { text: "First.".into() });
        team.hear("team-a", Event::Done);
        let said = Event::Message { text: "Also the tests".into(), by: Author::User };
        assert_eq!(events.try_iter().last(), Some(Event::SubagentWork { id: "team-a".into(), work: Box::new(said) }));
        team.hear("team-a", Event::Text { text: "Second.".into() });
        team.hear("team-a", Event::Done);
        let found = team.wait(&["team-a".to_owned()]).unwrap();
        assert_eq!(found[0].outcome, Outcome::Done("Second.".into()));
        assert_eq!(found[0].user_words, ["Also the tests"]);
        assert_eq!(write("old", "More"), Ok(false), "its session has to go on");
    }

    #[test]
    fn the_agent_stops_only_its_own() {
        let (sender, events) = std::sync::mpsc::channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), Duration::from_secs(5), report);
        let mut one = child();
        one.waiting.push_back(Word { shown: "And this".into(), prompt: Prompt::default(), by: Author::User });
        team.state().children.extend([("team-a".to_owned(), one), ("team-b".to_owned(), Child { is_of_user: true, ..child() })]);
        assert!(team.stop_own(&["team-b".into()], "Wrong way").unwrap_err().contains("only the user"));
        assert!(team.stop_own(&["nobody".into()], "Wrong way").is_err() && team.stop_own(&[], "Wrong way").is_err());
        team.stop_own(&["team-a".into()], "Wrong way").unwrap();
        let events: Vec<_> = events.try_iter().collect();
        let Event::SubagentWork { work, .. } = &events[0] else { panic!("{events:?}") };
        assert!(matches!(&**work, Event::Text { text } if text.contains("did not read this: “And this”")));
        assert_eq!(events[1], Event::SubagentEnd { id: "team-a".into(), failed: true });
    }

    /// A team of Codex and Claude, in a reply.
    fn replying() -> (Arc<Team>, Receiver<Event>) {
        let (sender, events) = channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let mut members: Vec<_> = super::super::driver::built_in().into_iter().filter(|one| ["claude", "codex"].contains(&one.id.as_str())).collect();
        members.iter_mut().for_each(|member| member.program = "kraken-no-such-program".into());
        let team = Team::new(std::env::temp_dir(), false, members, Duration::from_millis(100), report);
        team.begin_reply(&Prompt::default());
        (team, events)
    }

    fn task(agent: &str, title: &str) -> Task {
        Task { agent: agent.into(), earlier: None, title: title.into(), task: "Look".into(), model: None, effort: None }
    }

    #[test]
    fn one_at_work_tells_how_far_it_is() {
        let (team, _events) = replying();
        let mut one = child();
        one.began = Instant::now() - Duration::from_secs(14 * 60);
        team.state().children.insert("team-a".into(), one);
        let progress = || team.wait(&["team-a".to_owned()]).unwrap().remove(0).progress;
        assert_eq!(progress(), "Still works, for 14 min, 0 steps, the last 0 s ago: its start. Long work is normal.");
        let start = |id: &str, target: &str| Event::ToolStart { id: id.into(), kind: ToolKind::Run, target: target.into() };
        team.hear("team-a", start("1", ""));
        team.hear("team-a", start("1", "cargo test\nand more"));
        assert!(progress().contains("1 step, the last 0 s ago: command “cargo test”."), "{}", progress());
        team.state().children.get_mut("team-a").unwrap().last.0 -= Duration::from_secs(7 * 60);
        assert!(progress().ends_with("Nothing new for 7 min; the last was command “cargo test”."), "{}", progress());
        // A long tool that ends was at work.
        team.hear("team-a", Event::ToolEnd { id: "1".into(), failed: false, output: None });
        assert!(progress().contains("Long work is normal"));
        team.state().children.get_mut("team-a").unwrap().approvals.insert("team-a/1".into());
        assert!(progress().contains("waits for the user"));
    }

    #[test]
    fn an_earlier_id_waits_for_the_work_of_now() {
        let (team, _events) = replying();
        let now = Child { retires: retired("team-a", "S"), ..child() };
        team.state().children.insert("team-a".into(), now);
        team.state().retired.insert("old".into(), retired("old", "S"));
        assert_eq!(team.wait(&["old".to_owned()]).unwrap()[0].id, "team-a");
    }

    #[test]
    fn a_new_one_beside_an_idle_one_is_named_or_refused() {
        let (team, _events) = replying();
        for (id, session, title) in [("team-2", "A", "Look at tests"), ("team-10", "B", "Fix login")] {
            team.state().retired.insert(id.into(), Retired { title: title.into(), ..retired(id, session) });
        }
        // A later turn of the same session, under another title.
        team.state().retired.insert("team-11".into(), Retired { title: "And the docs".into(), ..retired("team-11", "A") });
        let note = team.idle_beside(&[task("claude", "Else")]).unwrap();
        assert_eq!(note, "Idle agents of this kind that still know their work: Look at tests (id: team-11), Fix login (id: team-10).");
        assert_eq!(team.idle_beside(&[task("codex", "Else")]), None, "another kind");
        let going_on = Task { earlier: Some("team-10".into()), ..task("", "More") };
        assert!(!team.idle_beside(&[going_on, task("claude", "Else")]).unwrap().contains("team-10"));

        for title in ["Look at tests", " And the docs "] {
            let refused = team.run(vec![task("codex", "Else"), task("claude", title)]).unwrap_err();
            assert!(refused.contains("message_agent and id “team-11”") && refused.contains("another title"), "{refused}");
        }
        assert!(team.state().children.is_empty(), "none started");
        team.state().children.insert("team-20".into(), Child { retires: Retired { title: "Watch".into(), ..retired("team-20", "") }, ..child() });
        let refused = team.run(vec![task("claude", "Watch")]).unwrap_err();
        assert!(refused.contains("works already, as “team-20”"), "{refused}");
        assert_eq!(team.run(vec![task("claude", "Watch more")]).unwrap().len(), 1);
    }

    #[test]
    fn what_broke_off_comes_first() {
        let (team, _events) = replying();
        for (id, session) in [("team-1", "A"), ("team-2", "B")] {
            team.state().children.insert(id.into(), Child { retires: retired(id, session), ..child() });
        }
        team.hear("team-1", Event::Failed { message: "You hit your usage limit.".into() });
        team.hear("team-2", Event::Done);
        assert_eq!(
            team.own(),
            "- Before (id: team-1, agent: claude): stopped or failed, go on with it\n- Before (id: team-2, agent: claude): done, can go on"
        );
        assert!(team.wait(&["team-1".to_owned()]).unwrap()[0].can_go_on);
        assert!(team.idle_beside(&[task("claude", "Else")]).unwrap().contains("Before (id: team-1, broke off), Before (id: team-2)"));
    }

    #[test]
    fn a_stop_needs_a_reason_that_the_user_reads() {
        let (team, events) = replying();
        team.state().children.insert("team-a".into(), Child { retires: retired("team-a", "S"), ..child() });
        for reason in ["", " \n "] {
            assert!(team.stop_own(&["team-a".into()], reason).unwrap_err().contains("reason"));
        }
        assert!(events.try_recv().is_err(), "it still works");
        let answer = team.stop_own(&["team-a".into()], "It edits\nthe wrong file.").unwrap();
        assert!(answer.contains("message_agent with id “team-a”"), "{answer}");
        let Ok(Event::SubagentWork { work, .. }) = events.try_recv() else { panic!("the reason comes first") };
        assert!(matches!(&*work, Event::Text { text } if text.ends_with("stopped it: It edits the wrong file.")));
    }

    #[test]
    fn the_idle_ones_are_said_once_until_the_memory_is_summarized() {
        let (team, _events) = replying();
        assert_eq!(team.roster(), None, "there are none");
        // From before a restart.
        team.remember((1..=7).map(|n| Retired { title: format!("Area {n}"), ..retired(&format!("team-{n}"), &format!("S{n}")) }).collect());
        let (line, sessions) = team.roster().unwrap();
        assert!(line.contains("Your subagents here: Area 7 (team-7, claude), Area 6"), "{line}");
        assert!(line.contains("Area 3 (team-3, claude).") && !line.contains("Area 2"), "{line}");
        assert!(team.roster().is_some(), "not heard yet");
        team.heard_of(sessions);
        assert_eq!(team.roster(), None);
        team.pass_on(Event::Context { used: 100_000, size: None });
        team.pass_on(Event::Context { used: 90_000, size: None });
        assert_eq!(team.roster(), None);
        team.pass_on(Event::Context { used: 20_000, size: None });
        let (_, sessions) = team.roster().expect("summarized");
        team.heard_of(sessions);
        team.state().retired.insert("team-8".into(), retired("team-8", "S8"));
        assert!(team.roster().is_some(), "a new one");
    }

    #[test]
    fn children_go_on_after_a_stop() {
        let (sender, events) = std::sync::mpsc::channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), Duration::from_secs(5), report);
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
        for name in ["krakencode: run_agents", "mcp__krakencode__list_agents", "wait_for_agents (krakencode MCP Server)", "MCP Tool run_agents", "krakencode: app_draw", "krakencode: app_read_chat"] {
            assert!(is_own_tool(name), "{name}");
        }
        assert!(is_team_tool("krakencode: run_agents") && !is_team_tool("krakencode: app_draw"));
        for name in ["grep run_agents src", "figma: draw", "other: run_agents", "krakencode: delete", ""] {
            assert!(!is_own_tool(name), "{name}");
        }
    }
}
