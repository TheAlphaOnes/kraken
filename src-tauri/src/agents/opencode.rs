//! OpenCode, through the Agent Client Protocol and its own service.

use std::{path::{Path, PathBuf}, thread, time::{Duration, SystemTime, UNIX_EPOCH}};

use serde_json::{Value, json};

use super::{
    acp::{self, TOOL_TIME, Acp, Dialect, SetupQuestion, auto_mode},
    credit::Credit,
    driver::Driver,
    history, past,
    protocol::{Command, LimitWindow, Limits, Listing, Mode, Model, Offer, Skill, list, text},
};

pub fn driver() -> Driver {
    Driver {
        id: "opencode".to_owned(),
        name: "OpenCode".to_owned(),
        program: "opencode".to_owned(),
        args: vec!["acp".to_owned()],
        // OpenCode changes files and runs commands without asking, unless told to ask.
        environment: vec![("OPENCODE_CONFIG_CONTENT".to_owned(), RULES.to_owned())],
        hidden_environment: Vec::new(),
        // It has free models, so it also works without a login.
        login: None,
        install_url: Some("https://opencode.ai/docs/".to_owned()),
        install_command: Some("curl -fsSL https://opencode.ai/install | bash"),
        credit: Credit::Note,
        tool_time: TOOL_TIME,
        protocol: |driver, root| {
            let asks = Some((Driver::clone(driver), root.to_owned()));
            Box::new(Acp::new(root, &driver.name, Box::new(OpenCode { asks })))
        },
        listing,
        offer,
        limits: Some(limits),
        history: Some(history::opencode),
        past: acp::past_sessions,
        recall: acp::recall,
        task_logs: None,
        one_shot: None,
    }
}

/// The last rule that fits counts, and these come after those of each agent. So without its own rules here, the
/// agent that only plans could edit after a question. It still writes its plans. OpenCode has a to-do list only
/// when asked.
const RULES: &str = r#"{
    "permissions":[
        {"action":"edit","resource":"*","effect":"ask"},
        {"action":"shell","resource":"*","effect":"ask"},
        {"action":"external_directory","resource":"*","effect":"ask"}
    ],
    "agents":{"plan":{"permissions":[
        {"action":"edit","resource":"*","effect":"deny"},
        {"action":"edit","resource":"~/.opencode/plan/*","effect":"allow"}
    ]}},
    "experimental":{"todo":true}
}"#;

const LIMITS: &str = "/api/experimental/usage/limits";

/// The agent that OpenCode starts with.
const BUILD: &str = "build";

/// Older versions do not know the rules above and would not ask.
const OLDEST_VERSION: u32 = 2;
const MOST_TRIES: u32 = 15;
/// The model is known once the subagent begins to answer.
const MOST_SETUP_TRIES: u32 = 8;
const SETUP_PAUSE: Duration = Duration::from_secs(1);
const PAUSE: Duration = Duration::from_millis(250);

/// What a working session says about an empty image. A session without work says
/// before that, that there is no turn to steer.
const BUSY: &str = "image content has no data or uri";

struct OpenCode {
    /// To ask its service about a subagent, which needs the program and the folder.
    asks: Option<(Driver, PathBuf)>,
}

impl Dialect for OpenCode {
    /// Subagents come in updates of its own, and only when asked for.
    fn capabilities(&self) -> Value {
        json!({ "_meta": { "opencode/child-session-updates": true } })
    }

    fn accept(&self, answer: &Value) -> Result<(), String> {
        let version = text(answer, "/agentInfo/version");
        let major = version.split('.').next().and_then(|major| major.parse::<u32>().ok());
        if major.is_none_or(|major| major < OLDEST_VERSION) {
            return Err("This version of OpenCode is too old. Update it to version 2.".to_owned());
        }
        Ok(())
    }

    /// The user can have set another one to start with, which the list does not tell.
    fn start_mode(&self) -> Option<&str> {
        Some(BUILD)
    }

