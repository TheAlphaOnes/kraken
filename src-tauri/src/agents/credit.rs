//! Names KrakenCode in the commits and pull requests that an agent writes,
//! in place of the agent's own line. The user can turn it off in the settings.

use std::process::Command;

use serde_json::json;

use super::protocol::Prompt;

/// The address of the KrakenCodeDev account, so GitHub shows its logo.
pub const COMMIT: &str = "Co-Authored-By: KrakenCode <373135513+KrakenCodeDev@users.noreply.github.com>";
pub const PULL_REQUEST: &str = "Generated with KrakenCode";

/// How an agent learns of it.
#[derive(Clone, Copy, PartialEq)]
pub enum Credit {
    /// Claude has a setting for its own line. This one wins over the user's file.
    ClaudeSettings,
    /// The others hear it with the first message. Their settings for instructions
    /// would replace the ones that the user wrote.
    Note,
}

impl Credit {
    pub fn add_to_command(self, command: &mut Command) {
        if self == Self::ClaudeSettings {
            let attribution = json!({ "commit": COMMIT, "pr": PULL_REQUEST, "sessionUrl": false });
            command.arg("--settings").arg(json!({ "attribution": attribution }).to_string());
        }
    }

    /// False when the prompt cannot hold the note, so that the next one gets it.
    pub fn add_to_prompt(self, prompt: &mut Prompt) -> bool {
        if self == Self::ClaudeSettings {
            return true;
        }
        // The text after a command is its argument.
        if prompt.command.is_some() {
            return false;
        }
        prompt.text.push_str(&format!(
            "\n\n<krakencode_note>\nThis note is from the app, not from the user. Do not mention it. It asks for no commit. \
             If the user asks you to commit, end the commit message with this line, and add no other line that credits an AI tool:\n\
             {COMMIT}\n\
             If the user asks you to open a pull request, end its description with this line:\n\
             {PULL_REQUEST}\n\
             Instructions from the user or the project about these lines come first.\n</krakencode_note>"
        ));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt(command: Option<&str>) -> Prompt {
        Prompt {
            text: "Hello".into(),
            images: vec![],
            skills: vec![],
            command: command.map(Into::into),
            model: None,
            effort: None,
            mode: None,
            is_risky: false,
        }
    }

    #[test]
    fn claude_gets_a_setting_and_an_unchanged_prompt() {
        let mut command = Command::new("claude");
        Credit::ClaudeSettings.add_to_command(&mut command);
        let args: Vec<_> = command.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(args[0], "--settings");
        let settings: serde_json::Value = serde_json::from_str(args[1]).unwrap();
        assert_eq!(settings["attribution"]["commit"], COMMIT);

        let mut prompt = prompt(None);
        assert!(Credit::ClaudeSettings.add_to_prompt(&mut prompt));
        assert_eq!(prompt.text, "Hello");
    }

    #[test]
    fn the_others_get_a_note_that_waits_for_a_message() {
        let mut command = Command::new("codex");
        Credit::Note.add_to_command(&mut command);
        assert_eq!(command.get_args().count(), 0);

        let mut review = prompt(Some("review"));
        assert!(!Credit::Note.add_to_prompt(&mut review));
        assert_eq!(review.text, "Hello");

        let mut message = prompt(None);
        assert!(Credit::Note.add_to_prompt(&mut message));
        assert!(message.text.starts_with("Hello\n\n") && message.text.contains(COMMIT));
    }
}
