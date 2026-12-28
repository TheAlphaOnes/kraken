//! The Agent Client Protocol (ACP), version 1, which many agents speak.
//! <https://agentclientprotocol.com/protocol/v1/overview>

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command as Program,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::{
    bridge::{self, Bridge},
    child_files::ChildFiles,
    driver::Driver,
    iso_time,
    past::{self, PastSession, Said},
    preview::{changes, short_path},
    process::{Process, Received},
    protocol::{
        Approval, ApprovalOption, Choice, Command, Earlier, Event, LimitWindow, Listing, Mode, Model, Offer, Output, PlanStep, Preview, Prompt,
        Protocol, SignIn, StepStatus, ToolKind, list, text,
    },
    rpc::{self, Calls, Incoming},
    team,
};

const VERSION: u64 = 1;
/// The agent wants the user to sign in first.
const AUTH_REQUIRED: i64 = -32000;

/// Says yes to each question. Not a mode of the agent, so it is never told.
pub const AUTO: &str = "kraken:auto";
/// Stands for an agent without modes.
const ASK: &str = "kraken:ask";

/// How often to look whether an agent still works after it answered the prompt.
/// Agents give up on a tool after a time of their own, often a minute.
pub const TOOL_TIME: Duration = Duration::from_secs(45);
/// An old session can be long.
const RECALL_TIME: Duration = Duration::from_secs(60);
pub const LOOK_TIME: Duration = Duration::from_millis(500);
/// Looks in a row without work after which nothing more is expected, from an
/// agent that can be asked whether it works.
pub const LAST_LOOK: u32 = 4;
/// The same for an agent that cannot be asked: a model may take this long to begin.
const LAST_QUIET_LOOK: u32 = 30;

/// The updates that only come while an agent works.
const WORK: [&str; 3] = ["agent_message_chunk", "agent_thought_chunk", "tool_call"];

/// The first start of a package can be a long download.
const START_TIME: Duration = Duration::from_secs(120);
/// The user signs in with a browser meanwhile.
const SIGN_IN_TIME: Duration = Duration::from_secs(300);
/// Commands come after the session, without a sign that there will be any.
const COMMANDS_TIME: Duration = Duration::from_secs(3);
const LEAVE_TIME: Duration = Duration::from_secs(3);

/// Where an agent differs from the protocol.
pub trait Dialect: Send {
    fn capabilities(&self) -> Value {
        json!({ "subagents": {}, "auth": { "terminal": true } })
    }

    /// Looks at the answer to `initialize`.
    fn accept(&self, _answer: &Value) -> Result<(), String> {
        Ok(())
    }

    /// The way to use the login that the user has already, for an agent that
    /// wants to be told before a session is opened.
    fn known_login(&self, _answer: &Value) -> Option<Value> {
        None
    }

    /// The mode to work in when the user chose none.
    fn start_mode(&self) -> Option<&str> {
        None
    }

    /// A notice of its own, as the updates of the protocol. Each has its session.
    fn translate(&self, _root: &str, _method: &str, _params: &Value) -> Vec<(String, Value)> {
        Vec::new()
    }

    /// The limit that ended a reply, when its error tells when that starts again.
    fn limit_of(&self, _error: &Value) -> Option<LimitWindow> {
        None
    }

    /// A tool that only starts a subagent, which has a row of its own.
    fn is_launch(&self, _update: &Value) -> bool {
        false
    }

    /// How to ask for the model and the effort of a subagent, when its updates do
    /// not tell. It can take a moment, so it runs beside the chat.
    fn setup_question(&self, _child: &str) -> Option<SetupQuestion> {
        None
    }

    /// Asks whether the session works although no prompt runs. An error that
    /// `says_busy` means yes. Such an agent is stopped by closing its sessions.
    fn busy_question(&self, _session: &str) -> Option<(&'static str, Value)> {
        None
    }

    fn says_busy(&self, _error: &str) -> bool {
        false
    }

    /// Its subagents go on when its turn is cancelled. Most agents end them, and not all of those say so.
    fn subagents_outlive_cancel(&self) -> bool {
        false
    }

    /// It takes a prompt while another one runs. That one is then answered at once, and the work
    /// goes on for the new one.
    fn takes_more(&self) -> bool {
        false
    }

    /// Its commands can go on after the answer to the prompt. It then replies
    /// again, and ends that reply with a `usage_update`.
    fn commands_outlive_prompt(&self) -> bool {
        false
    }
}

/// The model and the effort. An empty one is not known.
pub type SetupQuestion = Box<dyn FnOnce() -> Option<(String, String)> + Send>;

/// An agent that only does what the protocol says.
pub struct Plain;

impl Dialect for Plain {}

pub fn protocol(driver: &Driver, root: &Path) -> Box<dyn Protocol> {
    Box::new(Acp::new(root, &driver.name, Box::new(Plain)))
}

/// Asks the agent itself, in a session that is closed again.
pub fn listing(driver: &Driver, root: &Path) -> Result<Listing, String> {
    listing_as(driver, root, Box::new(Plain))
}

pub fn listing_as(driver: &Driver, root: &Path, dialect: Box<dyn Dialect>) -> Result<Listing, String> {
    let acp = probe(driver, root, dialect, |_| {}, START_TIME, Duration::ZERO)?;
    if acp.is_signed_out {
        return Ok(Listing::SignedOut { command: acp.sign_in_command(driver), methods: acp.sign_in_methods() });
    }
    Ok(Listing::Ready { models: acp.models(), modes: acp.modes() })
}

pub fn offer(driver: &Driver, root: &Path) -> Result<Offer, String> {
    offer_as(driver, root, Box::new(Plain))
}

pub fn offer_as(driver: &Driver, root: &Path, dialect: Box<dyn Dialect>) -> Result<Offer, String> {
    let acp = probe(driver, root, dialect, |_| {}, START_TIME, COMMANDS_TIME)?;
    Ok(Offer { skills: Vec::new(), commands: acp.commands })
}

/// Waits until the user has signed in, which most agents do in a browser.
pub fn sign_in(driver: &Driver, root: &Path, method: &str) -> Result<(), String> {
    let acp = probe(driver, root, Box::new(Plain), |acp| acp.sign_in = Some(method.to_owned()), SIGN_IN_TIME, Duration::ZERO)?;
    if acp.is_signed_out { Err(format!("{} is still not signed in.", driver.name)) } else { Ok(()) }
}

pub fn past_sessions(driver: &Driver, root: &Path) -> Result<Vec<PastSession>, String> {
    let mut acp = probe(driver, root, Box::new(Plain), |acp| acp.opens = Opens::List, START_TIME, Duration::ZERO)?;
    acp.past.take().ok_or_else(|| acp.signed_out())
}

pub fn recall(driver: &Driver, root: &Path, id: &str) -> Result<Vec<Said>, String> {
    past::check_id(id)?;
    let prepare = |acp: &mut Acp| {
        acp.opens = Opens::Earlier(id.to_owned());
        acp.recalled = Some(Vec::new());
    };
    let mut acp = probe(driver, root, Box::new(Plain), prepare, RECALL_TIME, Duration::ZERO)?;
    if acp.is_signed_out {
        return Err(acp.signed_out());
    }
    let mut said: Vec<Said> = Vec::new();
    for next in acp.recalled.unwrap_or_default() {
        match (said.last_mut(), next) {
            // A long message comes in pieces.
            (Some(Said::User { text }), Said::User { text: more }) => text.push_str(&more),
            (_, next) => said.push(next),
        }
    }
    for said in &mut said {
        if let Said::User { text } = said {
            *text = past::spoken(text).to_owned();
        }
    }
    // A note of the app alone, such as the end of a task, is no message of the user.
    said.retain(|said| !matches!(said, Said::User { text } if text.is_empty()));
    Ok(past::newest(said))
}

/// Starts the agent, up to a session or the need to sign in.
fn probe(
    driver: &Driver,
    root: &Path,
    dialect: Box<dyn Dialect>,
    prepare: impl FnOnce(&mut Acp),
    time: Duration,
    commands_time: Duration,
) -> Result<Acp, String> {
    let mut acp = Acp::new(root, &driver.name, dialect);
    prepare(&mut acp);
    let (process, received) = Process::spawn(&mut driver.command(root)?)?;
    let mut out = Output::default();
    acp.start(&mut out);
    let mut deadline = Instant::now() + time;
    let mut has_session = false;
    loop {
        out.messages.drain(..).for_each(|message| process.send(message));
        if let Some(problem) = acp.problem.take() {
            return if acp.is_signed_out { Ok(acp) } else { Err(problem) };
        }
        if acp.past.is_some() {
            return Ok(acp);
        }
        if acp.session.is_some() && !has_session {
            has_session = true;
            deadline = Instant::now() + commands_time;
        }
        if has_session && !acp.commands.is_empty() {
            break;
        }
        match received.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Received::Message(message)) => acp.receive(&message, &mut out),
            Ok(Received::Exit(reason)) if !reason.is_empty() => return Err(reason),
            Ok(Received::Exit(_)) | Err(RecvTimeoutError::Disconnected) => {
                return Err("It ended without an answer.".to_owned());
            }
            Err(RecvTimeoutError::Timeout) if has_session => break,
            Err(RecvTimeoutError::Timeout) => return Err("It did not answer in time.".to_owned()),
        }
    }
    if let Some(message) = acp.leave() {
        let id = message["id"].clone();
        process.send(message);
        let deadline = Instant::now() + LEAVE_TIME;
        // An agent whose input closes ends at once, and would leave the session behind.
        while let Ok(Received::Message(message)) =
            received.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            && (message.get("method").is_some() || message["id"] != id)
        {}
    }
    Ok(acp)
}

