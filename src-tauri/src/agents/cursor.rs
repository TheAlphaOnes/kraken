//! Cursor's own agent, through the Agent Client Protocol. Cursor is now Grok
//! Build, see `grok.rs`, but its program still works for those who have it.

use super::{acp, credit::Credit, driver::Driver, tasks::logs::Logs};

pub fn driver() -> Driver {
    Driver {
        id: "cursor".to_owned(),
        name: "Cursor".to_owned(),
        program: "cursor-agent".to_owned(),
        // It opens no folder that it does not trust, and can only ask in a terminal.
        // The user chose this one in the folder dialog. It still asks before it acts.
        args: ["--trust", "acp"].map(str::to_owned).into(),
        environment: Vec::new(),
        hidden_environment: Vec::new(),
        // It tells when a session is opened.
        login: None,
        install_url: Some("https://cursor.com/docs/cli/acp".to_owned()),
        install_command: Some("curl -fsSL https://cursor.com/install | bash"),
        credit: Credit::Note,
        tool_time: acp::TOOL_TIME,
        protocol: acp::protocol,
        listing: acp::listing,
        offer: acp::offer,
        limits: None,
        history: None,
        past: acp::past_sessions,
        recall: acp::recall,
        task_logs: Some(|_| Some(Logs::Cursor(std::env::home_dir()?.join(".cursor")))),
        one_shot: None,
    }
}
