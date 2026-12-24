//! Cursor's own agent, through the Agent Client Protocol. Cursor is now Grok
//! Build, see `grok.rs`, but its program still works for those who have it.

use super::{acp, credit::Credit, driver::Driver};

pub fn driver() -> Driver {
    Driver {
        id: "cursor".to_owned(),
        name: "Cursor".to_owned(),
        program: "cursor-agent".to_owned(),
        args: vec!["acp".to_owned()],
        environment: Vec::new(),
        hidden_environment: &[],
        // It tells when a session is opened.
        login: None,
        install_url: Some("https://cursor.com/docs/cli/acp".to_owned()),
        install_command: Some("curl -fsSL https://cursor.com/install | bash"),
        credit: Credit::Note,
        protocol: acp::protocol,
        listing: acp::listing,
        offer: acp::offer,
        limits: None,
        history: None,
    }
}