/// Something about a session that the user can choose.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Role {
    Mode,
    Model,
    Effort,
}

struct Control {
    /// The id of a config option. `None` for the older calls of modes and models.
    option: Option<String>,
    current: String,
    /// Used when the user chose nothing.
    default: String,
    values: Vec<Setting>,
}

struct Setting {
    id: String,
    name: String,
    description: String,
    group: Option<String>,
}

impl Control {
    fn new(option: Option<&str>, current: &str, values: Vec<Setting>) -> Self {
        // It may still have what was chosen before, so a value with this name wins.
        let default = if values.iter().any(|value| value.id == "default") { "default" } else { current };
        Self { option: option.map(str::to_owned), current: current.to_owned(), default: default.to_owned(), values }
    }

    /// A select option, which can have its values in groups.
    fn from_option(option: &Value) -> Self {
        let mut values = Vec::new();
        for item in list(option, "/options") {
            match item.get("options") {
                Some(_) => {
                    let group = Some(text(item, "/name").to_owned());
                    values.extend(list(item, "/options").iter().map(|item| setting(item, "/value", group.clone())));
                }
                None => values.push(setting(item, "/value", None)),
            }
        }
        Self::new(Some(text(option, "/id")), text(option, "/currentValue"), values)
    }

    fn has(&self, id: &str) -> bool {
        self.values.iter().any(|value| value.id == id)
    }
}

fn setting(item: &Value, id: &str, group: Option<String>) -> Setting {
    Setting {
        id: text(item, id).to_owned(),
        name: text(item, "/name").to_owned(),
        description: text(item, "/description").to_owned(),
        group,
    }
}

fn role_of(option: &Value) -> Option<Role> {
    match (text(option, "/category"), text(option, "/id")) {
        ("mode", _) | ("", "mode") => Some(Role::Mode),
        ("model", _) | ("", "model") => Some(Role::Model),
        ("thought_level", _) | ("", "effort" | "thought_level" | "reasoning_effort") => Some(Role::Effort),
        _ => None,
    }
}

enum Call {
    Initialize,
    Authenticate,
    NewSession,
    Set(Role, String),
    Prompt,
    /// Whether the session works although no prompt runs.
    IsBusy,
    CloseSession,
    ResumeSession(String),
    ListSessions,
    /// Nothing depends on the answer.
    Leave,
}

/// A tool, with what is known about it so far.
#[derive(Clone)]
struct Tool {
    kind: ToolKind,
    target: String,
    output: Option<Preview>,
    /// Made to run without an end, such as a server.
    is_daemon: bool,
}

/// What the agent asked permission for, with the names of its answers.
struct Question {
    id: Value,
    session: String,
    options: Vec<Value>,
}

/// A subagent, which has a session of its own.
#[derive(Default)]
struct Child {
    title: String,
    is_running: bool,
    /// The agent says when it ends, so it is worth waiting for.
    has_state: bool,
    /// The reply that started it is over, and no other one waits for it.
    is_left: bool,
    /// The model and the effort, as they were told last.
    setup: (String, String),
}

/// Both are only unique in their session.
type InSession = (String, String);

/// What follows the sign-in.
enum Opens {
    New,
    Earlier(String),
    /// A copy of one, which stays as it is.
    Copy(String),
    /// Nothing, only the list of the sessions.
    List,
}

pub struct Acp {
    opens: Opens,
    past: Option<Vec<PastSession>>,
    /// Collects what was said in an earlier session, while the agent repeats it.
    recalled: Option<Vec<Said>>,
    is_repeating: bool,
    /// The session was made here. Any other one belongs to the user.
    is_own_session: bool,
    root: PathBuf,
    name: String,
    dialect: Box<dyn Dialect>,
    calls: Calls<Call>,
    /// The tool servers for each session.
    servers: Vec<Value>,
    /// The answer to `initialize`.
    agent: Value,
    /// The method to sign in with before the session.
    sign_in: Option<String>,
    is_signed_out: bool,
    /// Why no session can be opened.
    problem: Option<String>,
    session: Option<String>,
    /// A session that was closed to stop it. The next prompt opens it again.
    closed: Option<String>,
    controls: Vec<(Role, Control)>,
    /// Kept apart, because a control that is read again only tells what is chosen now.
    defaults: HashMap<Role, String>,
    commands: Vec<Command>,
    /// Says yes to each question in the name of the user, who chose that.
    approves: bool,
    /// A prompt that waits for the session or its settings.
    waiting: Option<Prompt>,
    is_running: bool,
    is_stopping: bool,
    /// The turn was cancelled, and did not end by itself.
    is_cancelled: bool,
    /// Prompts that a newer one took the place of, and that are not answered yet.
    steers: u32,
    /// How the prompt ended, while the work that it started goes on. The agent
    /// then answers again without a prompt, and may not say when that ends.
    outcome: Option<Event>,
    /// The looks in a row that found no work.
    looks: u32,
    /// Calls that only start a subagent.
    launches: Vec<InSession>,
    /// Calls that only change the to-do list.
    list_calls: HashSet<InSession>,
    /// The to-do list of Cursor by id, which only tells what changed.
    todos: Vec<(String, PlanStep)>,
    /// The message that each session writes now, to keep two in a row apart.
    messages: HashMap<String, String>,
    tools: HashMap<InSession, Tool>,
    questions: HashMap<String, Question>,
    /// By the id of their session.
    children: HashMap<String, Child>,
    /// One of an earlier reply has ended, and the agent can go on with what it found.
    can_wake: bool,
    /// For an agent that tells about its subagents only there.
    files: Option<ChildFiles>,
    /// The subagents whose model was asked for, and the answers.
    asked: usize,
    setups: (Sender<Setup>, Receiver<Setup>),
    looked_at: Instant,
}

/// A subagent, with its model and its effort.
type Setup = (String, Option<(String, String)>);

impl Acp {
    pub fn new(root: &Path, name: &str, dialect: Box<dyn Dialect>) -> Self {
        Self {
            opens: Opens::New,
            past: None,
            recalled: None,
            is_repeating: false,
            is_own_session: false,
            root: root.to_owned(),
            name: name.to_owned(),
            dialect,
            calls: Calls::default(),
            servers: Vec::new(),
            agent: Value::Null,
            sign_in: None,
            is_signed_out: false,
            problem: None,
            session: None,
            closed: None,
            controls: Vec::new(),
            defaults: HashMap::new(),
            commands: Vec::new(),
            approves: false,
            waiting: None,
            is_running: false,
            is_stopping: false,
            is_cancelled: false,
            steers: 0,
            outcome: None,
            looks: 0,
            launches: Vec::new(),
            list_calls: HashSet::new(),
            todos: Vec::new(),
            messages: HashMap::new(),
            tools: HashMap::new(),
            questions: HashMap::new(),
            children: HashMap::new(),
            can_wake: false,
            files: None,
            asked: 0,
            setups: channel(),
            looked_at: Instant::now(),
        }
    }

    fn control(&self, role: Role) -> Option<&Control> {
        self.controls.iter().find(|(known, _)| *known == role).map(|(_, control)| control)
    }

    /// Takes what an answer or an update says about the settings. `changed` is
    /// the one that was set, which can give the others new defaults.
    fn read_controls(&mut self, answer: &Value, changed: Option<Role>) {
        let mut found: Vec<(Role, Control)> = Vec::new();
        for option in list(answer, "/configOptions").iter().filter(|option| text(option, "/type") != "boolean") {
            if let Some(role) = role_of(option)
                && !found.iter().any(|(known, _)| *known == role)
            {
                found.push((role, Control::from_option(option)));
            }
        }
        // The list is always complete, so what it lacks is gone.
        let mut known = std::mem::take(&mut self.controls);
        known.retain(|(_, control)| found.is_empty() || control.option.is_none());
        for (role, current, values, id) in [
            (Role::Mode, "/modes/currentModeId", "/modes/availableModes", "/id"),
            (Role::Model, "/models/currentModelId", "/models/availableModels", "/modelId"),
        ] {
            let values = list(answer, values);
            if !values.is_empty() && !found.iter().any(|(known, _)| *known == role) {
                let values = values.iter().map(|value| setting(value, id, None)).collect();
                found.push((role, Control::new(None, text(answer, current), values)));
            }
        }
        for (role, control) in &mut found {
            let is_fresh = match changed {
                Some(Role::Mode) => *role != Role::Mode,
                Some(Role::Model) => *role == Role::Effort,
                _ => false,
            };
            let start = self.dialect.start_mode().filter(|_| *role == Role::Mode);
            let last = self.defaults.get(role).filter(|_| !is_fresh).map(String::as_str);
            if let Some(default) = last.or(start).filter(|default| control.has(default)) {
                control.default = default.to_owned();
            }
            self.defaults.insert(*role, control.default.clone());
        }
        known.retain(|(role, _)| !found.iter().any(|(new, _)| new == role));
        found.append(&mut known);
        self.controls = found;
    }

    fn models(&self) -> Vec<Model> {
        let Some(models) = self.control(Role::Model) else { return Vec::new() };
        // Only known for the model in use. Most agents have the same for all,
        // and one that a model does not have is not sent.
        let effort = self.control(Role::Effort);
        let efforts: Vec<String> =
            effort.map(|effort| effort.values.iter().map(|value| value.id.clone()).collect()).unwrap_or_default();
        models
            .values
            .iter()
            .map(|model| Model {
                id: model.id.clone(),
                name: model.name.clone(),
                detail: model.group.clone(),
                is_default: model.id == models.default,
                efforts: efforts.clone(),
                default_effort: effort.map(|effort| effort.default.clone()),
            })
            .collect()
    }

