//! OpenCode, through the Agent Client Protocol (ACP).

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    credit::Credit,
    driver::Driver,
    preview::{changes, short_path},
    protocol::{
        Approval, Choice, Command, Event, Mode, Model, Offer, Output, Preview, Prompt, Protocol, Skill, ToolKind, list,
        text,
    },
    rpc::{self, Calls, Incoming},
};

pub const OPENCODE: Driver = Driver {
    id: "opencode",
    name: "OpenCode",
    program: "opencode",
    args: &["acp"],
    // OpenCode changes files and runs commands without asking, unless told to ask.
    environment: &[(
        "OPENCODE_CONFIG_CONTENT",
        r#"{"permissions":[
            {"action":"edit","resource":"*","effect":"ask"},
            {"action":"shell","resource":"*","effect":"ask"},
            {"action":"external_directory","resource":"*","effect":"ask"}
        ]}"#,
    )],
    hidden_environment: &[],
    // It has free models, so it also works without a login.
    login_check: None,
    login_command: "opencode auth login",
    install_url: "https://opencode.ai/docs/",
    credit: Credit::Note,
    protocol: |root| Box::new(OpenCode::new(root)),
    models,
    modes,
    offer,
};

/// The agent that OpenCode starts with.
const BUILD: &str = "build";
/// What `opencode --auto` does: the same agent, with a yes to each question.
const AUTO: &str = "kraken:auto";

/// Older versions do not know the rules above and would not ask.
const OLDEST_VERSION: u32 = 2;
/// What OpenCode calls the effort that a model has by itself.
const DEFAULT_EFFORT: &str = "default";
const MOST_TRIES: u32 = 15;
const PAUSE: Duration = Duration::from_millis(250);

enum Call {
    Initialize,
    NewSession,
    SetAgent(String),
    SetModel(Option<String>),
    SetEffort(Option<String>),
    Prompt,
}

/// Asking over ACP would leave an empty chat behind each time.
fn models(driver: &Driver, root: &Path) -> Result<Vec<Model>, String> {
    let mut models: Vec<Model> = ask(driver, root, "/api/model")?
        .iter()
        .filter(|model| model["enabled"] != false)
        .map(|model| {
            let (provider, id) = (text(model, "/providerID"), text(model, "/id"));
            Model {
                id: format!("{provider}/{id}"),
                name: text(model, "/name").to_owned(),
                detail: Some(provider.to_owned()),
                is_default: false,
                efforts: list(model, "/variants").iter().map(|effort| text(effort, "/id").to_owned()).collect(),
                default_effort: None,
            }
        })
        .collect();
    models.sort_by(|a, b| (&a.detail, &a.name).cmp(&(&b.detail, &b.name)));
    Ok(models)
}

/// The agents that a person can talk to, also the user's own.
fn modes(driver: &Driver, root: &Path) -> Result<Vec<Mode>, String> {
    let agents = ask(driver, root, "/api/agent")?;
    let mut modes: Vec<Mode> = agents
        .iter()
        .filter(|agent| agent["hidden"] != true && text(agent, "/mode") != "subagent")
        .map(|agent| {
            let id = text(agent, "/id").to_owned();
            let is_default = id == BUILD;
            let description = if is_default {
                "Asks before it edits files or runs commands"
            } else {
                text(agent, "/description")
            };
            Mode { name: text(agent, "/name").to_owned(), description: description.to_owned(), is_default, is_risky: false, id }
        })
        .collect();
    modes.sort_by_key(|mode| !mode.is_default);
    modes.push(Mode {
        id: AUTO.to_owned(),
        name: "Auto-approve".to_owned(),
        description: "Does everything without asking".to_owned(),
        is_default: false,
        is_risky: true,
    });
    Ok(modes)
}