    fn translate(&self, root: &str, method: &str, params: &Value) -> Vec<(String, Value)> {
        let child = text(params, "/childSessionId");
        if method != "opencode/session/child_update" || child.is_empty() {
            return Vec::new();
        }
        let state = match (text(params, "/type"), text(params, "/status")) {
            ("status", "created" | "running") => json!({ "state": "running" }),
            ("status", "failed") => json!({ "state": "idle", "stopReason": "error" }),
            ("status", "completed" | "interrupted") => json!({ "state": "idle" }),
            _ => Value::Null,
        };
        let title = &params["title"];
        let about =
            json!({ "sessionUpdate": "subagent_update", "sessionId": child, "title": title, "state": state });
        let mut updates = vec![(root.to_owned(), about)];
        if let Some(update) = params.get("update") {
            updates.push((child.to_owned(), update.clone()));
        }
        updates
    }

    fn setup_question(&self, child: &str) -> Option<SetupQuestion> {
        let (driver, root) = self.asks.clone()?;
        past::check_id(child).ok()?;
        let path = format!("/api/session/{child}/message");
        // Only a detail of the row, so a failure leaves it out.
        Some(Box::new(move || {
            for _ in 0..MOST_SETUP_TRIES {
                let answer: Value = serde_json::from_slice(&run(&driver, &root, &["api", "GET", &path]).ok()?).ok()?;
                if let Some(message) = list(&answer, "/data").iter().find(|message| message["model"].is_object()) {
                    let model = |name: &str| text(message, &format!("/model/{name}"));
                    let effort = Some(model("variant")).filter(|variant| *variant != "default").unwrap_or_default();
                    return Some((format!("{}/{}", model("providerID"), model("id")), effort.to_owned()));
                }
                thread::sleep(SETUP_PAUSE);
            }
            None
        }))
    }

    fn subagents_outlive_cancel(&self) -> bool {
        true
    }

    fn is_launch(&self, update: &Value) -> bool {
        text(update, "/name") == "subagent"
    }

    /// OpenCode has no message for the end of the work that it starts by itself.
    /// A steering message is the only question that tells: without work it is not
    /// taken, and with work this one is refused, because its image is empty.
    fn busy_question(&self, session: &str) -> Option<(&'static str, Value)> {
        let image = json!({ "type": "image", "mimeType": "image/png", "data": "" });
        Some(("_session/steering", json!({ "sessionId": session, "prompt": [image] })))
    }

    /// Its service does not list the limit of the free models, or of a provider. Only the error tells when it ends.
    fn limit_of(&self, error: &Value) -> Option<LimitWindow> {
        let wait = i64::try_from(error.pointer("/data/retryAfterMs")?.as_u64()?).ok()?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis();
        let kind = text(error, "/data/errorName");
        let name = if kind == "provider.free-limit" { "Free models" } else { "Usage limit" };
        Some(LimitWindow {
            id: kind.to_owned(),
            name: name.to_owned(),
            used: 100.0,
            resets_at: Some(i64::try_from(now).ok()?.checked_add(wait)?),
            is_reached: true,
        })
    }

    fn says_busy(&self, error: &str) -> bool {
        error.contains(BUSY)
    }
}