    fn modes(&self) -> Vec<Mode> {
        let mut modes: Vec<Mode> = match self.control(Role::Mode) {
            Some(modes) => modes
                .values
                .iter()
                .map(|mode| Mode {
                    id: mode.id.clone(),
                    name: mode.name.clone(),
                    description: mode.description.clone(),
                    is_default: mode.id == modes.default,
                    is_risky: is_risky(&mode.id),
                })
                .collect(),
            None => vec![Mode {
                id: ASK.to_owned(),
                name: "Default".to_owned(),
                description: "The agent decides when to ask".to_owned(),
                is_default: true,
                is_risky: false,
            }],
        };
        modes.push(auto_mode());
        modes
    }

    fn sign_in_methods(&self) -> Vec<SignIn> {
        list(&self.agent, "/authMethods")
            .iter()
            .filter(|method| matches!(text(method, "/type"), "" | "agent"))
            .map(|method| SignIn { id: text(method, "/id").to_owned(), name: text(method, "/name").to_owned() })
            .collect()
    }

    /// For an agent that signs in with a program in a terminal.
    fn sign_in_command(&self, driver: &Driver) -> Option<String> {
        let method = list(&self.agent, "/authMethods").iter().find(|method| text(method, "/type") == "terminal")?;
        let variables = method.get("env").and_then(Value::as_object).into_iter().flatten();
        let variables = variables.map(|(name, value)| format!("{name}={}", quote(value.as_str().unwrap_or_default())));
        let args = list(method, "/args").iter().filter_map(Value::as_str);
        let words = [driver.program.as_str()].into_iter().chain(driver.args.iter().map(String::as_str)).chain(args);
        Some(variables.chain(words.map(quote)).collect::<Vec<_>>().join(" "))
    }

    /// Removes the session of a probe, so that it does not stay in the list of the agent.
    fn leave(&mut self) -> Option<Value> {
        // An earlier session of the user must never be removed.
        if !self.is_own_session {
            return None;
        }
        let can = |name: &str| self.agent.pointer(&format!("/agentCapabilities/sessionCapabilities/{name}"));
        let is_there = |value: Option<&Value>| value.is_some_and(|value| !value.is_null());
        let method = if is_there(can("delete")) {
            "session/delete"
        } else if is_there(can("close")) {
            "session/close"
        } else {
            return None;
        };
        Some(self.calls.call(Call::Leave, method, json!({ "sessionId": self.session })))
    }

    /// Follows the subagents in the files that the agent writes.
    pub fn with_files(mut self, files: Option<ChildFiles>) -> Self {
        self.files = files;
        self
    }

    fn has_to_look(&self) -> bool {
        (self.is_running || !self.children.is_empty()) && (self.asked > 0 || self.files.as_ref().is_some_and(ChildFiles::is_open))
    }

    /// What the agent does not tell by itself about its subagents.
    fn look_after_children(&mut self, out: &mut Output) {
        self.looked_at = Instant::now();
        for (session, update) in self.files.as_mut().map(ChildFiles::news).unwrap_or_default() {
            self.update(&session, &update, out);
        }
        while let Ok((child, setup)) = self.setups.1.try_recv() {
            self.asked = self.asked.saturating_sub(1);
            if let Some((model, effort)) = setup {
                self.set_up(&child, &model, &effort, out);
            }
        }
    }

    /// No session can be opened, so this prompt and the next ones fail.
    fn give_up(&mut self, message: String, out: &mut Output) {
        self.problem = Some(message.clone());
        if self.is_running {
            self.finish(Event::Failed { message }, out);
        }
    }

    fn signed_out(&mut self) -> String {
        self.is_signed_out = true;
        format!("{} is not signed in. Open the list of models to see how.", self.name)
    }

    fn finish(&mut self, event: Event, out: &mut Output) {
        self.is_running = false;
        self.is_stopping = false;
        self.waiting = None;
        self.outcome = None;
        let failed = matches!(event, Event::Failed { .. });
        let ends_children = std::mem::take(&mut self.is_cancelled) && !self.dialect.subagents_outlive_cancel();
        // Those that tell when they end go on.
        self.children.retain(|id, child| {
            child.is_left = child.is_running && child.has_state && (child.is_left || !ends_children);
            if child.is_running && !child.is_left {
                out.emit(Event::SubagentEnd { id: id.clone(), failed });
            }
            child.is_left
        });
        let left = &self.children;
        if let Some(files) = &mut self.files {
            files.keep(|id| left.contains_key(id));
        }
        self.launches.retain(|(session, _)| left.contains_key(session));
        self.list_calls.clear();
        self.messages.retain(|session, _| left.contains_key(session));
        self.tools.retain(|(session, _), _| left.contains_key(session));
        self.cancel_questions(None, out);
        out.emit(event);
    }

    /// Those of a subagent that has ended, or those of the main agent, whose subagents go on.
    fn cancel_questions(&mut self, child: Option<&str>, out: &mut Output) {
        let children = &self.children;
        self.questions.retain(|approval, Question { id, session, .. }| {
            let is_open = child.map_or_else(|| children.get(session).is_some_and(|child| child.is_running), |child| child != session);
            if !is_open {
                out.send(cancelled(id));
                out.emit(Event::ApprovalEnd { id: approval.clone() });
            }
            is_open
        });
    }

    fn is_left(&self, session: &str) -> bool {
        self.children.get(session).is_some_and(|child| child.is_left)
    }

    /// The reply waits for these.
    fn has_children(&self) -> bool {
        self.children.values().any(|child| child.is_running && child.has_state && !child.is_left)
    }

    /// The prompt is answered. The subagents and commands that it started can
    /// still work, and what they find makes the agent go on by itself.
    fn answered(&mut self, event: Event, out: &mut Output) {
        self.look_after_children(out);
        // Such an agent has read what those that ended found.
        let is_followed = self.files.is_some();
        let goes_on = self.children.values().any(|child| child.has_state && !child.is_left && (child.is_running || !is_followed))
            || self.has_open_command();
        if !goes_on {
            self.finish(event, out);
            return;
        }
        self.outcome = Some(event);
        self.looks = 0;
        if !self.has_open_command() {
            // Not every agent tells how a tool ended. The prompt was answered without it.
            self.tools.retain(|(session, _), _| self.session.as_ref() != Some(session));
        }
        if self.is_stopping {
            self.stop_the_rest(out);
        } else if self.has_children() && !self.has_open_command() {
            out.emit(Event::Resting);
        }
    }

    fn has_open_command(&self) -> bool {
        self.dialect.commands_outlive_prompt()
            && self.tools.iter().any(|((session, _), tool)| {
                self.session.as_ref() == Some(session) && tool.kind == ToolKind::Run && !tool.is_daemon
            })
    }

    /// Whether something runs that will tell when it ends.
    fn is_waiting(&self) -> bool {
        self.has_children() || self.has_open_command()
    }

    /// Stops what the agent itself does after the answer to the prompt.
    fn stop_the_rest(&mut self, out: &mut Output) {
        let Some(session) = self.session.clone() else { return };
        if self.has_children() && !self.has_open_command() {
            self.finish(Event::Done, out);
            return;
        }
        if self.dialect.busy_question(&session).is_none() {
            out.send(rpc::notice("session/cancel", json!({ "sessionId": session })));
            self.finish(Event::Done, out);
        }
    }

    fn looked(&mut self, is_busy: bool, out: &mut Output) {
        if self.outcome.is_none() || self.is_waiting() {
            return;
        }
        self.looks = if is_busy { 0 } else { self.looks + 1 };
        let can_ask = self.session.as_deref().is_some_and(|session| self.dialect.busy_question(session).is_some());
        if is_busy && self.is_stopping {
            // Woken by the end of its subagents, which the user did not want.
            let params = json!({ "sessionId": self.session });
            out.send(self.calls.call(Call::CloseSession, "session/close", params));
        } else if self.looks >= if can_ask { LAST_LOOK } else { LAST_QUIET_LOOK }
            && let Some(event) = self.outcome.take()
        {
            self.finish(event, out);
        }
    }

    /// The first setting that the prompt wants different.
    fn next_setting(&self, prompt: &Prompt) -> Option<(Role, String)> {
        let mode = prompt.mode.as_ref().filter(|mode| ![AUTO, ASK].contains(&mode.as_str()));
        [(Role::Mode, mode), (Role::Model, prompt.model.as_ref()), (Role::Effort, prompt.effort.as_ref())]
            .into_iter()
            .find_map(|(role, wanted)| {
                let control = self.control(role)?;
                let value = wanted.unwrap_or(&control.default);
                // The efforts can differ between models.
                let is_missing = role == Role::Effort && !control.has(value);
                (*value != control.current && !is_missing).then(|| (role, value.clone()))
            })
    }

    /// Sends the waiting prompt as soon as the session and its settings are right.
    fn proceed(&mut self, out: &mut Output) {
        let Some(session) = self.session.clone() else { return };
        let Some(prompt) = self.waiting.take() else { return };
        self.approves = prompt.mode.as_deref() == Some(AUTO);
        if let Some((role, value)) = self.next_setting(&prompt) {
            let option = self.control(role).and_then(|control| control.option.clone());
            let (method, params) = match (option, role) {
                (Some(option), _) => {
                    let params = json!({ "sessionId": session, "configId": option, "value": value });
                    ("session/set_config_option", params)
                }
                (None, Role::Mode) => ("session/set_mode", json!({ "sessionId": session, "modeId": value })),
                (None, _) => ("session/set_model", json!({ "sessionId": session, "modelId": value })),
            };
            out.send(self.calls.call(Call::Set(role, value), method, params));
            self.waiting = Some(prompt);
            return;
        }
        // Agents tell nothing when they drop an image that they cannot use.
        if !prompt.images.is_empty() && !self.sees_images() {
            let message = format!("{} cannot look at images. Remove them and send the message again.", self.name);
            self.finish(Event::Failed { message }, out);
            return;
        }
        self.send_prompt(&session, &prompt, out);
    }

