//! Codex, through the app server that OpenAI made for other apps.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Command as Program,
    time::{Duration, Instant},
};

use serde_json::{Map, Value, json};

use super::{
    past::{self, PastSession, Said},
    bridge::{self, Bridge},
    credit::Credit,
    driver::{Driver, Login},
    history,
    preview::{marked, short_path},
    process,
    protocol::{
        Approval, Asked, AskedOption, Choice, Command, Earlier, Event, Image, LimitWindow, Limits, Listing, Mode, Model, Offer, Output, Preview, Prompt, Protocol, Skill, ToolKind, list,
        text,
    },
    rpc::{self, Calls, Incoming},
    tasks::{Status, Told},
    team,
};

/// Longer than the app takes to answer.
const PATIENCE: Duration = Duration::from_secs(team::LONG_TOOL_TIME.as_secs() + 60);

pub fn driver() -> Driver {
    Driver {
        id: "codex".to_owned(),
        name: "Codex".to_owned(),
        program: "codex".to_owned(),
        args: vec!["app-server".to_owned()],
        environment: Vec::new(),
        hidden_environment: Vec::new(),
        login: Some(Login { check: &["login", "status"], command: "codex login".to_owned() }),
        install_url: Some("https://developers.openai.com/codex/cli".to_owned()),
        install_command: Some("curl -fsSL https://chatgpt.com/codex/install.sh | sh"),
        credit: Credit::Note,
        tool_time: team::LONG_TOOL_TIME,
        protocol: |_, root| Box::new(Codex::new(root)),
        listing: |driver, root| {
            Ok(Listing::Ready { models: models(driver, root)?, modes: Mode::list(&MODES, FULL_ACCESS) })
        },
        offer,
        limits: Some(limits),
        history: Some(history::codex),
        past: past_sessions,
        recall,
        // The one that Codex itself has for small work.
        task_logs: None,
        one_shot: Some(|command| {
            command.args(["exec", "--ephemeral", "--skip-git-repo-check", "--sandbox", "read-only", "--color", "never"]);
            command.args(["--model", "gpt-6-luna", "-c", "model_reasoning_effort=\"low\"", "-c", "features.hooks=false"]);
            command.args(["-c", "features.plugins=false", "-c", "features.apps=false", "-"]);
        }),
    }
}

const READ_ONLY: &str = "read-only";
const WORKSPACE: &str = "workspace";
const REVIEWED: &str = "reviewed";
const FULL_ACCESS: &str = "full-access";
/// The permissions of Codex. The rules of each one are in `rules`.
const MODES: [(&str, &str, &str); 4] = [
    (READ_ONLY, "Read only", "Asks before it edits files or runs commands"),
    (WORKSPACE, "Workspace", "Works freely in the project, and asks for the rest"),
    (REVIEWED, "Approve for me", "Like Workspace, but a second agent answers the questions"),
    (FULL_ACCESS, "Full access", "Does everything without asking"),
];
const COMPACT: &str = "compact";
const REVIEW: &str = "review";
const INIT: &str = "init";
/// In its terminal, this command is only a message too.
const INIT_PROMPT: &str = "Write a file AGENTS.md in this folder, for agents and people who are new to the project. \
    Look at the project first and state only what you found: how it is organized, the commands to build, run and test it, \
    the style of its code, and how its commits and pull requests are written. Keep it under 400 words, with short \
    headings and real paths and commands. If the file exists, keep what is still right and correct the rest.";
/// Codex does not list its commands. These are the ones it lets other apps start.
const COMMANDS: [(&str, &str); 3] = [
    (INIT, "Write an AGENTS.md that explains this project to agents"),
    (COMPACT, "Summarize the chat to free up context"),
    (REVIEW, "Review the changes that are not committed, or what you write after it"),
];

/// When Codex asks, who answers, and what its commands can reach. A mode that is
/// not known gets the strictest rules.
fn rules(mode: Option<&str>) -> (&'static str, &'static str, Value) {
    let workspace = json!({
        "type": "workspaceWrite",
        "writableRoots": [],
        "networkAccess": false,
        "excludeTmpdirEnvVar": false,
        "excludeSlashTmp": false,
    });
    match mode {
        Some(WORKSPACE) => ("on-request", "user", workspace),
        Some(REVIEWED) => ("on-request", "auto_review", workspace),
        Some(FULL_ACCESS) => ("never", "user", json!({ "type": "dangerFullAccess" })),
        _ => ("untrusted", "user", json!({ "type": "readOnly", "networkAccess": false })),
    }
}

enum Call {
    /// A message for the turn with this name.
    Steer(String),
    Initialize,
    StartThread,
    StartTurn,
    Other,
}

fn client_info() -> Value {
    let version = env!("CARGO_PKG_VERSION");
    let client = json!({ "name": "kraken_code", "title": "KrakenCode", "version": version });
    // Only for `thread/backgroundTerminals`, which stops a command that goes on after its turn.
    json!({ "clientInfo": client, "capabilities": { "experimentalApi": true } })
}

fn models(driver: &Driver, root: &Path) -> Result<Vec<Model>, String> {
    let models = ask(driver, root, "model/list", json!({}))?;
    Ok(models
        .iter()
        .filter(|model| model["hidden"] != true)
        .map(|model| Model {
            id: text(model, "/model").to_owned(),
            name: text(model, "/displayName").to_owned(),
            detail: None,
            is_default: model["isDefault"] == true,
            efforts: list(model, "/supportedReasoningEfforts")
                .iter()
                .map(|effort| text(effort, "/reasoningEffort").to_owned())
                .collect(),
            default_effort: Some(text(model, "/defaultReasoningEffort").to_owned()),
        })
        .collect())
}

fn offer(driver: &Driver, root: &Path) -> Result<Offer, String> {
    let commands = COMMANDS.map(|(id, description)| Command { id: id.to_owned(), description: description.to_owned() });
    Ok(Offer { skills: skills(driver, root)?, commands: commands.into() })
}

fn skills(driver: &Driver, root: &Path) -> Result<Vec<Skill>, String> {
    let folders = ask(driver, root, "skills/list", json!({ "cwds": [root] }))?;
    Ok(folders
        .iter()
        .flat_map(|folder| list(folder, "/skills"))
        .filter(|skill| skill["enabled"] != false)
        .map(|skill| Skill {
            id: text(skill, "/name").to_owned(),
            description: text(skill, "/description").to_owned(),
        })
        .collect())
}

/// One list, from an app server that is started only for it.
fn ask(driver: &Driver, root: &Path, method: &str, params: Value) -> Result<Vec<Value>, String> {
    ask_for(driver, root, method, params, |message| message.pointer("/result/data")?.as_array().cloned())
}

/// Codex answers this without a prompt, so it costs nothing.
fn limits(driver: &Driver, root: &Path) -> Result<Limits, String> {
    let result = ask_for(driver, root, "account/rateLimits/read", Value::Null, |message| {
        let is_answer = message["result"].get("rateLimits").is_some() || message.get("error").is_some();
        is_answer.then(|| message.clone())
    })?;
    if result.get("error").is_some() {
        return Err(text(&result, "/error/message").to_owned());
    }
    let limits = result.pointer("/result/rateLimitsByLimitId/codex").unwrap_or(&result["result"]["rateLimits"]);
    let plan = text(limits, "/planType");
    Ok(Limits { plan: (!plan.is_empty()).then(|| plan.to_owned()), windows: limit_windows(limits) })
}

fn limit_windows(limits: &Value) -> Vec<LimitWindow> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|id| {
            let window = &limits[id];
            let used = window["usedPercent"].as_f64()?;
            let name = match window["windowDurationMins"].as_u64() {
                Some(minutes) if minutes >= 2880 => format!("{} days", minutes / 1440),
                Some(1440) => "1 day".to_owned(),
                Some(minutes) if minutes >= 60 => format!("{} hours", minutes / 60),
                _ => "Current limit".to_owned(),
            };
            let resets_at = window["resetsAt"].as_i64().map(|seconds| seconds * 1000);
            Some(LimitWindow { id: id.to_owned(), name, used, resets_at, is_reached: used >= 100.0 })
        })
        .collect()
}

fn ask_for<T>(
    driver: &Driver,
    root: &Path,
    method: &str,
    params: Value,
    pick: impl Fn(&Value) -> Option<T>,
) -> Result<T, String> {
    let mut calls = Calls::default();
    let messages = vec![
        calls.call((), "initialize", client_info()),
        rpc::notice("initialized", json!({})),
        calls.call((), method, params),
    ];
    process::ask(&mut driver.command(root)?, messages, pick)
}

/// How long an answer counts, in the words of Codex.
const SESSION: &str = "session";

