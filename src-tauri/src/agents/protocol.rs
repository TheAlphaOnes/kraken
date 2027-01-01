//! What every agent has in common. Keep in step with `src/features/chat/agents/api.ts`.

use std::{collections::HashMap, process::Command as Program, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{bridge::Bridge, tasks::{Task, Told}};

/// One step of a reply, in the order it happens. Each prompt ends with exactly
/// one of `Done`, `Failed` or `Exited`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    Text { text: String },
    Thinking { text: String },
    /// Sent again when more is known about the same tool.
    ToolStart { id: String, kind: ToolKind, target: String },
    ToolEnd {
        id: String,
        failed: bool,
        #[serde(flatten)]
        output: Option<Preview>,
    },
    SubagentStart {
        id: String,
        agent: String,
        task: String,
        /// The id of its agent, when that is another one than the agent of the chat.
        #[serde(skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
    },
    /// Which model works for a subagent, and how hard it thinks. Sent when it is known, also in parts.
    SubagentSetup {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
    },
    /// The user gave this work to an agent. The agent of the chat does not wait for it.
    SubagentAssigned { id: String, agent: String, task: String, provider: String },
    /// Where its agent keeps what was said, so that it can go on with more work.
    SubagentSession { id: String, session: String },
    SubagentEnd { id: String, failed: bool },
    /// Only as the work of a subagent: somebody wrote to it, and it reads that now.
    Message { text: String, by: Author },
    /// What a subagent does: its text, its thinking and its tools.
    SubagentWork { id: String, work: Box<Event> },
    /// The to-do list of the agent of the chat, always whole.
    Plan { steps: Vec<PlanStep> },
    /// Where the agent keeps what was said. With it, the chat can go on later.
    Session { id: String },
    Approval(Approval),
    /// The agent no longer needs the answer.
    ApprovalEnd { id: String },
    /// The agent of the chat makes room in its memory, which can take minutes without a word, or is done with it.
    Summarizing { on: bool },
    /// Of what was said before, it knows a summary now. With a problem, it could not make one.
    Summarized {
        #[serde(skip_serializing_if = "Option::is_none")]
        problem: Option<String>,
        /// The tokens in its memory before and after, when it tells them.
        #[serde(skip_serializing_if = "Option::is_none")]
        tokens: Option<(u64, u64)>,
    },
    /// How full the memory of the model is, in tokens. The size can be unknown.
    Context { used: u64, size: Option<u64> },
    /// The limits that changed, not always all.
    Limits { windows: Vec<LimitWindow> },
    /// Every background task there is, also those that ended a moment ago. `of` is the subagent
    /// of another agent that they belong to. Also comes between two replies.
    Tasks {
        #[serde(skip_serializing_if = "Option::is_none")]
        of: Option<String>,
        tasks: Vec<Task>,
    },
    /// The browser of the chat is open, and shows its picture at this port. Also comes between two replies.
    Browser { port: u16 },
    /// The agent uses a tool of the app, see `app_tools.rs`. The page does it and answers with this id.
    AppCall { id: String, tool: String, arguments: Value },
    /// The turn of the agent is over, and the reply only waits for its subagents. A stop now cuts nothing short.
    Resting,
    /// The agent has read the oldest message that `steer` took. What follows answers it.
    Steered,
    /// It did not take that message after all, and the reply goes on without it.
    NotSteered,
    /// It gave back the message that `take_back` asked for, unread.
    TakenBack,
    /// The agent works although nobody asked, because a task of it ended. This has an end of its own.
    Woke,
    Done,
    Failed { message: String },
    /// The program is gone. Nothing more can be sent to it.
    Exited { message: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Author {
    User,
    /// The agent of the chat.
    Agent,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlanStep {
    pub text: String,
    pub status: StepStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StepStatus {
    Pending,
    Working,
    Done,
}

impl StepStatus {
    /// In the words of any agent. `None` for a step that was given up, which leaves the list.
    pub fn read(status: &str) -> Option<Self> {
        match status {
            "in_progress" | "inProgress" => Some(Self::Working),
            "completed" => Some(Self::Done),
            "cancelled" | "deleted" => None,
            _ => Some(Self::Pending),
        }
    }
}

impl Event {
    /// From a whole list, where `name` is the field with the words of a step.
    pub fn plan(steps: &[Value], name: &str) -> Self {
        let steps = steps.iter().filter_map(|step| {
            Some(PlanStep { text: step[name].as_str()?.to_owned(), status: StepStatus::read(text(step, "/status"))? })
        });
        Self::Plan { steps: steps.collect() }
    }
}

/// How much of the user's plan is used.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Limits {
    /// Such as "pro".
    pub plan: Option<String>,
    /// Empty when the account has none, such as one that pays for each token.
    pub windows: Vec<LimitWindow>,
}

/// A limit that starts again after some time.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitWindow {
    pub id: String,
    /// Such as "5 hours".
    pub name: String,
    /// In percent.
    pub used: f64,
    /// Milliseconds since 1970.
    pub resets_at: Option<i64>,
    /// The agent does not answer until the reset.
    pub is_reached: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolKind {
    Read,
    Edit,
    Search,
    Run,
    /// Asks the user something.
    Ask,
}

/// Text to look at, such as the changes of an edit.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Preview {
    pub output: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// The agent waits until the user allows or denies this.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Approval {
    pub id: String,
    /// Who asks, when it is not the agent of the chat.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub kind: ToolKind,
    pub target: String,
    #[serde(flatten)]
    pub preview: Option<Preview>,
    /// What "always" means for this agent. Missing when it cannot be chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub always: Option<String>,
    /// The answers of the agent itself, for a question that yes and no do not
    /// answer. Empty for the usual ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ApprovalOption>,
    /// Not a wish but questions. The answer to them is `Choice::Answers`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<Asked>,
}

/// The user chooses one of the options, or answers in their own words.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    pub id: String,
    pub text: String,
    pub options: Vec<AskedOption>,
    /// More than one option can be right.
    pub takes_many: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AskedOption {
    pub name: String,
    pub description: String,
}

impl Asked {
    pub fn new(id: &str, question: &Value) -> Self {
        let options = list(question, "/options").iter().map(|option| AskedOption {
            name: text(option, "/label").to_owned(),
            description: text(option, "/description").to_owned(),
        });
        Self {
            id: id.to_owned(),
            text: text(question, "/question").to_owned(),
            options: options.collect(),
            takes_many: question["multiSelect"] == true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ApprovalOption {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    Once,
    Always,
    Deny,
    /// The id of an `ApprovalOption`.
    Option(String),
    /// What the user answered, by the id of the question.
    Answers(HashMap<String, Vec<String>>),
}

impl Choice {
    pub fn allows(&self) -> bool {
        matches!(self, Self::Once | Self::Always)
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub text: String,
    pub images: Vec<Image>,
    /// The names of the skills to use. The text also holds them, as `$name`.
    pub skills: Vec<String>,
    /// A command of the agent itself, without the slash. The text is what follows it.
    pub command: Option<String>,
    /// `None` is the agent's own default.
    pub model: Option<String>,
    /// How much the model thinks. `None` is its own default.
    pub effort: Option<String>,
    /// The id of a `Mode`. `None` is the default one.
    pub mode: Option<String>,
    /// The mode asks nothing, so a subagent of another agent may work like that too.
    #[serde(default)]
    pub is_risky: bool,
    /// The user wants to see the architecture in the drawings before it is built.
    #[serde(default)]
    pub draws_first: bool,
    /// The user lets agents use the simulator of this computer.
    #[serde(default)]
    pub uses_simulator: bool,
}

impl Prompt {
    /// For agents that start a command or a skill with a slash in front of the message.
    pub fn written(&self) -> String {
        if let Some(command) = &self.command {
            return format!("/{command} {}", self.text).trim_end().to_owned();
        }
        match self.skills.split_first() {
            None => self.text.clone(),
            Some((first, [])) => format!("/{first} {}", self.text),
            Some((first, others)) => {
                format!("/{first} {}\n\nAlso use these skills: {}.", self.text, others.join(", "))
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Image {
    pub media_type: String,
    /// Base64.
    pub data: String,
}

/// What the app answers to a tool call: words, and pictures for the agent to look at.
#[derive(Clone, Debug, Default)]
pub struct AppReply {
    pub text: String,
    pub pictures: Vec<Image>,
}

impl AppReply {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), pictures: Vec::new() }
    }
}

impl From<String> for AppReply {
    fn from(text: String) -> Self {
        Self::text(text)
    }
}

impl From<&str> for AppReply {
    fn from(text: &str) -> Self {
        Self::text(text)
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The model that answers when the user chose none.
    pub is_default: bool,
    /// The efforts to choose from, from low to high. Empty when there is no choice.
    pub efforts: Vec<String>,
    /// Missing when the agent does not tell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Skill {
    /// What the agent calls it.
    pub id: String,
    pub description: String,
}

/// A command that the agent itself knows, such as `/compact`.
#[derive(Debug, PartialEq, Serialize)]
pub struct Command {
    /// Without the slash.
    pub id: String,
    pub description: String,
}

/// What the user can start by name.
#[derive(Debug, Default, Serialize)]
pub struct Offer {
    pub skills: Vec<Skill>,
    pub commands: Vec<Command>,
}

/// How much the agent may do without asking.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_default: bool,
    /// Nothing is asked and nothing is protected.
    pub is_risky: bool,
}

impl Mode {
    /// The first one of an agent is its default.
    pub fn list(modes: &[(&str, &str, &str)], risky: &str) -> Vec<Self> {
        let modes = modes.iter().enumerate();
        modes
            .map(|(index, (id, name, description))| Self {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                description: (*description).to_owned(),
                is_default: index == 0,
                is_risky: *id == risky,
            })
            .collect()
    }
}

/// Whether an agent can work, and what the user can choose for it.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Listing {
    Ready { models: Vec<Model>, modes: Vec<Mode> },
    Missing { install_url: Option<String>, install_command: Option<&'static str> },
    /// The user runs the command in a terminal, or starts one of the methods here.
    SignedOut { command: Option<String>, methods: Vec<SignIn> },
}

/// A way to sign in that the agent handles by itself.
#[derive(Debug, PartialEq, Serialize)]
pub struct SignIn {
    pub id: String,
    pub name: String,
}

/// What a protocol wants to happen: messages for the agent, events for the chat.
#[derive(Debug, Default)]
pub struct Output {
    pub messages: Vec<Value>,
    pub events: Vec<Event>,
    /// What the agent says about its background tasks.
    pub told: Vec<Told>,
}

impl Output {
    pub fn send(&mut self, message: Value) {
        self.messages.push(message);
    }

    pub fn emit(&mut self, event: Event) {
        self.events.push(event);
    }
}

/// A session that is there already, whose id was checked.
#[derive(Clone, Copy, Debug)]
pub struct Earlier<'a> {
    pub session: &'a str,
    /// Goes on in a copy, and leaves the session as it is.
    pub is_copy: bool,
}

impl<'a> From<&'a str> for Earlier<'a> {
    fn from(session: &'a str) -> Self {
        Self { session, is_copy: false }
    }
}

/// The language an agent speaks. It starts no process and does no I/O, so each
/// one can be tested with plain messages. One prompt runs at a time.
pub trait Protocol: Send {
    /// Goes on with an earlier session. Before the program starts.
    fn resume(&mut self, earlier: Earlier, program: &mut Program);
    /// Gives the agent the tools of the app, before the program starts.
    fn connect(&mut self, _bridge: &Bridge, _program: &mut Program) {}
    fn start(&mut self, out: &mut Output);
    fn prompt(&mut self, prompt: Prompt, out: &mut Output);
    fn receive(&mut self, message: &Value, out: &mut Output);
    /// Does nothing when the question is no longer open.
    fn answer(&mut self, approval: &str, choice: Choice, out: &mut Output);
    /// Ends the running prompt, which then reports `Done`. Its subagents go on where the agent lets them,
    /// and their events also come between two replies. Those that end with it get a `SubagentEnd` before.
    fn stop(&mut self, out: &mut Output);
    /// Gives a message to the agent in the middle of its reply. False when it cannot take one now.
    /// `Steered` follows when it was read. A reply that ends without that has not seen it.
    fn steer(&mut self, _prompt: &Prompt, _out: &mut Output) -> bool {
        false
    }
    /// Asks for a message of `steer` that was not read yet, by how many came after it. False when it cannot.
    /// `TakenBack` follows, or `Steered` when it was read meanwhile.
    fn take_back(&mut self, _later: usize, _out: &mut Output) -> bool {
        false
    }
    /// How long the agent may stay silent before `look` is called. Only a message
    /// from the agent may change this from `None`.
    fn patience(&self) -> Option<Duration> {
        None
    }
    fn look(&mut self, _out: &mut Output) {}
    /// Asks the agent to stop a background task that it told about. False when it cannot.
    fn stop_task(&mut self, _task: &str, _out: &mut Output) -> bool {
        false
    }
    /// Asks the agent to stop one subagent. False when it cannot.
    fn stop_subagent(&mut self, _id: &str, _out: &mut Output) -> bool {
        false
    }
}

/// The string at a JSON pointer, or an empty one.
pub fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value.pointer(pointer).and_then(Value::as_str).unwrap_or_default()
}

/// The list at a JSON pointer, or an empty one.
pub fn list<'a>(value: &'a Value, pointer: &str) -> &'a [Value] {
    value.pointer(pointer).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