    fn sees_images(&self) -> bool {
        self.agent.pointer("/agentCapabilities/promptCapabilities/image") == Some(&Value::Bool(true))
    }

    fn send_prompt(&mut self, session: &str, prompt: &Prompt, out: &mut Output) {
        let images = prompt.images.iter().map(|image| {
            json!({ "type": "image", "mimeType": image.media_type, "data": image.data })
        });
        let content: Vec<Value> =
            images.chain([json!({ "type": "text", "text": prompt.written() })]).collect();
        let params = json!({ "sessionId": session, "prompt": content });
        out.send(self.calls.call(Call::Prompt, "session/prompt", params));
    }

    fn open_session(&mut self, out: &mut Output) {
        match std::mem::replace(&mut self.opens, Opens::New) {
            Opens::New => {
                let params = json!({ "cwd": self.root, "mcpServers": self.servers });
                out.send(self.calls.call(Call::NewSession, "session/new", params));
            }
            Opens::Earlier(session) => self.resume_session(session, out),
            Opens::Copy(session) if self.can("fork") => {
                let params = json!({ "sessionId": session, "cwd": self.root, "mcpServers": self.servers });
                out.send(self.calls.call(Call::NewSession, "session/fork", params));
            }
            // The page then begins a new one, with the messages.
            Opens::Copy(_) => self.give_up(format!("{} cannot copy a session.", self.name), out),
            Opens::List if self.can("list") => {
                let params = json!({ "cwd": self.root });
                out.send(self.calls.call(Call::ListSessions, "session/list", params));
            }
            Opens::List => {
                self.problem = Some(format!("{} does not list its earlier sessions.", self.name));
            }
        }
    }

    /// Something that not every agent can do with a session.
    fn can(&self, what: &str) -> bool {
        self.agent.pointer(&format!("/agentCapabilities/sessionCapabilities/{what}")).is_some()
    }

    fn resume_session(&mut self, session: String, out: &mut Output) {
        // Loading one also repeats what was said in it.
        let only_loads = !self.can("resume") && self.agent["agentCapabilities"]["loadSession"] == true;
        self.is_repeating = self.recalled.is_some() || only_loads;
        let method = if self.is_repeating { "session/load" } else { "session/resume" };
        let params = json!({ "sessionId": session, "cwd": self.root, "mcpServers": self.servers });
        out.send(self.calls.call(Call::ResumeSession(session), method, params));
    }

    fn reply(&mut self, call: Call, result: Result<&Value, String>, needs_sign_in: bool, out: &mut Output) {
        if matches!(call, Call::Prompt) && self.steers > 0 {
            self.steers -= 1;
            if self.is_running {
                self.messages.retain(|session, _| self.session.as_ref() != Some(session));
                out.emit(Event::Steered);
            }
            return;
        }
        let result = match result {
            Ok(result) => result,
            Err(mut message) => {
                let opens = matches!(call, Call::Initialize | Call::Authenticate | Call::NewSession);
                if needs_sign_in && !matches!(call, Call::Authenticate) {
                    message = self.signed_out();
                }
                match call {
                    Call::IsBusy => return self.looked(self.dialect.says_busy(&message), out),
                    Call::Leave => return,
                    Call::CloseSession => return self.finish(Event::Done, out),
                    Call::ResumeSession(session) => {
                        self.is_repeating = false;
                        self.closed = Some(session);
                        if self.recalled.is_some() {
                            self.problem = Some(message.clone());
                        }
                    }
                    Call::ListSessions => self.problem = Some(message.clone()),
                    _ => {}
                }
                if opens {
                    self.give_up(message, out);
                } else if self.is_running {
                    self.finish(Event::Failed { message }, out);
                }
                return;
            }
        };
        match call {
            Call::Initialize => {
                self.agent = result.clone();
                if result["protocolVersion"].as_u64().is_some_and(|version| version != VERSION) {
                    let message = format!("{} speaks a version of the protocol that KrakenCode does not know.", self.name);
                    return self.give_up(message, out);
                }
                if let Err(message) = self.dialect.accept(result) {
                    return self.give_up(message, out);
                }
                let chosen = self.sign_in.take().map(|method| json!({ "methodId": method }));
                match chosen.or_else(|| self.dialect.known_login(result)) {
                    Some(login) => out.send(self.calls.call(Call::Authenticate, "authenticate", login)),
                    None => self.open_session(out),
                }
            }
            Call::Authenticate => self.open_session(out),
            Call::NewSession => {
                let session = text(result, "/sessionId").to_owned();
                self.is_own_session = true;
                out.emit(Event::Session { id: session.clone() });
                self.session = Some(session);
                self.read_controls(result, None);
                self.proceed(out);
            }
            Call::Set(role, value) => {
                self.read_controls(result, Some(role));
                // Not every agent tells it, and asking again would never end.
                if let Some((_, control)) = self.controls.iter_mut().find(|(known, _)| *known == role) {
                    control.current = value;
                }
                self.proceed(out);
            }
            Call::Prompt => {
                let event = match text(result, "/stopReason") {
                    "refusal" => Event::Failed { message: "The model refused to answer.".to_owned() },
                    "max_tokens" => Event::Failed { message: "The model reached its longest answer.".to_owned() },
                    "max_turn_requests" => {
                        Event::Failed { message: format!("{} reached its limit of steps for one message.", self.name) }
                    }
                    _ => Event::Done,
                };
                self.answered(event, out);
            }
            Call::IsBusy => self.looked(false, out),
            Call::Leave => {}
            Call::CloseSession => {
                self.closed = self.session.take();
                self.finish(Event::Done, out);
            }
            Call::ListSessions => {
                let sessions = list(result, "/sessions").iter().filter(|session| {
                    // Some also list those of other folders.
                    Path::new(text(session, "/cwd")) == self.root
                });
                let sessions = sessions.filter_map(|session| {
                    let title = Some(past::title(text(session, "/title"))).filter(|title| !title.is_empty())?;
                    let updated_at = iso_time::millis(text(session, "/updatedAt")).unwrap_or_default();
                    Some(PastSession { id: text(session, "/sessionId").to_owned(), title, updated_at })
                });
                self.past = Some(sessions.collect());
            }
            Call::ResumeSession(session) => {
                self.is_repeating = false;
                out.emit(Event::Session { id: session.clone() });
                self.session = Some(session);
                self.read_controls(result, None);
                self.proceed(out);
            }
        }
    }

    /// `session` is the one that did it, which can be a subagent.
    fn update(&mut self, session: &str, update: &Value, out: &mut Output) {
        let is_root = self.session.as_deref().is_none_or(|root| root == session);
        match text(update, "/sessionUpdate") {
            // These also come between two prompts.
            "available_commands_update" if is_root => {
                self.commands = list(update, "/availableCommands")
                    .iter()
                    .map(|command| Command {
                        id: text(command, "/name").trim_start_matches('/').to_owned(),
                        description: text(command, "/description").to_owned(),
                    })
                    .collect();
                return;
            }
            "config_option_update" if is_root => return self.read_controls(update, None),
            "current_mode_update" if is_root => {
                if let Some((_, mode)) = self.controls.iter_mut().find(|(role, _)| *role == Role::Mode) {
                    mode.current = text(update, "/currentModeId").to_owned();
                }
                return;
            }
            kind if self.is_repeating => {
                if self.recalled.is_none() {
                    return;
                }
                let mut said: Vec<_> = if kind == "user_message_chunk" {
                    vec![Said::User { text: text(update, "/content/text").to_owned() }]
                } else {
                    self.work(session, update).into_iter().map(|event| Said::Agent { event }).collect()
                };
                self.recalled.iter_mut().for_each(|recalled| recalled.extend(said.drain(..)));
                return;
            }
            _ => {}
        }
        if !self.is_running {
            let ids = [session, text(update, "/sessionId"), text(update, "/subagentSessionId")];
            if is_root && self.can_wake && WORK.contains(&text(update, "/sessionUpdate")) {
                self.wake(out);
            } else if !ids.iter().any(|id| self.children.contains_key(*id)) {
                return;
            }
        }
        match text(update, "/sessionUpdate") {
            "subagent_update" => return self.child_update(update, out),
            // The names that Cursor has for it.
            "subagent_spawned" | "subagent_state_update" => {
                let state = match text(update, "/state") {
                    "" if text(update, "/sessionUpdate") == "subagent_spawned" => json!({ "state": "running" }),
                    "" => update["state"].clone(),
                    "failed" | "error" => json!({ "state": "idle", "stopReason": "error" }),
                    state => json!({ "state": state }),
                };
                let title = [text(update, "/task"), text(update, "/name")].into_iter().find(|title| !title.is_empty());
                let update = json!({ "sessionId": update["subagentSessionId"], "title": title.map(past::title),
                    "state": state, "setup": { "model": update.pointer("/_meta/cursor/model") } });
                return self.child_update(&update, out);
            }
            _ => {}
        }
        // Antigravity also tells the tools of a subagent as those of the main agent,
        // as `<subagent>:<tool>`. The files have them.
        let is_told_twice = self.files.is_some()
            && text(update, "/toolCallId").split_once(':').is_some_and(|(child, _)| self.children.contains_key(child));
        if is_told_twice {
            return;
        }
        if is_root {
            self.looks = 0;
            // What it says after a stop is not wanted any more.
            if self.is_stopping && self.outcome.is_some() {
                return;
            }
            out.events.extend(self.work(session, update));
            if text(update, "/sessionUpdate") == "usage_update"
                && let Some(used) = update["used"].as_u64()
            {
                // Zero is a size that the agent does not know.
                let size = update["size"].as_u64().filter(|size| *size > 0);
                out.emit(Event::Context { used, size });
            }
            let ends_reply = self.dialect.commands_outlive_prompt() && text(update, "/sessionUpdate") == "usage_update";
            if ends_reply
                && !self.is_waiting()
                && let Some(event) = self.outcome.take()
            {
                self.finish(event, out);
            }
        } else if self.children.contains_key(session) {
            self.start_child(session, false, out);
            for event in self.work(session, update) {
                out.emit(Event::SubagentWork { id: session.to_owned(), work: Box::new(event) });
            }
        }
    }