fn mcp_answer(action: &str, details: Value) -> Value {
    let content = if action == "accept" { json!({}) } else { Value::Null };
    json!({ "action": action, "content": content, "_meta": details })
}

/// What Codex asked permission for. The kinds want different answers.
enum Question {
    Action { id: Value },
    Permissions { id: Value, wanted: Value },
    McpTool { id: Value },
}

/// A subagent that runs in a child thread of its own.
#[derive(Default)]
struct Subagent {
    text_item: Option<String>,
    turn: Option<String>,
    /// The reply that started it is over, and no other one waits for it.
    is_left: bool,
}

/// A command that runs. Codex can go on without its end.
struct Terminal {
    thread: String,
    /// What Codex calls it.
    process: String,
    title: String,
    began: Instant,
    /// It can still wait for the user, and only then Codex does not tell its process.
    is_running: bool,
    is_told: bool,
}

/// Commands that Codex starts at once begin within this time.
const SIDE_BY_SIDE: Duration = Duration::from_secs(2);

/// What the main agent hears when its subagents ended after its own turn. Codex
/// gives it their results, but does not wake it.
const SUBAGENTS_ENDED: &str = "<krakencode_note>\nThis note is from the app, not from the user. \
    Your subagents have ended. Continue with their results.\n</krakencode_note>";

