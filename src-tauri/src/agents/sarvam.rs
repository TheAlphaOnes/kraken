//! Sarvam Code, through the Agent Client Protocol.
//! <https://www.sarvam.ai/products/coding-agents>

use super::{
    acp::{self, Acp, Plain},
    child_files::ChildFiles,
    credit::Credit,
    driver::{Driver, Login},
    history,
    tasks::logs::Logs,
};

pub fn driver() -> Driver {
    Driver {
        id: "sarvam".to_owned(),
        name: "Sarvam Code".to_owned(),
        program: "sarvam-code".to_owned(),
        args: vec!["acp".to_owned()],
        environment: Vec::new(),
        hidden_environment: Vec::new(),
        login: Some(Login { check: &["login", "status"], command: "sarvam-code login".to_owned(), far_command: None }),
        install_url: Some("https://www.sarvam.ai/products/coding-agents".to_owned()),
        install_command: None,
        // It rewrites each `git commit` and `gh pr`, so a note alone cannot stop its line.
        credit: Credit::NoteAnd(&["-c", "commit.enabled=false"]),
        tool_time: acp::TOOL_TIME,
        protocol: |driver, root| {
            let files = history::home(driver, "SARVAM_HOME", ".sarvam").ok().map(|home| ChildFiles::sarvam(&home));
            Box::new(Acp::new(root, &driver.name, Box::new(Plain)).with_files(files))
        },
        listing: acp::listing,
        offer: acp::offer,
        limits: None,
        history: Some(history::sarvam),
        past: acp::past_sessions,
        recall: acp::recall,
        task_logs: Some(|driver| history::home(driver, "SARVAM_HOME", ".sarvam").ok().map(Logs::Sarvam)),
        one_shot: None,
    }
}