    /// The agent goes on by itself with what a subagent of an earlier reply found.
    fn wake(&mut self, out: &mut Output) {
        self.can_wake = false;
        self.is_running = true;
        self.outcome = Some(Event::Done);
        self.looks = 0;
        out.emit(Event::Woke);
    }

    /// A subagent is announced, or starts or ends its work.
    fn child_update(&mut self, update: &Value, out: &mut Output) {
        let id = text(update, "/sessionId");
        if id.is_empty() {
            return;
        }
        let child = self.children.entry(id.to_owned()).or_default();
        for title in [text(update, "/title"), text(update, "/description")] {
            if child.title.is_empty() {
                child.title = title.to_owned();
            }
        }
        match text(update, "/state/state") {
            "" => {}
            // It can run again after more work.
            "running" | "requires_action" => self.start_child(id, true, out),
            // Not known any more counts as ended, since no end will be told.
            _ => {
                child.has_state = true;
                self.looks = 0;
                self.tools.retain(|(session, _), _| session != id);
                if std::mem::take(&mut child.is_running) {
                    self.can_wake |= child.is_left && !self.is_running;
                    let failed = text(update, "/state/stopReason") == "error";
                    self.cancel_questions(Some(id), out);
                    out.emit(Event::SubagentEnd { id: id.to_owned(), failed });
                }
            }
        }
        self.set_up(id, text(update, "/setup/model"), text(update, "/setup/effort"), out);
    }

    fn set_up(&mut self, id: &str, model: &str, effort: &str, out: &mut Output) {
        let Some(child) = self.children.get_mut(id) else { return };
        let setup = (model.to_owned(), effort.to_owned());
        if child.setup == setup || (model.is_empty() && effort.is_empty()) {
            return;
        }
        child.setup = setup;
        let known = |name: &str| Some(name.to_owned()).filter(|name| !name.is_empty());
        out.emit(Event::SubagentSetup { id: id.to_owned(), model: known(model), effort: known(effort) });
    }

    /// Work alone starts only one that never had a state.
    fn start_child(&mut self, id: &str, has_state: bool, out: &mut Output) {
        let Some(child) = self.children.get_mut(id) else { return };
        if child.is_running || (child.has_state && !has_state) {
            child.has_state |= has_state;
            return;
        }
        child.is_running = true;
        child.has_state = has_state;
        child.is_left = !self.is_running;
        let task = if child.title.is_empty() { "Subagent" } else { &child.title };
        out.emit(Event::SubagentStart { id: id.to_owned(), agent: self.name.clone(), task: task.to_owned(), provider: None });
        if let Some(question) = self.dialect.setup_question(id) {
            self.asked += 1;
            let (sender, id) = (self.setups.0.clone(), id.to_owned());
            thread::spawn(move || sender.send((id, question())));
        }
    }

    /// What Cursor says after a call that changed its to-do list.
    fn change_todos(&mut self, params: &Value, out: &mut Output) {
        // It does not name the session, so the call tells that it is not that of a subagent.
        let is_own = self.list_calls.iter().any(|(_, call)| call == text(params, "/toolCallId"));
        if !self.is_running || !is_own {
            return;
        }
        if params["merge"] != true {
            self.todos.clear();
        }
        for todo in list(params, "/todos") {
            let id = text(todo, "/id");
            let known = self.todos.iter().position(|(known, _)| known == id);
            let step = StepStatus::read(text(todo, "/status"))
                .map(|status| (id.to_owned(), PlanStep { text: text(todo, "/content").to_owned(), status }));
            match (known, step) {
                (Some(index), Some(step)) => self.todos[index] = step,
                (Some(index), None) => drop(self.todos.remove(index)),
                (None, step) => self.todos.extend(step),
            }
        }
        out.emit(Event::Plan { steps: self.todos.iter().map(|(_, step)| step.clone()).collect() });
    }

    fn work(&mut self, session: &str, update: &Value) -> Vec<Event> {
        let is_root = self.session.as_deref().is_none_or(|root| root == session);
        let mut events = Vec::new();
        match text(update, "/sessionUpdate") {
            "agent_message_chunk" => {
                let message = text(update, "/messageId").to_owned();
                let last = self.messages.insert(session.to_owned(), message.clone());
                if last.is_some_and(|last| last != message) {
                    events.push(Event::Text { text: "\n\n".to_owned() });
                }
                events.push(Event::Text { text: text(update, "/content/text").to_owned() });
            }
            "agent_thought_chunk" => {
                events.push(Event::Thinking { text: text(update, "/content/text").to_owned() });
            }
            "plan" if is_root => events.push(Event::plan(list(update, "/entries"), "content")),
            "tool_call" | "tool_call_update" => {
                let id = text(update, "/toolCallId").to_owned();
                let key = (session.to_owned(), id.clone());
                let is_of_cursor = text(update, "/rawInput/_toolName") == "updateTodos";
                if is_root && (is_of_cursor || text(update, "/name") == "todowrite") {
                    self.list_calls.insert(key.clone());
                }
                if self.list_calls.contains(&key) && text(update, "/status") != "failed" {
                    // OpenCode has the whole list here. That of Cursor comes to `change_todos`.
                    if !is_of_cursor && let Some(todos) = update["rawInput"]["todos"].as_array() {
                        events.push(Event::plan(todos, "content"));
                    }
                    return events;
                }
                if self.dialect.is_launch(update) || self.files.as_ref().is_some_and(|files| files.is_launch(update)) {
                    self.launches.push(key.clone());
                }
                // One that failed started nothing, so its reason must show.
                if self.launches.contains(&key) && text(update, "/status") != "failed" {
                    if self.is_running
                        && text(update, "/status") == "completed"
                        && let Some(files) = &mut self.files
                    {
                        files.launched(session, update);
                    }
                    return events;
                }
                let known = self.tools.get(&key).cloned();
                let tool = describe(&self.root, known.clone(), update);
                if known.is_none_or(|known| known.kind != tool.kind || known.target != tool.target) {
                    let (kind, target) = (tool.kind, tool.target.clone());
                    events.push(Event::ToolStart { id: id.clone(), kind, target });
                }
                let status = text(update, "/status");
                if matches!(status, "completed" | "failed") {
                    self.tools.remove(&key);
                    events.push(Event::ToolEnd { id, failed: status == "failed", output: tool.output });
                } else {
                    self.tools.insert(key, tool);
                }
            }
            _ => {}
        }
        events
    }

    fn ask(&mut self, id: &Value, params: &Value, out: &mut Output) {
        let call = &params["toolCall"];
        let of_child = |id: &str| self.children.get(id).is_some_and(|child| child.is_running);
        // OpenCode asks in the main session, and names the subagent in the tool, as `<subagent>:<tool>`.
        let child = text(call, "/toolCallId").split_once(':').map(|(child, _)| child).filter(|child| of_child(child));
        let session = child.unwrap_or(text(params, "/sessionId"));
        // A subagent goes on after a stop.
        let is_of_child = of_child(session);
        if !is_of_child && (!self.is_running || self.is_stopping) {
            out.send(cancelled(id));
            return;
        }
        self.looks = 0;
        let key = (session.to_owned(), text(call, "/toolCallId").to_owned());
        let known = self.tools.get(&key).cloned();
        let Tool { kind, target, output, .. } = describe(&self.root, known, call);
        let options = list(params, "/options").to_vec();
        let of_kind = |kind: &str| options.iter().filter(|option| text(option, "/kind") == kind).count();
        let (once, always, deny) = (of_kind("allow_once"), of_kind("allow_always"), of_kind("reject_once"));
        // Anything else is a question with answers of its own.
        let is_usual = once == 1 && always <= 1 && deny == 1 && once + always + deny == options.len();
        let approval = id.to_string();
        self.questions.insert(approval.clone(), Question { id: id.clone(), session: session.to_owned(), options: options.clone() });
        // A question to the user can use the same request, with several ways to say yes.
        // Its subagents ask for themselves. Another server can have a tool with the same name.
        let is_own = kind == ToolKind::Run && team::is_own_tool(&target) && call.to_string().contains(bridge::SERVER);
        if (self.approves || is_own) && once == 1 {
            self.answer(&approval, Choice::Once, out);
            return;
        }
        let always = options.iter().find(|option| text(option, "/kind") == "allow_always");
        let own = options.iter().map(|option| ApprovalOption {
            id: text(option, "/optionId").to_owned(),
            name: text(option, "/name").to_owned(),
        });
        out.emit(Event::Approval(Approval {
            id: approval,
            agent: is_of_child.then(|| self.name.clone()),
            kind,
            target,
            preview: output,
            always: always.filter(|_| is_usual).map(|option| text(option, "/name").to_owned()),
            options: if is_usual { Vec::new() } else { own.collect() },
            questions: Vec::new(),
        }));
    }
}