struct Codex {
    root: PathBuf,
    calls: Calls<Call>,
    /// Added to those of the user.
    settings: Value,
    thread: Option<String>,
    /// A thread to go on with, in place of a new one, and the method for that.
    earlier: Option<(String, &'static str)>,
    /// A prompt that waits until the thread is there.
    waiting: Option<Prompt>,
    /// The user wrote while Codex went on by itself. That part stops first.
    next: Option<Prompt>,
    turn: Option<String>,
    is_running: bool,
    is_stopping: bool,
    /// The text that arrives now, to keep two in a row apart.
    text_item: Option<String>,
    /// The changes of each edit, which a question about it does not repeat.
    edits: HashMap<String, (String, Option<Preview>)>,
    /// With the thread that asks.
    questions: HashMap<String, (String, Question)>,
    /// The commands that run, by the id of their item. They stay when a reply ends.
    terminals: HashMap<String, Terminal>,
    /// What Codex wants to know when its turn is over, and the message that says it.
    asked: Vec<Asked>,
    asked_item: Option<String>,
    last_asked: u32,
    /// The last problem, which a failed turn does not always repeat.
    problem: String,
    /// Subagents by the id of their thread.
    subagents: HashMap<String, Subagent>,
    /// Subagents whose last turn is over. Only another turn brings them back.
    ended: HashSet<String>,
    /// How the turn ended, while its subagents still work.
    outcome: Option<Event>,
    /// Continues the last prompt, with the same model and rules.
    wake: Prompt,
    /// Child threads that Codex named before their subagent was known.
    child_threads: HashSet<String>,
    /// The names of child threads, when Codex gave one.
    child_names: HashMap<String, String>,
}

impl Codex {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            calls: Calls::default(),
            // Without it, most models have no tool for a to-do list.
            settings: json!({ "tools.update_plan.enabled": true }),
            thread: None,
            earlier: None,
            waiting: None,
            next: None,
            turn: None,
            is_running: false,
            is_stopping: false,
            text_item: None,
            edits: HashMap::new(),
            questions: HashMap::new(),
            terminals: HashMap::new(),
            asked: Vec::new(),
            asked_item: None,
            last_asked: 0,
            problem: String::new(),
            subagents: HashMap::new(),
            ended: HashSet::new(),
            outcome: None,
            wake: Prompt::default(),
            child_threads: HashSet::new(),
            child_names: HashMap::new(),
        }
    }

    fn finish(&mut self, event: Event, out: &mut Output) {
        self.is_running = false;
        self.turn = None;
        self.asked.clear();
        self.asked_item = None;
        self.outcome = None;
        // They go on, also after a stop or a failure of the main agent.
        self.subagents.values_mut().for_each(|subagent| subagent.is_left = true);
        let left = &self.subagents;
        if left.is_empty() {
            self.edits.clear();
        }
        self.questions.retain(|id, (thread, _)| {
            let is_open = left.contains_key(thread);
            if !is_open {
                out.emit(Event::ApprovalEnd { id: id.clone() });
            }
            is_open
        });
        self.ended.clear();
        self.child_threads.retain(|id| left.contains_key(id));
        self.child_names.retain(|id, _| left.contains_key(id));
        out.emit(event);
        if let Some(prompt) = self.next.take() {
            self.prompt(prompt, out);
        }
    }

    /// The reply waits for these.
    fn has_subagents(&self) -> bool {
        self.subagents.values().any(|subagent| !subagent.is_left)
    }

    fn start_turn(&mut self, thread: &str, prompt: Prompt, out: &mut Output) {
        self.wake = Prompt {
            text: SUBAGENTS_ENDED.to_owned(),
            model: prompt.model.clone(),
            effort: prompt.effort.clone(),
            mode: prompt.mode.clone(),
            ..Prompt::default()
        };
        match prompt.command.as_deref() {
            Some(COMPACT) => {
                let params = json!({ "threadId": thread });
                out.send(self.calls.call(Call::StartTurn, "thread/compact/start", params));
                return;
            }
            Some(REVIEW) => {
                let target = match prompt.text.trim() {
                    "" => json!({ "type": "uncommittedChanges" }),
                    instructions => json!({ "type": "custom", "instructions": instructions }),
                };
                let params = json!({ "threadId": thread, "target": target });
                out.send(self.calls.call(Call::StartTurn, "review/start", params));
                return;
            }
            _ => {}
        }
        let (policy, reviewer, sandbox) = rules(prompt.mode.as_deref());
        // Codex finds the skills itself, by their `$name` in the text.
        let text = match prompt.command.as_deref() {
            Some(INIT) => format!("{INIT_PROMPT}\n\n{}", prompt.text).trim_end().to_owned(),
            Some(_) => prompt.written(),
            None => prompt.text,
        };
        let input = input_of(&text, &prompt.images);
        let params = json!({
            "threadId": thread,
            "input": input,
            "model": prompt.model,
            "effort": prompt.effort,
            "approvalPolicy": policy,
            "approvalsReviewer": reviewer,
            "sandboxPolicy": sandbox,
            "summary": "auto",
        });
        out.send(self.calls.call(Call::StartTurn, "turn/start", params));
    }

    /// Codex takes the answers as the next message.
    fn answer_asked(&mut self, choice: Choice, out: &mut Output) {
        let (Choice::Answers(answers), Some(thread)) = (choice, self.thread.clone()) else {
            self.finish(Event::Done, out);
            return;
        };
        let asked = std::mem::take(&mut self.asked);
        let lines = asked.iter().filter_map(|question| Some(format!("{}\n{}", question.text, answers.get(&question.id)?.join(", "))));
        let text = lines.collect::<Vec<_>>().join("\n\n");
        // So that the reply shows what was answered.
        self.last_asked += 1;
        let id = format!("{ASKED}-{}", self.last_asked);
        out.emit(Event::ToolStart { id: id.clone(), kind: ToolKind::Ask, target: words_of(&asked) });
        out.emit(Event::ToolEnd { id, failed: false, output: Preview::plain(&text) });
        self.outcome = None;
        let prompt = Prompt { text, ..std::mem::take(&mut self.wake) };
        self.start_turn(&thread, prompt, out);
    }

    fn interrupt(&mut self, out: &mut Output) {
        if let (Some(thread), Some(turn)) = (&self.thread, &self.turn) {
            let params = json!({ "threadId": thread, "turnId": turn });
            out.send(self.calls.call(Call::Other, "turn/interrupt", params));
        }
    }

    /// The turn gets its name after it starts, which may be after a stop.
    fn turn_started(&mut self, turn: &str, out: &mut Output) {
        if !self.is_running || self.turn.is_some() {
            return;
        }
        self.turn = Some(turn.to_owned());
        if self.is_stopping {
            self.interrupt(out);
        }
    }

    fn reply(&mut self, call: Call, result: Result<&Value, String>, out: &mut Output) {
        match (call, result) {
            (Call::Initialize, Ok(_)) => {
                out.send(rpc::notice("initialized", json!({})));
                // The strictest rules. Each turn brings its own.
                let mut params = json!({
                    "cwd": self.root,
                    "approvalPolicy": "untrusted",
                    "approvalsReviewer": "user",
                    "sandbox": "read-only",
                    "config": self.settings,
                });
                let method = match self.earlier.take() {
                    Some((thread, method)) => {
                        params["threadId"] = json!(thread);
                        params["excludeTurns"] = json!(true);
                        method
                    }
                    None => "thread/start",
                };
                out.send(self.calls.call(Call::StartThread, method, params));
            }
            (Call::StartThread, Ok(result)) => {
                let thread = text(result, "/thread/id").to_owned();
                out.emit(Event::Session { id: thread.clone() });
                if let Some(prompt) = self.waiting.take() {
                    self.start_turn(&thread, prompt, out);
                }
                self.thread = Some(thread);
            }
            // A summary only tells its name in a notice.
            (Call::StartTurn, Ok(result)) if text(result, "/turn/id").is_empty() => {}
            (Call::StartTurn, Ok(result)) => self.turn_started(text(result, "/turn/id"), out),
            (Call::Other | Call::Steer(_), Ok(_)) | (Call::Other, Err(_)) => {}
            // Without the turn, the message goes out after it.
            (Call::Steer(turn), Err(_)) => {
                if self.turn == Some(turn) {
                    out.emit(Event::NotSteered);
                }
            }
            (_, Err(message)) => {
                self.waiting = None;
                self.finish(Event::Failed { message }, out);
            }
        }
    }

    fn notice(&mut self, method: &str, params: &Value, out: &mut Output) {
        if method == "thread/started" {
            let id = text(params, "/thread/id");
            if !text(params, "/thread/parentThreadId").is_empty() {
                let name = [
                    text(params, "/thread/name"),
                    text(params, "/thread/agentNickname"),
                    text(params, "/thread/agentRole"),
                ]
                .into_iter()
                .find(|name| !name.is_empty())
                .unwrap_or("Subagent");
                self.child_threads.insert(id.to_owned());
                self.child_names.insert(id.to_owned(), name.to_owned());
            }
            return;
        }
        // These belong to the account, not to a thread. Other ids are other products.
        if method == "account/rateLimits/updated" {
            let limits = &params["rateLimits"];
            let windows = limit_windows(limits);
            if matches!(text(limits, "/limitId"), "" | "codex") && !windows.is_empty() {
                out.emit(Event::Limits { windows });
            }
            return;
        }
        // Subagents have threads of their own.
        let thread = text(params, "/threadId");
        self.follow_terminals(thread, method, params, out);
        if method == "serverRequest/resolved" {
            let id = params["requestId"].to_string();
            if self.questions.remove(&id).is_some() {
                out.emit(Event::ApprovalEnd { id });
            }
            return;
        }
        // A command that ends after its reply has nothing to say there.
        if !self.is_running && method.starts_with("item/") && !self.subagents.contains_key(thread) {
            return;
        }
        if self.thread.as_deref() != Some(thread) {
            if self.subagents.contains_key(thread) || self.child_threads.contains(thread) {
                if !self.subagents.contains_key(thread) {
                    // Codex also tells about a thread that no longer works.
                    if self.ended.contains(thread) && method != "turn/started" {
                        return;
                    }
                    self.ended.remove(thread);
                    let task = self.child_names.get(thread).cloned().unwrap_or_else(|| "Subagent".to_owned());
                    self.ensure_subagent(thread, &task, out);
                }
                self.child_notice(thread, method, params, out);
            }
            return;
        }
        let item = &params["item"];
        match method {
            "turn/started" => self.turn_started(text(params, "/turn/id"), out),
            "turn/plan/updated" if self.is_running => out.emit(Event::plan(list(params, "/plan"), "step")),
            "thread/tokenUsage/updated" => {
                if let Some(used) = params.pointer("/tokenUsage/last/totalTokens").and_then(Value::as_u64) {
                    out.emit(Event::Context { used, size: params["tokenUsage"]["modelContextWindow"].as_u64() });
                }
            }
            // Not a part of the text, see `answer_asked`.
            "item/started" if !list(item, "/questions").is_empty() => {
                self.asked.extend(list(item, "/questions").iter().map(asked));
                self.asked_item = Some(text(item, "/id").to_owned());
            }
            "item/agentMessage/delta" | "item/completed"
                if self.asked_item.as_deref().is_some_and(|id| [text(params, "/itemId"), text(item, "/id")].contains(&id)) => {}
            "item/agentMessage/delta" => {
                self.add_text(text(params, "/itemId"), text(params, "/delta"), out);
            }
            // Short texts can arrive whole, without any piece before.
            "item/completed" if text(item, "/type") == "agentMessage" => {
                if self.text_item.as_deref() != Some(text(item, "/id")) {
                    self.add_text(text(item, "/id"), text(item, "/text"), out);
                }
            }
            "error" => {
                let details = text(params, "/error/additionalDetails");
                let message = text(params, "/error/message");
                self.problem = if details.is_empty() { message } else { details }.to_owned();
                if params["willRetry"] == true {
                    out.emit(Event::Thinking { text: format!("{message}\n") });
                }
            }
            "item/reasoning/summaryTextDelta" => {
                out.emit(Event::Thinking { text: text(params, "/delta").to_owned() });
            }
            "item/completed" if text(item, "/type") == "exitedReviewMode" => {
                self.add_text(text(item, "/id"), text(item, "/review"), out);
            }
            "item/started" if text(item, "/type") == "contextCompaction" => out.emit(Event::Summarizing { on: true }),
            "item/completed" if text(item, "/type") == "contextCompaction" => {
                // What comes next is a text of its own.
                self.text_item = None;
                out.emit(Event::Summarizing { on: false });
                out.emit(Event::Summarized { problem: None, tokens: None });
            }
            "item/started" if text(item, "/clientId") == STEER => {
                self.text_item = None;
                out.emit(Event::Steered);
            }
            "item/started" if text(item, "/type") == "collabAgentToolCall" => {
                self.collab_tool_call(item, out);
            }
            "item/completed" if text(item, "/type") == "collabAgentToolCall" => {
                self.collab_tool_call(item, out);
            }
            "item/started" if text(item, "/type") == "subAgentActivity" => {
                self.subagent_activity(item, out);
            }
            "item/completed" if text(item, "/type") == "subAgentActivity" => {
                self.subagent_activity(item, out);
            }
            "item/started" => {
                if let Some(event) = self.start_item(item) {
                    out.emit(event);
                }
            }
            "item/completed" => {
                for event in self.end_item(item) {
                    out.emit(event);
                }
            }
            "turn/completed" if self.is_running => {
                let event = match text(params, "/turn/status") {
                    "failed" => {
                        let reported = text(params, "/turn/error/message");
                        let reasons = [reported, &self.problem, "Codex stopped because of an error."];
                        let message = reasons.into_iter().find(|reason| !reason.is_empty());
                        Event::Failed { message: message.unwrap_or_default().to_owned() }
                    }
                    _ => Event::Done,
                };
                if event == Event::Done && !self.is_stopping && self.has_subagents() {
                    self.outcome = Some(event);
                    self.turn = None;
                    out.emit(Event::Resting);
                } else if event == Event::Done && !self.is_stopping && !self.asked.is_empty() {
                    self.outcome = Some(event);
                    self.turn = None;
                    out.emit(Event::Approval(Approval {
                        id: ASKED.to_owned(),
                        agent: None,
                        kind: ToolKind::Ask,
                        target: words_of(&self.asked),
                        preview: None,
                        always: None,
                        options: Vec::new(),
                        questions: self.asked.clone(),
                    }));
                } else {
                    self.finish(event, out);
                }
            }
            _ => {}
        }
    }

    /// A command is a background task as soon as Codex goes on without its end.
    fn follow_terminals(&mut self, thread: &str, method: &str, params: &Value, out: &mut Output) {
        let item = &params["item"];
        let is_command = text(item, "/type") == "commandExecution";
        match method {
            "item/started" => {
                self.leave_terminals(thread, SIDE_BY_SIDE, out);
                let process = text(item, "/processId").to_owned();
                if is_command {
                    let title = unwrap_shell(text(item, "/command")).to_owned();
                    let terminal = Terminal { thread: thread.to_owned(), is_running: !process.is_empty(), process, title, began: Instant::now(), is_told: false };
                    self.terminals.insert(text(item, "/id").to_owned(), terminal);
                }
            }
            "item/commandExecution/outputDelta" => {
                let tool = text(params, "/itemId");
                if let Some(terminal) = self.terminals.get_mut(tool) {
                    terminal.is_running = true;
                    out.told.push(Told::Output { tool: tool.to_owned(), piece: text(params, "/delta").to_owned() });
                }
            }
            "item/completed" if is_command => {
                let task = text(item, "/id");
                if self.terminals.remove(task).is_some_and(|terminal| terminal.is_told) {
                    let status = if text(item, "/status") == "failed" { Status::Failed } else { Status::Ended };
                    out.told.push(Told::Ended { task: task.to_owned(), status, output: None });
                }
            }
            "turn/completed" => self.leave_terminals(thread, Duration::ZERO, out),
            _ => {}
        }
    }

    fn leave_terminals(&mut self, thread: &str, age: Duration, out: &mut Output) {
        let is_main = self.thread.as_deref() == Some(thread);
        for (id, terminal) in &mut self.terminals {
            let is_waiting = !terminal.is_running && !age.is_zero();
            if is_waiting || terminal.is_told || terminal.thread != thread || terminal.began.elapsed() < age {
                continue;
            }
            terminal.is_told = true;
            // Its call is over, and did not fail.
            let end = Event::ToolEnd { id: id.clone(), failed: false, output: None };
            out.emit(if is_main { end } else { Event::SubagentWork { id: thread.to_owned(), work: Box::new(end) } });
            out.told.push(Told::Detached { tool: id.clone(), task: id.clone(), title: terminal.title.clone() });
        }
    }

    /// A message of a subagent, which is not part of the reply itself.
    fn child_notice(&mut self, thread: &str, method: &str, params: &Value, out: &mut Output) {
        let item = &params["item"];
        match method {
            "item/agentMessage/delta" => {
                self.add_child_text(thread, text(params, "/itemId"), text(params, "/delta"), out);
            }
            "item/completed" if text(item, "/type") == "agentMessage" => {
                let id = text(item, "/id");
                let is_new = self.subagents.get(thread).is_some_and(|subagent| subagent.text_item.as_deref() != Some(id));
                if is_new {
                    self.add_child_text(thread, id, text(item, "/text"), out);
                }
            }
            "item/reasoning/summaryTextDelta" => {
                let work = Event::Thinking { text: text(params, "/delta").to_owned() };
                out.emit(Event::SubagentWork { id: thread.to_owned(), work: Box::new(work) });
            }
            "item/started" => {
                if let Some(event) = self.start_item(item) {
                    out.emit(Event::SubagentWork { id: thread.to_owned(), work: Box::new(event) });
                }
            }
            "item/completed" => {
                for event in self.end_item(item) {
                    out.emit(Event::SubagentWork { id: thread.to_owned(), work: Box::new(event) });
                }
            }
            "turn/started" => {
                if let Some(subagent) = self.subagents.get_mut(thread) {
                    subagent.turn = Some(text(params, "/turn/id").to_owned());
                }
            }
            "turn/completed" => self.end_subagent(thread, text(params, "/turn/status") == "failed", out),
            _ => {}
        }
    }

    fn add_child_text(&mut self, thread: &str, item: &str, piece: &str, out: &mut Output) {
        let Some(subagent) = self.subagents.get_mut(thread) else { return };
        if subagent.text_item.as_deref().is_some_and(|last| last != item) {
            let gap = Event::Text { text: "\n\n".to_owned() };
            out.emit(Event::SubagentWork { id: thread.to_owned(), work: Box::new(gap) });
        }
        subagent.text_item = Some(item.to_owned());
        let text = Event::Text { text: piece.to_owned() };
        out.emit(Event::SubagentWork { id: thread.to_owned(), work: Box::new(text) });
    }

    fn set_up_subagent(&self, id: &str, about: &Value, out: &mut Output) {
        let known = |name: &str| about[name].as_str().filter(|value| !value.is_empty()).map(str::to_owned);
        let (model, effort) = (known("model"), known("reasoningEffort"));
        if self.subagents.contains_key(id) && (model.is_some() || effort.is_some()) {
            out.emit(Event::SubagentSetup { id: id.to_owned(), model, effort });
        }
    }

    fn ensure_subagent(&mut self, id: &str, task: &str, out: &mut Output) {
        if let Some(subagent) = self.subagents.get_mut(id) {
            // This reply gave it more to do.
            subagent.is_left &= !self.is_running;
            return;
        }
        if self.ended.contains(id) {
            return;
        }
        let task = if task.is_empty() { "Subagent" } else { task };
        self.subagents.insert(id.to_owned(), Subagent { is_left: !self.is_running, ..Subagent::default() });
        self.child_threads.insert(id.to_owned());
        self.child_names.entry(id.to_owned()).or_insert_with(|| task.to_owned());
        out.emit(Event::SubagentStart {
            id: id.to_owned(),
            agent: "Codex".to_owned(),
            task: task.to_owned(),
            provider: None,
        });
    }

    fn end_subagent(&mut self, id: &str, failed: bool, out: &mut Output) {
        let Some(subagent) = self.remove_subagent(id, failed, out) else { return };
        if subagent.is_left {
            // Claude does this by itself.
            if !self.is_running && self.subagents.is_empty() {
                self.begin();
                out.emit(Event::Woke);
                self.wake_up(out);
            }
        } else if !self.has_subagents() && self.outcome.take().is_some() {
            self.wake_up(out);
        }
    }

    fn remove_subagent(&mut self, id: &str, failed: bool, out: &mut Output) -> Option<Subagent> {
        let subagent = self.subagents.remove(id)?;
        self.ended.insert(id.to_owned());
        out.emit(Event::SubagentEnd { id: id.to_owned(), failed });
        Some(subagent)
    }

    fn wake_up(&mut self, out: &mut Output) {
        let prompt = std::mem::take(&mut self.wake);
        if let Some(thread) = self.thread.clone() {
            self.start_turn(&thread, prompt, out);
        }
    }

    fn begin(&mut self) {
        self.is_running = true;
        self.is_stopping = false;
        self.text_item = None;
        self.problem.clear();
    }

    fn subagent_activity(&mut self, item: &Value, out: &mut Output) {
        let id = text(item, "/agentThreadId");
        if id.is_empty() || self.thread.as_deref() == Some(id) {
            return;
        }
        match text(item, "/kind") {
            "started" | "interacted" => {
                let path = text(item, "/agentPath");
                let task = path.trim_start_matches("/root/").trim_start_matches('/');
                self.ensure_subagent(id, task, out);
                self.set_up_subagent(id, item, out);
            }
            "completed" | "interrupted" => self.end_subagent(id, false, out),
            _ => {}
        }
    }

    fn collab_tool_call(&mut self, item: &Value, out: &mut Output) {
        if text(item, "/tool") == "spawnAgent" {
            let prompt = text(item, "/prompt");
            for id in list(item, "/receiverThreadIds") {
                if let Some(id) = id.as_str() {
                    self.ensure_subagent(id, prompt, out);
                    self.set_up_subagent(id, item, out);
                }
            }
        }
        let Some(states) = item["agentsStates"].as_object() else { return };
        for (id, state) in states {
            if !self.subagents.contains_key(id) {
                continue;
            }
            match text(state, "/status") {
                "completed" | "interrupted" | "shutdown" => self.end_subagent(id, false, out),
                "errored" | "notFound" => self.end_subagent(id, true, out),
                _ => {}
            }
        }
    }

    fn add_text(&mut self, item: &str, piece: &str, out: &mut Output) {
        if self.text_item.as_deref().is_some_and(|last| last != item) {
            out.emit(Event::Text { text: "\n\n".to_owned() });
        }
        self.text_item = Some(item.to_owned());
        out.emit(Event::Text { text: piece.to_owned() });
    }

    fn start_item(&mut self, item: &Value) -> Option<Event> {
        let id = text(item, "/id").to_owned();
        let (kind, target) = match text(item, "/type") {
            "commandExecution" => describe_command(&self.root, item),
            "fileChange" => {
                let (paths, preview) = describe_changes(&self.root, list(item, "/changes"));
                self.edits.insert(id.clone(), (paths.clone(), preview));
                (ToolKind::Edit, paths)
            }
            "mcpToolCall" => {
                (ToolKind::Run, format!("{}: {}", text(item, "/server"), text(item, "/tool")))
            }
            "webSearch" => (ToolKind::Search, text(item, "/query").to_owned()),
            _ => return None,
        };
        Some(Event::ToolStart { id, kind, target })
    }

    fn end_item(&mut self, item: &Value) -> Vec<Event> {
        let id = text(item, "/id").to_owned();
        let failed = matches!(text(item, "/status"), "failed" | "declined");
        let output = match text(item, "/type") {
            "commandExecution" => Preview::plain(text(item, "/aggregatedOutput")),
            "fileChange" => describe_changes(&self.root, list(item, "/changes")).1,
            "mcpToolCall" => {
                let texts: Vec<&str> =
                    list(item, "/result/content").iter().map(|block| text(block, "/text")).collect();
                Preview::plain(&texts.join("\n")).or_else(|| Preview::plain(text(item, "/error/message")))
            }
            // Its words are known only now.
            "webSearch" => {
                let start = self.start_item(item);
                let end = Event::ToolEnd { id, failed, output: None };
                return start.into_iter().chain([end]).collect();
            }
            _ => return Vec::new(),
        };
        vec![Event::ToolEnd { id, failed, output }]
    }

    fn request(&mut self, id: &Value, method: &str, params: &Value, out: &mut Output) {
        let question = Question::Action { id: id.clone() };
        let mut always = Some("Allow for this chat");
        let (kind, target, preview, question) = match method {
            "item/commandExecution/requestApproval" if text(params, "/command").is_empty() => {
                let target = "Send input to a running command".to_owned();
                (ToolKind::Run, target, Preview::plain(text(params, "/reason")), question)
            }
            "item/commandExecution/requestApproval" => {
                let command = unwrap_shell(text(params, "/command")).to_owned();
                let reason = Preview::plain(text(params, "/reason"));
                (ToolKind::Run, command, reason, question)
            }
            "item/fileChange/requestApproval" => {
                let (paths, preview) =
                    self.edits.get(text(params, "/itemId")).cloned().unwrap_or_default();
                (ToolKind::Edit, paths, preview, question)
            }
            "item/permissions/requestApproval" => {
                let wanted = params["permissions"].clone();
                let preview = Preview::plain(&format!("{wanted:#}"));
                let target = match text(params, "/reason") {
                    "" => "More access",
                    reason => reason,
                };
                (ToolKind::Run, target.to_owned(), preview, Question::Permissions { id: id.clone(), wanted })
            }
            "mcpServer/elicitation/request" => {
                let details = &params["_meta"];
                if text(details, "/codex_approval_kind") != "mcp_tool_call" {
                    // A form of an MCP server, which this app cannot show.
                    out.send(rpc::reply(id, mcp_answer("cancel", Value::Null)));
                    return;
                }
                // Its subagents ask for themselves.
                if text(params, "/serverName") == bridge::SERVER {
                    out.send(rpc::reply(id, mcp_answer("accept", Value::Null)));
                    return;
                }
                if !list(details, "/persist").contains(&json!(SESSION)) {
                    always = None;
                }
                let target = format!("{}: {}", text(params, "/serverName"), text(details, "/tool_name"));
                let input = &details["tool_params"];
                let input = if input.is_null() { String::new() } else { format!("{input:#}") };
                let preview = Preview::plain(&[text(params, "/message"), &input].join("\n"));
                (ToolKind::Run, target, preview, Question::McpTool { id: id.clone() })
            }
            _ => {
                out.send(rpc::refuse(id, method));
                return;
            }
        };
        let approval = id.to_string();
        let thread = text(params, "/threadId");
        self.questions.insert(approval.clone(), (thread.to_owned(), question));
        let always = always.map(str::to_owned);
        let agent = self.subagents.contains_key(thread).then(|| "Codex".to_owned());
        out.emit(Event::Approval(Approval { id: approval, agent, kind, target, preview, always, options: Vec::new(), questions: Vec::new() }));
    }
}

