//! Google Antigravity, through the Agent Client Protocol.
//! <https://antigravity.google/docs/ide/extensions/acp/>

use std::{path::Path, time::Duration};

use serde_json::Value;

use super::{
    acp::{self, Acp, Dialect},
    child_files::ChildFiles,
    credit::Credit,
    driver::Driver,
    iso_time,
    protocol::{LimitWindow, Limits, list, text},
    tasks::logs::Logs,
};
use crate::project::run_program;

pub fn driver() -> Driver {
    Driver {
        id: "antigravity".to_owned(),
        name: "Antigravity".to_owned(),
        program: "agy".to_owned(),
        args: vec!["acp".to_owned()],
        // An update while it runs would end the chat.
        environment: vec![("AGY_CLI_DISABLE_AUTO_UPDATE".to_owned(), "true".to_owned())],
        hidden_environment: Vec::new(),
        // It tells when a session is opened.
        login: None,
        install_url: Some("https://antigravity.google/docs/getting-started".to_owned()),
        install_command: Some("curl -fsSL https://antigravity.google/cli/install.sh | bash"),
        credit: Credit::Note,
        tool_time: acp::TOOL_TIME,
        protocol: |driver, root| {
            let files = std::env::home_dir().map(|home| ChildFiles::antigravity(&home.join(".gemini")));
            Box::new(Acp::new(root, &driver.name, Box::new(Antigravity)).with_files(files))
        },
        listing: acp::listing,
        offer: acp::offer,
        limits: Some(limits),
        history: None,
        past: acp::past_sessions,
        recall: acp::recall,
        task_logs: Some(|_| Some(Logs::Antigravity(std::env::home_dir()?.join(".gemini")))),
        one_shot: None,
    }
}

/// Its own `/usage` command, which asks no model and leaves no session.
fn limits(driver: &Driver, root: &Path) -> Result<Limits, String> {
    let mut command = driver.program(root)?;
    command.args(["--no-server", "--print", "/usage", "--output-format", "json"]);
    let output = run_program(&driver.name, &mut command, Some(Duration::from_secs(30)), b"")?;
    let answer = serde_json::from_slice(&output).map_err(|error| format!("Its answer could not be read: {error}"))?;
    Ok(read_limits(&answer))
}

fn read_limits(answer: &Value) -> Limits {
    let windows = list(answer, "/command/data/groups")
        .iter()
        .flat_map(|group| list(group, "/buckets").iter().map(move |bucket| (text(group, "/name"), bucket)))
        .filter_map(|(group, bucket)| {
            let left = bucket["remaining_fraction"].as_f64()?;
            let span = match text(bucket, "/window") {
                "weekly" => "7 days",
                _ => text(bucket, "/name").trim_end_matches(" Remaining"),
            };
            Some(LimitWindow {
                id: text(bucket, "/id").to_owned(),
                name: format!("{span}, {}", group.trim_end_matches(" Models")),
                used: (1.0 - left) * 100.0,
                resets_at: iso_time::millis(text(bucket, "/reset_time")),
                is_reached: left <= 0.0,
            })
        })
        .collect();
    Limits { plan: None, windows }
}

struct Antigravity;

impl Dialect for Antigravity {
    fn takes_more(&self) -> bool {
        true
    }

