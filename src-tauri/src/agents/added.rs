//! The agents that the user added. Rust keeps what each one runs, so the page
//! can only name one that the user agreed to in a dialog of the system.

use std::{
    env, fs,
    io::{ErrorKind, Write},
    path::PathBuf,
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, async_runtime::spawn_blocking};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use super::{
    accounts,
    acp,
    credit::Credit,
    driver::{Driver, built_in},
};

pub use super::acp::quote;

const FILE: &str = "agents.json";
const LONGEST_NAME: usize = 60;
const LONGEST_WORD: usize = 4096;
const MOST_WORDS: usize = 64;

/// Held while the file is read and written again.
static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Added {
    pub id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    /// Can hold keys, so it is never shown or logged.
    pub environment: Vec<(String, String)>,
    pub website: Option<String>,
    /// An SVG in one color. Only those of the public list have one.
    #[serde(default)]
    pub icon: Option<String>,
}

/// What the page may know about one.
#[derive(Debug, Serialize)]
pub struct AddedInfo {
    id: String,
    name: String,
    command: String,
    icon: Option<String>,
}

impl Added {
    pub fn command(&self) -> String {
        let words = [&self.program].into_iter().chain(&self.args);
        words.map(|word| quote(word)).collect::<Vec<_>>().join(" ")
    }

    /// The page and the registry are not trusted to send something sound.
    pub fn check(&self) -> Result<(), String> {
        let is_clean = |text: &str| text.len() <= LONGEST_WORD && !text.chars().any(is_hidden);
        if self.name.trim().is_empty() || self.name.chars().count() > LONGEST_NAME || !is_clean(&self.name) {
            return Err(format!("The name needs 1 to {LONGEST_NAME} characters."));
        }
        if self.program.trim().is_empty() || !is_clean(&self.program) {
            return Err("Enter the program that starts the agent.".to_owned());
        }
        if self.args.len() > MOST_WORDS || !self.args.iter().all(|arg| is_clean(arg)) {
            return Err("The arguments are too long, or have characters that cannot be shown.".to_owned());
        }
        let is_name = |name: &str| {
            !name.starts_with(|letter: char| letter.is_ascii_digit())
                && !name.is_empty()
                && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
        };
        let is_sound = |(name, value): &(String, String)| is_name(name) && is_clean(value);
        if self.environment.len() > MOST_WORDS || !self.environment.iter().all(is_sound) {
            return Err("Write each variable as NAME=value.".to_owned());
        }
        Ok(())
    }

    fn driver(self) -> Driver {
        Driver {
            id: self.id,
            name: self.name,
            program: self.program,
            args: self.args,
            environment: self.environment,
            hidden_environment: Vec::new(),
            login: None,
            install_url: self.website,
            install_command: None,
            credit: Credit::Note,
            tool_time: acp::TOOL_TIME,
            protocol: acp::protocol,
            listing: acp::listing,
            offer: acp::offer,
            limits: None,
            history: None,
            past: acp::past_sessions,
            recall: acp::recall,
            task_logs: None,
            one_shot: None,
        }
    }
}

/// Control characters and those that change the direction of text could make the
/// dialog show another command than the one that runs.
pub fn is_hidden(letter: char) -> bool {
    letter.is_control() || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub fn find(app: &AppHandle, id: &str) -> Result<Driver, String> {
    if let Some(account) = accounts::find(app, id) {
        return account;
    }
    if let Some(driver) = built_in().into_iter().find(|driver| driver.id == id) {
        return Ok(driver);
    }
    let added = list(app)?.into_iter().find(|agent| agent.id == id);
    added.map(Added::driver).ok_or_else(|| "This agent was removed.".to_owned())
}

fn place(app: &AppHandle) -> Result<PathBuf, String> {
    let folder = app.path().app_config_dir().map_err(|error| error.to_string())?;
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    Ok(folder.join(FILE))
}

pub fn list(app: &AppHandle) -> Result<Vec<Added>, String> {
    match fs::read_to_string(place(app)?) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| format!("The list of added agents is damaged: {error}")),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("Could not read the added agents: {error}")),
    }
}

/// Reads the list, changes it and writes it, as one step.
fn change(app: &AppHandle, work: impl FnOnce(&mut Vec<Added>)) -> Result<(), String> {
    let _changing = CHANGING.lock().map_err(|error| error.to_string())?;
    let mut agents = list(app)?;
    work(&mut agents);
    let text = serde_json::to_string_pretty(&agents).map_err(|error| error.to_string())?;
    let place = place(app)?;
    let draft = place.with_extension("json.new");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // It can hold keys, so only the user may read it.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(&draft)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&draft, &place))
        .map_err(|error| format!("Could not save the added agents: {error}"))
}

