//! Google Antigravity, through the Agent Client Protocol.
//! <https://antigravity.google/docs/ide/extensions/acp/>

use super::{
    acp::{self, Acp, Dialect},
    child_files::ChildFiles,
    credit::Credit,
    driver::Driver,
    tasks::logs::Logs,
};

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
        limits: None,
        history: None,
        past: acp::past_sessions,
        recall: acp::recall,
        task_logs: Some(|_| Some(Logs::Antigravity(std::env::home_dir()?.join(".gemini")))),
        one_shot: None,
    }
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