fn offer(driver: &Driver, root: &Path) -> Result<Offer, String> {
    let commands = ask(driver, root, "/api/command")?;
    let commands = commands.iter().map(|command| Command {
        id: text(command, "/name").to_owned(),
        description: text(command, "/description").to_owned(),
    });
    Ok(Offer { commands: commands.collect(), skills: skills(driver, root)? })
}

fn skills(driver: &Driver, root: &Path) -> Result<Vec<Skill>, String> {
    Ok(ask(driver, root, "/api/skill")?
        .iter()
        .map(|skill| Skill {
            id: text(skill, "/id").to_owned(),
            description: text(skill, "/description").to_owned(),
        })
        .collect())
}

/// One list from OpenCode's own service. It answers at once, also while it still
/// looks through the folder, so this asks until the list stops growing.
fn ask(driver: &Driver, root: &Path, path: &str) -> Result<Vec<Value>, String> {
    // Starts the service when it does not run yet.
    run(driver, root, &["models"])?;
    let mut last = Vec::new();
    for _ in 0..MOST_TRIES {
        let answer: Value =
            serde_json::from_slice(&run(driver, root, &["api", "GET", path])?).map_err(|error| error.to_string())?;
        let next = list(&answer, "/data").to_vec();
        if !next.is_empty() && next.len() == last.len() {
            return Ok(next);
        }
        last = next;
        thread::sleep(PAUSE);
    }
    Ok(last)
}

fn run(driver: &Driver, root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let result = driver.program(root)?.args(args).output().map_err(|error| error.to_string())?;
    if result.status.success() {
        Ok(result.stdout)
    } else {
        Err(String::from_utf8_lossy(&result.stderr).trim().to_owned())
    }
}

/// A tool, with what is known about it so far.
#[derive(Clone)]
struct Tool {
    kind: ToolKind,
    target: String,
    output: Option<Preview>,
}

/// What OpenCode asked permission for, with the names of its answers.
struct Question {
    id: Value,
    options: Vec<Value>,
}

struct OpenCode {
    root: PathBuf,
    calls: Calls<Call>,
    session: Option<String>,
    /// What OpenCode calls a mode.
    agent: String,
    /// Says yes to each question in the name of the user, who chose that.
    approves: bool,
    model: Option<String>,
    effort: Option<String>,
    /// A prompt that waits for the session, its agent, its model or its effort.
    waiting: Option<Prompt>,
    is_running: bool,
    tools: HashMap<String, Tool>,
    questions: HashMap<String, Question>,
    /// Subagents by the id of their session.
    subagents: HashSet<String>,
}

