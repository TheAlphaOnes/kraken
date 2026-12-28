//! What differs between the agents. A new one is a file like `codex.rs`, or like
//! `antigravity.rs` when it speaks ACP, and an entry in `built_in`.

use std::{
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

use super::{
    antigravity, claude, codex,
    credit::Credit,
    cursor, environment, grok, sarvam,
    history::{Day, Spent},
    opencode,
    past::{PastSession, Said},
    protocol::{Limits, Listing, Offer, Protocol},
    tasks::logs::Logs,
    writer::OneShot,
};
use crate::machines::{places, start};

/// Those that come with the app. The user can add others, see `added.rs`.
pub fn built_in() -> [Driver; 7] {
    [claude::driver(), codex::driver(), opencode::driver(), antigravity::driver(), cursor::driver(), grok::driver(), sarvam::driver()]
}

#[derive(Clone)]
pub struct Driver {
    pub id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub hidden_environment: Vec<&'static str>,
    /// `None` if no login is needed, or if the listing tells.
    pub login: Option<Login>,
    pub install_url: Option<String>,
    /// From its maker, for the terminals of macOS and Linux. Only shown to the user, who runs it.
    pub install_command: Option<&'static str>,
    pub credit: Credit,
    /// How long it waits for a tool of the app.
    pub tool_time: Duration,
    pub protocol: fn(&Driver, &Path) -> Box<dyn Protocol>,
    /// Only asked when the program is there.
    pub listing: fn(&Driver, &Path) -> Result<Listing, String>,
    pub offer: fn(&Driver, &Path) -> Result<Offer, String>,
    /// `None` when the agent does not tell them without the user's login.
    pub limits: Option<fn(&Driver, &Path) -> Result<Limits, String>>,
    /// `None` when the agent keeps no token counts that can be read.
    pub history: Option<fn(&Driver, &Path, &[Day]) -> Result<Vec<Spent>, String>>,
    /// The sessions that it already has for a folder, in any order.
    pub past: fn(&Driver, &Path) -> Result<Vec<PastSession>, String>,
    /// What was said in one of them.
    pub recall: fn(&Driver, &Path, &str) -> Result<Vec<Said>, String>,
    /// `None` when the agent tells what its background tasks print, or where.
    pub task_logs: Option<fn(&Driver) -> Option<Logs>>,
    /// `None` when the agent only knows sessions, see `writer.rs`.
    pub one_shot: Option<OneShot>,
}

#[derive(Clone)]
pub struct Login {
    /// Succeeds when the user is signed in.
    pub check: &'static [&'static str],
    pub command: String,
    /// For a computer without a browser, when that is another one.
    pub far_command: Option<String>,
}

impl Driver {
    pub fn is_installed(&self) -> bool {
        environment::find(&self.program).is_some()
    }

    pub fn list(&self, root: &Path) -> Result<Listing, String> {
        let place = places::of(root);
        let is_there = match &place {
            Some(place) => start::has(place, root, &self.program)?,
            None => self.is_installed(),
        };
        if !is_there {
            return Ok(Listing::Missing {
                install_url: self.install_url.clone(),
                install_command: self.install_command.filter(|_| cfg!(unix) || place.is_some()),
            });
        }
        if let Some(login) = &self.login {
            let status = self
                .program(root)?
                .args(login.check)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|error| format!("Could not start {}: {error}", self.name))?;
            if !status.success() {
                return Ok(Listing::SignedOut { command: Some(login.command.clone()), methods: Vec::new() });
            }
        }
        (self.listing)(self, root)
            .map_err(|error| format!("Could not list the models of {}. {error}", self.name))
    }

    /// The program alone, in the user's environment. When the folder is also on a machine, it runs there.
    pub fn program(&self, root: &Path) -> Result<Command, String> {
        if let Some(place) = places::of(root) {
            if self.id.contains('@') {
                return Err(format!("{} is an account on this computer. Choose another agent, or let the chat work here.", self.name));
            }
            let mut command = start::command(&place, root, &self.program, self.environment.iter().map(|(name, _)| name.as_str()))?;
            command.envs(self.environment.iter().cloned());
            return Ok(command);
        }
        let path = environment::find(&self.program)
            .ok_or_else(|| format!("{} is not installed.", self.name))?;
        let mut command = Command::new(path);
        command.env_clear().envs(environment::variables()).envs(self.environment.iter().cloned());
        for name in &self.hidden_environment {
            command.env_remove(name);
        }
        command.current_dir(environment::plain(root));
        environment::hide_window(&mut command);
        Ok(command)
    }

    /// The program, ready to talk.
    pub fn command(&self, root: &Path) -> Result<Command, String> {
        let mut command = self.program(root)?;
        command.args(&self.args);
        Ok(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Starts the installed agents without a prompt, so it costs nothing.
    /// Run it with `cargo test -- --ignored` after an agent was updated.
    #[test]
    #[ignore = "needs the agents on this machine"]
    fn installed_agents_tell_what_they_offer() {
        let root = std::env::temp_dir();
        std::thread::scope(|scope| {
            for agent in built_in().into_iter().filter(Driver::is_installed) {
                let root = &root;
                scope.spawn(move || {
                    let listing = agent.list(root).unwrap();
                    let Listing::Ready { models, modes } = listing else { panic!("{} is not ready", agent.name) };
                    println!("{}: {} models, first {:?}", agent.name, models.len(), models.first());
                    assert!(models.iter().all(|model| !model.id.is_empty() && !model.name.is_empty()));
                    // Cursor puts the effort into the name of the model.
                    let has_efforts = models.iter().any(|model| model.efforts.len() > 1);
                    assert!(has_efforts || agent.id == "cursor", "{} has no efforts", agent.name);
                    println!("{}: modes {:?}", agent.name, modes.iter().map(|mode| &mode.name).collect::<Vec<_>>());
                    assert_eq!(modes.iter().filter(|mode| mode.is_default).count(), 1);
                    assert!(modes.iter().all(|mode| !(mode.is_default && mode.is_risky)));
                    let Offer { skills, commands } = (agent.offer)(&agent, root).unwrap();
                    println!("{}: {} skills, {} commands", agent.name, skills.len(), commands.len());
                    assert!(skills.iter().all(|skill| !skill.id.is_empty()));
                    assert!(!commands.is_empty() && commands.iter().all(|command| !command.id.is_empty()));
                });
            }
        });
    }

    /// OpenCode stands in for the agents that the user can add.
    #[test]
    #[ignore = "needs OpenCode on this machine"]
    fn an_agent_tells_everything_through_the_protocol_alone() {
        let (driver, root) = (opencode::driver(), std::env::temp_dir());
        let listing = super::super::acp::listing(&driver, &root).unwrap();
        let Listing::Ready { models, modes } = listing else { panic!("{listing:?}") };
        println!("{} models, modes {modes:?}", models.len());
        assert_eq!(models.iter().filter(|model| model.is_default).count(), 1);
        let offer = super::super::acp::offer(&driver, &root).unwrap();
        println!("{} commands", offer.commands.len());
        assert!(!offer.commands.is_empty());
    }
}
