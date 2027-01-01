//! Claude Code, run as the user installed it and with the user's own login.

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::Command as Program,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    past,
    bridge::{self, Bridge},
    credit::Credit,
    driver::{Driver, Login},
    history, iso_time,
    preview::{changes, short_path},
    process,
    tasks::{Status, Told},
    protocol::{
        Approval, Asked, Choice, Command, Earlier, Event, LimitWindow, Limits, Listing, Mode, Model, Offer, Output, PlanStep, Preview, Prompt, Protocol, Skill,
        StepStatus, ToolKind, list, text,
    },
    team,
};

const ARGS: [&str; 9] = [
    "--print",
    "--verbose",
    "--input-format=stream-json",
    "--output-format=stream-json",
    "--include-partial-messages",
    "--permission-prompt-tool=stdio",
    "--permission-mode=default",
    // Only lets the user choose that mode later. It does not turn it on.
    "--allow-dangerously-skip-permissions",
    // These need a dialog of their own. Without them Claude tells its plan in its reply.
    "--disallowedTools=EnterPlanMode,ExitPlanMode",
];

/// Longer than the app takes to answer.
const PATIENCE: Duration = Duration::from_secs(team::LONG_TOOL_TIME.as_secs() + 60);

pub fn driver() -> Driver {
    Driver {
        id: "claude".to_owned(),
        name: "Claude".to_owned(),
        program: "claude".to_owned(),
        args: ARGS.map(str::to_owned).into(),
        // Without it, Claude has no tools for a to-do list here.
        environment: vec![("CLAUDE_CODE_ENABLE_TODO_TOOLS".to_owned(), "1".to_owned())],
        // Set when the app itself was started from Claude Code. A new Claude would
        // take them as its own and act as part of that session.
        hidden_environment: vec![
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_CODE_CHILD_SESSION",
            "CLAUDE_CODE_SESSION_ATTENDED",
            "CLAUDE_CODE_MESSAGING_SOCKET",
            "CLAUDE_CODE_MESSAGING_TOKEN",
            "CLAUDE_CODE_EXECPATH",
            "CLAUDE_EFFORT",
            "CLAUDE_PID",
        ],
        login: Some(Login { check: &["auth", "status"], command: "claude auth login".to_owned() }),
        install_url: Some("https://code.claude.com/docs/en/setup".to_owned()),
        install_command: Some("curl -fsSL https://claude.ai/install.sh | bash"),
        credit: Credit::ClaudeSettings,
        tool_time: team::LONG_TOOL_TIME,
        protocol: |driver, root| {
            Box::new(Claude { folder: past::claude_folder(driver, root).ok(), ..Claude::new(root) })
        },
        listing: |driver, root| {
            let modes = Mode::list(&MODES, "bypassPermissions");
            Ok(Listing::Ready { models: models(driver, root)?, modes })
        },
        offer,
        limits: Some(limits),
        history: Some(history::claude),
        past: past::of_claude,
        recall: past::recall_claude,
        task_logs: None,
        one_shot: Some(|command| {
            command.args(["-p", "--output-format", "text", "--model", "haiku", "--tools", "", "--strict-mcp-config"]);
            command.args(["--disable-slash-commands", "--no-session-persistence"]);
            command.args(["--settings", r#"{"disableAllHooks":true}"#]);
        }),
    }
}

/// The tool that asks the user something.
const ASK: &str = "AskUserQuestion";
const DEFAULT_MODE: &str = "default";
/// Those of `claude --permission-mode`.
const MODES: [(&str, &str, &str); 6] = [
    (DEFAULT_MODE, "Manual", "Asks before it edits files or runs commands"),
    ("acceptEdits", "Accept edits", "Edits files without asking, and asks for most commands"),
    ("plan", "Plan", "Looks and plans, and changes nothing"),
    ("auto", "Auto", "A safety check decides for you, and blocks what is risky"),
    ("dontAsk", "Don’t ask", "Refuses what is not allowed already, instead of asking"),
    ("bypassPermissions", "Bypass permissions", "Does everything without asking"),
];
/// The app has its own control for these, and would not notice a change.
const OWN_CONTROLS: [&str; 6] = ["clear", "model", "effort", "color", "focus", "rename"];
const DEFAULT_MODEL: &str = "default";
const INITIALIZE: &str = "initialize";
const SERVERS_TIME: Duration = Duration::from_millis(1500);
const INTERRUPT: &str = "interrupt";
const LIMITS: &str = "limits";
const STOP_TASK: &str = "stop-task";
const TO_BACKGROUND: &str = "to-background";
/// Followed by the id of the message.
const TAKE_BACK: &str = "take-back ";

fn control(id: &str, request: Value) -> Value {
    json!({ "type": "control_request", "request_id": id, "request": request })
}

/// Its answer tells whether Claude had not read it yet.
fn cancel_message(id: &str) -> Value {
    control(&format!("{TAKE_BACK}{id}"), json!({ "subtype": "cancel_async_message", "message_uuid": id }))
}

fn respond(id: &str, answer: Value) -> Value {
    let response = json!({ "subtype": "success", "request_id": id, "response": answer });
    json!({ "type": "control_response", "response": response })
}

fn initialize() -> Value {
    // Without a way to stop each task, a stop of the reply would end all of them.
    control(INITIALIZE, json!({ "subtype": "initialize", "perTaskStopAffordance": true }))
}

fn models(driver: &Driver, root: &Path) -> Result<Vec<Model>, String> {
    let models = ask(driver, root, "/response/response/models")?;
    Ok(models
        .iter()
        .map(|model| Model {
            id: text(model, "/value").to_owned(),
            name: text(model, "/displayName").to_owned(),
            detail: None,
            is_default: text(model, "/value") == DEFAULT_MODEL,
            efforts: list(model, "/supportedEffortLevels")
                .iter()
                .filter_map(|effort| effort.as_str().map(str::to_owned))
                .collect(),
            default_effort: None,
        })
        .collect())
}

/// Claude lists its skills between its own commands, such as `/compact`. Both
/// start with a slash, so a skill is also a command.
fn offer(driver: &Driver, root: &Path) -> Result<Offer, String> {
    // The prompts of the MCP servers come in a second list, once the servers run.
    let commands = process::ask_for_latest(&mut driver.command(root)?, vec![initialize()], SERVERS_TIME, |message| {
        let is_changed = message["subtype"] == "commands_changed";
        let path = if is_changed { "/commands" } else { "/response/response/commands" };
        message.pointer(path)?.as_array().cloned()
    })?;
    Ok(offered(&commands))
}

fn offered(commands: &[Value]) -> Offer {
    let mut offer = Offer::default();
    for command in commands {
        let id = text(command, "/name").to_owned();
        let description = text(command, "/description");
        let description = description.strip_suffix(text(command, "/descriptionEnding")).unwrap_or(description);
        // Claude lists some that are gone, or that only its own apps can use.
        let is_usable = !id.starts_with("__")
            && id != "workflow-launch-exec"
            && !description.starts_with("(removed)")
            && !description.starts_with("Renamed to");
        if !is_usable || OWN_CONTROLS.contains(&id.as_str()) {
            continue;
        }
        if command["builtin"] != true {
            offer.skills.push(Skill { id: id.clone(), description: description.to_owned() });
        }
        offer.commands.push(Command { id, description: description.to_owned() });
    }
    offer
}

/// Claude answers this without a prompt, so it costs nothing.
fn limits(driver: &Driver, root: &Path) -> Result<Limits, String> {
    let question = control(LIMITS, json!({ "subtype": "get_usage", "skipBehaviors": true }));
    let answer = process::ask(&mut driver.command(root)?, vec![initialize(), question], |message| {
        let response = &message["response"];
        (text(response, "/request_id") == LIMITS).then(|| response.clone())
    })?;
    if text(&answer, "/subtype") != "success" {
        return Err(text(&answer, "/error").to_owned());
    }
    Ok(read_limits(&answer["response"]))
}

fn read_limits(usage: &Value) -> Limits {
    let plan = text(usage, "/subscription_type");
    let windows = list(usage, "/rate_limits/limits")
        .iter()
        .filter_map(|limit| {
            let used = limit["percent"].as_f64()?;
            let model = text(limit, "/scope/model/display_name");
            let (id, name) = match text(limit, "/kind") {
                "session" => ("five_hour".to_owned(), "5 hours".to_owned()),
                "weekly_all" => ("seven_day".to_owned(), "7 days".to_owned()),
                // A weekly limit of one model.
                _ if !model.is_empty() => (format!("seven_day_{}", model.to_lowercase()), format!("7 days, {model}")),
                _ => return None,
            };
            let resets_at = iso_time::millis(text(limit, "/resets_at"));
            Some(LimitWindow { id, name, used, resets_at, is_reached: used >= 100.0 })
        })
        .collect();
    Limits { plan: (!plan.is_empty()).then(|| plan.to_owned()), windows }
}

/// Claude tells about a limit when it changes, one at a time.
fn changed_limit(info: &Value) -> Option<LimitWindow> {
    let id = text(info, "/rateLimitType");
    let name = match id {
        "five_hour" => "5 hours",
        "seven_day" => "7 days",
        "seven_day_opus" => "7 days, Opus",
        "seven_day_sonnet" => "7 days, Sonnet",
        _ => return None,
    };
    let is_rejected = text(info, "/status") == "rejected";
    // Far from the limit, it does not say how much is used.
    let used = if is_rejected { 100.0 } else { info["utilization"].as_f64()? * 100.0 };
    let resets_at = info["resetsAt"].as_i64().map(|seconds| seconds * 1000);
    let is_reached = is_rejected && info["isUsingOverage"] != true;
    Some(LimitWindow { id: id.to_owned(), name: name.to_owned(), used, resets_at, is_reached })
}

/// One answer of the model has read everything before it and wrote its own text.
fn context_of(usage: &Value) -> Option<u64> {
    // Several calls can be behind one message. The last one has read the most.
    let usage = list(usage, "/iterations").iter().rfind(|call| text(call, "/type") == "message").unwrap_or(usage);
    let count = |name: &str| usage[name].as_u64().unwrap_or(0);
    let read = count("input_tokens") + count("cache_creation_input_tokens") + count("cache_read_input_tokens");
    (read > 0).then(|| read + count("output_tokens"))
}

/// One list from what Claude tells about itself when it starts.
fn ask(driver: &Driver, root: &Path, pointer: &str) -> Result<Vec<Value>, String> {
    process::ask(&mut driver.command(root)?, vec![initialize()], |message| {
        message.pointer(pointer)?.as_array().cloned()
    })
}

/// The to-do list of the main agent. Claude tells only what changed, unless it still uses `TodoWrite`.
#[derive(Default)]
struct TodoList {
    /// By the id of the task.
    steps: Vec<(String, PlanStep)>,
    /// The calls without a result yet, with their input.
    calls: HashMap<String, Value>,
}

impl TodoList {
    /// `None` for a tool that has nothing to do with the list.
    fn call(&mut self, block: &Value) -> Option<Vec<Event>> {
        match text(block, "/name") {
            "TodoWrite" => {
                self.calls.insert(text(block, "/id").to_owned(), Value::Null);
                Some(vec![Event::plan(list(block, "/input/todos"), "content")])
            }
            "TaskCreate" | "TaskUpdate" | "TaskList" | "TaskGet" => {
                self.calls.insert(text(block, "/id").to_owned(), block["input"].clone());
                Some(Vec::new())
            }
            _ => None,
        }
    }

    /// `told` is the result as data, next to its words. `None` when it is of another tool.
    fn result(&mut self, id: &str, told: &Value) -> Option<Vec<Event>> {
        let input = self.calls.remove(id)?;
        let before = self.steps.clone();
        if told["task"].is_object() {
            // A new one has no status, and that of `TaskGet` is known.
            self.set(text(told, "/task/id"), told["task"]["subject"].as_str(), told["task"]["status"].as_str());
        } else if told["success"] == true {
            self.set(text(&input, "/taskId"), input["subject"].as_str(), input["status"].as_str());
        }
        for task in list(told, "/tasks") {
            // Those of an earlier list are done, and not of interest any more.
            if self.knows(text(task, "/id")) || text(task, "/status") != "completed" {
                self.set(text(task, "/id"), task["subject"].as_str(), task["status"].as_str());
            }
        }
        let has_changed = self.steps != before;
        let steps = self.steps.iter().map(|(_, step)| step.clone()).collect();
        Some(has_changed.then_some(Event::Plan { steps }).into_iter().collect())
    }

    fn knows(&self, id: &str) -> bool {
        self.steps.iter().any(|(known, _)| known == id)
    }

    fn set(&mut self, id: &str, subject: Option<&str>, status: Option<&str>) {
        let status = status.map(StepStatus::read);
        if status == Some(None) {
            self.steps.retain(|(known, _)| known != id);
        } else if let Some((_, step)) = self.steps.iter_mut().find(|(known, _)| known == id) {
            step.text = subject.unwrap_or(&step.text).to_owned();
            step.status = status.flatten().unwrap_or(step.status);
        } else if let Some(subject) = subject {
            let status = status.flatten().unwrap_or(StepStatus::Pending);
            self.steps.push((id.to_owned(), PlanStep { text: subject.to_owned(), status }));
        }
    }

    /// The next message begins a new list when this one is done.
    fn begin(&mut self) {
        self.calls.clear();
        if self.steps.iter().all(|(_, step)| step.status == StepStatus::Done) {
            self.steps.clear();
        }
    }
}

/// A tool that runs now.
enum Tool {
    Step(Option<Preview>),
    /// With its name.
    Subagent(String),
    /// Words for a subagent, with what they are about. One that was done goes on with them.
    Message(String),
}

/// How a subagent works, next to its main agent.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// Claude waits for it.
    Foreground,
    /// Claude goes on, and is woken by its end. The reply stays open for it.
    Background,
    /// The reply that started it is over.
    Left,
}

/// How long Claude may take to go on after the last of its subagents ended.
const WAKE_TIME: Duration = Duration::from_secs(5);

/// What Claude asked permission for.
struct Question {
    input: Value,
    suggestions: Vec<Value>,
    is_of_subagent: bool,
}

struct Claude {
    root: PathBuf,
    model: Option<String>,
    effort: Option<String>,
    /// `None` when it is not known.
    mode: Option<String>,
    /// A prompt that waits for the changes below.
    waiting: Option<Value>,
    /// The changes of the model, the effort or the mode that are not confirmed yet.
    changes: Vec<String>,
    last_change: u32,
    is_running: bool,
    is_stopping: bool,
    /// A prompt of the user has no result yet.
    is_prompted: bool,
    /// The ids of messages for the running reply that Claude did not read yet.
    steers: Vec<String>,
    /// The turn is over, and only goes on for those messages.
    is_late: bool,
    /// Claude began this reply by itself, and the chat knows it.
    has_woken: bool,
    /// How the turn ended, while subagents still work in the background. They wake Claude.
    outcome: Option<Event>,
    /// Commands that Claude still waits for, with their tool and their words, by the id of the task.
    commands: HashMap<String, (String, String)>,
    /// The subagents that work: the id of the task, by the id of the tool.
    subagents: HashMap<String, (String, Place)>,
    /// The model that answers, and how many tokens it has in mind.
    answering: String,
    context: u64,
    /// How many tokens each model can hold. Only known after a reply.
    sizes: HashMap<String, u64>,
    /// The message that arrives piece by piece. It also arrives once more, whole.
    streamed: String,
    has_text: bool,
    /// It makes room in its memory now.
    is_summarizing: bool,
    tools: HashMap<String, Tool>,
    todos: TodoList,
    /// The tools of subagents, with the subagent and what an edit changes.
    inner_tools: HashMap<String, (String, Option<Preview>)>,
    questions: HashMap<String, Question>,
    /// Subagents that already sent their report with `SubagentHandback`.
    reports: HashSet<String>,
    /// Where Claude keeps the chats of this project.
    folder: Option<PathBuf>,
    /// The file of each subagent whose model and effort are not known yet.
    logs: HashMap<String, PathBuf>,
}

impl Claude {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            model: None,
            effort: None,
            mode: Some(DEFAULT_MODE.to_owned()),
            waiting: None,
            changes: Vec::new(),
            last_change: 0,
            is_running: false,
            is_stopping: false,
            is_prompted: false,
            steers: Vec::new(),
            is_late: false,
            has_woken: false,
            outcome: None,
            commands: HashMap::new(),
            subagents: HashMap::new(),
            answering: String::new(),
            context: 0,
            sizes: HashMap::new(),
            streamed: String::new(),
            has_text: false,
            is_summarizing: false,
            tools: HashMap::new(),
            todos: TodoList::default(),
            inner_tools: HashMap::new(),
            questions: HashMap::new(),
            reports: HashSet::new(),
            folder: None,
            logs: HashMap::new(),
        }
    }

    fn finish(&mut self, event: Event, out: &mut Output) {
        self.is_late = false;
        self.is_running = false;
        self.is_prompted = false;
        self.has_woken = false;
        self.outcome = None;
        // Those in the background go on, also after a stop. The others end with the turn.
        self.subagents.retain(|_, (_, place)| *place != Place::Foreground);
        self.subagents.values_mut().for_each(|(_, place)| *place = Place::Left);
        let left = &self.subagents;
        for (id, tool) in &self.tools {
            if matches!(tool, Tool::Subagent(_)) && !left.contains_key(id) {
                out.emit(Event::SubagentEnd { id: id.clone(), failed: true });
            }
        }
        self.tools.retain(|id, _| left.contains_key(id));
        self.inner_tools.retain(|_, (subagent, _)| left.contains_key(subagent));
        self.reports.retain(|id| left.contains_key(id));
        self.logs.retain(|id, _| left.contains_key(id));
        self.questions.retain(|id, question| {
            let is_open = question.is_of_subagent && !left.is_empty();
            if !is_open {
                out.emit(Event::ApprovalEnd { id: id.clone() });
            }
            is_open
        });
        out.emit(event);
    }

    /// The reply waits for these.
    fn has_background(&self) -> bool {
        self.subagents.values().any(|(_, place)| *place == Place::Background)
    }

    fn streamed_event(&mut self, event: &Value, out: &mut Output) {
        match (text(event, "/type"), text(event, "/delta/type")) {
            ("message_start", _) => {
                self.streamed = text(event, "/message/id").to_owned();
                self.answering = text(event, "/message/model").to_owned();
                self.tell_context(context_of(&event["message"]["usage"]), out);
            }
            ("message_delta", _) => self.tell_context(context_of(&event["usage"]), out),
            ("content_block_start", _) if text(event, "/content_block/type") == "text" => {
                self.start_text(out);
            }
            ("content_block_delta", "text_delta") => {
                out.emit(Event::Text { text: text(event, "/delta/text").to_owned() });
            }
            ("content_block_delta", "thinking_delta") => {
                out.emit(Event::Thinking { text: text(event, "/delta/thinking").to_owned() });
            }
            _ => {}
        }
    }

    fn tell_context(&mut self, used: Option<u64>, out: &mut Output) {
        let Some(used) = used else { return };
        self.context = used;
        out.emit(Event::Context { used, size: self.sizes.get(&self.answering).copied() });
    }

    /// The end of a reply tells how much each of its models can hold.
    fn learn_sizes(&mut self, result: &Value, out: &mut Output) {
        for (model, usage) in result["modelUsage"].as_object().into_iter().flatten() {
            if let Some(size) = usage["contextWindow"].as_u64() {
                // Its name can end in the size, such as `[1m]`.
                let name = model.split('[').next().unwrap_or(model);
                self.sizes.insert(name.to_owned(), size);
            }
        }
        if self.context > 0 {
            self.tell_context(Some(self.context), out);
        }
    }

    /// Keeps two texts in a row from becoming one paragraph.
    fn start_text(&mut self, out: &mut Output) {
        if self.has_text {
            out.emit(Event::Text { text: "\n\n".to_owned() });
        }
        self.has_text = true;
    }

    fn whole_message(&mut self, message: &Value, out: &mut Output) {
        let was_streamed = text(message, "/message/id") == self.streamed;
        // The result reports the problem again, with more detail.
        let is_problem = message.get("error").is_some_and(|error| !error.is_null());
        for block in list(message, "/message/content") {
            match text(block, "/type") {
                "tool_use" => self.start_tool(block, out),
                "text" if !was_streamed && !is_problem => {
                    self.start_text(out);
                    out.emit(Event::Text { text: text(block, "/text").to_owned() });
                }
                _ => {}
            }
        }
    }

    fn start_tool(&mut self, block: &Value, out: &mut Output) {
        let (id, name) = (text(block, "/id").to_owned(), text(block, "/name"));
        let input = &block["input"];
        if let Some(events) = self.todos.call(block) {
            out.events.extend(events);
            return;
        }
        if matches!(name, "Agent" | "Task") {
            let kind = text(input, "/subagent_type");
            let agent = if kind.is_empty() { "Claude" } else { kind }.to_owned();
            out.emit(Event::SubagentStart {
                id: id.clone(),
                agent: agent.clone(),
                task: text(input, "/description").to_owned(),
                provider: None,
            });
            let chosen = |name: &str| input[name].as_str().map(str::to_owned);
            let (model, effort) = (chosen("model"), chosen("effort"));
            if model.is_some() || effort.is_some() {
                out.emit(Event::SubagentSetup { id: id.clone(), model, effort });
            }
            self.tools.insert(id, Tool::Subagent(agent));
            return;
        }
        let (kind, target) = describe(&self.root, name, input);
        out.emit(Event::ToolStart { id: id.clone(), kind, target });
        let tool = if name == "SendMessage" {
            Tool::Message(text(input, "/summary").to_owned())
        } else {
            Tool::Step(preview(name, input))
        };
        self.tools.insert(id, tool);
    }

    /// A turn is over. The reply is not, as long as something of it goes on.
    fn end_turn(&mut self, result: &Value, out: &mut Output) {
        let is_told = text(result, "/origin/kind") == TASK_ENDED;
        let is_of_task = is_told && list(result, "/user_message_uuids").is_empty();
        if is_of_task && self.is_prompted {
            // The message of the user comes next, in a turn of its own.
            if std::mem::take(&mut self.has_woken) {
                out.emit(Event::Done);
            }
            return;
        }
        if is_of_task && result["num_turns"] == 0 && !self.is_stopping {
            // Only says that a task ended. The turn about it follows.
            self.outcome = Some(Event::Done);
            return;
        }
        let event = if self.is_stopping { Event::Done } else { outcome(result) };
        if event != Event::Done {
            self.take_all_back(out);
        } else if !self.steers.is_empty() {
            // It came too late for this turn, and begins the next one.
            self.is_late = true;
            return;
        }
        self.end_reply(event, out);
    }

    fn end_reply(&mut self, event: Event, out: &mut Output) {
        self.is_prompted = false;
        if event == Event::Done && !self.is_stopping && self.has_background() {
            self.outcome = Some(event);
            out.emit(Event::Resting);
        } else {
            self.finish(event, out);
        }
    }

    /// What Claude did not read yet would begin a turn that nobody expects.
    fn take_all_back(&mut self, out: &mut Output) {
        for id in self.steers.drain(..) {
            out.send(cancel_message(&id));
        }
    }

    /// The answer to a `take_back`. False when it is about something else.
    fn taken_back(&mut self, response: &Value, out: &mut Output) -> bool {
        let Some(id) = text(response, "/request_id").strip_prefix(TAKE_BACK) else { return false };
        if response["response"]["cancelled"] != true {
            return true;
        }
        let Some(index) = self.steers.iter().position(|steer| steer == id) else { return true };
        self.steers.remove(index);
        out.emit(Event::TakenBack);
        if self.steers.is_empty() && std::mem::take(&mut self.is_late) {
            self.end_reply(Event::Done, out);
        }
        true
    }

    /// Claude waits for these. In the background they go on, and it is free for something else.
    fn free_from_subagents(&self, out: &mut Output) {
        for (tool, (_, place)) in &self.subagents {
            if *place == Place::Foreground {
                out.send(control(TO_BACKGROUND, json!({ "subtype": "background_tasks", "tool_use_id": tool })));
            }
        }
    }

    /// Each turn begins with this.
    fn begin_turn(&mut self, out: &mut Output) {
        self.outcome = None;
        self.is_late = false;
        if !self.is_running {
            self.is_running = true;
            self.is_stopping = false;
            self.is_summarizing = false;
            self.has_woken = true;
            self.has_text = false;
            out.emit(Event::Woke);
        } else if self.is_stopping {
            out.send(control(INTERRUPT, json!({ "subtype": "interrupt" })));
        }
    }

    /// Something runs in the background: a command, or a subagent.
    fn task_message(&mut self, message: &Value, out: &mut Output) {
        let (task, tool) = (text(message, "/task_id").to_owned(), text(message, "/tool_use_id").to_owned());
        if text(message, "/subtype") == "task_started" {
            self.go_on(&tool, message, out);
        }
        let is_known = matches!(self.tools.get(&tool), Some(Tool::Subagent(_)));
        let is_subagent = text(message, "/task_type") == "local_agent" || is_known;
        match text(message, "/subtype") {
            "task_started" if message["ambient"] == true || message["skip_transcript"] == true => {}
            "task_started" if is_subagent => {
                if is_known {
                    let place = if message["is_backgrounded"] == true { Place::Background } else { Place::Foreground };
                    self.subagents.insert(tool.clone(), (task.clone(), place));
                }
                let session = text(message, "/session_id");
                if let Some(folder) = &self.folder
                    && past::check_id(session).is_ok()
                    && past::check_id(&task).is_ok()
                {
                    let log = folder.join(session).join("subagents").join(format!("agent-{task}.jsonl"));
                    self.logs.insert(tool, log);
                }
            }
            "task_started" => {
                let title = text(message, "/description").to_owned();
                if message["is_backgrounded"] == false {
                    self.commands.insert(task, (tool, title));
                } else {
                    out.told.push(Told::Detached { tool, task, title });
                }
            }
            // The user, a stop or a time limit sent it to the background.
            "task_updated" if message["patch"]["is_backgrounded"] == true => {
                if let Some((_, place)) = self.subagents.values_mut().find(|(id, _)| *id == task) {
                    *place = Place::Background;
                }
                if let Some((tool, title)) = self.commands.remove(&task) {
                    out.told.push(Told::Detached { tool, task, title });
                }
            }
            "task_notification" => {
                self.commands.remove(&task);
                // Claude tells the end of one that it waits for as that of the tool.
                if self.subagents.get(&tool).is_some_and(|(_, place)| *place != Place::Foreground) {
                    self.subagents.remove(&tool);
                    self.tools.remove(&tool);
                    self.reports.remove(&tool);
                    self.tell_setup(&tool, out);
                    self.logs.remove(&tool);
                    out.emit(Event::SubagentEnd { id: tool, failed: text(message, "/status") != "completed" });
                    return;
                }
                let status = match text(message, "/status") {
                    "failed" => Status::Failed,
                    "stopped" => Status::Stopped,
                    _ => Status::Ended,
                };
                let output = Some(text(message, "/output_file")).filter(|path| !path.is_empty()).map(PathBuf::from);
                out.told.push(Told::Ended { task, status, output });
            }
            _ => {}
        }
    }

    /// A message made a subagent work again. That work gets a row of its own, in place of the message.
    fn go_on(&mut self, tool: &str, message: &Value, out: &mut Output) {
        let Some(Tool::Message(about)) = self.tools.get(tool) else { return };
        let task = if about.is_empty() { text(message, "/description") } else { about }.to_owned();
        let agent = Some(text(message, "/subagent_type")).filter(|kind| !kind.is_empty()).unwrap_or("Claude").to_owned();
        self.tools.insert(tool.to_owned(), Tool::Subagent(agent.clone()));
        out.emit(Event::ToolEnd { id: tool.to_owned(), failed: false, output: None });
        out.emit(Event::SubagentStart { id: tool.to_owned(), agent, task, provider: None });
    }

    fn end_tool(&mut self, result: &Value, out: &mut Output) {
        let id = text(result, "/tool_use_id").to_owned();
        // Only says that the subagent began. It tells the end by itself.
        if self.subagents.get(&id).is_some_and(|(_, place)| *place != Place::Foreground) {
            return;
        }
        self.subagents.remove(&id);
        let failed = result["is_error"].as_bool().unwrap_or(false);
        match self.tools.remove(&id) {
            Some(Tool::Subagent(_)) => {
                self.tell_setup(&id, out);
                self.logs.remove(&id);
                // What the subagent reports back is the end of its work. A report
                // sent with `SubagentHandback` already arrived as its own message.
                let report = result_text(result);
                if !self.reports.remove(&id) && !report.is_empty() {
                    let report = clean_report(&report);
                    if !report.is_empty() {
                        out.emit(Event::SubagentWork {
                            id: id.clone(),
                            work: Box::new(Event::Text { text: report }),
                        });
                    }
                }
                out.emit(Event::SubagentEnd { id, failed });
            }
            Some(tool) => {
                let Tool::Step(preview) = tool else {
                    return out.emit(Event::ToolEnd { id, failed, output: Preview::plain(&result_text(result)) });
                };
                let output = preview.filter(|_| !failed).or_else(|| Preview::plain(&result_text(result)));
                out.emit(Event::ToolEnd { id, failed, output });
            }
            None => {}
        }
    }

    /// Claude only tells what was asked for. What really works is in the file.
    fn tell_setup(&mut self, subagent: &str, out: &mut Output) {
        let Some(Ok(log)) = self.logs.get(subagent).map(File::open) else { return };
        let answers = BufReader::new(log).lines().map_while(Result::ok).filter(|line| line.contains(r#""assistant""#));
        let mut answers = answers.filter_map(|line| serde_json::from_str::<Value>(&line).ok());
        let Some(answer) = answers.find(|line| text(line, "/type") == "assistant") else { return };
        let known = |place: &str| Some(text(&answer, place).to_owned()).filter(|value| !value.is_empty());
        let (model, effort) = (known("/message/model"), known("/effort"));
        out.emit(Event::SubagentSetup { id: subagent.to_owned(), model, effort });
        self.logs.remove(subagent);
    }

    /// A message of a subagent, which is not part of the reply itself.
    fn inner(&mut self, subagent: &str, message: &Value, out: &mut Output) {
        if !matches!(self.tools.get(subagent), Some(Tool::Subagent(_))) {
            return; // A subagent of a subagent, or one that has ended.
        }
        self.tell_setup(subagent, out);
        let mut work = |event| out.emit(Event::SubagentWork { id: subagent.to_owned(), work: Box::new(event) });
        for block in list(message, "/message/content") {
            match (text(message, "/type"), text(block, "/type")) {
                ("assistant", "text") => {
                    let content = text(block, "/text");
                    // Claude says the report went out as its own message. The
                    // report itself is in the `SubagentHandback` call.
                    if !content.starts_with("This agent's report was delivered to you as a message from ") {
                        work(Event::Text { text: format!("{content}\n\n") });
                    }
                }
                ("assistant", "thinking") => work(Event::Thinking { text: text(block, "/thinking").to_owned() }),
                ("assistant", "tool_use") => {
                    let (id, name, input) = (text(block, "/id"), text(block, "/name"), &block["input"]);
                    if name == "SubagentHandback" {
                        let report = text(input, "/message");
                        if !report.is_empty() {
                            self.reports.insert(subagent.to_owned());
                            work(Event::Text { text: format!("{report}\n\n") });
                        }
                        continue;
                    }
                    let (kind, target) = describe(&self.root, name, input);
                    self.inner_tools.insert(id.to_owned(), (subagent.to_owned(), preview(name, input)));
                    work(Event::ToolStart { id: id.to_owned(), kind, target });
                }
                ("user", "tool_result") => {
                    let id = text(block, "/tool_use_id");
                    let Some((_, preview)) = self.inner_tools.remove(id) else { continue };
                    let failed = block["is_error"].as_bool().unwrap_or(false);
                    let output = preview.filter(|_| !failed).or_else(|| Preview::plain(&result_text(block)));
                    work(Event::ToolEnd { id: id.to_owned(), failed, output });
                }
                _ => {}
            }
        }
    }

    /// The name of the subagent that asks. One of a subagent of a subagent is not known.
    fn asker(&self, request: &Value) -> Option<String> {
        let task = request["agent_id"].as_str()?;
        let tool = self.subagents.iter().find(|(_, (known, _))| known == task).and_then(|(id, _)| self.tools.get(id));
        Some(if let Some(Tool::Subagent(name)) = tool { name.clone() } else { "Claude".to_owned() })
    }

    fn ask(&mut self, id: &str, request: &Value, out: &mut Output) {
        let agent = self.asker(request);
        let is_of_subagent = agent.is_some();
        let (name, input) = (text(request, "/tool_name"), &request["input"]);
        if name == ASK {
            let questions = list(input, "/questions").iter();
            // Claude finds an answer by the words of its question.
            let questions = questions.map(|question| Asked::new(text(question, "/question"), question)).collect();
            let (kind, target) = describe(&self.root, name, input);
            out.emit(Event::Approval(Approval {
                id: id.to_owned(),
                agent,
                kind,
                target,
                preview: None,
                always: None,
                options: Vec::new(),
                questions,
            }));
            self.questions.insert(id.to_owned(), Question { input: input.clone(), suggestions: Vec::new(), is_of_subagent });
            return;
        }
        let is_once_only = request["suppress_always_allow_rule"].as_bool().unwrap_or(false);
        let suggestions = if is_once_only { &[] } else { list(request, "/permission_suggestions") };
        let (kind, target) = describe(&self.root, name, input);
        out.emit(Event::Approval(Approval {
            id: id.to_owned(),
            agent,
            kind,
            target,
            preview: preview(name, input).or_else(|| explanation(name, request)),
            always: (!suggestions.is_empty()).then(|| "Allow for this chat".to_owned()),
            options: Vec::new(),
            questions: Vec::new(),
        }));
        let question = Question { input: input.clone(), suggestions: suggestions.to_vec(), is_of_subagent };
        self.questions.insert(id.to_owned(), question);
    }

    fn change(&mut self, request: Value, out: &mut Output) {
        self.last_change += 1;
        let id = format!("change-{}", self.last_change);
        out.send(control(&id, request));
        self.changes.push(id);
    }

    fn changed(&mut self, message: &Value, out: &mut Output) {
        let id = text(message, "/response/request_id");
        let Some(index) = self.changes.iter().position(|change| change == id) else { return };
        self.changes.remove(index);
        if text(message, "/response/subtype") != "success" {
            // Unknown now, so the next prompt sets them again.
            (self.model, self.effort, self.mode) = (None, None, None);
            self.changes.clear();
            if self.waiting.take().is_some() {
                let reason = text(message, "/response/error");
                let message = format!("Claude cannot use this model, effort or permission mode: {reason}");
                self.finish(Event::Failed { message }, out);
            }
        } else if self.changes.is_empty()
            && let Some(prompt) = self.waiting.take()
        {
            out.send(prompt);
        }
    }
}

/// Turns the lines of an old session into events.
#[derive(Default)]
pub struct Memory {
    /// What each open tool changes.
    tools: HashMap<String, Option<Preview>>,
    todos: TodoList,
}

impl Memory {
    pub fn events(&mut self, root: &Path, line: &Value) -> Vec<Event> {
        let blocks = list(line, "/message/content").iter();
        let events = blocks.flat_map(|block| match text(block, "/type") {
            "tool_use" => self.todos.call(block),
            "tool_result" => self.todos.result(text(block, "/tool_use_id"), &line["toolUseResult"]),
            _ => None,
        }
        .unwrap_or_else(|| self.event(root, text(line, "/type"), block).into_iter().collect()));
        events.collect()
    }

    fn event(&mut self, root: &Path, role: &str, block: &Value) -> Option<Event> {
        match (role, text(block, "/type")) {
            ("assistant", "text") => Some(Event::Text { text: format!("{}\n\n", text(block, "/text")) }),
            // Claude often keeps only that it thought.
            ("assistant", "thinking") if !text(block, "/thinking").is_empty() => {
                Some(Event::Thinking { text: text(block, "/thinking").to_owned() })
            }
            ("assistant", "tool_use") => {
                let (id, name, input) = (text(block, "/id").to_owned(), text(block, "/name"), &block["input"]);
                let (kind, target) = describe(root, name, input);
                self.tools.insert(id.clone(), preview(name, input));
                Some(Event::ToolStart { id, kind, target })
            }
            ("user", "tool_result") => {
                let id = text(block, "/tool_use_id").to_owned();
                let preview = self.tools.remove(&id)?;
                let failed = block["is_error"].as_bool().unwrap_or(false);
                let output = preview.filter(|_| !failed).or_else(|| Preview::plain(&result_text(block)));
                Some(Event::ToolEnd { id, failed, output })
            }
            _ => None,
        }
    }
}

impl Protocol for Claude {
    fn resume(&mut self, earlier: Earlier, program: &mut Program) {
        program.arg("--resume").arg(earlier.session);
        if earlier.is_copy {
            program.arg("--fork-session");
        }
    }

    fn connect(&mut self, bridge: &Bridge, program: &mut Program) {
        let environment = bridge.add_to_environment(program);
        let mut server = json!({
            "type": "stdio",
            "command": bridge.program,
            "args": [bridge::ARGUMENT],
            "env": environment,
        });
        if bridge.is_own() {
            server["timeout"] = json!(u64::try_from(PATIENCE.as_millis()).unwrap_or(u64::MAX));
            program.arg(format!("--allowedTools=mcp__{}", bridge::SERVER));
        }
        // Next to the servers of the user, not in place of them.
        program.arg("--mcp-config").arg(json!({ "mcpServers": { (bridge.name.as_str()): server } }).to_string());
    }

    fn start(&mut self, out: &mut Output) {
        out.send(initialize());
    }

    fn prompt(&mut self, prompt: Prompt, out: &mut Output) {
        self.is_running = true;
        self.is_stopping = false;
        self.is_summarizing = false;
        self.has_text = false;
        self.todos.begin();
        let message = user_message(&prompt, new_id());
        self.is_prompted = true;
        if prompt.model != self.model {
            self.change(json!({ "subtype": "set_model", "model": prompt.model }), out);
            self.model = prompt.model;
        }
        if prompt.effort != self.effort {
            let settings = json!({ "effortLevel": prompt.effort });
            self.change(json!({ "subtype": "apply_flag_settings", "settings": settings }), out);
            self.effort = prompt.effort;
        }
        let mode = prompt.mode.unwrap_or_else(|| DEFAULT_MODE.to_owned());
        if self.mode.as_ref() != Some(&mode) {
            self.change(json!({ "subtype": "set_permission_mode", "mode": mode }), out);
            self.mode = Some(mode);
        }
        if self.changes.is_empty() {
            out.send(message);
        } else {
            self.waiting = Some(message);
        }
    }

    fn steer(&mut self, prompt: &Prompt, out: &mut Output) -> bool {
        let is_busy = self.is_running && !self.is_stopping && self.waiting.is_none() && self.outcome.is_none();
        // It would wait for the answer to an open question, and a command gets a turn of its own.
        let is_asking = self.questions.values().any(|question| !question.is_of_subagent);
        if !is_busy || is_asking || prompt.command.is_some() || !prompt.skills.is_empty() {
            return false;
        }
        let Some(id) = new_id() else { return false };
        let mut message = user_message(prompt, Some(id.clone()));
        message["priority"] = json!("next");
        out.send(message);
        self.steers.push(id);
        self.free_from_subagents(out);
        true
    }

    fn take_back(&mut self, later: usize, out: &mut Output) -> bool {
        let Some(id) = self.steers.iter().rev().nth(later) else { return false };
        out.send(cancel_message(id));
        true
    }

    fn receive(&mut self, message: &Value, out: &mut Output) {
        // What a subagent does inside its own work is not part of the reply, and
        // neither is anything that comes after its end.
        let is_inner = message["parent_tool_use_id"].is_string() || !self.is_running;
        if let Some(subagent) = message["parent_tool_use_id"].as_str()
            && matches!(text(message, "/type"), "assistant" | "user")
        {
            // One that goes on still names the tool that first started it.
            let agent = text(message, "/agent_id");
            let row = self.subagents.iter().find(|(_, (task, _))| task == agent).map(|(id, _)| id.clone());
            self.inner(row.as_deref().unwrap_or(subagent), message, out);
            return;
        }
        match text(message, "/type") {
            "stream_event" if !is_inner => self.streamed_event(&message["event"], out),
            "assistant" if !is_inner => self.whole_message(message, out),
            "user" if !is_inner => {
                let content = list(message, "/message/content");
                for result in content.iter().filter(|block| text(block, "/type") == "tool_result") {
                    match self.todos.result(text(result, "/tool_use_id"), &message["tool_use_result"]) {
                        Some(events) => out.events.extend(events),
                        None => self.end_tool(result, out),
                    }
                }
            }
            "control_request" => {
                let (id, request) = (text(message, "/request_id"), &message["request"]);
                match text(request, "/subtype") {
                    // A subagent can outlive the reply, and ask later.
                    "can_use_tool" if self.is_running || (request["agent_id"].is_string() && !self.subagents.is_empty()) => self.ask(id, request, out),
                    "can_use_tool" => {
                        out.send(respond(id, json!({ "behavior": "deny", "message": "Nobody is there to answer." })));
                    }
                    // A form of an MCP server, which this app cannot show.
                    "elicitation" => out.send(respond(id, json!({ "action": "cancel" }))),
                    other => {
                        let error = format!("KrakenCode does not support {other}.");
                        let response = json!({ "subtype": "error", "request_id": id, "error": error });
                        out.send(json!({ "type": "control_response", "response": response }));
                    }
                }
            }
            "control_cancel_request" => {
                let id = text(message, "/request_id");
                if self.questions.remove(id).is_some() {
                    out.emit(Event::ApprovalEnd { id: id.to_owned() });
                }
            }
            "control_response" if self.taken_back(&message["response"], out) => {}
            "control_response" => self.changed(message, out),
            "command_lifecycle" if text(message, "/state") == "started" => {
                let id = text(message, "/command_uuid");
                if let Some(index) = self.steers.iter().position(|steer| steer == id) {
                    self.steers.remove(index);
                    self.has_text = false;
                    out.emit(Event::Steered);
                }
            }
            "rate_limit_event" => {
                if let Some(window) = changed_limit(&message["rate_limit_info"]) {
                    out.emit(Event::Limits { windows: vec![window] });
                }
            }
            // Comes with each prompt, once the session is there.
            "system" if message["parent_tool_use_id"].is_null() && text(message, "/subtype") == "init" => {
                self.begin_turn(out);
                out.emit(Event::Session { id: text(message, "/session_id").to_owned() });
            }
            // These also come between two replies.
            "system" if text(message, "/subtype").starts_with("task_") => self.task_message(message, out),
            "system" if !is_inner && text(message, "/subtype") == "status" => {
                let on = text(message, "/status") == "compacting";
                if on == self.is_summarizing {
                    return;
                }
                self.is_summarizing = on;
                out.emit(Event::Summarizing { on });
                if !on && text(message, "/compact_result") == "failed" {
                    let reason = text(message, "/compact_error");
                    let reason = if reason.is_empty() { "It did not say why." } else { reason };
                    out.emit(Event::Summarized { problem: Some(reason.to_owned()), tokens: None });
                }
            }
            "system" if !is_inner && text(message, "/subtype") == "compact_boundary" => {
                let tokens = |key: &str| message["compact_metadata"][key].as_u64();
                out.emit(Event::Summarized { problem: None, tokens: tokens("pre_tokens").zip(tokens("post_tokens")) });
                self.tell_context(tokens("post_tokens"), out);
            }
            "result" if self.is_running => {
                self.learn_sizes(message, out);
                self.end_turn(message, out);
            }
            _ => {}
        }
    }

    fn answer(&mut self, approval: &str, choice: Choice, out: &mut Output) {
        let Some(Question { mut input, suggestions, .. }) = self.questions.remove(approval) else { return };
        let answer = match choice {
            Choice::Once => json!({ "behavior": "allow", "updatedInput": input }),
            Choice::Always => {
                // Never written to the user's settings.
                let rules: Vec<Value> = suggestions
                    .into_iter()
                    .map(|mut rule| {
                        rule["destination"] = json!("session");
                        rule
                    })
                    .collect();
                json!({ "behavior": "allow", "updatedInput": input, "updatedPermissions": rules })
            }
            Choice::Answers(answers) => {
                input["answers"] = answers.into_iter().map(|(question, answer)| (question, json!(answer.join(", ")))).collect();
                json!({ "behavior": "allow", "updatedInput": input })
            }
            Choice::Deny if input["questions"].is_array() => {
                json!({ "behavior": "deny", "message": "The user does not want to answer. Go on without an answer." })
            }
            Choice::Deny | Choice::Option(_) => json!({ "behavior": "deny", "message": "The user denied this." }),
        };
        out.send(respond(approval, answer));
    }

    fn stop(&mut self, out: &mut Output) {
        if self.waiting.take().is_some() {
            self.finish(Event::Done, out);
        } else if self.is_running {
            self.is_stopping = true;
            self.take_all_back(out);
            if self.outcome.is_some() {
                self.finish(Event::Done, out);
            } else {
                // The interrupt ends what Claude waits for, but not what is in the background.
                self.free_from_subagents(out);
                out.send(control(INTERRUPT, json!({ "subtype": "interrupt" })));
            }
        }
    }

    fn patience(&self) -> Option<Duration> {
        (self.outcome.is_some() && !self.has_background()).then_some(WAKE_TIME)
    }

    /// Claude had nothing to add.
    fn look(&mut self, out: &mut Output) {
        if !self.has_background()
            && let Some(event) = self.outcome.take()
        {
            self.finish(event, out);
        }
    }

    fn stop_task(&mut self, task: &str, out: &mut Output) -> bool {
        out.send(control(STOP_TASK, json!({ "subtype": "stop_task", "task_id": task })));
        true
    }

    fn stop_subagent(&mut self, id: &str, out: &mut Output) -> bool {
        let Some((task, _)) = self.subagents.get(id).cloned() else { return false };
        self.stop_task(&task, out)
    }
}

/// Where a turn comes from that no prompt began.
const TASK_ENDED: &str = "task-notification";

fn user_message(prompt: &Prompt, id: Option<String>) -> Value {
    let images = prompt.images.iter().map(|image| {
        let source = json!({ "type": "base64", "media_type": image.media_type, "data": image.data });
        json!({ "type": "image", "source": source })
    });
    let content: Vec<Value> = images.chain([json!({ "type": "text", "text": prompt.written() })]).collect();
    json!({
        "type": "user",
        "message": { "role": "user", "content": content },
        "parent_tool_use_id": null,
        "uuid": id,
    })
}

/// With it, Claude tells which of the messages a result answers.
fn new_id() -> Option<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).inspect_err(|error| eprintln!("could not make an id for a message: {error}")).ok()?;
    (bytes[6], bytes[8]) = (bytes[6] & 0x0f | 0x40, bytes[8] & 0x3f | 0x80);
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Some(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

fn outcome(result: &Value) -> Event {
    let is_error = result["is_error"].as_bool().unwrap_or(false);
    if text(result, "/subtype") == "success" && !is_error {
        return Event::Done;
    }
    let errors: Vec<&str> = list(result, "/errors").iter().filter_map(Value::as_str).collect();
    let message = match (text(result, "/result"), errors.join("\n")) {
        (reason, _) if reason.contains("/login") => {
            "Claude is not signed in. Open the list of models to see how.".to_owned()
        }
        (reason, _) if !reason.is_empty() => reason.to_owned(),
        (_, errors) if !errors.is_empty() => errors,
        _ => "Claude stopped because of an error.".to_owned(),
    };
    Event::Failed { message }
}

fn describe(root: &Path, name: &str, input: &Value) -> (ToolKind, String) {
    let path = |field| short_path(root, text(input, field));
    match name {
        "Read" => (ToolKind::Read, path("/file_path")),
        "WebFetch" => (ToolKind::Read, text(input, "/url").to_owned()),
        "Edit" | "MultiEdit" | "Write" => (ToolKind::Edit, path("/file_path")),
        "NotebookEdit" => (ToolKind::Edit, path("/notebook_path")),
        "Grep" | "Glob" => (ToolKind::Search, text(input, "/pattern").to_owned()),
        "WebSearch" => (ToolKind::Search, text(input, "/query").to_owned()),
        ASK => {
            let questions: Vec<&str> = list(input, "/questions").iter().map(|asked| text(asked, "/question")).collect();
            (ToolKind::Ask, questions.join(" "))
        }
        "Bash" => (ToolKind::Run, text(input, "/command").to_owned()),
        // "mcp__server__tool" is a tool of another program.
        _ => (ToolKind::Run, name.trim_start_matches("mcp__").replace("__", ": ")),
    }
}

/// For tools whose target does not say everything the user must know.
fn explanation(name: &str, request: &Value) -> Option<Preview> {
    let reason = text(request, "/decision_reason");
    let is_clear = matches!(name, "Bash" | "Read" | "Grep" | "Glob" | "WebFetch" | "WebSearch");
    let input = if is_clear { String::new() } else { format!("{:#}", request["input"]) };
    Preview::plain(&[reason, &input].join("\n"))
}

/// What an edit is about to change.
fn preview(name: &str, input: &Value) -> Option<Preview> {
    let edit = |edit: &Value| changes(text(edit, "/old_string"), text(edit, "/new_string"));
    match name {
        "Edit" => Preview::diff(&edit(input)),
        "MultiEdit" => {
            let edits: Vec<String> = list(input, "/edits").iter().map(edit).collect();
            Preview::diff(&edits.join("\n\n"))
        }
        "Write" => Preview::file(text(input, "/file_path"), text(input, "/content")),
        _ => None,
    }
}

fn result_text(result: &Value) -> String {
    if let Some(content) = result["content"].as_str() {
        return content.to_owned();
    }
    let texts: Vec<&str> = list(result, "/content").iter().map(|block| text(block, "/text")).collect();
    texts.join("\n")
}

/// Claude wraps a subagent's report in notes for the parent model. The report
/// itself is indented under a frame, with a usage trailer after it.
fn clean_report(text: &str) -> String {
    let mut report = text.to_owned();
    if let Some(start) = report.find("<tools-used-before-summary>")
        && let Some(end) = report[start..].find("</tools-used-before-summary>")
    {
        let end = start + end + "</tools-used-before-summary>".len();
        report.replace_range(start..end, "");
    }
    report = report.trim_start().to_owned();
    if report.starts_with("[Subagent hand-back]") {
        if let Some((_, body)) = report.split_once("The report follows:\n") {
            let body = body.to_owned();
            report = body
                .lines()
                .map(|line| line.strip_prefix("  ").unwrap_or(line))
                .collect::<Vec<_>>()
                .join("\n");
        }
    }
    if let Some(index) = report.find("<usage>") {
        report.truncate(index);
    }
    if let Some(index) = report.find("\nagentId: ") {
        report.truncate(index);
    } else if report.starts_with("agentId: ") {
        report.clear();
    }
    report.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude() -> Claude {
        let mut claude = Claude::new(Path::new("/app"));
        claude.prompt(Prompt::default(), &mut Output::default());
        claude
    }

    fn receive(claude: &mut Claude, message: Value) -> Output {
        let mut out = Output::default();
        claude.receive(&message, &mut out);
        out
    }

    #[test]
    fn asks_the_user() {
        let ask = json!({ "type": "control_request", "request_id": "r", "request": { "subtype": "can_use_tool", "tool_name": ASK,
            "input": { "questions": [{ "question": "Which one?", "header": "Data", "multiSelect": true,
                "options": [{ "label": "SQLite", "description": "One file" }, { "label": "Files", "description": "" }] }] } } });
        let mut claude = claude();
        let events = receive(&mut claude, ask.clone()).events;
        let [Event::Approval(approval)] = &events[..] else { panic!("asks: {events:?}") };
        assert!(approval.questions[0].takes_many && approval.target == "Which one?");
        let mut answer = |choice| {
            receive(&mut claude, ask.clone());
            let mut out = Output::default();
            claude.answer("r", choice, &mut out);
            out.messages[0]["response"]["response"].clone()
        };
        let both = HashMap::from([("Which one?".to_owned(), vec!["SQLite".to_owned(), "Files".to_owned()])]);
        assert_eq!(answer(Choice::Answers(both))["updatedInput"]["answers"], json!({ "Which one?": "SQLite, Files" }));
        assert_eq!(answer(Choice::Deny)["behavior"], "deny");
    }

    #[test]
    fn tells_how_full_the_context_is() {
        let mut claude = claude();
        let stream = |event| json!({ "type": "stream_event", "parent_tool_use_id": null, "event": event });
        let usage = json!({ "input_tokens": 2, "cache_creation_input_tokens": 100, "cache_read_input_tokens": 900, "output_tokens": 8 });
        let start = json!({ "type": "message_start", "message": { "id": "m", "model": "opus", "usage": usage } });
        assert_eq!(receive(&mut claude, stream(start.clone())).events, [Event::Context { used: 1010, size: None }]);
        let result = json!({ "type": "result", "subtype": "success", "modelUsage": {
            "opus[1m]": { "contextWindow": 1_000_000 }, "haiku": { "contextWindow": 200_000 } } });
        let context = Event::Context { used: 1010, size: Some(1_000_000) };
        assert_eq!(receive(&mut claude, result).events, [context.clone(), Event::Done]);

        claude.prompt(Prompt::default(), &mut Output::default());
        assert_eq!(receive(&mut claude, stream(start.clone())).events, [context]);
        let mut inner = stream(start);
        inner["parent_tool_use_id"] = json!("subagent");
        assert!(receive(&mut claude, inner).events.is_empty(), "a subagent has a context of its own");
    }

    #[test]
    fn reads_the_limits_of_the_plan() {
        let limits = read_limits(&json!({ "subscription_type": "pro", "rate_limits": { "limits": [
            { "kind": "session", "percent": 78, "resets_at": "1970-01-01T00:00:01+00:00", "scope": null },
            { "kind": "weekly_all", "percent": 100, "resets_at": null, "scope": null },
            { "kind": "weekly_scoped", "percent": 5, "scope": { "model": { "display_name": "Opus" } } },
            { "kind": "new", "percent": 5, "scope": null },
        ] } }));
        let short: Vec<_> = limits.windows.iter().map(|w| (w.id.as_str(), w.used, w.resets_at, w.is_reached)).collect();
        let expected =
            [("five_hour", 78.0, Some(1000), false), ("seven_day", 100.0, None, true), ("seven_day_opus", 5.0, None, false)];
        assert_eq!(short, expected);
        assert!(read_limits(&json!({ "rate_limits": null })).windows.is_empty());

        let changed = |status: &str, used: Value| {
            changed_limit(&json!({ "status": status, "rateLimitType": "five_hour", "resetsAt": 1, "utilization": used }))
        };
        assert_eq!(changed("allowed_warning", json!(0.5)).map(|window| (window.used, window.is_reached)), Some((50.0, false)));
        assert_eq!(changed("rejected", Value::Null).map(|window| (window.used, window.is_reached)), Some((100.0, true)));
        assert_eq!(changed("allowed", Value::Null), None);
    }

    #[test]
    fn streams_text_once() {
        let mut claude = claude();
        let stream = |event| json!({ "type": "stream_event", "parent_tool_use_id": null, "event": event });
        receive(&mut claude, stream(json!({ "type": "message_start", "message": { "id": "m" } })));
        let piece = json!({ "type": "content_block_delta", "delta": { "type": "text_delta", "text": "Hey" } });
        assert_eq!(receive(&mut claude, stream(piece)).events, [Event::Text { text: "Hey".into() }]);
        let whole = json!({ "type": "assistant", "parent_tool_use_id": null,
            "message": { "id": "m", "content": [{ "type": "text", "text": "Hey" }] } });
        assert!(receive(&mut claude, whole).events.is_empty());
        let end = json!({ "type": "result", "subtype": "success", "is_error": false });
        assert_eq!(receive(&mut claude, end.clone()).events, [Event::Done]);
        assert!(receive(&mut claude, end).events.is_empty());
    }

    #[test]
    fn an_edit_is_asked_for_and_shown() {
        let mut claude = claude();
        let input = json!({ "file_path": "/app/a.ts", "old_string": "1", "new_string": "2" });
        let shown = Preview { output: "-1\n+2".into(), language: Some("diff".into()) };
        let start = json!({ "type": "assistant", "message": { "id": "m", "content": [
            { "type": "tool_use", "id": "t", "name": "Edit", "input": input }] } });
        assert_eq!(
            receive(&mut claude, start).events,
            [Event::ToolStart { id: "t".into(), kind: ToolKind::Edit, target: "a.ts".into() }]
        );

        let ask = json!({ "type": "control_request", "request_id": "r", "request": {
            "subtype": "can_use_tool", "tool_name": "Edit", "input": input,
            "permission_suggestions": [{ "type": "setMode", "mode": "acceptEdits", "destination": "userSettings" }] } });
        let events = receive(&mut claude, ask).events;
        let [Event::Approval(approval)] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!(approval.preview, Some(shown.clone()));

        let mut out = Output::default();
        claude.answer("r", Choice::Always, &mut out);
        let answer = &out.messages[0]["response"]["response"];
        assert_eq!(answer["updatedInput"], input);
        assert_eq!(answer["updatedPermissions"][0]["destination"], "session");
        claude.answer("r", Choice::Once, &mut out);
        assert_eq!(out.messages.len(), 1, "a question is answered once");

        let end = json!({ "type": "user", "message": { "content": [
            { "type": "tool_result", "tool_use_id": "t", "content": "ok" }] } });
        let done = Event::ToolEnd { id: "t".into(), failed: false, output: Some(shown) };
        assert_eq!(receive(&mut claude, end).events, [done]);
    }

    #[test]
    fn shows_the_input_of_unknown_tools() {
        let ask = json!({ "type": "control_request", "request_id": "r", "request": {
            "subtype": "can_use_tool", "tool_name": "mcp__mail__send", "input": { "to": "ada" } } });
        let events = receive(&mut claude(), ask.clone()).events;
        let [Event::Approval(approval)] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!(approval.target, "mail: send");
        assert!(approval.preview.as_ref().is_some_and(|preview| preview.output.contains("ada")));

        let idle = receive(&mut Claude::new(Path::new("/app")), ask);
        assert!(idle.events.is_empty());
        assert_eq!(idle.messages[0]["response"]["response"]["behavior"], "deny");
    }

    #[test]
    fn waits_for_the_model_and_the_effort_before_the_prompt() {
        let mut claude = Claude::new(Path::new("/app"));
        let mut out = Output::default();
        let prompt = Prompt {
            text: "Hi".into(),
            skills: vec!["docs".into()],
            model: Some("opus".into()),
            effort: Some("low".into()),
            ..Prompt::default()
        };
        claude.prompt(prompt, &mut out);
        assert_eq!(out.messages.len(), 2);
        assert_eq!(out.messages[0]["request"]["model"], "opus");
        assert_eq!(out.messages[1]["request"]["settings"]["effortLevel"], "low");
        let ok = |sent: &Value| {
            json!({ "type": "control_response", "response": { "subtype": "success", "request_id": sent["request_id"] } })
        };
        assert!(receive(&mut claude, ok(&out.messages[0])).messages.is_empty());
        let sent = receive(&mut claude, ok(&out.messages[1])).messages;
        assert_eq!(sent[0]["message"]["content"][0]["text"], "/docs Hi");
    }

    #[test]
    fn tells_while_it_summarizes() {
        let mut claude = Claude::new(Path::new("/app"));
        claude.prompt(Prompt::default(), &mut Output::default());
        let status = |status: Value, more: Value| {
            let mut message = json!({ "type": "system", "subtype": "status", "status": status });
            message.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            message
        };
        assert_eq!(receive(&mut claude, status(json!("requesting"), json!({}))).events, []);
        assert_eq!(receive(&mut claude, status(json!("compacting"), json!({}))).events, [Event::Summarizing { on: true }]);
        assert_eq!(receive(&mut claude, status(json!("compacting"), json!({}))).events, []);
        assert_eq!(receive(&mut claude, status(Value::Null, json!({ "compact_result": "success" }))).events, [Event::Summarizing { on: false }]);
        receive(&mut claude, status(json!("compacting"), json!({})));
        let failed = receive(&mut claude, status(Value::Null, json!({ "compact_result": "failed", "compact_error": "Too long" })));
        assert_eq!(failed.events, [Event::Summarizing { on: false }, Event::Summarized { problem: Some("Too long".to_owned()), tokens: None }]);
        let boundary = json!({ "type": "system", "subtype": "compact_boundary", "compact_metadata": { "pre_tokens": 180_000, "post_tokens": 12_000 } });
        assert!(receive(&mut claude, boundary).events.contains(&Event::Summarized { problem: None, tokens: Some((180_000, 12_000)) }));
    }

    #[test]
    fn changes_the_mode_before_a_command() {
        let mut claude = Claude::new(Path::new("/app"));
        let mut out = Output::default();
        let prompt = |mode: Option<&str>| Prompt {
            command: Some("compact".into()),
            mode: mode.map(str::to_owned),
            ..Prompt::default()
        };
        claude.prompt(prompt(None), &mut out);
        assert_eq!(out.messages.len(), 1, "it starts in the default mode");
        assert_eq!(out.messages[0]["message"]["content"][0]["text"], "/compact");
        receive(&mut claude, json!({ "type": "result", "subtype": "success" }));

        let mut out = Output::default();
        claude.prompt(prompt(Some("plan")), &mut out);
        assert_eq!(out.messages[0]["request"], json!({ "subtype": "set_permission_mode", "mode": "plan" }));
        let refused = json!({ "type": "control_response", "response": {
            "subtype": "error", "request_id": out.messages[0]["request_id"], "error": "No" } });
        let events = receive(&mut claude, refused).events;
        assert!(matches!(events.as_slice(), [Event::Failed { .. }]), "it never goes on in another mode");
    }

    #[test]
    fn offers_what_works_here() {
        let offer = offered(&[
            json!({ "name": "compact", "description": "Free up context", "builtin": true }),
            json!({ "name": "docs", "description": "Write (user)", "descriptionEnding": " (user)" }),
            json!({ "name": "model", "description": "Set the model", "builtin": true }),
            json!({ "name": "__inner", "description": "", "builtin": true }),
            json!({ "name": "agents", "description": "(removed) Ask Claude", "builtin": true }),
        ]);
        assert_eq!(offer.skills, [Skill { id: "docs".into(), description: "Write".into() }]);
        let commands: Vec<_> = offer.commands.iter().map(|command| command.id.as_str()).collect();
        assert_eq!(commands, ["compact", "docs"]);
    }

    /// The shapes are from Claude Code 2.1.358.
    #[test]
    fn puts_the_tasks_together() {
        let call = |id: &str, name: &str, input: Value| json!({ "type": "assistant", "parent_tool_use_id": null, "message": { "id": "m", "content": [
            { "type": "tool_use", "id": id, "name": name, "input": input }] } });
        let result = |id: &str, field: &str, told: Value| json!({ "type": "user", "parent_tool_use_id": null, "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": id, "content": "Updated task #1 status" }] }, (field): told });
        let plan = |steps: &[(&str, StepStatus)]| {
            vec![Event::Plan { steps: steps.iter().map(|(text, status)| PlanStep { text: (*text).into(), status: *status }).collect() }]
        };
        use StepStatus::{Done, Pending, Working};
        let steps = [
            ("TaskCreate", json!({ "subject": "Task A", "description": "a" }), json!({ "task": { "id": "1", "subject": "Task A" } }), plan(&[("Task A", Pending)])),
            ("TaskCreate", json!({ "subject": "Task B", "description": "b" }), json!({ "task": { "id": "2", "subject": "Task B" } }), plan(&[("Task A", Pending), ("Task B", Pending)])),
            ("TaskUpdate", json!({ "taskId": "1", "status": "in_progress" }), json!({ "success": true, "taskId": "1" }), plan(&[("Task A", Working), ("Task B", Pending)])),
            ("TaskUpdate", json!({ "taskId": "1", "status": "completed" }), json!({ "success": true, "taskId": "1" }), plan(&[("Task A", Done), ("Task B", Pending)])),
            ("TaskUpdate", json!({ "taskId": "2", "status": "deleted" }), json!({ "success": true, "taskId": "2" }), plan(&[("Task A", Done)])),
            ("TaskList", json!({}), json!({ "tasks": [{ "id": "1", "subject": "Task A", "status": "completed", "blockedBy": [] }] }), Vec::new()),
        ];
        let (mut claude, mut memory) = (claude(), Memory::default());
        for (name, input, told, expected) in steps {
            assert!(receive(&mut claude, call("t", name, input.clone())).events.is_empty());
            assert_eq!(receive(&mut claude, result("t", "tool_use_result", told.clone())).events, expected);
            assert!(memory.events(Path::new("/app"), &call("t", name, input)).is_empty());
            assert_eq!(memory.events(Path::new("/app"), &result("t", "toolUseResult", told)), expected);
        }

        receive(&mut claude, json!({ "type": "result", "subtype": "success" }));
        claude.prompt(Prompt::default(), &mut Output::default());
        receive(&mut claude, call("t", "TaskCreate", json!({ "subject": "Task C" })));
        let events = receive(&mut claude, result("t", "tool_use_result", json!({ "task": { "id": "3", "subject": "Task C" } }))).events;
        assert_eq!(events, plan(&[("Task C", Pending)]), "the list before was done");

        // What it uses with CLAUDE_CODE_ENABLE_TASKS=0.
        let todos = json!({ "todos": [{ "content": "Task A", "status": "in_progress", "activeForm": "Working on Task A" }] });
        assert_eq!(receive(&mut claude, call("t", "TodoWrite", todos)).events, plan(&[("Task A", Working)]));
        assert!(receive(&mut claude, result("t", "tool_use_result", json!({ "oldTodos": [], "newTodos": [] }))).events.is_empty());
    }

    #[test]
    fn keeps_the_work_of_a_subagent_apart() {
        let mut claude = claude();
        let start = json!({ "type": "assistant", "message": { "id": "m", "content": [{ "type": "tool_use", "id": "a",
            "name": "Agent", "input": { "subagent_type": "Explore", "description": "Map it" } }] } });
        receive(&mut claude, start);
        let inner = json!({ "type": "assistant", "parent_tool_use_id": "a", "message": { "id": "n", "content": [
            { "type": "text", "text": "Looking" },
            { "type": "tool_use", "id": "g", "name": "Grep", "input": { "pattern": "fn" } }] } });
        let events = receive(&mut claude, inner).events;
        let work = |event| Event::SubagentWork { id: "a".into(), work: Box::new(event) };
        let grep = Event::ToolStart { id: "g".into(), kind: ToolKind::Search, target: "fn".into() };
        assert_eq!(events, [work(Event::Text { text: "Looking\n\n".into() }), work(grep)]);
        let result = json!({ "type": "user", "parent_tool_use_id": "a", "message": { "content": [
            { "type": "tool_result", "tool_use_id": "g", "content": "a.rs" }] } });
        let end = Event::ToolEnd { id: "g".into(), failed: false, output: Preview::plain("a.rs") };
        assert_eq!(receive(&mut claude, result).events, [work(end)]);
        let report = json!({ "type": "user", "message": { "content": [
            { "type": "tool_result", "tool_use_id": "a", "content": "Done mapping" }] } });
        let events = receive(&mut claude, report).events;
        assert_eq!(events, [work(Event::Text { text: "Done mapping".into() }), Event::SubagentEnd { id: "a".into(), failed: false }]);
    }

    #[test]
    fn tells_the_model_and_effort_of_a_subagent() {
        let folder = std::env::temp_dir().join(format!("kraken-claude-log-{}", std::process::id()));
        let logs = folder.join("S/subagents");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("agent-T.jsonl"), concat!(
            r#"{"type":"user","message":{"content":"say \"assistant\""}}"#, "\n",
            r#"{"type":"assistant","effort":"medium","message":{"model":"claude-sonnet-5-6"}}"#, "\n")).unwrap();
        let mut claude = Claude { folder: Some(folder.clone()), is_running: true, ..Claude::new(Path::new("/app")) };
        let start = json!({ "type": "assistant", "message": { "id": "m", "content": [{ "type": "tool_use", "id": "a", "name": "Agent",
            "input": { "description": "Map it", "model": "sonnet" } }] } });
        let setup = |model: &str, effort: Option<&str>| Event::SubagentSetup { id: "a".into(), model: Some(model.into()), effort: effort.map(Into::into) };
        assert_eq!(receive(&mut claude, start).events.last(), Some(&setup("sonnet", None)), "what was asked for");
        receive(&mut claude, json!({ "type": "system", "subtype": "task_started", "session_id": "S", "task_id": "T", "tool_use_id": "a" }));
        let end = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "a", "content": "" }] } });
        let ended = Event::SubagentEnd { id: "a".into(), failed: false };
        assert_eq!(receive(&mut claude, end).events, [setup("claude-sonnet-5-6", Some("medium")), ended]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// The shapes are from Claude Code 2.1.358.
    fn system(subtype: &str, more: Value) -> Value {
        let mut message = json!({ "type": "system", "subtype": subtype, "session_id": "S" });
        message.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        message
    }

    fn result(more: Value) -> Value {
        let mut message = json!({ "type": "result", "subtype": "success", "is_error": false, "num_turns": 1 });
        message.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        message
    }

    fn of_task() -> Value {
        result(json!({ "origin": { "kind": "task-notification", "producer": "session-task" } }))
    }

    #[test]
    fn tells_about_background_commands() {
        let mut claude = claude();
        let started = |more: Value| {
            let mut message = system("task_started", json!({ "task_id": "b", "tool_use_id": "t", "description": "Serve", "task_type": "local_bash" }));
            message.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            message
        };
        let detached = [Told::Detached { tool: "t".into(), task: "b".into(), title: "Serve".into() }];
        assert_eq!(receive(&mut claude, started(json!({ "is_backgrounded": true }))).told, detached);
        assert!(receive(&mut claude, started(json!({ "ambient": true }))).told.is_empty());
        assert!(receive(&mut claude, started(json!({ "is_backgrounded": false }))).told.is_empty(), "Claude waits for it");
        let moved = system("task_updated", json!({ "task_id": "b", "patch": { "is_backgrounded": true } }));
        assert_eq!(receive(&mut claude, moved).told, detached);
        receive(&mut claude, result(json!({})));

        let mut out = Output::default();
        assert!(claude.stop_task("b", &mut out));
        assert_eq!(out.messages[0]["request"], json!({ "subtype": "stop_task", "task_id": "b" }));
        let ended = system("task_notification", json!({ "task_id": "b", "tool_use_id": "t", "status": "stopped", "output_file": "/tmp/b.output" }));
        let ended = receive(&mut claude, ended);
        assert_eq!(ended.told, [Told::Ended { task: "b".into(), status: Status::Stopped, output: Some("/tmp/b.output".into()) }]);
        assert!(ended.events.is_empty());
    }

    #[test]
    fn a_task_that_ends_starts_a_reply() {
        let mut claude = claude();
        assert_eq!(receive(&mut claude, result(json!({}))).events, [Event::Done]);
        let session = Event::Session { id: "S".into() };
        assert_eq!(receive(&mut claude, system("init", json!({}))).events, [Event::Woke, session.clone()]);
        let ask = json!({ "type": "control_request", "request_id": "r", "request": { "subtype": "can_use_tool", "tool_name": "Bash", "input": {} } });
        assert!(matches!(receive(&mut claude, ask).events[..], [Event::Approval(_)]), "somebody is there to answer");
        assert_eq!(receive(&mut claude, of_task()).events, [Event::ApprovalEnd { id: "r".into() }, Event::Done]);

        // The user wrote before the chat knew that Claude goes on. Each reply has its end.
        receive(&mut claude, system("init", json!({})));
        claude.prompt(Prompt::default(), &mut Output::default());
        assert_eq!(receive(&mut claude, of_task()).events, [Event::Done]);
        assert_eq!(receive(&mut claude, system("init", json!({}))).events, [session.clone()]);
        assert_eq!(receive(&mut claude, result(json!({ "user_message_uuids": ["u"] }))).events, [Event::Done]);

        // Claude went on just before the prompt arrived, so both are one reply.
        claude.prompt(Prompt::default(), &mut Output::default());
        assert_eq!(receive(&mut claude, system("init", json!({}))).events, [session.clone()]);
        assert!(receive(&mut claude, of_task()).events.is_empty());
        claude.stop(&mut Output::default());
        assert_eq!(receive(&mut claude, system("init", json!({}))).messages[0]["request"]["subtype"], "interrupt");
        assert_eq!(receive(&mut claude, result(json!({}))).events, [Event::Done]);
    }

    #[test]
    fn a_subagent_in_the_background_keeps_the_reply_open() {
        let launched = || {
            let mut claude = claude();
            receive(&mut claude, json!({ "type": "assistant", "message": { "id": "m", "content": [{ "type": "tool_use", "id": "a",
                "name": "Agent", "input": { "description": "Map it" } }] } }));
            let started = json!({ "task_id": "T", "tool_use_id": "a", "task_type": "local_agent", "is_backgrounded": true });
            assert!(receive(&mut claude, system("task_started", started)).told.is_empty(), "it has a row of its own");
            let placeholder = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "a", "content": "Async agent launched" }] } });
            assert!(receive(&mut claude, placeholder).events.is_empty());
            assert_eq!(receive(&mut claude, result(json!({}))).events, [Event::Resting], "the subagent still works");
            claude
        };
        let ended = Event::SubagentEnd { id: "a".into(), failed: false };
        let notice = || system("task_notification", json!({ "task_id": "T", "tool_use_id": "a", "status": "completed" }));
        let mut claude = launched();
        let inner = json!({ "type": "assistant", "parent_tool_use_id": "a", "message": { "id": "n", "content": [{ "type": "text", "text": "Hi" }] } });
        assert_eq!(receive(&mut claude, inner).events.len(), 1);
        assert_eq!(claude.patience(), None);
        assert_eq!(receive(&mut claude, notice()).events, [ended.clone()]);
        assert!(claude.patience().is_some());
        receive(&mut claude, system("init", json!({})));
        assert_eq!(claude.patience(), None);
        assert_eq!(receive(&mut claude, of_task()).events, [Event::Done]);

        let mut quiet = launched();
        receive(&mut quiet, notice());
        let mut out = Output::default();
        quiet.look(&mut out);
        assert_eq!(out.events, [Event::Done], "Claude had nothing to add");

        let (mut stopped, mut out) = (launched(), Output::default());
        stopped.stop(&mut out);
        assert!(out.messages.is_empty(), "the subagent goes on");
        assert_eq!(out.events, [Event::Done]);
        assert_eq!(receive(&mut stopped, notice()).events, [ended]);
    }

    /// The shapes are from Claude Code 2.1.358.
    #[test]
    fn a_subagent_that_goes_on_gets_a_new_row() {
        let mut claude = claude();
        let tool = |id: &str, name: &str, input: Value| json!({ "type": "assistant", "message": { "id": id, "content": [
            { "type": "tool_use", "id": id, "name": name, "input": input }] } });
        let end = |id: &str| json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "content": "OK" }] } });
        let started = |tool: &str, is_backgrounded| system("task_started", json!({ "task_id": "T", "tool_use_id": tool,
            "task_type": "local_agent", "subagent_type": "Explore", "description": "Map it", "is_backgrounded": is_backgrounded }));
        receive(&mut claude, tool("a", "Agent", json!({ "description": "Map it", "subagent_type": "Explore" })));
        receive(&mut claude, started("a", false));
        receive(&mut claude, end("a"));

        receive(&mut claude, tool("b", "SendMessage", json!({ "to": "T", "summary": "Look again" })));
        let row = Event::SubagentStart { id: "b".into(), agent: "Explore".into(), task: "Look again".into(), provider: None };
        assert_eq!(receive(&mut claude, started("b", true)).events, [Event::ToolEnd { id: "b".into(), failed: false, output: None }, row]);
        assert!(receive(&mut claude, end("b")).events.is_empty(), "it only says that the subagent goes on");
        let inner = json!({ "type": "assistant", "parent_tool_use_id": "a", "agent_id": "T",
            "message": { "id": "n", "content": [{ "type": "text", "text": "Hi" }] } });
        let work = Event::SubagentWork { id: "b".into(), work: Box::new(Event::Text { text: "Hi\n\n".into() }) };
        assert_eq!(receive(&mut claude, inner).events, [work]);
        assert_eq!(receive(&mut claude, result(json!({}))).events, [Event::Resting], "the reply waits for it");
        let notice = system("task_notification", json!({ "task_id": "T", "tool_use_id": "b", "status": "completed" }));
        assert_eq!(receive(&mut claude, notice).events, [Event::SubagentEnd { id: "b".into(), failed: false }]);

        // One that still works only reads it.
        receive(&mut claude, tool("c", "SendMessage", json!({ "to": "T" })));
        assert!(matches!(receive(&mut claude, end("c")).events[..], [Event::ToolEnd { .. }]));
    }

    #[test]
    fn a_stop_leaves_the_subagents_at_work() {
        let mut claude = claude();
        receive(&mut claude, json!({ "type": "assistant", "message": { "id": "m", "content": [{ "type": "tool_use", "id": "a",
            "name": "Agent", "input": { "description": "Map it", "subagent_type": "Explore" } }, { "type": "tool_use", "id": "b",
            "name": "Agent", "input": { "description": "Not yet at work" } }] } }));
        let started = json!({ "task_id": "T", "tool_use_id": "a", "task_type": "local_agent", "is_backgrounded": false });
        receive(&mut claude, system("task_started", started));
        let ask = |id: &str| json!({ "type": "control_request", "request_id": id, "request": { "subtype": "can_use_tool",
            "tool_name": "Bash", "input": { "command": "ls" }, "agent_id": "T" } });
        receive(&mut claude, ask("first"));

        let mut out = Output::default();
        claude.stop(&mut out);
        let sent: Vec<_> = out.messages.iter().map(|message| message["request"].clone()).collect();
        assert_eq!(sent, [json!({ "subtype": "background_tasks", "tool_use_id": "a" }), json!({ "subtype": "interrupt" })]);
        receive(&mut claude, system("task_updated", json!({ "task_id": "T", "patch": { "is_backgrounded": true } })));
        let placeholder = json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "a", "content": "Async agent launched" }] } });
        assert!(receive(&mut claude, placeholder).events.is_empty());
        let interrupted = json!({ "type": "result", "subtype": "error_during_execution", "is_error": true });
        let ended = |id: &str, failed| Event::SubagentEnd { id: id.into(), failed };
        assert_eq!(receive(&mut claude, interrupted).events, [ended("b", true), Event::Done]);

        // Between two replies.
        let inner = json!({ "type": "assistant", "parent_tool_use_id": "a", "message": { "id": "n", "content": [{ "type": "text", "text": "Hi" }] } });
        assert_eq!(receive(&mut claude, inner).events.len(), 1);
        let mut out = Output::default();
        claude.answer("first", Choice::Once, &mut out);
        assert_eq!(out.messages[0]["response"]["response"]["behavior"], "allow", "it was open before the stop");
        let events = receive(&mut claude, ask("second")).events;
        assert!(matches!(&events[..], [Event::Approval(approval)] if approval.agent.as_deref() == Some("Explore")), "{events:?}");

        // Nor does the end of the next reply end it, and that does not wait for it.
        claude.prompt(Prompt::default(), &mut Output::default());
        assert_eq!(receive(&mut claude, result(json!({}))).events, [Event::Done]);
        let mut out = Output::default();
        assert!(claude.stop_subagent("a", &mut out) && !claude.stop_subagent("b", &mut out));
        assert_eq!(out.messages[0]["request"], json!({ "subtype": "stop_task", "task_id": "T" }));
        let stopped = json!({ "task_id": "T", "tool_use_id": "a", "status": "stopped" });
        assert_eq!(receive(&mut claude, system("task_notification", stopped)).events, [ended("a", true)]);
        let late = receive(&mut claude, ask("third"));
        assert!(late.events.is_empty() && late.messages[0]["response"]["response"]["behavior"] == "deny");
    }

    #[test]
    fn takes_a_message_in_the_middle_of_a_reply() {
        let steer = |claude: &mut Claude| {
            let mut out = Output::default();
            assert!(claude.steer(&Prompt::default(), &mut out));
            assert_eq!(out.messages[0]["priority"], "next");
            out.messages[0]["uuid"].as_str().unwrap().to_owned()
        };
        let read = |id: &str| json!({ "type": "command_lifecycle", "command_uuid": id, "state": "started" });
        let mut claude = claude();
        let id = steer(&mut claude);
        assert_eq!(receive(&mut claude, read(&id)).events, [Event::Steered]);
        assert_eq!(receive(&mut claude, result(json!({}))).events, [Event::Done]);
        assert!(!claude.steer(&Prompt::default(), &mut Output::default()), "no reply runs");

        // The older of two goes back, and the reply goes on with the other one.
        let given = |id: &str, cancelled: bool| json!({ "type": "control_response", "response": {
            "subtype": "success", "request_id": format!("{TAKE_BACK}{id}"), "response": { "cancelled": cancelled }
        } });
        claude.prompt(Prompt::default(), &mut Output::default());
        let (first, second) = (steer(&mut claude), steer(&mut claude));
        let mut out = Output::default();
        assert!(claude.take_back(1, &mut out) && !claude.take_back(2, &mut out));
        assert_eq!(out.messages[0]["request"]["message_uuid"], first.as_str());
        assert_eq!(receive(&mut claude, given(&first, true)).events, [Event::TakenBack]);
        assert!(receive(&mut claude, given(&second, false)).events.is_empty(), "it was read meanwhile");
        assert!(receive(&mut claude, result(json!({}))).events.is_empty(), "it waits for the second one");
        assert_eq!(receive(&mut claude, given(&second, true)).events, [Event::TakenBack, Event::Done]);

        // Too late for the turn, so the reply goes on with one more.
        claude.prompt(Prompt::default(), &mut Output::default());
        let id = steer(&mut claude);
        assert!(receive(&mut claude, result(json!({}))).events.is_empty());
        assert_eq!(receive(&mut claude, read(&id)).events, [Event::Steered]);
        assert_eq!(receive(&mut claude, system("init", json!({}))).events, [Event::Session { id: "S".into() }]);
        assert_eq!(receive(&mut claude, result(json!({}))).events, [Event::Done]);

        claude.prompt(Prompt::default(), &mut Output::default());
        let id = steer(&mut claude);
        let mut out = Output::default();
        claude.stop(&mut out);
        assert_eq!(out.messages[0]["request"], json!({ "subtype": "cancel_async_message", "message_uuid": id }));
        let interrupted = json!({ "type": "result", "subtype": "error_during_execution", "is_error": true });
        assert_eq!(receive(&mut claude, interrupted).events, [Event::Done]);
    }

    #[test]
    fn tells_a_stop_from_a_failure() {
        let failure = json!({ "type": "result", "subtype": "error_during_execution", "is_error": true, "errors": ["Broken"] });
        assert_eq!(receive(&mut claude(), failure.clone()).events, [Event::Failed { message: "Broken".into() }]);
        let mut stopped = claude();
        stopped.stop(&mut Output::default());
        assert_eq!(receive(&mut stopped, failure).events, [Event::Done]);
    }

    #[test]
    fn catches_the_report_of_a_subagent() {
        let mut claude = claude();
        let start = json!({ "type": "assistant", "message": { "id": "m", "content": [{ "type": "tool_use", "id": "a",
            "name": "Agent", "input": { "subagent_type": "Explore", "description": "Map it" } }] } });
        receive(&mut claude, start);
        let work = |event| Event::SubagentWork { id: "a".into(), work: Box::new(event) };

        let handback = json!({ "type": "assistant", "parent_tool_use_id": "a", "message": { "id": "n", "content": [
            { "type": "tool_use", "id": "h", "name": "SubagentHandback", "input": { "message": "The report" } }] } });
        assert_eq!(receive(&mut claude, handback).events, [work(Event::Text { text: "The report\n\n".into() })]);

        let boilerplate = json!({ "type": "assistant", "parent_tool_use_id": "a", "message": { "id": "o", "content": [
            { "type": "text", "text": "This agent's report was delivered to you as a message from \"x\" (its SubagentHandback call). Read it there; it is not repeated here." }] } });
        assert!(receive(&mut claude, boilerplate).events.is_empty());

        let report = json!({ "type": "user", "message": { "content": [
            { "type": "tool_result", "tool_use_id": "a", "content": "[Subagent hand-back] The text below is the final report of a subagent. The report follows:\n  The report\n<usage>tokens</usage>" }] } });
        assert_eq!(receive(&mut claude, report).events, [Event::SubagentEnd { id: "a".into(), failed: false }]);
    }

    #[test]
    fn cleans_a_hand_back_report() {
        let report = "[Subagent hand-back] The text below is the final report of a subagent. The report follows:\n  Line one\n  Line two\n<usage>tokens</usage>";
        assert_eq!(clean_report(report), "Line one\nLine two");
        assert_eq!(clean_report("Plain report"), "Plain report");
    }
}
