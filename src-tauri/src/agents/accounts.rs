//! More accounts of the user for one agent, such as one for work. An account is
//! a folder that the agent uses in place of its usual one, which its maker
//! supports. So it has its own login, settings and history, and the agent signs in
//! by itself: KrakenCode never reads or copies a login.
//!
//! The user chooses the account of a chat. Nothing here changes to another one when
//! a limit is reached, and `others_of` keeps them from working for each other,
//! because the makers do not allow to get around a limit.

use std::{fs, path::PathBuf, process::Stdio, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, async_runtime::spawn_blocking};

use super::{
    acp::quote,
    driver::{Driver, built_in},
};

const FILE: &str = "accounts.json";
const FOLDER: &str = "accounts";
const LONGEST_NAME: usize = 30;
/// Stands between the id of the agent and the one of the account.
const MARK: char = '@';

/// Held while the file is read and written again.
static CHANGING: Mutex<()> = Mutex::new(());

/// An agent whose maker supports a folder for each account.
struct Kind {
    agent: &'static str,
    /// <https://code.claude.com/docs/en/authentication>, <https://learn.chatgpt.com/docs/auth>
    folder: &'static str,
    /// With one of these in the environment, every account would be the same.
    keys: &'static [&'static str],
    logout: &'static [&'static str],
}

const KINDS: [Kind; 2] = [
    Kind {
        agent: "claude",
        folder: "CLAUDE_CONFIG_DIR",
        keys: &["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"],
        logout: &["auth", "logout"],
    },
    Kind {
        agent: "codex",
        folder: "CODEX_HOME",
        keys: &["OPENAI_API_KEY", "CODEX_API_KEY", "CODEX_ACCESS_TOKEN"],
        logout: &["logout"],
    },
];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Account {
    /// Such as `claude@work`.
    id: String,
    name: String,
}

/// The id of the agent that an account belongs to.
fn agent_of(id: &str) -> &str {
    id.split(MARK).next().unwrap_or(id)
}

fn is_account(id: &str) -> bool {
    id.contains(MARK) && KINDS.iter().any(|kind| kind.agent == agent_of(id))
}

/// Those that may work for `agent`. Never an account next to its own agent, and
/// never one that the user did not choose for this chat.
pub fn others_of<'a>(agent: &'a str, others: &'a [String]) -> impl Iterator<Item = &'a String> {
    others.iter().filter(move |other| !is_account(other) && agent_of(other) != agent_of(agent))
}

fn config_folder(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|error| error.to_string())
}

/// The id is from the list, where `new_id` made it, so it is a sound name.
fn folder_of(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(config_folder(app)?.join(FOLDER).join(id))
}