/// Those that the user began. Codex leaves out what other programs did with it.
fn past_sessions(driver: &Driver, root: &Path) -> Result<Vec<PastSession>, String> {
    let params = json!({ "cwd": root, "limit": 100, "sortKey": "updated_at" });
    Ok(ask(driver, root, "thread/list", params)?
        .iter()
        .filter_map(|thread| {
            let name = Some(text(thread, "/name")).filter(|name| !name.is_empty()).unwrap_or(text(thread, "/preview"));
            let title = Some(past::title(name)).filter(|title| !title.is_empty())?;
            Some(PastSession { id: text(thread, "/id").to_owned(), title, updated_at: thread["updatedAt"].as_i64()? * 1000 })
        })
        .collect())
}

fn recall(driver: &Driver, root: &Path, id: &str) -> Result<Vec<Said>, String> {
    past::check_id(id)?;
    let answer = ask_for(driver, root, "thread/read", json!({ "threadId": id, "includeTurns": true }), |message| {
        let is_answer = message.pointer("/result/thread").is_some() || message.get("error").is_some();
        is_answer.then(|| message.clone())
    })?;
    if answer.get("error").is_some() {
        return Err(text(&answer, "/error/message").to_owned());
    }
    let mut codex = Codex::new(root);
    let mut said = Vec::new();
    for item in list(&answer, "/result/thread/turns").iter().flat_map(|turn| list(turn, "/items")) {
        let events = match text(item, "/type") {
            "userMessage" => {
                let words: Vec<_> = list(item, "/content").iter().map(|input| text(input, "/text")).collect();
                let words = past::spoken(&words.join("\n")).to_owned();
                if !words.is_empty() {
                    said.push(Said::User { text: words });
                }
                continue;
            }
            "agentMessage" => vec![Event::Text { text: format!("{}\n\n", text(item, "/text")) }],
            "webSearch" => codex.end_item(item),
            _ => codex.start_item(item).into_iter().chain(codex.end_item(item)).collect(),
        };
        said.extend(events.into_iter().map(|event| Said::Agent { event }));
    }
    Ok(past::newest(said))
}