fn cancelled(id: &Value) -> Value {
    rpc::reply(id, json!({ "outcome": { "outcome": "cancelled" } }))
}

/// Agents name them freely. These are the names in use for one that asks nothing.
fn is_risky(mode: &str) -> bool {
    let mode = mode.to_lowercase();
    ["yolo", "bypass", "full-access", "full_access", "dangerous"].iter().any(|name| mode.contains(name))
}

pub fn auto_mode() -> Mode {
    Mode {
        id: AUTO.to_owned(),
        name: "Auto-approve".to_owned(),
        description: "Does everything without asking".to_owned(),
        is_default: false,
        is_risky: true,
    }
}

/// A word of a command, as a person would type it. Only to show it.
pub fn quote(word: &str) -> String {
    let is_plain = |letter: char| letter.is_alphanumeric() || "-_./:=@%+,~".contains(letter);
    if !word.is_empty() && word.chars().all(is_plain) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

impl Protocol for Acp {
    fn resume(&mut self, earlier: Earlier, _program: &mut Program) {
        let session = earlier.session.to_owned();
        self.opens = if earlier.is_copy { Opens::Copy(session) } else { Opens::Earlier(session) };
    }

    fn connect(&mut self, bridge: &Bridge, _program: &mut Program) {
        let environment = bridge.environment().map(|(name, value)| json!({ "name": name, "value": value }));
        self.servers.push(json!({
            "name": bridge.name,
            "command": bridge.program,
            "args": [bridge::ARGUMENT],
            "env": environment,
        }));
    }

    fn start(&mut self, out: &mut Output) {
        let version = env!("CARGO_PKG_VERSION");
        let params = json!({
            "protocolVersion": VERSION,
            "clientCapabilities": self.dialect.capabilities(),
            "clientInfo": { "name": "kraken-code", "title": "KrakenCode", "version": version },
        });
        out.send(self.calls.call(Call::Initialize, "initialize", params));
    }

    fn prompt(&mut self, prompt: Prompt, out: &mut Output) {
        self.can_wake = false;
        if self.is_running {
            // It went on by itself at the same moment. Both are one reply, and this ends the first part.
            self.outcome = None;
            out.emit(Event::Done);
        }
        self.is_running = true;
        if let Some(message) = self.problem.clone() {
            self.finish(Event::Failed { message }, out);
            return;
        }
        self.waiting = Some(prompt);
        if let Some(session) = self.closed.take() {
            self.resume_session(session, out);
            return;
        }
        self.proceed(out);
    }

    fn steer(&mut self, prompt: &Prompt, out: &mut Output) -> bool {
        let is_busy = self.is_running && !self.is_stopping && self.outcome.is_none() && self.waiting.is_none();
        let is_asking = self.questions.values().any(|question| self.session.as_ref() == Some(&question.session));
        let can_see = prompt.images.is_empty() || self.sees_images();
        let Some(session) = self.session.clone().filter(|_| is_busy && !is_asking && can_see) else { return false };
        if !self.dialect.takes_more() || prompt.command.is_some() {
            return false;
        }
        self.steers += 1;
        self.send_prompt(&session, prompt, out);
        true
    }

    fn receive(&mut self, message: &Value, out: &mut Output) {
        match rpc::read(message) {
            Some(Incoming::Reply { id, result }) => {
                if let Some(call) = self.calls.finish(id) {
                    let limit = message.get("error").and_then(|error| self.dialect.limit_of(error));
                    if let (Call::Prompt, Some(limit)) = (&call, limit) {
                        out.emit(Event::Limits { windows: vec![limit] });
                    }
                    let needs_sign_in = message.pointer("/error/code").and_then(Value::as_i64) == Some(AUTH_REQUIRED);
                    self.reply(call, result, needs_sign_in, out);
                }
            }
            Some(Incoming::Notice { method: "session/update", params }) => {
                self.update(text(params, "/sessionId"), &params["update"], out);
            }
            Some(Incoming::Notice { method, params }) => {
                let Some(root) = &self.session else { return };
                for (session, update) in self.dialect.translate(root, method, params) {
                    self.update(&session, &update, out);
                }
            }
            Some(Incoming::Request { id, method: "session/request_permission", params }) => {
                self.ask(id, params, out);
            }
            Some(Incoming::Request { id, method: "cursor/update_todos", params }) => {
                self.change_todos(params, out);
                out.send(rpc::reply(id, json!({})));
            }
            Some(Incoming::Request { id, method, .. }) => out.send(rpc::refuse(id, method)),
            None => {}
        }
        // An agent that talks all the time leaves no pause for `look`.
        if self.has_to_look() && self.looked_at.elapsed() >= LOOK_TIME {
            self.look_after_children(out);
        }
    }

    fn answer(&mut self, approval: &str, choice: Choice, out: &mut Output) {
        let Some(Question { id, options, .. }) = self.questions.remove(approval) else { return };
        let (field, wanted) = match &choice {
            Choice::Once => ("/kind", "allow_once"),
            Choice::Always => ("/kind", "allow_always"),
            Choice::Deny | Choice::Answers(_) => ("/kind", "reject_once"),
            Choice::Option(option) => ("/optionId", option.as_str()),
        };
        out.send(match options.iter().find(|option| text(option, field) == wanted) {
            Some(option) => {
                rpc::reply(&id, json!({ "outcome": { "outcome": "selected", "optionId": option["optionId"] } }))
            }
            None => cancelled(&id),
        });
    }

    fn stop(&mut self, out: &mut Output) {
        if self.waiting.is_some() {
            self.finish(Event::Done, out);
        } else if self.is_running
            && let Some(session) = &self.session
        {
            self.is_stopping = true;
            if self.outcome.is_none() {
                self.is_cancelled = true;
                out.send(rpc::notice("session/cancel", json!({ "sessionId": session })));
            }
            self.cancel_questions(None, out);
            if self.outcome.is_some() {
                self.stop_the_rest(out);
            }
        }
    }

    fn stop_subagent(&mut self, id: &str, out: &mut Output) -> bool {
        let Some(session) = self.session.as_deref().filter(|_| self.children.get(id).is_some_and(|child| child.is_running)) else {
            return false;
        };
        // The others have no message for it. Sarvam Code takes a cancel without a turn, and does nothing.
        if self.dialect.busy_question(session).is_none() {
            return false;
        }
        out.send(self.calls.call(Call::Leave, "session/close", json!({ "sessionId": id })));
        true
    }

    fn patience(&self) -> Option<Duration> {
        (self.has_to_look() || (self.outcome.is_some() && !self.is_waiting())).then_some(LOOK_TIME)
    }

    fn look(&mut self, out: &mut Output) {
        self.look_after_children(out);
        if self.outcome.is_none() || self.is_waiting() {
            return;
        }
        match self.session.as_deref().and_then(|session| self.dialect.busy_question(session)) {
            Some((method, params)) => out.send(self.calls.call(Call::IsBusy, method, params)),
            // The agent waits for the user, or for a tool that still runs.
            None if self.questions.values().any(|question| !self.is_left(&question.session)) => {}
            None if self.tools.keys().any(|(session, _)| !self.is_left(session)) => {}
            None => self.looked(false, out),
        }
    }
}

/// Adds what an update says. Each one only names what is new.
fn describe(root: &Path, known: Option<Tool>, update: &Value) -> Tool {
    let kind = match (text(update, "/kind"), &known) {
        ("", Some(known)) => known.kind,
        ("read" | "fetch", _) => ToolKind::Read,
        ("edit" | "delete" | "move", _) => ToolKind::Edit,
        ("search", _) => ToolKind::Search,
        _ => ToolKind::Run,
    };
    let first = |names: &[&str]| {
        let input = names.iter().map(|name| text(update, &format!("/rawInput/{name}")));
        input.into_iter().find(|text| !text.is_empty())
    };
    let target = first(&["command", "CommandLine", "commandLine", "command_line", "pattern", "query", "url"])
        .map(str::to_owned)
        .or_else(|| {
            let path = first(&["filePath", "file_path", "path", "absolute_path", "AbsolutePath"]).or_else(|| {
                // The location of a command is only the folder it runs in.
                Some(text(update, "/locations/0/path")).filter(|path| kind != ToolKind::Run && !path.is_empty())
            });
            path.map(|path| short_path(root, path))
        })
        .or_else(|| known.as_ref().map(|known| known.target.clone()))
        .unwrap_or_else(|| text(update, "/title").to_owned());
    let is_daemon = update.pointer("/rawInput/IsDaemon") == Some(&Value::Bool(true))
        || known.as_ref().is_some_and(|known| known.is_daemon);
    let output = output(list(update, "/content")).or_else(|| known.and_then(|known| known.output));
    Tool { kind, target, output, is_daemon }
}

/// Changes say more than the text next to them.
fn output(content: &[Value]) -> Option<Preview> {
    let of_type = |wanted: &'static str| content.iter().filter(move |item| text(item, "/type") == wanted);
    let diffs: Vec<String> =
        of_type("diff").map(|diff| changes(text(diff, "/oldText"), text(diff, "/newText"))).collect();
    let texts: Vec<&str> = of_type("content").map(|item| text(item, "/content/text")).collect();
    Preview::diff(&diffs.join("\n\n")).or_else(|| Preview::plain(&texts.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receive(acp: &mut Acp, message: Value) -> Output {
        let mut out = Output::default();
        acp.receive(&message, &mut out);
        out
    }

    fn update(session: &str, update: Value) -> Value {
        json!({ "method": "session/update", "params": { "sessionId": session, "update": update } })
    }

    fn says(message: &str) -> Value {
        json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": message } })
    }

    fn started() -> Acp {
        let mut acp = Acp::new(Path::new("/app"), "Pal", Box::new(Plain));
        let mut out = Output::default();
        acp.start(&mut out);
        assert_eq!(out.messages[0]["params"]["protocolVersion"], 1);
        acp
    }

    fn opened(session: Value) -> Acp {
        let mut acp = started();
        receive(&mut acp, json!({ "id": 1, "result": { "protocolVersion": 1 } }));
        receive(&mut acp, json!({ "id": 2, "result": session }));
        assert!(acp.session.is_some());
        acp
    }

    #[test]
    fn a_look_removes_only_its_own_session() {
        let abilities = json!({ "loadSession": true, "sessionCapabilities": { "delete": {}, "close": {} } });
        let open = |opens, answer: Value| {
            let mut acp = Acp::new(Path::new("/app"), "Pal", Box::new(Plain));
            acp.opens = opens;
            acp.recalled = Some(Vec::new());
            acp.start(&mut Output::default());
            receive(&mut acp, json!({ "id": 1, "result": { "protocolVersion": 1, "agentCapabilities": abilities } }));
            receive(&mut acp, update("S", says("Hi")));
            receive(&mut acp, json!({ "id": 2, "result": answer }));
            assert_eq!(acp.session.as_deref(), Some("S"));
            acp
        };
        let mut earlier = open(Opens::Earlier("S".to_owned()), json!({}));
        assert_eq!(earlier.recalled.as_ref().map(Vec::len), Some(1));
        assert_eq!(earlier.leave(), None);
        assert_eq!(open(Opens::New, json!({ "sessionId": "S" })).leave().unwrap()["method"], "session/delete");
    }

    fn prompt(acp: &mut Acp, prompt: Prompt) -> Output {
        let mut out = Output::default();
        acp.prompt(prompt, &mut out);
        out
    }

    /// The example of the protocol, with an effort.
    fn options(mode: &str, model: &str, effort: &str) -> Value {
        json!([
            { "id": "m1", "category": "mode", "type": "select", "currentValue": mode,
              "options": [{ "value": "ask", "name": "Ask" }, { "value": "yolo", "name": "YOLO" }] },
            { "id": "m2", "category": "model", "type": "select", "currentValue": model,
              "options": [{ "group": "g", "name": "Best", "options": [
                  { "value": "one", "name": "One" }, { "value": "two", "name": "Two" }] }] },
            { "id": "t", "category": "thought_level", "type": "select", "currentValue": effort,
              "options": [{ "value": "low", "name": "Low" }, { "value": "high", "name": "High" }] },
        ])
    }

    #[test]
    fn lists_what_the_agent_lets_the_user_choose() {
        let acp = opened(json!({ "sessionId": "S", "configOptions": options("ask", "one", "low") }));
        let models = acp.models();
        assert_eq!((models[1].id.as_str(), models[1].detail.as_deref()), ("two", Some("Best")));
        assert!(models[0].is_default && !models[1].is_default);
        assert_eq!((&models[0].efforts[..], models[0].default_effort.as_deref()), (&["low".into(), "high".into()][..], Some("low")));
        let modes: Vec<_> = acp.modes().into_iter().map(|mode| (mode.id, mode.is_default, mode.is_risky)).collect();
        assert_eq!(modes, [("ask".into(), true, false), ("yolo".into(), false, true), (AUTO.into(), false, true)]);
    }

    #[test]
    fn sets_what_the_user_chose_and_goes_back_to_the_defaults() {
        let mut acp = opened(json!({ "sessionId": "S", "configOptions": options("ask", "one", "low") }));
        let chosen = || Prompt { model: Some("two".into()), effort: Some("high".into()), ..Prompt::default() };
        let model = prompt(&mut acp, chosen()).messages;
        assert_eq!((&model[0]["params"]["configId"], &model[0]["params"]["value"]), (&json!("m2"), &json!("two")));
        let effort = receive(&mut acp, json!({ "id": 3, "result": { "configOptions": options("ask", "two", "low") } })).messages;
        assert_eq!((&effort[0]["params"]["configId"], &effort[0]["params"]["value"]), (&json!("t"), &json!("high")));
        let sent = receive(&mut acp, json!({ "id": 4, "result": { "configOptions": options("ask", "two", "high") } })).messages;
        assert_eq!(sent[0]["method"], "session/prompt");
        receive(&mut acp, json!({ "id": 5, "result": { "stopReason": "end_turn" } }));

        assert_eq!(prompt(&mut acp, chosen()).messages[0]["method"], "session/prompt", "nothing changed");
        receive(&mut acp, json!({ "id": 6, "result": { "stopReason": "end_turn" } }));
        assert_eq!(prompt(&mut acp, Prompt::default()).messages[0]["params"]["value"], "one");
    }

    #[test]
    fn knows_the_older_modes_and_models() {
        let mut acp = opened(json!({ "sessionId": "S",
            "modes": { "currentModeId": "a", "availableModes": [{ "id": "a", "name": "A" }, { "id": "b", "name": "B" }] },
            "models": { "currentModelId": "x", "availableModels": [{ "modelId": "x", "name": "X" }, { "modelId": "y", "name": "Y" }] } }));
        let chosen = Prompt { model: Some("y".into()), mode: Some("b".into()), ..Prompt::default() };
        let mode = prompt(&mut acp, chosen).messages;
        assert_eq!((&mode[0]["method"], &mode[0]["params"]["modeId"]), (&json!("session/set_mode"), &json!("b")));
        let model = receive(&mut acp, json!({ "id": 3, "result": {} })).messages;
        assert_eq!((&model[0]["method"], &model[0]["params"]["modelId"]), (&json!("session/set_model"), &json!("y")));
        assert_eq!(receive(&mut acp, json!({ "id": 4, "result": null })).messages[0]["method"], "session/prompt");
    }

    #[test]
    fn an_agent_without_settings_works_too() {
        let mut acp = opened(json!({ "sessionId": "S" }));
        assert!(acp.models().is_empty());
        assert_eq!(acp.modes().iter().filter(|mode| mode.is_default).count(), 1);
        let chosen = Prompt { model: Some("gone".into()), mode: Some(ASK.into()), ..Prompt::default() };
        assert_eq!(prompt(&mut acp, chosen).messages[0]["method"], "session/prompt");
    }

    #[test]
    fn tells_how_to_sign_in() {
        let mut acp = started();
        receive(&mut acp, json!({ "id": 1, "result": { "protocolVersion": 1, "authMethods": [
            { "id": "web", "name": "With the browser" },
            { "id": "term", "name": "In a terminal", "type": "terminal", "args": ["--login"], "env": { "A": "b c" } }] } }));
        prompt(&mut acp, Prompt::default());
        let refused = json!({ "id": 2, "error": { "code": -32000, "message": "Authentication required" } });
        let events = receive(&mut acp, refused).events;
        assert!(matches!(&events[..], [Event::Failed { message }] if message.contains("not signed in")), "{events:?}");
        assert!(acp.is_signed_out);
        assert_eq!(acp.sign_in_methods(), [SignIn { id: "web".into(), name: "With the browser".into() }]);
        let driver = super::super::opencode::driver();
        assert_eq!(acp.sign_in_command(&driver).as_deref(), Some("A='b c' opencode acp --login"));
        assert_eq!(prompt(&mut acp, Prompt::default()).events.len(), 1, "the next message fails too, and does not hang");
    }

    #[test]
    fn signs_in_before_it_opens_a_session() {
        let mut acp = started();
        acp.sign_in = Some("web".into());
        let sent = receive(&mut acp, json!({ "id": 1, "result": { "protocolVersion": 1 } })).messages;
        assert_eq!((&sent[0]["method"], &sent[0]["params"]["methodId"]), (&json!("authenticate"), &json!("web")));
        assert_eq!(receive(&mut acp, json!({ "id": 2, "result": {} })).messages[0]["method"], "session/new");
    }

    #[test]
    fn refuses_another_version_of_the_protocol() {
        let mut acp = started();
        receive(&mut acp, json!({ "id": 1, "result": { "protocolVersion": 2 } }));
        assert!(matches!(prompt(&mut acp, Prompt::default()).events[..], [Event::Failed { .. }]));
    }

    #[test]
    fn a_question_can_have_answers_of_its_own() {
        let mut acp = opened(json!({ "sessionId": "S" }));
        prompt(&mut acp, Prompt { mode: Some(AUTO.into()), ..Prompt::default() });
        let ask = json!({ "id": 9, "method": "session/request_permission", "params": { "sessionId": "S",
            "toolCall": { "toolCallId": "q", "title": "Which one?" }, "options": [
                { "optionId": "l", "name": "Left", "kind": "allow_once" }, { "optionId": "r", "name": "Right", "kind": "allow_once" }] } });
        let events = receive(&mut acp, ask).events;
        let [Event::Approval(approval)] = &events[..] else { panic!("only the user can answer it: {events:?}") };
        assert_eq!(approval.options[1], ApprovalOption { id: "r".into(), name: "Right".into() });
        let mut out = Output::default();
        acp.answer(&approval.id, Choice::Option("r".into()), &mut out);
        assert_eq!(out.messages[0]["result"]["outcome"]["optionId"], "r");
    }

    #[test]
    fn a_question_without_a_prompt_is_not_left_open() {
        let mut acp = opened(json!({ "sessionId": "S" }));
        let ask = json!({ "id": 9, "method": "session/request_permission", "params": { "sessionId": "S", "options": [] } });
        assert_eq!(receive(&mut acp, ask).messages[0]["result"]["outcome"]["outcome"], "cancelled");
    }

    #[test]
    fn shows_the_subagents_of_the_protocol() {
        let mut acp = opened(json!({ "sessionId": "S" }));
        prompt(&mut acp, Prompt::default());
        let child = |state: Value| update("S", json!({ "sessionUpdate": "subagent_update", "sessionId": "C", "title": "Look", "state": state }));
        assert!(receive(&mut acp, child(Value::Null)).events.is_empty(), "only announced");
        let start = Event::SubagentStart { id: "C".into(), agent: "Pal".into(), task: "Look".into(), provider: None };
        assert_eq!(receive(&mut acp, child(json!({ "state": "running" }))).events, [start]);
        assert_eq!(receive(&mut acp, json!({ "id": 3, "result": { "stopReason": "end_turn" } })).events, [Event::Resting]);
        let work = Event::SubagentWork { id: "C".into(), work: Box::new(Event::Text { text: "Hi".into() }) };
        assert_eq!(receive(&mut acp, update("C", says("Hi"))).events, [work]);
        let end = Event::SubagentEnd { id: "C".into(), failed: true };
        assert_eq!(receive(&mut acp, child(json!({ "state": "idle", "stopReason": "error" }))).events, [end]);
        assert_eq!(receive(&mut acp, update("S", says("It failed."))).events.len(), 1);
        let mut out = Output::default();
        for _ in 0..LAST_QUIET_LOOK {
            assert!(out.events.is_empty());
            acp.look(&mut out);
        }
        assert_eq!(out.events, [Event::Done]);
    }

    #[test]
    fn a_subagent_goes_on_unless_its_turn_is_cancelled() {
        let child = |state: &str| update("S", json!({ "sessionUpdate": "subagent_update", "sessionId": "C", "title": "Look", "state": { "state": state } }));
        let working = || {
            let mut acp = opened(json!({ "sessionId": "S" }));
            prompt(&mut acp, Prompt::default());
            receive(&mut acp, child("running"));
            acp
        };
        let (mut acp, mut out) = (working(), Output::default());
        acp.stop(&mut out);
        assert_eq!(out.messages[0]["method"], "session/cancel");
        let ended = Event::SubagentEnd { id: "C".into(), failed: false };
        assert_eq!(receive(&mut acp, json!({ "id": 3, "result": { "stopReason": "cancelled" } })).events, [ended.clone(), Event::Done]);

        let (mut acp, mut out) = (working(), Output::default());
        receive(&mut acp, json!({ "id": 3, "result": { "stopReason": "end_turn" } }));
        acp.stop(&mut out);
        assert_eq!((out.events, out.messages.len()), (vec![Event::Done], 0));
        assert_eq!(receive(&mut acp, update("C", says("Hi"))).events.len(), 1);
        prompt(&mut acp, Prompt::default());
        acp.stop(&mut Output::default());
        assert_eq!(receive(&mut acp, json!({ "id": 4, "result": { "stopReason": "cancelled" } })).events, [Event::Done], "it has its own turn");
        assert_eq!(receive(&mut acp, child("idle")).events, [ended]);
    }

    fn steps(told: &[(&str, StepStatus)]) -> Vec<Event> {
        vec![Event::Plan { steps: told.iter().map(|(text, status)| PlanStep { text: (*text).into(), status: *status }).collect() }]
    }

    /// The first shape is that of the protocol, the second one is from the code of OpenCode 2.
    #[test]
    fn tells_the_plan_of_the_main_agent() {
        let mut acp = opened(json!({ "sessionId": "S" }));
        prompt(&mut acp, Prompt::default());
        let plan = json!({ "sessionUpdate": "plan", "entries": [
            { "content": "Look", "priority": "high", "status": "completed" }, { "content": "Build", "priority": "medium", "status": "in_progress" }] });
        let told = steps(&[("Look", StepStatus::Done), ("Build", StepStatus::Working)]);
        assert_eq!(receive(&mut acp, update("S", plan)).events, told);

        let start = json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "name": "todowrite", "title": "todowrite", "kind": "other", "status": "pending", "rawInput": {} });
        assert!(receive(&mut acp, update("S", start)).events.is_empty());
        let called = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "title": "todowrite", "kind": "other", "status": "in_progress",
            "rawInput": { "todos": [{ "content": "Test", "status": "pending" }, { "content": "Ship", "status": "cancelled" }] } });
        assert_eq!(receive(&mut acp, update("S", called)).events, steps(&[("Test", StepStatus::Pending)]));
        let end = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed", "content": [] });
        assert!(receive(&mut acp, update("S", end)).events.is_empty());
    }

    /// The shapes are from the code of Cursor 2026.12.23.
    #[test]
    fn puts_the_list_of_cursor_together() {
        let mut acp = opened(json!({ "sessionId": "S" }));
        prompt(&mut acp, Prompt::default());
        let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "Update TODOs", "status": "pending", "rawInput": { "_toolName": "updateTodos", "todos": [] } });
        assert!(receive(&mut acp, update("S", call)).events.is_empty());
        let mut todos = |call: &str, merge: bool, todos: Value| {
            let params = json!({ "toolCallId": call, "todos": todos, "merge": merge });
            let out = receive(&mut acp, json!({ "id": 7, "method": "cursor/update_todos", "params": params }));
            assert_eq!(out.messages[0]["result"], json!({}));
            out.events
        };
        let both = json!([{ "id": "1", "content": "Look", "status": "in_progress" }, { "id": "2", "content": "Build", "status": "pending" }]);
        assert_eq!(todos("t", false, both.clone()), steps(&[("Look", StepStatus::Working), ("Build", StepStatus::Pending)]));
        let one = json!([{ "id": "1", "content": "Look", "status": "completed" }]);
        assert_eq!(todos("t", true, one), steps(&[("Look", StepStatus::Done), ("Build", StepStatus::Pending)]));
        assert!(todos("of-a-subagent", false, both).is_empty());
    }

    #[test]
    fn commands_come_before_the_first_prompt() {
        let mut acp = started();
        let commands = json!({ "sessionUpdate": "available_commands_update", "availableCommands": [{ "name": "plan", "description": "Plans" }] });
        receive(&mut acp, update("S", commands));
        assert_eq!(acp.commands, [Command { id: "plan".into(), description: "Plans".into() }]);
    }

    #[test]
    fn an_image_needs_an_agent_that_sees() {
        let mut acp = opened(json!({ "sessionId": "S" }));
        let image = super::super::protocol::Image { media_type: "image/png".into(), data: "x".into() };
        let events = prompt(&mut acp, Prompt { images: vec![image], ..Prompt::default() }).events;
        assert!(matches!(events[..], [Event::Failed { .. }]));
    }

    #[test]
    fn follows_a_subagent_that_only_a_file_tells_about() {
        use std::{fs, io::Write};
        const ID: &str = "01a2a9b1-a187-7b32-a40a-a5a879b33726";
        let home = std::env::temp_dir().join(format!("kraken-acp-files-{}", std::process::id()));
        let day = home.join("sessions/2026/12/25");
        fs::create_dir_all(&day).unwrap();
        let mut log = fs::File::create(day.join(format!("rollout-x-{ID}.jsonl"))).unwrap();
        let mut acp = Acp::new(Path::new("/app"), "Sarvam Code", Box::new(Plain)).with_files(Some(ChildFiles::sarvam(&home)));
        acp.is_running = true;
        acp.session = Some("S".into());
        let update = |update: Value| json!({ "method": "session/update", "params": { "sessionId": "S", "update": update } });
        let said = |words: &str| json!({ "type": "content", "content": { "type": "text", "text": words } });
        let start = json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "Spawn sub-agent", "name": "spawn_agent",
            "status": "in_progress", "content": [said("Read it")] });
        assert!(receive(&mut acp, update(start)).events.is_empty());
        let end = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "completed",
            "content": [said("Read it"), said(&format!("- {ID}: starting"))] });
        receive(&mut acp, update(end));
        assert_eq!(acp.patience(), Some(LOOK_TIME));

        writeln!(log, r#"{{"type":"turn_context","payload":{{"model":"m","effort":"high"}}}}"#).unwrap();
        let mut out = Output::default();
        acp.look(&mut out);
        acp.answered(Event::Done, &mut out);
        let start = Event::SubagentStart { id: ID.into(), agent: "Sarvam Code".into(), task: "Read it".into(), provider: None };
        let setup = Event::SubagentSetup { id: ID.into(), model: Some("m".into()), effort: Some("high".into()) };
        assert_eq!(out.events, [start, setup, Event::Resting], "the reply waits for it");

        writeln!(log, r#"{{"type":"event_msg","payload":{{"type":"agent_message","message":"Done"}}}}"#).unwrap();
        writeln!(log, r#"{{"type":"event_msg","payload":{{"type":"task_complete"}}}}"#).unwrap();
        let mut out = Output::default();
        for _ in 0..LAST_QUIET_LOOK {
            acp.look(&mut out);
        }
        let work = Event::SubagentWork { id: ID.into(), work: Box::new(Event::Text { text: "Done".into() }) };
        assert_eq!(out.events, [work, Event::SubagentEnd { id: ID.into(), failed: false }, Event::Done]);
        assert_eq!(acp.patience(), None);
        fs::remove_dir_all(home).unwrap();
    }
}