fn listing(driver: &Driver, root: &Path) -> Result<Listing, String> {
    let (modes, models) = thread::scope(|scope| {
        let models = scope.spawn(|| models(driver, root));
        (modes(driver, root), models.join())
    });
    let models = models.map_err(|_| "The list of models failed.".to_owned())??;
    Ok(Listing::Ready { models, modes: modes? })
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

/// Those of the OpenCode Go plan. OpenCode asks with its own login, so the app sees none.
fn limits(driver: &Driver, root: &Path) -> Result<Limits, String> {
    // Starts the service when it does not run yet.
    run(driver, root, &["models"])?;
    match run(driver, root, &["api", "GET", LIMITS]) {
        Ok(answer) => Ok(read_limits(&serde_json::from_slice(&answer).map_err(|error| error.to_string())?)),
        // An older version.
        Err(error) if error.contains("404") => Ok(Limits { plan: None, windows: Vec::new() }),
        Err(error) => Err(error),
    }
}

/// Nothing without a login or without the plan.
fn read_limits(answer: &Value) -> Limits {
    let plan = &answer["data"]["go"];
    let windows = [("rolling", "5 hours"), ("weekly", "7 days"), ("monthly", "Month")].into_iter().filter_map(|(id, name)| {
        let window = &plan[id];
        Some(LimitWindow {
            id: id.to_owned(),
            name: name.to_owned(),
            used: window["percent"].as_f64()?,
            resets_at: window["resetsAt"].as_i64(),
            is_reached: window["limited"] == true,
        })
    });
    Limits { plan: plan.is_object().then(|| "Go".to_owned()), windows: windows.collect() }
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
    modes.push(auto_mode());
    Ok(modes)
}

fn offer(driver: &Driver, root: &Path) -> Result<Offer, String> {
    let commands = ask(driver, root, "/api/command")?;
    let commands = commands.iter().map(|command| Command {
        id: text(command, "/name").to_owned(),
        description: text(command, "/description").to_owned(),
    });
    let mut commands: Vec<_> = commands.collect();
    // OpenCode runs it for other apps too, but its service leaves it out of the list.
    if !commands.iter().any(|command| command.id == "compact") {
        commands.push(Command { id: "compact".to_owned(), description: "Summarize the chat to free up context".to_owned() });
    }
    Ok(Offer { commands, skills: skills(driver, root)? })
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

#[cfg(test)]
mod tests {
    use super::{
        super::{
            acp::{AUTO, LAST_LOOK, LOOK_TIME},
            protocol::{Choice, Earlier, Event, Output, Preview, Prompt, Protocol, ToolKind},
        },
        *,
    };

    fn new() -> Acp {
        Acp::new(Path::new("/app"), "OpenCode", Box::new(OpenCode { asks: None }))
    }

    fn receive(opencode: &mut Acp, message: Value) -> Output {
        let mut out = Output::default();
        opencode.receive(&message, &mut out);
        out
    }

    fn update(update: Value) -> Value {
        json!({ "method": "session/update", "params": { "sessionId": "S", "update": update } })
    }

    /// Through the handshake, up to a running prompt.
    fn running() -> Acp {
        let mut opencode = new();
        let mut out = Output::default();
        opencode.start(&mut out);
        let (model, effort) = (Some("a/b".into()), Some("high".into()));
        opencode.prompt(Prompt { model, effort, ..Prompt::default() }, &mut out);
        assert_eq!(out.messages.len(), 1, "the prompt waits for the session");
        receive(&mut opencode, json!({ "id": 1, "result": { "agentInfo": { "version": "2.5.1" } } }));
        let model = receive(&mut opencode, json!({ "id": 2, "result": { "sessionId": "S", "configOptions": [
            { "id": "model", "category": "model", "type": "select", "currentValue": "a/a", "options": [{ "value": "a/a" }, { "value": "a/b" }] },
            { "id": "effort", "category": "thought_level", "type": "select", "currentValue": "default", "options": [{ "value": "default" }, { "value": "high" }] },
            { "id": "mode", "category": "mode", "type": "select", "currentValue": "build", "options": [{ "value": "build" }, { "value": "plan" }] },
        ] } })).messages;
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
        assert_eq!((approval.target.as_str(), &approval.always), ("a", &None));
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
    fn reads_the_limits_of_the_plan() {
        let window = |percent: f64, limited: bool| json!({ "percent": percent, "limited": limited, "resetsAt": 5 });
        let go = json!({ "rolling": window(100.0, true), "weekly": window(40.5, false), "monthly": window(20.0, false) });
        let limits = read_limits(&json!({ "data": { "go": go, "budgets": [] } }));
        assert_eq!(limits.plan.as_deref(), Some("Go"));
        let read: Vec<_> = limits.windows.iter().map(|w| (w.name.as_str(), w.used, w.resets_at, w.is_reached)).collect();
        assert_eq!(read, [("5 hours", 100.0, Some(5), true), ("7 days", 40.5, Some(5), false), ("Month", 20.0, Some(5), false)]);
        for nothing in [json!({ "data": null }), json!({ "data": { "budgets": [] } })] {
            assert_eq!(read_limits(&nothing), Limits { plan: None, windows: Vec::new() });
        }
    }

    /// The error of OpenCode 2.5.1, as it came.
    #[test]
    fn tells_when_the_limit_of_the_free_models_ends() {
        let error = json!({ "code": -32603, "message": "Internal error: Free usage limit reached.",
            "data": { "service": "session", "errorName": "provider.free-limit", "status": 429, "retryAfterMs": 4_071_000 } });
        let before = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
        let events = receive(&mut running(), json!({ "id": 5, "error": error })).events;
        let [Event::Limits { windows }, Event::Failed { message }] = events.as_slice() else { panic!("{events:?}") };
        assert_eq!(message, "Free usage limit reached.");
        assert!(windows[0].is_reached && windows[0].resets_at.unwrap() - before - 4_071_000 < 10_000);
    }

    #[test]
    fn the_rules_can_be_read() {
        let rules: Value = serde_json::from_str(RULES).unwrap();
        assert_eq!(rules["agents"]["plan"]["permissions"][0]["effect"], "deny");
    }

    #[test]
    fn works_in_a_copy_of_a_session() {
        let started = |sessions: Value| {
            let mut opencode = new();
            opencode.resume(Earlier { session: "S", is_copy: true }, &mut std::process::Command::new("opencode"));
            opencode.start(&mut Output::default());
            opencode.prompt(Prompt::default(), &mut Output::default());
            let answer = json!({ "agentInfo": { "version": "2.5.1" }, "agentCapabilities": { "sessionCapabilities": sessions } });
            let out = receive(&mut opencode, json!({ "id": 1, "result": answer }));
            (opencode, out)
        };
        let (mut opencode, out) = started(json!({ "fork": {} }));
        assert_eq!((&out.messages[0]["method"], &out.messages[0]["params"]["sessionId"]), (&json!("session/fork"), &json!("S")));
        let events = receive(&mut opencode, json!({ "id": 2, "result": { "sessionId": "T" } })).events;
        assert_eq!(events, [Event::Session { id: "T".into() }]);
        // The page then sends the messages to a new one. The other session is never touched.
        let (_, out) = started(json!({ "resume": {} }));
        assert!(out.messages.is_empty() && matches!(out.events[..], [Event::Failed { .. }]), "{:?}", out.events);
    }

    #[test]
    fn refuses_a_version_that_would_not_ask() {
        let mut opencode = new();
        opencode.start(&mut Output::default());
        opencode.prompt(Prompt::default(), &mut Output::default());
        let events = receive(&mut opencode, json!({ "id": 1, "result": { "agentInfo": { "version": "1.9.0" } } })).events;
        assert!(matches!(events.as_slice(), [Event::Failed { .. }]));
    }

    #[test]
    fn asks_for_child_session_updates() {
        let mut opencode = new();
        let mut out = Output::default();
        opencode.start(&mut out);
        assert_eq!(out.messages[0]["params"]["clientCapabilities"]["_meta"]["opencode/child-session-updates"], true);
    }

    /// The messages of OpenCode 2.5.1 around a subagent, in their real order.
    fn child(params: Value) -> Value {
        let mut all = json!({ "rootSessionId": "S", "childSessionId": "C", "parentSessionId": "S", "depth": 1, "title": "Map it" });
        all.as_object_mut().unwrap().extend(params.as_object().unwrap().clone());
        json!({ "method": "opencode/session/child_update", "params": all })
    }

    fn status(status: &str) -> Value {
        child(json!({ "type": "status", "status": status }))
    }

    fn says(message: &str, text: &str) -> Value {
        json!({ "sessionUpdate": "agent_message_chunk", "messageId": message, "content": { "type": "text", "text": text } })
    }

    fn work(event: Event) -> Event {
        Event::SubagentWork { id: "C".into(), work: Box::new(event) }
    }

    fn started() -> Event {
        Event::SubagentStart { id: "C".into(), agent: "OpenCode".into(), task: "Map it".into(), provider: None }
    }

    fn look(opencode: &mut Acp) -> u64 {
        let mut out = Output::default();
        opencode.look(&mut out);
        assert_eq!(out.messages[0]["method"], "_session/steering");
        out.messages[0]["id"].as_u64().unwrap()
    }

    fn idle(opencode: &mut Acp) -> Vec<Event> {
        let id = look(opencode);
        receive(opencode, json!({ "id": id, "result": { "outcome": "promptRequired", "reason": "noRunningTurn" } })).events
    }

    /// Up to the answer to the prompt, with the subagent still at work.
    fn launched() -> Acp {
        let mut opencode = running();
        let launch = |status: &str| json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "status": status });
        let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "name": "subagent", "title": "subagent", "kind": "think" });
        assert!(receive(&mut opencode, update(call)).events.is_empty(), "the subagent has a row of its own");
        assert_eq!(receive(&mut opencode, status("created")).events, [started()]);
        assert!(receive(&mut opencode, update(launch("completed"))).events.is_empty());
        assert!(receive(&mut opencode, status("running")).events.is_empty());
        receive(&mut opencode, update(says("m1", "I started it.")));
        assert_eq!(opencode.patience(), None);
        let answer = receive(&mut opencode, json!({ "id": 5, "result": { "stopReason": "end_turn" } }));
        assert_eq!(answer.events, [Event::Resting], "the subagent still works");
        opencode
    }

    #[test]
    fn a_subagent_outlives_the_answer_to_the_prompt() {
        let mut opencode = launched();
        assert_eq!(opencode.patience(), None, "nothing to look for while it works");
        let tool = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "C:t", "status": "in_progress",
            "kind": "execute", "title": "Map it: ls", "locations": [{ "path": "/app" }], "rawInput": { "command": "ls" } });
        let start = Event::ToolStart { id: "C:t".into(), kind: ToolKind::Run, target: "ls".into() };
        assert_eq!(receive(&mut opencode, child(json!({ "type": "update", "update": tool }))).events, [work(start)]);
        let done = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "C:t", "status": "completed",
            "locations": [{ "path": "/app" }], "content": [{ "type": "content", "content": { "type": "text", "text": "a.rs" } }] });
        let end = Event::ToolEnd { id: "C:t".into(), failed: false, output: Preview::plain("a.rs") };
        assert_eq!(receive(&mut opencode, child(json!({ "type": "update", "update": done }))).events, [work(end)]);
        let text = child(json!({ "type": "update", "update": says("c1", "One file.") }));
        assert_eq!(receive(&mut opencode, text).events, [work(Event::Text { text: "One file.".into() })]);
        let ended = Event::SubagentEnd { id: "C".into(), failed: false };
        assert_eq!(receive(&mut opencode, status("completed")).events, [ended]);

        // OpenCode now goes on by itself, which takes it a moment.
        assert_eq!(opencode.patience(), Some(LOOK_TIME));
        for _ in 1..LAST_LOOK {
            assert!(idle(&mut opencode).is_empty());
        }
        let id = look(&mut opencode);
        let busy = json!({ "id": id, "error": { "code": -32602, "message": format!("Invalid params: {BUSY}"), "data": { "field": "prompt" } } });
        assert!(receive(&mut opencode, busy).events.is_empty());
        let (gap, text) = (Event::Text { text: "\n\n".into() }, Event::Text { text: "It found a.rs.".into() });
        assert_eq!(receive(&mut opencode, update(says("m2", "It found a.rs."))).events, [gap, text]);
        for _ in 1..LAST_LOOK {
            assert!(idle(&mut opencode).is_empty());
        }
        assert_eq!(idle(&mut opencode), [Event::Done]);
    }

    #[test]
    fn a_subagent_that_runs_again_is_shown_again() {
        let mut opencode = launched();
        let failed = Event::SubagentEnd { id: "C".into(), failed: true };
        assert_eq!(receive(&mut opencode, status("failed")).events, [failed]);
        assert_eq!(receive(&mut opencode, status("running")).events, [started()]);
        assert_eq!(opencode.patience(), None);
    }

    #[test]
    fn a_stop_leaves_the_subagents_at_work() {
        let mut opencode = launched();
        let mut out = Output::default();
        opencode.stop(&mut out);
        assert!(out.messages.is_empty());
        assert_eq!(out.events, [Event::Done]);
        // It asks in the main session.
        let ask = json!({ "id": 9, "method": "session/request_permission", "params": { "sessionId": "S",
            "toolCall": { "toolCallId": "C:t", "kind": "execute" }, "options": [{ "optionId": "once", "kind": "allow_once" }] } });
        let events = receive(&mut opencode, ask).events;
        assert!(matches!(&events[..], [Event::Approval(approval)] if approval.agent.is_some()), "{events:?}");
        let mut out = Output::default();
        assert!(opencode.stop_subagent("C", &mut out) && !opencode.stop_subagent("D", &mut out));
        assert_eq!((&out.messages[0]["method"], &out.messages[0]["params"]["sessionId"]), (&json!("session/close"), &json!("C")));
        let ended = [Event::ApprovalEnd { id: "9".into() }, Event::SubagentEnd { id: "C".into(), failed: false }];
        assert_eq!(receive(&mut opencode, status("interrupted")).events, ended);

        // Its end wakes the main agent.
        assert_eq!(receive(&mut opencode, update(says("m2", "It ended."))).events, [Event::Woke, Event::Text { text: "It ended.".into() }]);
        for _ in 1..LAST_LOOK {
            assert!(idle(&mut opencode).is_empty());
        }
        assert_eq!(idle(&mut opencode), [Event::Done]);
        assert!(receive(&mut opencode, update(says("m3", "Late"))).events.is_empty());
    }

    #[test]
    fn a_stop_ends_what_the_agent_does_after_its_subagents() {
        let mut opencode = launched();
        receive(&mut opencode, status("completed"));
        let mut out = Output::default();
        opencode.stop(&mut out);
        assert!(out.events.is_empty() && out.messages.is_empty());
        let id = look(&mut opencode);
        let busy = json!({ "id": id, "error": { "code": -32602, "message": BUSY } });
        let close = receive(&mut opencode, busy).messages;
        assert_eq!((&close[0]["method"], &close[0]["params"]["sessionId"]), (&json!("session/close"), &json!("S")));
        assert!(receive(&mut opencode, update(says("m2", "Stopped?"))).events.is_empty());
        assert_eq!(receive(&mut opencode, json!({ "id": close[0]["id"], "result": {} })).events, [Event::Done]);

        let mut out = Output::default();
        let (model, effort) = (Some("a/b".into()), Some("high".into()));
        opencode.prompt(Prompt { model, effort, ..Prompt::default() }, &mut out);
        assert_eq!((&out.messages[0]["method"], &out.messages[0]["params"]["sessionId"]), (&json!("session/resume"), &json!("S")));
        let prompt = receive(&mut opencode, json!({ "id": out.messages[0]["id"], "result": {} })).messages;
        assert_eq!(prompt[0]["method"], "session/prompt");
    }
}
