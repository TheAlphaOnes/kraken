//! What differs between the agents. A new one is a file like `codex.rs` and an
//! entry in `AGENTS`.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use serde::Serialize;

use super::{
    claude::CLAUDE,
    codex::CODEX,
    credit::Credit,
    environment,
    opencode::OPENCODE,
    protocol::{Mode, Model, Offer, Protocol},
};

static AGENTS: [Driver; 3] = [CLAUDE, CODEX, OPENCODE];

pub struct Driver {
    pub id: &'static str,
    pub name: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub environment: &'static [(&'static str, &'static str)],
    pub hidden_environment: &'static [&'static str],
    /// Succeeds when the user is signed in. `None` if no login is needed.
    pub login_check: Option<&'static [&'static str]>,
    pub login_command: &'static str,
    pub install_url: &'static str,
    pub credit: Credit,
    pub protocol: fn(&Path) -> Box<dyn Protocol>,
    pub models: fn(&Driver, &Path) -> Result<Vec<Model>, String>,
    pub modes: fn(&Driver, &Path) -> Result<Vec<Mode>, String>,
    pub offer: fn(&Driver, &Path) -> Result<Offer, String>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AgentState {
    Ready,
    Missing { install_url: &'static str },
    SignedOut { command: &'static str },
}

impl Driver {
    pub fn find(id: &str) -> Result<&'static Self, String> {
        AGENTS
            .iter()
            .find(|agent| agent.id == id)
            .ok_or_else(|| format!("KrakenCode does not know the agent “{id}”."))
    }

    pub fn state(&self, root: &Path) -> Result<AgentState, String> {
        if environment::find(self.program).is_none() {
            return Ok(AgentState::Missing { install_url: self.install_url });
        }
        let Some(check) = self.login_check else { return Ok(AgentState::Ready) };
        let status = self
            .program(root)?
            .args(check)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| format!("Could not start {}: {error}", self.name))?;
        Ok(if status.success() {
            AgentState::Ready
        } else {
            AgentState::SignedOut { command: self.login_command }
        })
    }

    /// The program alone, in the user's environment.
    pub fn program(&self, root: &Path) -> Result<Command, String> {
        let path = environment::find(self.program)
            .ok_or_else(|| format!("{} is not installed.", self.name))?;
        let mut command = Command::new(path);
        command.env_clear().envs(environment::variables()).envs(self.environment.iter().copied());
        for name in self.hidden_environment {
            command.env_remove(name);
        }
        command.current_dir(root);
        Ok(command)
    }

    /// The program, ready to talk.
    pub fn command(&self, root: &Path) -> Result<Command, String> {
        let mut command = self.program(root)?;
        command.args(self.args);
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
            for agent in &AGENTS {
                let root = &root;
                scope.spawn(move || {
                    let state = agent.state(root).unwrap();
                    assert!(matches!(state, AgentState::Ready), "{} is not ready", agent.name);
                    let models = (agent.models)(agent, root).unwrap();
                    println!("{}: {} models, first {:?}", agent.name, models.len(), models.first());
                    assert!(models.iter().all(|model| !model.id.is_empty() && !model.name.is_empty()));
                    assert!(models.iter().any(|model| model.efforts.len() > 1), "{} has no efforts", agent.name);
                    let modes = (agent.modes)(agent, root).unwrap();
                    println!("{}: modes {:?}", agent.name, modes.iter().map(|mode| &mode.name).collect::<Vec<_>>());
                    assert_eq!(modes.iter().filter(|mode| mode.is_default).count(), 1);
                    assert!(modes.iter().all(|mode| !(mode.is_default && mode.is_risky)));
                    let Offer { skills, commands } = (agent.offer)(agent, root).unwrap();
                    println!("{}: {} skills, {} commands", agent.name, skills.len(), commands.len());
                    assert!(skills.iter().all(|skill| !skill.id.is_empty()));
                    assert!(!commands.is_empty() && commands.iter().all(|command| !command.id.is_empty()));
                });
            }
        });
    }
}