impl OpenCode {
    fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            calls: Calls::default(),
            session: None,
            agent: BUILD.to_owned(),
            approves: false,
            model: None,
            effort: None,
            waiting: None,
            is_running: false,
            tools: HashMap::new(),
            questions: HashMap::new(),
            subagents: HashSet::new(),
        }
    }

    fn finish(&mut self, event: Event, out: &mut Output) {
        self.is_running = false;
        self.waiting = None;
        self.tools.clear();
        self.questions.clear();
        let failed = matches!(event, Event::Failed { .. });
        for id in self.subagents.drain() {
            out.emit(Event::SubagentEnd { id, failed });
        }
        out.emit(event);
    }

    /// Sends the waiting prompt as soon as the session, the agent, the model and the effort are right.
    fn proceed(&mut self, out: &mut Output) {
        let Some(session) = &self.session else { return };
        let Some(prompt) = self.waiting.take() else { return };
        self.approves = prompt.mode.as_deref() == Some(AUTO);
        let agent = prompt.mode.as_deref().filter(|mode| *mode != AUTO).unwrap_or(BUILD);
        if agent != self.agent {
            let params = json!({ "sessionId": session, "configId": "mode", "value": agent });
            out.send(self.calls.call(Call::SetAgent(agent.to_owned()), "session/set_config_option", params));
            self.waiting = Some(prompt);
            return;
        }
        if prompt.model.is_some() && prompt.model != self.model {
            let params = json!({ "sessionId": session, "configId": "model", "value": prompt.model });
            let call = Call::SetModel(prompt.model.clone());
            out.send(self.calls.call(call, "session/set_config_option", params));
            self.waiting = Some(prompt);
            return;
        }
        if prompt.effort != self.effort {
            let value = prompt.effort.as_deref().unwrap_or(DEFAULT_EFFORT);
            let params = json!({ "sessionId": session, "configId": "effort", "value": value });
            let call = Call::SetEffort(prompt.effort.clone());
            out.send(self.calls.call(call, "session/set_config_option", params));
            self.waiting = Some(prompt);
            return;
        }
        let images = prompt.images.iter().map(|image| {
            json!({ "type": "image", "mimeType": image.media_type, "data": image.data })
        });
        let content: Vec<Value> =
            images.chain([json!({ "type": "text", "text": prompt.written() })]).collect();
        let params = json!({ "sessionId": session, "prompt": content });
        out.send(self.calls.call(Call::Prompt, "session/prompt", params));
    }

    fn reply(&mut self, call: Call, result: Result<&Value, String>, out: &mut Output) {
        let result = match result {
            Ok(result) => result,
            Err(message) => {
                if self.is_running {
                    self.finish(Event::Failed { message }, out);
                }
                return;
            }
        };
        match call {
            Call::Initialize => {
                let version = text(result, "/agentInfo/version");
                let major = version.split('.').next().and_then(|major| major.parse::<u32>().ok());
                if major.is_none_or(|major| major < OLDEST_VERSION) {
                    let message = "This version of OpenCode is too old. Update it to version 2.";
                    self.finish(Event::Failed { message: message.to_owned() }, out);
                    return;
                }
                let params = json!({ "cwd": self.root, "mcpServers": [] });
                out.send(self.calls.call(Call::NewSession, "session/new", params));
            }
            Call::NewSession => {
                self.session = Some(text(result, "/sessionId").to_owned());
                let mode = list(result, "/configOptions").iter().find(|option| text(option, "/id") == "mode");
                // The user can have set another one to start with.
                if let Some(agent) = mode.map(|mode| text(mode, "/currentValue")) {
                    self.agent = agent.to_owned();
                }
                self.proceed(out);
            }
            Call::SetAgent(agent) => {
                self.agent = agent;
                // An agent can have a model of its own.
                (self.model, self.effort) = (None, None);
                self.proceed(out);
            }
            Call::SetModel(model) => {
                self.model = model;
                // Another model starts with its own effort.
                self.effort = None;
                self.proceed(out);
            }
            Call::SetEffort(effort) => {
                self.effort = effort;
                self.proceed(out);
            }
            Call::Prompt => {
                let event = match text(result, "/stopReason") {
                    "refusal" => Event::Failed { message: "The model refused to answer.".to_owned() },
                    _ => Event::Done,
                };
                self.finish(event, out);
            }
        }
    }

    fn update(&mut self, update: &Value) -> Vec<Event> {
        let mut events = Vec::new();
        match text(update, "/sessionUpdate") {
            "agent_message_chunk" => {
                events.push(Event::Text { text: text(update, "/content/text").to_owned() });
            }
            "agent_thought_chunk" => {
                events.push(Event::Thinking { text: text(update, "/content/text").to_owned() });
            }
            "tool_call" | "tool_call_update" => {
                let id = text(update, "/toolCallId").to_owned();
                let known = self.tools.get(&id).cloned();
                let tool = describe(&self.root, known.clone(), update);
                if known.is_none_or(|known| known.kind != tool.kind || known.target != tool.target) {
                    let (kind, target) = (tool.kind, tool.target.clone());
                    events.push(Event::ToolStart { id: id.clone(), kind, target });
                }
                let status = text(update, "/status");
                if matches!(status, "completed" | "failed") {
                    self.tools.remove(&id);
                    events.push(Event::ToolEnd { id, failed: status == "failed", output: tool.output });
                } else {
                    self.tools.insert(id, tool);
                }
            }
            "subagent_update" => {
                let id = text(update, "/sessionId");
                if !id.is_empty() {
                    match text(update, "/state/state") {
                        // A subagent that is waiting for an answer is still working.
                        "running" | "requires_action" => {
                            let title = text(update, "/title");
                            if let Some(event) = self.start_subagent(id, title) {
                                events.push(event);
                            }
                        }
                        // Idle is the end of the subagent, not of one execution.
                        "idle" | "unknown" => {
                            if let Some(event) = self.end_subagent(id, false) {
                                events.push(event);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "session_message" | "session_message_chunk" => {
                let sender = text(update, "/senderSessionId");
                let content = text(update, "/content/text");
                let content = if content.is_empty() {
                    list(update, "/content")
                        .iter()
                        .find_map(|block| {
                            let text = text(block, "/text");
                            (!text.is_empty()).then_some(text)
                        })
                        .unwrap_or_default()
                } else {
                    content
                };
                if !sender.is_empty() && !content.is_empty() && self.subagents.contains(sender) {
                    let text = Event::Text { text: content.to_owned() };
                    events.push(Event::SubagentWork { id: sender.to_owned(), work: Box::new(text) });
                }
            }
            _ => {}
        }
        events
    }

    fn start_subagent(&mut self, id: &str, title: &str) -> Option<Event> {
        if !self.subagents.insert(id.to_owned()) {
            return None;
        }
        let task = if title.is_empty() { "Subagent" } else { title };
        Some(Event::SubagentStart {
            id: id.to_owned(),
            agent: "OpenCode".to_owned(),
            task: task.to_owned(),
        })
    }

    fn end_subagent(&mut self, id: &str, failed: bool) -> Option<Event> {
        self.subagents
            .remove(id)
            .then(|| Event::SubagentEnd { id: id.to_owned(), failed })
    }

    /// A child session of the current prompt. OpenCode sends these only when
    /// the client asks for them in `initialize`.
    fn child_update(&mut self, params: &Value, out: &mut Output) {
        let id = text(params, "/childSessionId");
        if id.is_empty() {
            return;
        }
        let title = text(params, "/title");
        match text(params, "/type") {
            "status" => match text(params, "/status") {
                "created" | "running" => {
                    if let Some(event) = self.start_subagent(id, title) {
                        out.emit(event);
                    }
                }
                // One execution of the child ended. The subagent can run again,
                // so only its own idle state ends it.
                "failed" => {
                    if let Some(event) = self.end_subagent(id, true) {
                        out.emit(event);
                    }
                }
                _ => {}
            },
            "update" => {
                if let Some(event) = self.start_subagent(id, title) {
                    out.emit(event);
                }
                for event in self.update(&params["update"]) {
                    out.emit(Event::SubagentWork { id: id.to_owned(), work: Box::new(event) });
                }
            }
            _ => {}
        }
    }

    fn ask(&mut self, id: &Value, params: &Value, out: &mut Output) {
        let call = &params["toolCall"];
        let known = self.tools.get(text(call, "/toolCallId")).cloned();
        let Tool { kind, target, output } = describe(&self.root, known, call);
        let options = list(params, "/options").to_vec();
        let has_always = options.iter().any(|option| text(option, "/kind") == "allow_always");
        let approval = id.to_string();
        self.questions.insert(approval.clone(), Question { id: id.clone(), options });
        if self.approves {
            self.answer(&approval, Choice::Once, out);
            return;
        }
        out.emit(Event::Approval(Approval {
            id: approval,
            kind,
            target,
            preview: output,
            always: has_always.then_some("Always allow in this project"),
        }));
    }
}

impl Protocol for OpenCode {
    fn start(&mut self, out: &mut Output) {
        let version = env!("CARGO_PKG_VERSION");
        let params = json!({
            "protocolVersion": 1,
            // Asks for the updates of subagent sessions too.
            "clientCapabilities": { "_meta": { "opencode/child-session-updates": true } },
            "clientInfo": { "name": "kraken-code", "title": "KrakenCode", "version": version },
        });
        out.send(self.calls.call(Call::Initialize, "initialize", params));
    }

    fn prompt(&mut self, prompt: Prompt, out: &mut Output) {
        self.is_running = true;
        self.waiting = Some(prompt);
        self.proceed(out);
    }

    fn receive(&mut self, message: &Value, out: &mut Output) {
        match rpc::read(message) {
            Some(Incoming::Reply { id, result }) => {
                if let Some(call) = self.calls.finish(id) {
                    self.reply(call, result, out);
                }
            }
            // Subagents have sessions of their own.
            Some(Incoming::Notice { method: "opencode/session/child_update", params }) if self.is_running => {
                self.child_update(params, out);
            }
            Some(Incoming::Notice { method: "session/update", params })
                if self.is_running && self.session.as_deref() == Some(text(params, "/sessionId")) =>
            {
                for event in self.update(&params["update"]) {
                    out.emit(event);
                }
            }
            Some(Incoming::Request { id, method: "session/request_permission", params }) => {
                self.ask(id, params, out);
            }
            Some(Incoming::Request { id, method, .. }) => out.send(rpc::refuse(id, method)),
            _ => {}
        }
    }

    fn answer(&mut self, approval: &str, choice: Choice, out: &mut Output) {
        let Some(Question { id, options }) = self.questions.remove(approval) else { return };
        let wanted = match choice {
            Choice::Once => "allow_once",
            Choice::Always => "allow_always",
            Choice::Deny => "reject_once",
        };
        let outcome = match options.iter().find(|option| text(option, "/kind") == wanted) {
            Some(option) => json!({ "outcome": "selected", "optionId": option["optionId"] }),
            None => json!({ "outcome": "cancelled" }),
        };
        out.send(rpc::reply(&id, json!({ "outcome": outcome })));
    }

    fn stop(&mut self, out: &mut Output) {
        if self.waiting.is_some() {
            self.finish(Event::Done, out);
        } else if self.is_running
            && let Some(session) = &self.session
        {
            out.send(rpc::notice("session/cancel", json!({ "sessionId": session })));
            for (_, question) in self.questions.drain() {
                out.send(rpc::reply(&question.id, json!({ "outcome": { "outcome": "cancelled" } })));
            }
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
    let first = |pointers: &[&str]| {
        pointers.iter().map(|pointer| text(update, pointer)).find(|text| !text.is_empty())
    };
    let target = first(&["/rawInput/command", "/rawInput/pattern", "/rawInput/query", "/rawInput/url"])
        .map(str::to_owned)
        .or_else(|| {
            first(&["/rawInput/filePath", "/rawInput/path", "/locations/0/path"])
                .map(|path| short_path(root, path))
        })
        .or_else(|| known.as_ref().map(|known| known.target.clone()))
        .unwrap_or_else(|| text(update, "/title").to_owned());
    let output = output(list(update, "/content")).or_else(|| known.and_then(|known| known.output));
    Tool { kind, target, output }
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

    fn receive(opencode: &mut OpenCode, message: Value) -> Output {
        let mut out = Output::default();
        opencode.receive(&message, &mut out);
        out
    }

    fn update(update: Value) -> Value {
        json!({ "method": "session/update", "params": { "sessionId": "S", "update": update } })
    }

    /// Through the handshake, up to a running prompt.
    fn running() -> OpenCode {
        let mut opencode = OpenCode::new(Path::new("/app"));
        let mut out = Output::default();
        opencode.start(&mut out);
        let (model, effort) = (Some("a/b".into()), Some("high".into()));
        opencode.prompt(Prompt { model, effort, ..Prompt::default() }, &mut out);
        assert_eq!(out.messages.len(), 1, "the prompt waits for the session");
        receive(&mut opencode, json!({ "id": 1, "result": { "agentInfo": { "version": "2.5.1" } } }));
        let model = receive(&mut opencode, json!({ "id": 2, "result": { "sessionId": "S" } })).messages;
        assert_eq!(model[0]["params"]["value"], "a/b");
        let effort = receive(&mut opencode, json!({ "id": 3, "result": {} })).messages;
        assert_eq!(effort[0]["params"]["value"], "high");
        let prompt = receive(&mut opencode, json!({ "id": 4, "result": {} })).messages;
        assert_eq!(prompt[0]["method"], "session/prompt");
        opencode
    }

    #[test]
    fn a_tool_learns_its_target_later() {
        let mut opencode = running();
        receive(&mut opencode, update(json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "shell", "kind": "execute" })));
        let more = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "in_progress", "rawInput": { "command": "ls" } });
        let start = Event::ToolStart { id: "t".into(), kind: ToolKind::Run, target: "ls".into() };
        assert_eq!(receive(&mut opencode, update(more)).events, [start]);
        let end = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed",
            "content": [{ "type": "content", "content": { "type": "text", "text": "a.rs" } }] });
        let done = Event::ToolEnd { id: "t".into(), failed: false, output: Preview::plain("a.rs") };
        assert_eq!(receive(&mut opencode, update(end)).events, [done]);
        assert_eq!(receive(&mut opencode, json!({ "id": 5, "result": { "stopReason": "end_turn" } })).events, [Event::Done]);
    }

    #[test]
    fn answers_with_the_option_of_the_agent() {
        let ask = json!({ "id": 7, "method": "session/request_permission", "params": { "sessionId": "S",
            "toolCall": { "toolCallId": "t", "kind": "edit", "title": "edit", "locations": [{ "path": "/app/a" }],
                "content": [{ "type": "diff", "path": "/app/a", "oldText": "1", "newText": "2" }] },
            "options": [{ "optionId": "once", "kind": "allow_once" }, { "optionId": "reject", "kind": "reject_once" }] } });
        let mut opencode = running();
        let events = receive(&mut opencode, ask.clone()).events;
        let [Event::Approval(approval)] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!((approval.target.as_str(), approval.always), ("a", None));
        assert_eq!(approval.preview, Preview::diff("-1\n+2"));
        let mut out = Output::default();
        opencode.answer(&approval.id, Choice::Once, &mut out);
        assert_eq!(out.messages[0]["result"]["outcome"]["optionId"], "once");

        receive(&mut opencode, ask);
        let mut out = Output::default();
        opencode.stop(&mut out);
        assert_eq!(out.messages.len(), 2, "a stop also closes the open question");
    }

    #[test]
    fn approves_only_when_the_user_chose_it() {
        let ask = json!({ "id": 9, "method": "session/request_permission", "params": { "sessionId": "S",
            "toolCall": { "toolCallId": "t", "kind": "edit" }, "options": [{ "optionId": "once", "kind": "allow_once" }] } });
        let end = json!({ "id": 5, "result": { "stopReason": "end_turn" } });
        let mut opencode = running();
        assert_eq!(receive(&mut opencode, ask.clone()).events.len(), 1);
        receive(&mut opencode, end);
        let prompt = |mode: &str| Prompt { effort: Some("high".into()), mode: Some(mode.into()), ..Prompt::default() };
        opencode.prompt(prompt(AUTO), &mut Output::default());
        let out = receive(&mut opencode, ask.clone());
        assert!(out.events.is_empty());
        assert_eq!(out.messages[0]["result"]["outcome"]["optionId"], "once");
        receive(&mut opencode, json!({ "id": 6, "result": { "stopReason": "end_turn" } }));

        let mut out = Output::default();
        opencode.prompt(prompt("plan"), &mut out);
        assert_eq!(out.messages[0]["params"]["value"], "plan");
        assert_eq!(receive(&mut opencode, ask).events.len(), 1, "it asks again in another mode");
    }

    #[test]
    fn refuses_a_version_that_would_not_ask() {
        let mut opencode = OpenCode::new(Path::new("/app"));
        opencode.start(&mut Output::default());
        let events = receive(&mut opencode, json!({ "id": 1, "result": { "agentInfo": { "version": "1.9.0" } } })).events;
        assert!(matches!(events.as_slice(), [Event::Failed { .. }]));
    }

    #[test]
    fn asks_for_child_session_updates() {
        let mut opencode = OpenCode::new(Path::new("/app"));
        let mut out = Output::default();
        opencode.start(&mut out);
        assert_eq!(out.messages[0]["params"]["clientCapabilities"]["_meta"]["opencode/child-session-updates"], true);
    }

    #[test]
    fn shows_the_work_of_a_subagent() {
        let mut opencode = running();
        let child = |params: Value| {
            json!({ "method": "opencode/session/child_update", "params": params })
        };
        let created = child(json!({ "rootSessionId": "S", "childSessionId": "C", "parentSessionId": "S",
            "depth": 1, "title": "Map it", "type": "status", "status": "created" }));
        let started = Event::SubagentStart { id: "C".into(), agent: "OpenCode".into(), task: "Map it".into() };
        assert_eq!(receive(&mut opencode, created).events, [started]);

        let work = |event| Event::SubagentWork { id: "C".into(), work: Box::new(event) };
        let text = child(json!({ "rootSessionId": "S", "childSessionId": "C", "parentSessionId": "S",
            "depth": 1, "type": "update", "update": { "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "Looking" } } }));
        assert_eq!(receive(&mut opencode, text).events, [work(Event::Text { text: "Looking".into() })]);

        let tool = child(json!({ "rootSessionId": "S", "childSessionId": "C", "parentSessionId": "S",
            "depth": 1, "type": "update", "update": { "sessionUpdate": "tool_call", "toolCallId": "C:t",
                "title": "shell", "kind": "execute", "rawInput": { "command": "ls" } } }));
        let start = Event::ToolStart { id: "C:t".into(), kind: ToolKind::Run, target: "ls".into() };
        assert_eq!(receive(&mut opencode, tool).events, [work(start)]);

        let done = child(json!({ "rootSessionId": "S", "childSessionId": "C", "parentSessionId": "S",
            "depth": 1, "type": "status", "status": "completed" }));
        assert!(receive(&mut opencode, done).events.is_empty(), "one execution ending is not the subagent ending");

        let more = child(json!({ "rootSessionId": "S", "childSessionId": "C", "parentSessionId": "S",
            "depth": 1, "type": "update", "update": { "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "Still here" } } }));
        assert_eq!(receive(&mut opencode, more).events, [work(Event::Text { text: "Still here".into() })]);

        let idle = update(json!({ "sessionUpdate": "subagent_update", "sessionId": "C", "title": "Map it",
            "state": { "state": "idle" } }));
        assert_eq!(receive(&mut opencode, idle).events, [Event::SubagentEnd { id: "C".into(), failed: false }]);
    }

    #[test]
    fn a_subagent_that_runs_again_is_shown_again() {
        let mut opencode = running();
        let state = |state: &str| {
            update(json!({ "sessionUpdate": "subagent_update", "sessionId": "C", "title": "Map it",
                "state": { "state": state } }))
        };
        let started = Event::SubagentStart { id: "C".into(), agent: "OpenCode".into(), task: "Map it".into() };
        assert_eq!(receive(&mut opencode, state("running")).events, [started.clone()]);
        assert!(receive(&mut opencode, state("running")).events.is_empty(), "a running subagent is not started twice");
        assert_eq!(receive(&mut opencode, state("idle")).events, [Event::SubagentEnd { id: "C".into(), failed: false }]);
        assert_eq!(receive(&mut opencode, state("running")).events, [started], "a follow-up shows it again");
    }
}