fn list(app: &AppHandle) -> Result<Vec<Account>, String> {
    let file = config_folder(app)?.join(FILE);
    if !file.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(file).map_err(|error| format!("Could not read the accounts: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("The list of accounts is damaged: {error}"))
}

fn save(app: &AppHandle, accounts: &[Account]) -> Result<(), String> {
    let folder = config_folder(app)?;
    let draft = folder.join(format!("{FILE}.new"));
    let text = serde_json::to_string_pretty(accounts).map_err(|error| error.to_string())?;
    fs::create_dir_all(&folder)
        .and_then(|()| fs::write(&draft, text))
        .and_then(|()| fs::rename(&draft, folder.join(FILE)))
        .map_err(|error| format!("Could not save the accounts: {error}"))
}

/// `None` when the id is not one of an account.
pub fn find(app: &AppHandle, id: &str) -> Option<Result<Driver, String>> {
    is_account(id).then(|| {
        let account = list(app)?.into_iter().find(|account| account.id == id);
        let account = account.ok_or("This account was removed.")?;
        let folder = folder_of(app, id)?;
        driver(account, folder).ok_or_else(|| "This account was removed.".to_owned())
    })
}

fn driver(account: Account, folder: PathBuf) -> Option<Driver> {
    let kind = KINDS.iter().find(|kind| kind.agent == agent_of(&account.id))?;
    let mut driver = built_in().into_iter().find(|driver| driver.id == kind.agent)?;
    let folder = folder.to_string_lossy().into_owned();
    if let Some(login) = &mut driver.login {
        login.command = with_variable(kind.folder, &folder, &login.command);
    }
    driver.environment.push((kind.folder.to_owned(), folder));
    driver.hidden_environment.extend(kind.keys);
    driver.name = format!("{} ({})", driver.name, account.name);
    driver.id = account.id;
    Some(driver)
}

/// For the shell of a terminal, which the user sees and runs.
fn with_variable(name: &str, value: &str, command: &str) -> String {
    if cfg!(windows) {
        format!("set \"{name}={value}\" && {command}")
    } else {
        format!("env {name}={} {command}", quote(value))
    }
}

fn new_id(agent: &str, name: &str, taken: &[Account]) -> String {
    let letters: String =
        name.to_lowercase().chars().map(|letter| if letter.is_ascii_alphanumeric() { letter } else { '-' }).collect();
    let id = format!("{agent}{MARK}{}", letters.trim_matches('-'));
    let is_free = |id: &String| !id.ends_with(MARK) && !taken.iter().any(|account| account.id == *id);
    let mut others = (2..).map(|count| format!("{id}-{count}"));
    if is_free(&id) { id } else { others.find(is_free).unwrap_or(id) }
}

#[tauri::command]
pub async fn agent_accounts(app: AppHandle) -> Result<Vec<Account>, String> {
    list(&app)
}

/// Makes the folder. The user then signs in there.
#[tauri::command]
pub async fn agent_add_account(app: AppHandle, agent: String, name: String) -> Result<(), String> {
    let name = name.trim().to_owned();
    if name.is_empty() || name.chars().count() > LONGEST_NAME || name.chars().any(char::is_control) {
        return Err(format!("The name needs 1 to {LONGEST_NAME} characters."));
    }
    if !KINDS.iter().any(|kind| kind.agent == agent) {
        return Err("This agent has only one account.".to_owned());
    }
    let _changing = CHANGING.lock().map_err(|error| error.to_string())?;
    let mut accounts = list(&app)?;
    if accounts.iter().any(|account| agent_of(&account.id) == agent && account.name == name) {
        return Err(format!("There is an account with the name “{name}”."));
    }
    let id = new_id(&agent, &name, &accounts);
    let folder = folder_of(&app, &id)?;
    fs::create_dir_all(&folder).map_err(|error| format!("Could not make the folder of the account: {error}"))?;
    // The agent keeps its login in it.
    #[cfg(unix)]
    fs::set_permissions(&folder, std::os::unix::fs::PermissionsExt::from_mode(0o700)).map_err(|error| error.to_string())?;
    accounts.push(Account { id, name });
    save(&app, &accounts)
}

/// Signs out, and moves the folder with the history to the Trash.
#[tauri::command]
pub async fn agent_remove_account(app: AppHandle, account: String) -> Result<(), String> {
    spawn_blocking(move || {
        let _changing = CHANGING.lock().map_err(|error| error.to_string())?;
        let mut accounts = list(&app)?;
        let position = accounts.iter().position(|known| known.id == account).ok_or("This account was removed.")?;
        let folder = folder_of(&app, &account)?;
        let known = accounts.remove(position);
        if folder.exists() {
            sign_out(known, folder.clone())?;
            trash::delete(&folder).map_err(|error| format!("Could not move the account to the Trash: {error}"))?;
        }
        save(&app, &accounts)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The login can be in the keychain of the system, where only the agent finds it.
fn sign_out(account: Account, folder: PathBuf) -> Result<(), String> {
    let kind = KINDS.iter().find(|kind| kind.agent == agent_of(&account.id));
    let (Some(kind), Some(driver)) = (kind, driver(account, folder.clone())) else { return Ok(()) };
    let run = |args: &[&str]| {
        let mut command = driver.program(&folder)?;
        command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command.status().map_err(|error| error.to_string())
    };
    // Without its program, or without a login, there is nothing to sign out of.
    let Some(login) = driver.login.as_ref().filter(|_| driver.is_installed()) else { return Ok(()) };
    if run(login.check)?.success() && !run(kind.logout)?.success() {
        return Err(format!("{} could not sign out. Sign out in a terminal, then remove it again.", driver.name));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(agent: &str) -> Account {
        Account { id: new_id(agent, "Work", &[]), name: "Work".into() }
    }

    #[test]
    fn an_account_is_its_agent_in_another_folder() {
        let driver = driver(work("claude"), "/a b/claude@work".into()).unwrap();
        assert_eq!((driver.id.as_str(), driver.name.as_str()), ("claude@work", "Claude (Work)"));
        assert!(driver.environment.contains(&("CLAUDE_CONFIG_DIR".into(), "/a b/claude@work".into())));
        assert!(driver.hidden_environment.contains(&"ANTHROPIC_API_KEY"));
        #[cfg(unix)]
        assert_eq!(driver.login.unwrap().command, "env CLAUDE_CONFIG_DIR='/a b/claude@work' claude auth login");
    }

    #[test]
    fn accounts_never_work_for_each_other() {
        let all = ["claude", "claude@work", "codex", "codex@work", "custom-a"].map(str::to_owned);
        let names = |agent: &str| others_of(agent, &all).cloned().collect::<Vec<_>>();
        assert_eq!(names("claude"), ["codex", "custom-a"]);
        assert_eq!(names("claude@work"), ["codex", "custom-a"]);
        assert_eq!(names("custom-a"), ["claude", "codex"]);
    }

    #[test]
    fn an_id_is_a_sound_folder() {
        assert_eq!(new_id("codex", "../Über me", &[]), "codex@ber-me");
        assert_eq!(new_id("codex", "工作", &[]), "codex@-2");
        assert_eq!(new_id("codex", "work", &[work("codex")]), "codex@work-2");
    }

    /// Both makers keep the login of each folder apart. Reads no login.
    #[test]
    #[ignore = "needs Claude and Codex on this machine"]
    fn a_new_account_is_signed_out() {
        for agent in ["claude", "codex"] {
            let folder = std::env::temp_dir().join(format!("kraken-account-{agent}"));
            fs::create_dir_all(&folder).unwrap();
            let listing = driver(work(agent), folder.clone()).unwrap().list(&folder).unwrap();
            assert!(matches!(listing, super::super::protocol::Listing::SignedOut { .. }), "{agent}");
        }
    }
}