    fn commands_outlive_prompt(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::{Value, json};

    use super::{
        super::protocol::{Event, Output, Prompt, Protocol, ToolKind},
        *,
    };

    #[test]
    fn reads_what_is_left_of_the_plan() {
        let bucket = |id: &str, window: &str, left: Value| {
            json!({ "id": id, "name": "Weekly Limit Remaining", "window": window, "remaining_fraction": left, "reset_time": "1970-01-01T00:00:01Z" })
        };
        let buckets = [bucket("a", "weekly", json!(0.75)), bucket("b", "new", json!(0)), bucket("c", "weekly", Value::Null)];
        let answer = json!({ "command": { "data": { "groups": [{ "name": "Gemini Models", "buckets": buckets }] } } });
        let limits = read_limits(&answer);
        let short: Vec<_> = limits.windows.iter().map(|w| (w.name.as_str(), w.used, w.resets_at, w.is_reached)).collect();
        assert_eq!(short, [("7 days, Gemini", 25.0, Some(1000), false), ("Weekly Limit, Gemini", 100.0, Some(1000), true)]);
        assert!(read_limits(&json!({ "response": "No quota" })).windows.is_empty());
    }

    /// Asks no model: `cargo test limits_of_the_installed -- --ignored --nocapture`
    #[test]
    #[ignore = "needs Antigravity on this machine"]
    fn limits_of_the_installed_one() {
        let limits = limits(&driver(), &std::env::temp_dir()).unwrap();
        println!("{limits:?}");
        assert!(!limits.windows.is_empty());
    }

    /// The shapes are from the tests of T3 Code, because it was never run here.
    fn running() -> Acp {
        let mut agent = Acp::new(Path::new("/app"), "Antigravity", Box::new(Antigravity));
        let mut out = Output::default();
        agent.start(&mut out);
        agent.prompt(Prompt { model: Some("high".into()), ..Prompt::default() }, &mut out);
        let version = json!({ "name": "Antigravity ACP Server", "version": "1.5.11" });
        receive(&mut agent, json!({ "id": 1, "result": { "protocolVersion": 1, "agentInfo": version } }));
        let model = receive(&mut agent, json!({ "id": 2, "result": { "sessionId": "S",
            "modes": { "currentModeId": "default", "availableModes": [{ "id": "default", "name": "Default" }, { "id": "plan", "name": "Plan" }] },
            "models": { "currentModelId": "low", "availableModels": [{ "modelId": "low", "name": "Low" }, { "modelId": "high", "name": "High" }] },
            "configOptions": [{ "id": "model", "name": "Model", "category": "model", "type": "select", "currentValue": "low",
                "options": [{ "value": "low", "name": "Low" }, { "value": "high", "name": "High" }] }] } }));
        assert_eq!(model.messages[0]["params"]["configId"], "model");
        assert_eq!(receive(&mut agent, json!({ "id": 3, "result": {} })).messages[0]["method"], "session/prompt");
        agent
    }

    fn receive(agent: &mut Acp, message: Value) -> Output {
        let mut out = Output::default();
        agent.receive(&message, &mut out);
        out
    }

    fn update(update: Value) -> Value {
        json!({ "method": "session/update", "params": { "sessionId": "S", "update": update } })
    }

    fn command(input: Value) -> Value {
        update(json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "Run command", "kind": "execute",
            "status": "in_progress", "rawInput": input }))
    }

    const ANSWERED: &str = r#"{ "id": 4, "result": { "stopReason": "end_turn" } }"#;

    #[test]
    fn a_command_outlives_the_answer_to_the_prompt() {
        let mut agent = running();
        let start = Event::ToolStart { id: "t".into(), kind: ToolKind::Run, target: "make".into() };
        assert_eq!(receive(&mut agent, command(json!({ "CommandLine": "make", "Cwd": "/app" }))).events, [start]);
        let usage = || update(json!({ "sessionUpdate": "usage_update", "used": 9000, "size": 1048576 }));
        assert!(receive(&mut agent, serde_json::from_str(ANSWERED).unwrap()).events.is_empty());
        assert!(!receive(&mut agent, usage()).events.contains(&Event::Done), "the command still runs");
        assert_eq!(agent.patience(), None);
        let end = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "completed" });
        assert_eq!(receive(&mut agent, update(end)).events.len(), 1);
        let text = json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "Built." } });
        assert_eq!(receive(&mut agent, update(text)).events, [Event::Text { text: "Built.".into() }]);
        let context = Event::Context { used: 9000, size: Some(1_048_576) };
        assert_eq!(receive(&mut agent, usage()).events, [context, Event::Done]);
    }

    #[test]
    fn a_second_prompt_takes_the_place_of_the_first() {
        let mut agent = running();
        let mut out = Output::default();
        assert!(agent.steer(&Prompt::default(), &mut out));
        assert_eq!(out.messages[0]["method"], "session/prompt");
        assert_eq!(receive(&mut agent, serde_json::from_str(ANSWERED).unwrap()).events, [Event::Steered]);
        let answered = json!({ "id": 5, "result": { "stopReason": "end_turn" } });
        assert_eq!(receive(&mut agent, answered).events, [Event::Done]);
    }

    #[test]
    fn a_server_does_not_keep_the_reply_open() {
        let mut agent = running();
        receive(&mut agent, command(json!({ "CommandLine": "serve", "IsDaemon": true })));
        assert_eq!(receive(&mut agent, serde_json::from_str(ANSWERED).unwrap()).events, [Event::Done]);
    }
}