impl Protocol for Codex {
    fn resume(&mut self, earlier: Earlier, _program: &mut Program) {
        let method = if earlier.is_copy { "thread/fork" } else { "thread/resume" };
        self.earlier = Some((earlier.session.to_owned(), method));
    }

    fn connect(&mut self, bridge: &Bridge, _program: &mut Program) {
        let mut server = json!({
            "command": bridge.program,
            "args": [bridge::ARGUMENT],
            "env": Map::from_iter(bridge.environment().map(|(name, value)| (name.to_owned(), json!(value)))),
        });
        if bridge.is_own() {
            server["tool_timeout_sec"] = json!(PATIENCE.as_secs());
        } else {
            // The first start of a server can load it from the web.
            server["startup_timeout_sec"] = json!(bridge::START_TIME.as_secs());
        }
        // Next to the servers of the user, not in place of them.
        self.settings[format!("mcp_servers.{}", bridge.name)] = server;
    }

    fn start(&mut self, out: &mut Output) {
        out.send(self.calls.call(Call::Initialize, "initialize", client_info()));
    }

    fn prompt(&mut self, prompt: Prompt, out: &mut Output) {
        self.stop(out);
        if self.is_running {
            self.next = Some(prompt);
            return;
        }
        self.begin();
        match self.thread.clone() {
            Some(thread) => self.start_turn(&thread, prompt, out),
            None => self.waiting = Some(prompt),
        }
    }

    fn steer(&mut self, prompt: &Prompt, out: &mut Output) -> bool {
        let is_busy = self.is_running && !self.is_stopping && self.outcome.is_none() && self.next.is_none();
        // It would wait for the answer to an open question, and a command is a turn of its own.
        let is_asking = self.questions.values().any(|(thread, _)| self.thread.as_ref() == Some(thread));
        let (Some(thread), Some(turn)) = (&self.thread, &self.turn) else { return false };
        if !is_busy || is_asking || prompt.command.is_some() {
            return false;
        }
        let input = input_of(&prompt.text, &prompt.images);
        let params = json!({ "threadId": thread, "expectedTurnId": turn, "clientUserMessageId": STEER, "input": input });
        out.send(self.calls.call(Call::Steer(turn.clone()), "turn/steer", params));
        true
    }

    fn receive(&mut self, message: &Value, out: &mut Output) {
        match rpc::read(message) {
            Some(Incoming::Reply { id, result }) => {
                if let Some(call) = self.calls.finish(id) {
                    self.reply(call, result, out);
                }
            }
            Some(Incoming::Notice { method, params }) => self.notice(method, params, out),
            Some(Incoming::Request { id, method, params }) => self.request(id, method, params, out),
            None => {}
        }
    }

    fn answer(&mut self, approval: &str, choice: Choice, out: &mut Output) {
        if approval == ASKED && !self.asked.is_empty() {
            self.answer_asked(choice, out);
            return;
        }
        match self.questions.remove(approval).map(|(_, question)| question) {
            Some(Question::Action { id }) => {
                let decision = match choice {
                    Choice::Once => "accept",
                    Choice::Always => "acceptForSession",
                    Choice::Deny | Choice::Option(_) | Choice::Answers(_) => "decline",
                };
                out.send(rpc::reply(&id, json!({ "decision": decision })));
            }
            Some(Question::Permissions { id, wanted }) => {
                let granted = if choice.allows() { wanted } else { json!({}) };
                let scope = if choice == Choice::Always { SESSION } else { "turn" };
                out.send(rpc::reply(&id, json!({ "permissions": granted, "scope": scope })));
            }
            Some(Question::McpTool { id }) => {
                let action = if choice.allows() { "accept" } else { "decline" };
                let keep = if choice == Choice::Always { json!({ "persist": SESSION }) } else { Value::Null };
                out.send(rpc::reply(&id, mcp_answer(action, keep)));
            }
            None => {}
        }
    }

