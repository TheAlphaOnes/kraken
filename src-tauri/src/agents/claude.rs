//! Claude Code, run as the user installed it and with the user's own login.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{
    credit::Credit,
    driver::{Driver, Login},
    preview::{changes, short_path},
    process,
    protocol::{
        Approval, Choice, Command, Event, Listing, Mode, Model, Offer, Output, Preview, Prompt, Protocol, Skill, ToolKind, list,
        text,
    },
};

const LOGIN_COMMAND: &str = "claude auth login";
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
    // These need a dialog of their own. Without them Claude asks in its reply.
    "--disallowedTools=AskUserQuestion,EnterPlanMode,ExitPlanMode",
];

pub fn driver() -> Driver {
    Driver {
        id: "claude".to_owned(),
        name: "Claude".to_owned(),
        program: "claude".to_owned(),
        args: ARGS.map(str::to_owned).into(),
        // A background task wakes Claude after the reply has ended, when nobody
        // listens. Without them, a reply ends only when all of its work has.
        environment: vec![("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS".to_owned(), "1".to_owned())],
        // Set when the app itself was started from Claude Code. A new Claude would
        // take them as its own and act as part of that session.
        hidden_environment: &[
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
        login: Some(Login { check: &["auth", "status"], command: LOGIN_COMMAND }),
        install_url: Some("https://code.claude.com/docs/en/setup".to_owned()),
        credit: Credit::ClaudeSettings,
        protocol: |_, root| Box::new(Claude::new(root)),
        listing: |driver, root| {
            let modes = Mode::list(&MODES, "bypassPermissions");
            Ok(Listing::Ready { models: models(driver, root)?, modes })
        },
        offer,
    }
}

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
const OWN_CONTROLS: [&str; 5] = ["clear", "model", "effort", "color", "focus"];
const DEFAULT_MODEL: &str = "default";
const INITIALIZE: &str = "initialize";
const INTERRUPT: &str = "interrupt";

fn control(id: &str, request: Value) -> Value {
    json!({ "type": "control_request", "request_id": id, "request": request })
}

fn respond(id: &str, answer: Value) -> Value {
    let response = json!({ "subtype": "success", "request_id": id, "response": answer });
    json!({ "type": "control_response", "response": response })
}

fn initialize() -> Value {
    control(INITIALIZE, json!({ "subtype": "initialize" }))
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
    Ok(offered(&ask(driver, root, "/response/response/commands")?))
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

/// One list from what Claude tells about itself when it starts.
fn ask(driver: &Driver, root: &Path, pointer: &str) -> Result<Vec<Value>, String> {
    process::ask(&mut driver.command(root)?, vec![initialize()], |message| {
        message.pointer(pointer)?.as_array().cloned()
    })
}

/// A tool that runs now.
enum Tool {
    Step(Option<Preview>),
    Subagent,
}

/// What Claude asked permission for.
struct Question {
    input: Value,
    suggestions: Vec<Value>,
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
    /// The message that arrives piece by piece. It also arrives once more, whole.
    streamed: String,
    has_text: bool,
    tools: HashMap<String, Tool>,
    /// The tools of subagents, with the subagent and what an edit changes.
    inner_tools: HashMap<String, (String, Option<Preview>)>,
    questions: HashMap<String, Question>,
    /// Subagents that already sent their report with `SubagentHandback`.
    reports: HashSet<String>,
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
            streamed: String::new(),
            has_text: false,
            tools: HashMap::new(),
            inner_tools: HashMap::new(),
            questions: HashMap::new(),
            reports: HashSet::new(),
        }
    }

    fn finish(&mut self, event: Event, out: &mut Output) {
        self.is_running = false;
        self.tools.clear();
        self.inner_tools.clear();
        self.questions.clear();
        self.reports.clear();
        out.emit(event);
    }

    fn streamed_event(&mut self, event: &Value, out: &mut Output) {
        match (text(event, "/type"), text(event, "/delta/type")) {
            ("message_start", _) => self.streamed = text(event, "/message/id").to_owned(),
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
        if matches!(name, "Agent" | "Task") {
            let kind = text(input, "/subagent_type");
            out.emit(Event::SubagentStart {
                id: id.clone(),
                agent: if kind.is_empty() { "Claude" } else { kind }.to_owned(),
                task: text(input, "/description").to_owned(),
            });
            self.tools.insert(id, Tool::Subagent);
            return;
        }
        let (kind, target) = describe(&self.root, name, input);
        out.emit(Event::ToolStart { id: id.clone(), kind, target });
        self.tools.insert(id, Tool::Step(preview(name, input)));
    }

    fn end_tool(&mut self, result: &Value, out: &mut Output) {
        let id = text(result, "/tool_use_id").to_owned();
        let failed = result["is_error"].as_bool().unwrap_or(false);
        match self.tools.remove(&id) {
            Some(Tool::Subagent) => {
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
            Some(Tool::Step(preview)) => {
                let output = preview.filter(|_| !failed).or_else(|| Preview::plain(&result_text(result)));
                out.emit(Event::ToolEnd { id, failed, output });
            }
            None => {}
        }
    }

    /// A message of a subagent, which is not part of the reply itself.
    fn inner(&mut self, subagent: &str, message: &Value, out: &mut Output) {
        if !matches!(self.tools.get(subagent), Some(Tool::Subagent)) {
            return; // A subagent of a subagent, or one that has ended.
        }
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

    fn ask(&mut self, id: &str, request: &Value, out: &mut Output) {
        let (name, input) = (text(request, "/tool_name"), &request["input"]);
        let is_once_only = request["suppress_always_allow_rule"].as_bool().unwrap_or(false);
        let suggestions = if is_once_only { &[] } else { list(request, "/permission_suggestions") };
        let (kind, target) = describe(&self.root, name, input);
        out.emit(Event::Approval(Approval {
            id: id.to_owned(),
            kind,
            target,
            preview: preview(name, input).or_else(|| explanation(name, request)),
            always: (!suggestions.is_empty()).then(|| "Allow for this chat".to_owned()),
            options: Vec::new(),
        }));
        let question = Question { input: input.clone(), suggestions: suggestions.to_vec() };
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

impl Protocol for Claude {
    fn start(&mut self, out: &mut Output) {
        out.send(initialize());
    }

    fn prompt(&mut self, prompt: Prompt, out: &mut Output) {
        self.is_running = true;
        self.is_stopping = false;
        self.has_text = false;
        let images = prompt.images.iter().map(|image| {
            let source = json!({ "type": "base64", "media_type": image.media_type, "data": image.data });
            json!({ "type": "image", "source": source })
        });
        let content: Vec<Value> =
            images.chain([json!({ "type": "text", "text": prompt.written() })]).collect();
        let message = json!({
            "type": "user",
            "message": { "role": "user", "content": content },
            "parent_tool_use_id": null,
        });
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

    fn receive(&mut self, message: &Value, out: &mut Output) {
        // What a subagent does inside its own work is not part of the reply, and
        // neither is anything that comes after its end.
        let is_inner = message["parent_tool_use_id"].is_string() || !self.is_running;
        if let (Some(subagent), true) = (message["parent_tool_use_id"].as_str(), self.is_running)
            && matches!(text(message, "/type"), "assistant" | "user")
        {
            self.inner(subagent, message, out);
            return;
        }
        match text(message, "/type") {
            "stream_event" if !is_inner => self.streamed_event(&message["event"], out),
            "assistant" if !is_inner => self.whole_message(message, out),
            "user" if !is_inner => {
                let content = list(message, "/message/content");
                for result in content.iter().filter(|block| text(block, "/type") == "tool_result") {
                    self.end_tool(result, out);
                }
            }
            "control_request" => {
                let (id, request) = (text(message, "/request_id"), &message["request"]);
                match text(request, "/subtype") {
                    "can_use_tool" if self.is_running => self.ask(id, request, out),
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
            "control_response" => self.changed(message, out),
            "result" if self.is_running => {
                let event = if self.is_stopping { Event::Done } else { outcome(message) };
                self.finish(event, out);
            }
            _ => {}
        }
    }

    fn answer(&mut self, approval: &str, choice: Choice, out: &mut Output) {
        let Some(Question { input, suggestions }) = self.questions.remove(approval) else { return };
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
            Choice::Deny | Choice::Option(_) => json!({ "behavior": "deny", "message": "The user denied this." }),
        };
        out.send(respond(approval, answer));
    }

    fn stop(&mut self, out: &mut Output) {
        if self.waiting.take().is_some() {
            self.finish(Event::Done, out);
        } else if self.is_running {
            self.is_stopping = true;
            out.send(control(INTERRUPT, json!({ "subtype": "interrupt" })));
        }
    }
}

fn outcome(result: &Value) -> Event {
    let is_error = result["is_error"].as_bool().unwrap_or(false);
    if text(result, "/subtype") == "success" && !is_error {
        return Event::Done;
    }
    let errors: Vec<&str> = list(result, "/errors").iter().filter_map(Value::as_str).collect();
    let message = match (text(result, "/result"), errors.join("\n")) {
        (reason, _) if reason.contains("/login") => {
            format!("Claude is not signed in. Run “{}” in a terminal, then try again.", LOGIN_COMMAND)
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
    if let Some(start) = report.find("<tools-used-before-summary>")
        && let Some(end) = report[start..].find("</tools-used-before-summary>")
    {
        let end = start + end + "</tools-used-before-summary>".len();
        report.replace_range(start..end, "");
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