/// Asks the user, in a dialog that the page cannot answer. False after a cancel.
pub async fn add(app: AppHandle, agent: Added, note: &str) -> Result<bool, String> {
    agent.check()?;
    let variables: Vec<&str> = agent.environment.iter().map(|(name, _)| name.as_str()).collect();
    let variables = if variables.is_empty() {
        String::new()
    } else {
        format!("\n\nIt sets these variables: {}.", variables.join(", "))
    };
    let question = format!(
        "KrakenCode will run this program, which can use your files and your account:\n\n{}{variables}\n\n{note}Only add an agent that you trust.",
        agent.command()
    );
    let dialog = app
        .dialog()
        .message(question)
        .title(format!("Add {}?", agent.name))
        .buttons(MessageDialogButtons::OkCancelCustom("Add".to_owned(), "Cancel".to_owned()));
    spawn_blocking(move || {
        if !dialog.blocking_show() {
            return Ok(false);
        }
        change(&app, |agents| match agents.iter_mut().find(|known| known.id == agent.id) {
            Some(known) => *known = agent,
            None => agents.push(agent),
        })?;
        Ok(true)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Puts the folder of the user in the place of `~`. No shell looks at it, so nothing else would do this.
pub fn with_home(program: &str) -> String {
    match (program.strip_prefix("~/"), env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest).to_string_lossy().into_owned(),
        _ => program.to_owned(),
    }
}

/// Such as `custom-my-agent`. Counts on when it is taken.
fn new_id(name: &str, taken: &[Added]) -> String {
    let letters = name.to_lowercase().chars().map(|letter| if letter.is_alphanumeric() { letter } else { '-' }).collect::<String>();
    let id = format!("custom-{}", letters.trim_matches('-'));
    let is_free = |id: &String| !taken.iter().any(|agent| agent.id == *id);
    let mut others = (2..).map(|count| format!("{id}-{count}"));
    if is_free(&id) { id } else { others.find(is_free).unwrap_or(id) }
}

#[tauri::command]
pub async fn agent_added(app: AppHandle) -> Result<Vec<AddedInfo>, String> {
    let info = |agent: Added| AddedInfo { command: agent.command(), id: agent.id, name: agent.name, icon: agent.icon };
    Ok(list(&app)?.into_iter().map(info).collect())
}

/// Adds an agent that the user described. False when they changed their mind.
#[tauri::command]
pub async fn agent_add(
    app: AppHandle,
    name: String,
    program: String,
    args: Vec<String>,
    environment: Vec<(String, String)>,
) -> Result<bool, String> {
    let program = with_home(program.trim());
    let name = name.trim().to_owned();
    let id = new_id(&name, &list(&app)?);
    add(app, Added { id, name, program, args, environment, website: None, icon: None }, "").await
}

#[tauri::command]
pub async fn agent_remove(app: AppHandle, agent: String) -> Result<(), String> {
    change(&app, |agents| agents.retain(|known| known.id != agent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent() -> Added {
        Added {
            id: "custom-a".into(),
            name: "A".into(),
            program: "a".into(),
            args: vec!["--say".into(), "two words".into()],
            environment: vec![("KEY".into(), "secret".into())],
            website: None,
            icon: None,
        }
    }

    #[test]
    fn shows_the_command_without_the_secrets() {
        assert_eq!(agent().command(), "a --say 'two words'");
        assert!(agent().check().is_ok());
    }

    #[test]
    fn refuses_what_the_dialog_could_not_show() {
        assert!(Added { args: vec!["a\nb".into()], ..agent() }.check().is_err());
        assert!(Added { program: "a\u{202e}b".into(), ..agent() }.check().is_err());
        assert!(Added { program: " ".into(), ..agent() }.check().is_err());
        assert!(Added { environment: vec![("A B".into(), "1".into())], ..agent() }.check().is_err());
    }

    #[test]
    fn two_agents_can_have_the_same_name() {
        let first = Added { id: new_id("My agent", &[]), ..agent() };
        assert_eq!(first.id, "custom-my-agent");
        assert_eq!(new_id("My agent", &[first]), "custom-my-agent-2");
    }
}