    fn stop_task(&mut self, task: &str, out: &mut Output) -> bool {
        // Without its process, the app ends it by itself.
        let Some(terminal) = self.terminals.get(task).filter(|terminal| !terminal.process.is_empty()) else { return false };
        let params = json!({ "threadId": terminal.thread, "processId": terminal.process });
        out.send(self.calls.call(Call::Other, "thread/backgroundTerminals/terminate", params));
        true
    }

    fn stop_subagent(&mut self, id: &str, out: &mut Output) -> bool {
        let Some(subagent) = self.subagents.get(id) else { return false };
        if let Some(turn) = &subagent.turn {
            let params = json!({ "threadId": id, "turnId": turn });
            out.send(self.calls.call(Call::Other, "turn/interrupt", params));
        }
        if subagent.is_left {
            // The user wants less work, so this wakes nobody.
            self.remove_subagent(id, true, out);
        } else {
            self.end_subagent(id, true, out);
        }
        true
    }

    fn stop(&mut self, out: &mut Output) {
        if self.next.take().is_some() {
            // It has an end of its own.
            out.emit(Event::Done);
        }
        if self.waiting.take().is_some() {
            self.finish(Event::Done, out);
        } else if self.is_running {
            self.is_stopping = true;
            if self.outcome.is_some() {
                self.finish(Event::Done, out);
            } else {
                self.interrupt(out);
            }
        }
    }
}

/// `/bin/zsh -lc 'ls -a'` as `ls -a`. Anything less simple stays as it is, so
/// that the user always sees what really runs.
/// Names the questions that come at the end of a turn. There is one set at a time.
const ASKED: &str = "asked";
/// Tells a message in the middle of a turn from the one that began it.
const STEER: &str = "krakencode-steer";

fn input_of(text: &str, images: &[Image]) -> Vec<Value> {
    let images = images.iter().map(|image| {
        json!({ "type": "image", "url": format!("data:{};base64,{}", image.media_type, image.data) })
    });
    images.chain([json!({ "type": "text", "text": text, "text_elements": [] })]).collect()
}

fn asked(question: &Value) -> Asked {
    let options = list(question, "/options").iter().filter_map(Value::as_str);
    let title = text(question, "/title").to_owned();
    Asked {
        id: title.clone(),
        text: title,
        options: options.map(|name| AskedOption { name: name.to_owned(), description: String::new() }).collect(),
        takes_many: false,
    }
}

fn words_of(asked: &[Asked]) -> String {
    asked.iter().map(|question| question.text.as_str()).collect::<Vec<_>>().join(" ")
}

pub fn unwrap_shell(command: &str) -> &str {
    let Some((shell, script)) = command.split_once(" -lc ") else { return command };
    if shell.contains(' ') {
        return command;
    }
    let is_word = |text: &str| !text.contains([' ', '\'', '"', '\\', '$', '`', ';', '&', '|']);
    match script.strip_prefix('\'').and_then(|script| script.strip_suffix('\'')) {
        Some(inner) if !inner.contains('\'') => inner,
        None if is_word(script) => script,
        _ => command,
    }
}

fn describe_command(root: &Path, item: &Value) -> (ToolKind, String) {
    if let [action] = list(item, "/commandActions") {
        match text(action, "/type") {
            "read" => return (ToolKind::Read, short_path(root, text(action, "/path"))),
            "search" if !text(action, "/query").is_empty() => {
                return (ToolKind::Search, text(action, "/query").to_owned());
            }
            _ => {}
        }
    }
    (ToolKind::Run, unwrap_shell(text(item, "/command")).to_owned())
}

