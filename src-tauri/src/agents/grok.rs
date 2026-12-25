//! Grok Build, which was Cursor before, through the Agent Client Protocol.
//! <https://docs.grok.com/build/cli/headless-scripting>

use serde_json::{Value, json};

use super::{
    acp::{self, Acp, Dialect},
    credit::Credit,
    driver::Driver,
    environment,
    protocol::{list, text},
};

const KEY: &str = "XAI_API_KEY";

pub fn driver() -> Driver {
    Driver {
        id: "grok".to_owned(),
        name: "Grok Build".to_owned(),
        program: "grok".to_owned(),
        // An update while it runs would end the chat.
        args: ["--no-auto-update", "agent", "stdio"].map(str::to_owned).into(),
        environment: Vec::new(),
        hidden_environment: Vec::new(),
        // It tells when a session is opened.
        login: None,
        install_url: Some("https://x.ai/cli".to_owned()),
        install_command: Some("curl -fsSL https://x.ai/cli/install.sh | bash"),
        credit: Credit::Note,
        tool_time: acp::TOOL_TIME,
        protocol: |driver, root| Box::new(Acp::new(root, &driver.name, Grok::new())),
        listing: |driver, root| acp::listing_as(driver, root, Grok::new()),
        offer: |driver, root| acp::offer_as(driver, root, Grok::new()),
        limits: None,
        history: None,
        past: acp::past_sessions,
        recall: acp::recall,
        task_logs: None,
        one_shot: None,
    }
}

struct Grok {
    has_key: bool,
}

impl Grok {
    fn new() -> Box<Self> {
        Box::new(Self { has_key: environment::variables().contains_key(KEY) })
    }
}

impl Dialect for Grok {
    /// It keeps the login itself. KrakenCode only says to use it.
    fn known_login(&self, answer: &Value) -> Option<Value> {
        let offers = |id: &&str| list(answer, "/authMethods").iter().any(|method| text(method, "/id") == *id);
        let ways = [self.has_key.then_some("xai.api_key"), Some("cached_token")];
        let method = ways.into_iter().flatten().find(offers)?;
        Some(json!({ "methodId": method, "_meta": { "headless": true } }))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        super::protocol::{Output, Prompt, Protocol},
        *,
    };

    /// The shapes are from the documentation, because it was never run here.
    fn after_start(has_key: bool, methods: Value) -> Value {
        let mut agent = Acp::new(Path::new("/app"), "Grok Build", Box::new(Grok { has_key }));
        let mut out = Output::default();
        agent.start(&mut out);
        agent.prompt(Prompt::default(), &mut out);
        let mut out = Output::default();
        agent.receive(&json!({ "id": 1, "result": { "protocolVersion": 1, "authMethods": methods } }), &mut out);
        out.messages.remove(0)
    }

    #[test]
    fn uses_the_login_of_the_user() {
        let both = json!([{ "id": "cached_token" }, { "id": "xai.api_key" }]);
        let login = after_start(false, both.clone());
        assert_eq!((&login["method"], &login["params"]["methodId"]), (&json!("authenticate"), &json!("cached_token")));
        assert_eq!(after_start(true, both)["params"]["methodId"], "xai.api_key");
        assert_eq!(after_start(true, json!([{ "id": "browser" }]))["method"], "session/new");
    }
}