/// The names of the changed files, and what changes in them.
fn describe_changes(root: &Path, files: &[Value]) -> (String, Option<Preview>) {
    let names: Vec<String> = files.iter().map(|file| short_path(root, text(file, "/path"))).collect();
    let diffs: Vec<String> = files
        .iter()
        .map(|file| {
            let diff = text(file, "/diff");
            let lines: Vec<&str> = diff.lines().collect();
            // A new or deleted file comes as its content, without marks.
            match text(file, "/kind/type") {
                "add" => marked("+", &lines).collect::<Vec<_>>().join("\n"),
                "delete" => marked("-", &lines).collect::<Vec<_>>().join("\n"),
                _ => diff.to_owned(),
            }
        })
        .collect();
    (names.join(", "), Preview::diff(&diffs.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::{super::protocol::{PlanStep, StepStatus}, *};

    fn receive(codex: &mut Codex, message: Value) -> Output {
        let mut out = Output::default();
        codex.receive(&message, &mut out);
        out
    }

    /// Through the handshake, up to a running turn.
    fn running() -> Codex {
        let mut codex = Codex::new(Path::new("/app"));
        let mut out = Output::default();
        codex.start(&mut out);
        codex.prompt(Prompt::default(), &mut out);
        assert_eq!(out.messages.len(), 1, "the prompt waits for the thread");
        let start = receive(&mut codex, json!({ "id": 1, "result": {} })).messages;
        assert_eq!(start[1]["method"], "thread/start");
        let turn = receive(&mut codex, json!({ "id": 2, "result": { "thread": { "id": "T" } } })).messages;
        assert_eq!(turn[0]["params"]["threadId"], "T");
        codex
    }

    #[test]
    fn streams_a_reply() {
        let mut codex = running();
        let delta = |item: &str| json!({ "method": "item/agentMessage/delta",
            "params": { "threadId": "T", "itemId": item, "delta": item } });
        assert_eq!(receive(&mut codex, delta("a")).events, [Event::Text { text: "a".into() }]);
        assert_eq!(receive(&mut codex, delta("b")).events.len(), 2, "a gap between two texts");
        let end = json!({ "method": "turn/completed", "params": { "threadId": "T", "turn": { "status": "completed" } } });
        assert_eq!(receive(&mut codex, end).events, [Event::Done]);
    }

    /// The shapes are from Codex 0.177.4.
    #[test]
    fn tells_its_plan() {
        let mut codex = running();
        let plan = |thread: &str| json!({ "method": "turn/plan/updated", "params": { "threadId": thread, "turnId": "U", "explanation": null,
            "plan": [{ "step": "Say A", "status": "completed" }, { "step": "Say B", "status": "inProgress" }, { "step": "Say C", "status": "pending" }] } });
        let step = |text: &str, status| PlanStep { text: text.into(), status };
        let steps = vec![step("Say A", StepStatus::Done), step("Say B", StepStatus::Working), step("Say C", StepStatus::Pending)];
        assert_eq!(receive(&mut codex, plan("T")).events, [Event::Plan { steps }]);
        assert!(receive(&mut codex, plan("child")).events.is_empty(), "that of a subagent");
    }

    /// The shapes are from Codex 0.177.4.
    #[test]
    fn takes_a_message_in_the_middle_of_a_turn() {
        let mut codex = running();
        let mut out = Output::default();
        assert!(!codex.steer(&Prompt::default(), &mut out), "the turn has no name yet");
        receive(&mut codex, json!({ "id": 3, "result": { "turn": { "id": "U" } } }));
        assert!(codex.steer(&Prompt::default(), &mut out));
        assert_eq!((&out.messages[0]["method"], &out.messages[0]["params"]["expectedTurnId"]), (&json!("turn/steer"), &json!("U")));
        let item = json!({ "type": "userMessage", "id": "m", "clientId": STEER });
        let read = json!({ "method": "item/started", "params": { "threadId": "T", "item": item } });
        assert_eq!(receive(&mut codex, read).events, [Event::Steered]);

        let refused = |id: u32| json!({ "id": id, "error": { "code": -32600, "message": "no active turn to steer" } });
        codex.steer(&Prompt::default(), &mut Output::default());
        assert_eq!(receive(&mut codex, refused(5)).events, [Event::NotSteered]);
        codex.steer(&Prompt::default(), &mut Output::default());
        let ended = json!({ "method": "turn/completed", "params": { "threadId": "T", "turn": { "id": "U", "status": "completed" } } });
        assert_eq!(receive(&mut codex, ended).events, [Event::Done]);
        assert!(receive(&mut codex, refused(6)).events.is_empty(), "it goes out after the reply");
    }

    #[test]
    fn a_command_can_outlive_its_turn() {
        let item = |method: &str, status: &str| json!({ "method": method, "params": { "threadId": "T", "item": { "type": "commandExecution",
            "id": "x", "command": "/bin/zsh -lc 'npm run dev'", "processId": "17844", "source": "unifiedExecStartup", "status": status } } });
        let mut codex = running();
        assert_eq!(receive(&mut codex, item("item/started", "inProgress")).events.len(), 1);
        let delta = json!({ "method": "item/commandExecution/outputDelta", "params": { "threadId": "T", "itemId": "x", "delta": "ready" } });
        assert_eq!(receive(&mut codex, delta).told, [Told::Output { tool: "x".into(), piece: "ready".into() }]);

        let end = json!({ "method": "turn/completed", "params": { "threadId": "T", "turn": { "status": "completed" } } });
        let out = receive(&mut codex, end);
        assert_eq!(out.events, [Event::ToolEnd { id: "x".into(), failed: false, output: None }, Event::Done]);
        assert_eq!(out.told, [Told::Detached { tool: "x".into(), task: "x".into(), title: "npm run dev".into() }]);

        let mut out = Output::default();
        assert!(codex.stop_task("x", &mut out) && !codex.stop_task("y", &mut out));
        assert_eq!(out.messages[0]["method"], "thread/backgroundTerminals/terminate");
        assert_eq!(out.messages[0]["params"], json!({ "threadId": "T", "processId": "17844" }));
        let out = receive(&mut codex, item("item/completed", "failed"));
        assert!(out.events.is_empty(), "its reply is over");
        assert_eq!(out.told, [Told::Ended { task: "x".into(), status: Status::Failed, output: None }]);
    }

    #[test]
    fn a_command_that_the_user_allowed_can_outlive_its_turn() {
        let item = |method: &str| json!({ "method": method, "params": { "threadId": "T", "item": { "type": "commandExecution",
            "id": "x", "command": "/bin/zsh -lc 'npm run dev'", "processId": null, "source": "agent", "status": "inProgress" } } });
        let mut codex = running();
        receive(&mut codex, item("item/started"));
        codex.terminals.get_mut("x").unwrap().began -= SIDE_BY_SIDE;
        let mut out = Output::default();
        codex.leave_terminals("T", SIDE_BY_SIDE, &mut out);
        assert!(out.told.is_empty(), "it still waits for the user");
        let delta = json!({ "method": "item/commandExecution/outputDelta", "params": { "threadId": "T", "itemId": "x", "delta": "ready" } });
        assert_eq!(receive(&mut codex, delta).told, [Told::Output { tool: "x".into(), piece: "ready".into() }]);
        let end = json!({ "method": "turn/completed", "params": { "threadId": "T", "turn": { "status": "completed" } } });
        assert_eq!(receive(&mut codex, end).told, [Told::Detached { tool: "x".into(), task: "x".into(), title: "npm run dev".into() }]);
        assert!(!codex.stop_task("x", &mut Output::default()), "Codex cannot be asked without its process");
    }

    #[test]
    fn a_question_shows_the_change() {
        let mut codex = running();
        receive(&mut codex, json!({ "method": "item/started", "params": { "threadId": "T", "item": {
            "type": "fileChange", "id": "f", "changes": [{ "path": "/app/a", "kind": { "type": "add" }, "diff": "x" }] } } }));
        let ask = json!({ "id": 0, "method": "item/fileChange/requestApproval", "params": { "threadId": "T", "itemId": "f" } });
        let events = receive(&mut codex, ask).events;
        let [Event::Approval(approval)] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!((approval.target.as_str(), &approval.preview), ("a", &Preview::diff("+x")));
        let mut out = Output::default();
        codex.answer(&approval.id, Choice::Deny, &mut out);
        assert_eq!(out.messages, [json!({ "jsonrpc": "2.0", "id": 0, "result": { "decision": "decline" } })]);
    }

    #[test]
    fn a_stop_before_the_turn_has_a_name_still_works() {
        let mut codex = running();
        let mut out = Output::default();
        codex.stop(&mut out);
        assert!(out.messages.is_empty());
        let sent = receive(&mut codex, json!({ "id": 3, "result": { "turn": { "id": "U" } } })).messages;
        assert_eq!(sent[0]["method"], "turn/interrupt");
        assert_eq!(sent[0]["params"]["turnId"], "U");
    }

    #[test]
    fn asks_before_a_tool_of_an_mcp_server() {
        let mut codex = running();
        let ask = json!({ "id": 4, "method": "mcpServer/elicitation/request", "params": { "threadId": "T",
            "serverName": "mail", "message": "Allow?", "mode": "form",
            "_meta": { "codex_approval_kind": "mcp_tool_call", "tool_name": "send", "persist": ["session"] } } });
        let events = receive(&mut codex, ask).events;
        let [Event::Approval(approval)] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!(approval.target, "mail: send");
        let mut out = Output::default();
        codex.answer(&approval.id, Choice::Always, &mut out);
        assert_eq!(out.messages[0]["result"]["action"], "accept");
        assert_eq!(out.messages[0]["result"]["_meta"]["persist"], "session");
    }

    #[test]
    fn tells_the_context_and_the_limits() {
        let mut codex = running();
        let usage = |thread: &str| {
            json!({ "method": "thread/tokenUsage/updated", "params": { "threadId": thread,
                "tokenUsage": { "last": { "totalTokens": 50 }, "total": { "totalTokens": 900 }, "modelContextWindow": 400 } } })
        };
        assert_eq!(receive(&mut codex, usage("T")).events, [Event::Context { used: 50, size: Some(400) }]);
        assert!(receive(&mut codex, usage("other")).events.is_empty());
        let limits = |id: &str| {
            json!({ "method": "account/rateLimits/updated", "params": { "rateLimits": { "limitId": id,
                "primary": { "usedPercent": 40, "windowDurationMins": 300, "resetsAt": 1 }, "secondary": null } } })
        };
        let window =
            LimitWindow { id: "primary".into(), name: "5 hours".into(), used: 40.0, resets_at: Some(1000), is_reached: false };
        assert_eq!(receive(&mut codex, limits("codex")).events, [Event::Limits { windows: vec![window] }]);
        assert!(receive(&mut codex, limits("another")).events.is_empty());
    }

    #[test]
    fn a_failure_always_has_a_reason() {
        let mut codex = running();
        receive(&mut codex, json!({ "method": "error", "params": { "threadId": "T", "willRetry": false,
            "error": { "message": "Offline" } } }));
        let end = json!({ "method": "turn/completed", "params": { "threadId": "T", "turn": { "status": "failed", "error": null } } });
        assert_eq!(receive(&mut codex, end).events, [Event::Failed { message: "Offline".into() }]);
    }

    #[test]
    fn an_answer_goes_on_with_the_same_reply() {
        let asked = |codex: &mut Codex| {
            let item = json!({ "type": "agentMessage", "id": "q", "text": "Tea?", "questions": [{ "title": "Tea?", "options": ["Yes", "No"] }] });
            let notice = |method: &str, params: Value| json!({ "method": method, "params": params });
            let delta = json!({ "threadId": "T", "itemId": "q", "delta": "Tea?" });
            for (method, params) in [
                ("item/started", json!({ "threadId": "T", "item": item })),
                ("item/agentMessage/delta", delta),
                ("item/completed", json!({ "threadId": "T", "item": item })),
            ] {
                assert!(receive(codex, notice(method, params)).events.is_empty(), "the question has a place of its own");
            }
            receive(codex, notice("turn/completed", json!({ "threadId": "T", "turn": { "status": "completed" } }))).events
        };
        let mut codex = running();
        let events = asked(&mut codex);
        let [Event::Approval(approval)] = &events[..] else { panic!("asks: {events:?}") };
        assert_eq!(approval.questions[0].options[1].name, "No");
        let mut out = Output::default();
        codex.answer(&approval.id, Choice::Answers(HashMap::from([("Tea?".into(), vec!["No".into()])])), &mut out);
        assert_eq!(out.messages[0]["method"], "turn/start");
        assert_eq!(out.messages[0]["params"]["input"][0]["text"], "Tea?\nNo");
        assert!(matches!(&out.events[1], Event::ToolEnd { output: Some(shown), .. } if shown.output == "Tea?\nNo"));

        let mut codex = running();
        asked(&mut codex);
        let mut out = Output::default();
        codex.answer(ASKED, Choice::Deny, &mut out);
        assert_eq!(out.events, [Event::Done]);
    }

    #[test]
    fn unknown_requests_are_refused() {
        let sent = receive(&mut running(), json!({ "id": 9, "method": "item/tool/call", "params": {} })).messages;
        assert!(sent[0]["error"].is_object());
    }

    #[test]
    fn shows_commands_without_the_shell() {
        assert_eq!(unwrap_shell("/bin/zsh -lc 'ls -a | wc'"), "ls -a | wc");
        assert_eq!(unwrap_shell("/bin/zsh -lc ls"), "ls");
        let odd = r#"/bin/zsh -lc "rm '$HOME'""#;
        assert_eq!(unwrap_shell(odd), odd);
    }

    #[test]
    fn shows_the_work_of_a_subagent() {
        let mut codex = running();
        let activity = |kind: &str| {
            json!({ "method": "item/completed", "params": { "threadId": "T", "item": {
                "type": "subAgentActivity", "id": "a", "kind": kind,
                "agentThreadId": "C", "agentPath": "/root/alpha" } } })
        };
        let started = Event::SubagentStart { id: "C".into(), agent: "Codex".into(), task: "alpha".into(), provider: None };
        assert_eq!(receive(&mut codex, activity("started")).events, [started]);

        let delta = json!({ "method": "item/agentMessage/delta",
            "params": { "threadId": "C", "itemId": "m", "delta": "Looking" } });
        let work = |event| Event::SubagentWork { id: "C".into(), work: Box::new(event) };
        assert_eq!(receive(&mut codex, delta).events, [work(Event::Text { text: "Looking".into() })]);

        let tool = json!({ "method": "item/started", "params": { "threadId": "C", "item": {
            "type": "commandExecution", "id": "cmd", "command": "ls", "commandActions": [] } } });
        let start = Event::ToolStart { id: "cmd".into(), kind: ToolKind::Run, target: "ls".into() };
        assert_eq!(receive(&mut codex, tool).events, [work(start)]);

        let done = json!({ "method": "item/completed", "params": { "threadId": "C", "item": {
            "type": "commandExecution", "id": "cmd", "command": "ls", "aggregatedOutput": "a.rs", "status": "completed" } } });
        let end = Event::ToolEnd { id: "cmd".into(), failed: false, output: Preview::plain("a.rs") };
        assert_eq!(receive(&mut codex, done).events, [work(end)]);

        let completed = json!({ "method": "item/completed", "params": { "threadId": "T", "item": {
            "type": "subAgentActivity", "id": "b", "kind": "completed",
            "agentThreadId": "C", "agentPath": "/root/alpha" } } });
        assert_eq!(receive(&mut codex, completed).events, [Event::SubagentEnd { id: "C".into(), failed: false }]);

        let root = json!({ "method": "item/completed", "params": { "threadId": "T", "item": {
            "type": "subAgentActivity", "id": "r", "kind": "interacted",
            "agentThreadId": "T", "agentPath": "/root" } } });
        assert!(receive(&mut codex, root).events.is_empty(), "the root thread is not a subagent");
    }

    #[test]
    fn a_subagent_outlives_the_turn_and_wakes_the_agent() {
        let of = |method: &str, thread: &str, turn: Value| {
            json!({ "method": method, "params": { "threadId": thread, "turn": turn } })
        };
        let launched = || {
            let mut codex = running();
            receive(&mut codex, json!({ "method": "item/completed", "params": { "threadId": "T", "item": {
                "type": "subAgentActivity", "id": "a", "kind": "started", "agentThreadId": "C", "agentPath": "/root/alpha" } } }));
            receive(&mut codex, of("turn/started", "C", json!({ "id": "V" })));
            let end = of("turn/completed", "T", json!({ "status": "completed" }));
            assert_eq!(receive(&mut codex, end).events, [Event::Resting], "the subagent still works");
            codex
        };
        let mut codex = launched();
        let out = receive(&mut codex, of("turn/completed", "C", json!({ "status": "completed" })));
        assert_eq!(out.events, [Event::SubagentEnd { id: "C".into(), failed: false }]);
        assert_eq!(out.messages[0]["method"], "turn/start");
        assert_eq!(out.messages[0]["params"]["input"][0]["text"], SUBAGENTS_ENDED);
        let late = json!({ "method": "thread/tokenUsage/updated", "params": { "threadId": "C" } });
        assert!(receive(&mut codex, late).events.is_empty(), "it does not come back without a turn");
        let end = of("turn/completed", "T", json!({ "status": "completed" }));
        assert_eq!(receive(&mut codex, end).events, [Event::Done]);

        let mut codex = launched();
        let mut out = Output::default();
        codex.stop(&mut out);
        assert!(out.messages.is_empty(), "the subagent goes on");
        assert_eq!(out.events, [Event::Done]);
        let says = json!({ "method": "item/agentMessage/delta", "params": { "threadId": "C", "itemId": "i", "delta": "Hi" } });
        assert_eq!(receive(&mut codex, says.clone()).events.len(), 1, "also between two replies");
        let ask = json!({ "id": 7, "method": "item/commandExecution/requestApproval", "params": { "threadId": "C", "command": "ls" } });
        let events = receive(&mut codex, ask).events;
        assert!(matches!(&events[..], [Event::Approval(approval)] if approval.agent.is_some()), "{events:?}");
        codex.prompt(Prompt::default(), &mut Output::default());
        let end = of("turn/completed", "T", json!({ "status": "completed" }));
        assert_eq!(receive(&mut codex, end).events, [Event::Done], "the next reply does not wait for it");

        let mut out = Output::default();
        assert!(codex.stop_subagent("C", &mut out) && !codex.stop_subagent("C", &mut out));
        assert_eq!(out.messages[0]["params"], json!({ "threadId": "C", "turnId": "V" }));
        assert_eq!(out.events, [Event::SubagentEnd { id: "C".into(), failed: true }]);
        assert!(receive(&mut codex, says).events.is_empty());
        assert!(!codex.is_running, "a stop by the user wakes nobody");

        let mut codex = launched();
        codex.stop(&mut Output::default());
        let completed = |thread: &str| of("turn/completed", thread, json!({ "status": "completed" }));
        let out = receive(&mut codex, completed("C"));
        assert_eq!(out.events, [Event::SubagentEnd { id: "C".into(), failed: false }, Event::Woke]);
        assert_eq!(out.messages[0]["params"]["input"][0]["text"], SUBAGENTS_ENDED);
        // The user writes at the same moment.
        receive(&mut codex, of("turn/started", "T", json!({ "id": "W" })));
        let mut out = Output::default();
        codex.prompt(Prompt { text: "Hi".into(), ..Prompt::default() }, &mut out);
        assert_eq!((&out.messages[..].len(), &out.messages[0]["method"]), (&1, &json!("turn/interrupt")));
        let out = receive(&mut codex, of("turn/completed", "T", json!({ "status": "interrupted" })));
        assert_eq!(out.events, [Event::Done]);
        assert_eq!(out.messages[0]["params"]["input"][0]["text"], "Hi");
        assert_eq!(receive(&mut codex, completed("T")).events, [Event::Done]);
    }

    #[test]
    fn subagents_of_a_review_wake_the_agent_with_its_settings() {
        let mut codex = running();
        let end = |thread: &str| json!({ "method": "turn/completed", "params": { "threadId": thread, "turn": { "status": "completed" } } });
        receive(&mut codex, end("T"));
        let review = Prompt { command: Some(REVIEW.into()), mode: Some(FULL_ACCESS.into()), ..Prompt::default() };
        codex.prompt(review, &mut Output::default());
        receive(&mut codex, json!({ "method": "item/completed", "params": { "threadId": "T", "item": {
            "type": "subAgentActivity", "id": "a", "kind": "started", "agentThreadId": "C", "agentPath": "/root/alpha" } } }));
        receive(&mut codex, end("T"));
        let wake = receive(&mut codex, end("C")).messages;
        assert_eq!(wake[0]["params"]["input"][0]["text"], SUBAGENTS_ENDED);
        assert_eq!(wake[0]["params"]["approvalPolicy"], rules(Some(FULL_ACCESS)).0);
    }

    #[test]
    fn a_spawned_subagent_gets_its_prompt() {
        let mut codex = running();
        let spawn = json!({ "method": "item/started", "params": { "threadId": "T", "item": {
            "type": "collabAgentToolCall", "id": "call", "tool": "spawnAgent",
            "receiverThreadIds": ["C"], "prompt": "Map it", "agentsStates": {} } } });
        let started = Event::SubagentStart { id: "C".into(), agent: "Codex".into(), task: "Map it".into(), provider: None };
        assert_eq!(receive(&mut codex, spawn).events, [started]);

        let done = json!({ "method": "item/completed", "params": { "threadId": "T", "item": {
            "type": "collabAgentToolCall", "id": "call", "tool": "wait",
            "receiverThreadIds": ["C"], "agentsStates": { "C": { "status": "completed" } } } } });
        assert_eq!(receive(&mut codex, done).events, [Event::SubagentEnd { id: "C".into(), failed: false }]);
    }
}
