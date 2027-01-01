//! The tool servers of the user (Model Context Protocol). They are set up once, here, and
//! every agent gets them. Rust keeps what each one runs, and asks in a dialog of the system
//! before that changes, because the page is not trusted. The values are only in the keychain.

mod address;
mod browser;
pub mod curl;
mod found;
mod relay;
pub mod sign_in;
mod upstream;
pub mod vault;

use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, Url, async_runtime::spawn_blocking};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_opener::OpenerExt;

use crate::{
    agents::{
        Driver,
        OWN_NAME,
        added::{self, is_hidden, quote},
    },
    project::{Projects, trust::nowhere},
};
use browser::Browser;
use upstream::{AllSeen, Seen, Tool};
use vault::Values;

pub use browser::ID as BROWSER;
pub use found::is_managed;
pub use relay::Relay;

const FILE: &str = "servers.json";
const LONGEST_NAME: usize = 40;
const LONGEST_WORD: usize = 4096;
/// Some values are whole files with a key.
const LONGEST_VALUE: usize = 32 * 1024;
const MOST_WORDS: usize = 64;
/// More do not fit in one dialog.
const MOST_AT_ONCE: usize = 8;
const QUIT_TIME: Duration = Duration::from_millis(300);
const GONE: &str = "This server was removed.";

/// Held while the file is read and written again.
static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Runs {
    Command { program: String, args: Vec<String> },
    /// Streamable HTTP.
    Address { url: String },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    /// What the agents call it.
    pub name: String,
    pub runs: Runs,
    /// The names of its variables, or of its headers.
    pub values: Vec<String>,
    pub is_on: bool,
    /// `None` for all projects.
    pub project: Option<PathBuf>,
    #[serde(default)]
    pub is_signed_in: bool,
}

/// What the page may know about one.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    #[serde(flatten)]
    server: Server,
    line: String,
    problem: Option<String>,
    needs_sign_in: bool,
    tools: Option<Vec<Tool>>,
    /// For a terminal, when the app knows how to get a program that is missing.
    install_command: Option<&'static str>,
}

/// What the user wrote. It has values, so it is never shown or logged.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    name: String,
    runs: Runs,
    /// `None` keeps the value from before.
    values: Vec<(String, Option<String>)>,
    is_for_project: bool,
}

/// An agent that does not get all servers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clash {
    agent: String,
    /// It has servers with these names in its own settings.
    names: Vec<String>,
    /// It takes none, because a company decides its servers.
    is_managed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundInfo {
    key: String,
    name: String,
    sources: Vec<&'static str>,
    line: String,
    problem: Option<String>,
    /// A server like this is in the list.
    is_known: bool,
}

#[derive(Serialize)]
pub struct FoundList {
    servers: Vec<FoundInfo>,
    problems: Vec<String>,
}

#[derive(Default)]
pub struct Servers {
    seen: AllSeen,
    running: relay::Running,
    browsers: Mutex<Vec<Weak<Browser>>>,
    /// Counts the sign-ins, so that a new one or a cancel ends the one before.
    sign_in: Arc<AtomicU32>,
}

/// What one session of an agent, and of those that work for it, can get.
pub struct Offered {
    home: PathBuf,
    /// The project of the user, also when the agent works in a worktree.
    project: PathBuf,
    seen: AllSeen,
    running: relay::Running,
    browser: Arc<Browser>,
}

impl Servers {
    /// `opened` gets the port with the picture of the browser, when an agent opens it.
    pub fn offered(&self, app: &AppHandle, project: PathBuf, opened: impl Fn(u16) + Send + Sync + 'static) -> Result<Offered, String> {
        let home = home(app)?;
        let browser = Arc::new(Browser::new(browser::Settings::read(&home)?, Box::new(opened))?);
        let mut browsers = self.browsers.lock().unwrap_or_else(PoisonError::into_inner);
        browsers.retain(|known| known.strong_count() > 0);
        browsers.push(Arc::downgrade(&browser));
        Ok(Offered { home, project, seen: self.seen.clone(), running: self.running.clone(), browser })
    }

    /// For the end of the app. A server is a program of its own, and would stay.
    pub fn quit(&self) {
        relay::quit(&self.running, QUIT_TIME);
        let browsers = std::mem::take(&mut *self.browsers.lock().unwrap_or_else(PoisonError::into_inner));
        browsers.iter().filter_map(Weak::upgrade).for_each(|browser| browser.close());
    }

    /// The browser of a chat that shows its picture at this port.
    fn browser_at(&self, port: u16) -> Option<Arc<Browser>> {
        let browsers: Vec<_> = self.browsers.lock().unwrap_or_else(PoisonError::into_inner).iter().filter_map(Weak::upgrade).collect();
        browsers.into_iter().find(|browser| browser.is_at(port))
    }

    fn forget(&self, id: &str) {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }
}

impl Offered {
    /// Those that this agent does not have by itself.
    pub fn relays(&self, driver: &Driver, root: &Path) -> Vec<(String, Relay)> {
        if is_managed(driver) {
            return Vec::new();
        }
        let servers = list(&self.home).unwrap_or_else(|error| {
            // The chat works without them, and the page of the servers tells it.
            eprintln!("{error}");
            Vec::new()
        });
        let mut servers: Vec<_> = servers.into_iter().filter(|server| server.is_on && server.is_in(&self.project)).collect();
        if !servers.is_empty() {
            let own = found::names_of(driver, root);
            servers.retain(|server| !has_name(&own, &server.name));
        }
        let relay = |server: Server| {
            let (seen, running) = (self.seen.clone(), self.running.clone());
            let browser = (server.id == browser::ID).then(|| Arc::downgrade(&self.browser));
            (server.name, Relay { home: self.home.clone(), id: server.id, root: root.to_owned(), seen, running, browser })
        };
        servers.into_iter().map(relay).collect()
    }
}

/// Agents write a name in different ways, such as in small letters.
fn has_name(names: &[String], name: &str) -> bool {
    names.iter().any(|known| known.eq_ignore_ascii_case(name))
}

impl Server {
    fn is_in(&self, project: &Path) -> bool {
        self.project.as_deref().is_none_or(|own| own == project)
    }

    /// Both can be offered to the same agent.
    fn meets(&self, other: &Self) -> bool {
        match (&self.project, &other.project) {
            (Some(one), Some(two)) => one == two,
            _ => true,
        }
    }

    /// The page and the settings of other programs are not trusted to be sound.
    fn check(&self, others: &[Self]) -> Result<(), String> {
        let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_';
        // "__" stands between the server and the tool in the names that agents make.
        if self.name.is_empty() || self.name.len() > LONGEST_NAME || !self.name.chars().all(is_name) || self.name.contains("__") {
            return Err(format!("The name needs 1 to {LONGEST_NAME} letters, digits or hyphens."));
        }
        // The tools of that one work without a question.
        if self.name.to_lowercase().starts_with(OWN_NAME) {
            return Err(format!("Choose another name. Those that begin with “{OWN_NAME}” are for the app itself."));
        }
        if others.iter().any(|other| other.id != self.id && other.meets(self) && other.name.eq_ignore_ascii_case(&self.name)) {
            return Err(format!("There is already a server “{}”. Choose another name.", self.name));
        }
        let is_clean = |text: &str| text.len() <= LONGEST_WORD && !text.chars().any(is_hidden);
        if self.values.len() > MOST_WORDS {
            return Err("There are too many values.".to_owned());
        }
        match &self.runs {
            Runs::Command { program, args } => {
                if program.trim().is_empty() || !is_clean(program) {
                    return Err("Enter the command that starts the server.".to_owned());
                }
                if args.len() > MOST_WORDS || !args.iter().all(|arg| is_clean(arg)) {
                    return Err("The arguments are too long, or have characters that cannot be shown.".to_owned());
                }
                let is_variable = |name: &String| {
                    !name.starts_with(|letter: char| letter.is_ascii_digit())
                        && !name.is_empty()
                        && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
                };
                if !self.values.iter().all(is_variable) {
                    return Err("The name of a variable has only letters, digits and “_”.".to_owned());
                }
            }
            Runs::Address { url } => {
                let is_web = Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some());
                if !is_web || !is_clean(url) {
                    return Err("Enter an address that begins with https://.".to_owned());
                }
                let is_header = |name: &String| !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || "-_.".contains(letter));
                if !self.values.iter().all(is_header) {
                    return Err("The name of a header has only letters, digits and “-”.".to_owned());
                }
                if !self.values.is_empty() && !curl::is_private(url) {
                    return Err("Others could read the values on their way to this address. Use one that begins with https://.".to_owned());
                }
            }
        }
        Ok(())
    }
}

impl Runs {
    /// The whole of it, for the dialog. Nothing may be hidden there.
    fn whole(&self) -> String {
        match self {
            Self::Command { program, args } => words([program].into_iter().chain(args)),
            Self::Address { url } => url.clone(),
        }
    }

    /// One line for a list, without what looks like a key.
    fn line(&self) -> String {
        let (program, args) = match self {
            Self::Command { program, args } => (program, args),
            Self::Address { url } => {
                let host = Url::parse(url).ok().and_then(|url| {
                    let port = url.port().map(|port| format!(":{port}")).unwrap_or_default();
                    Some(format!("{}{port}", url.host_str()?))
                });
                return host.unwrap_or_default();
            }
        };
        let names_key = |text: &str| {
            let text = text.to_lowercase();
            ["key", "token", "secret", "password", "auth"].iter().any(|word| text.contains(word))
        };
        let is_key = |text: &str| ["sk-", "ghp_", "github_pat_", "glpat-", "xox"].iter().any(|start| text.starts_with(start));
        let mut shown = vec![program.clone()];
        let mut is_next_key = false;
        for arg in args {
            let is_option = arg.starts_with('-');
            shown.push(match arg.split_once('=') {
                Some((name, _)) if names_key(name) => format!("{name}=…"),
                _ if is_next_key && !is_option || is_key(arg) => "…".to_owned(),
                // Such as `postgres://name:password@host`.
                _ if arg.contains("://") && arg.contains('@') => format!("{}://…", arg.split("://").next().unwrap_or_default()),
                _ => arg.clone(),
            });
            is_next_key = is_option && !arg.contains('=') && names_key(arg);
        }
        words(shown.iter())
    }
}

fn words<'a>(words: impl Iterator<Item = &'a String>) -> String {
    words.map(|word| if word.contains('…') { word.clone() } else { quote(word) }).collect::<Vec<_>>().join(" ")
}

fn home(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|error| error.to_string())
}

/// The browser is always in it, at first turned off.
fn list(home: &Path) -> Result<Vec<Server>, String> {
    let mut servers = read(home)?;
    // Only whether it is on comes from the file.
    let is_on = servers.iter().any(|server| server.id == browser::ID && server.is_on);
    servers.retain(|server| server.id != browser::ID);
    servers.push(browser::server(is_on));
    Ok(servers)
}

fn read(home: &Path) -> Result<Vec<Server>, String> {
    match fs::read_to_string(home.join(FILE)) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| format!("The list of servers is damaged: {error}")),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("Could not read the servers: {error}")),
    }
}

fn find(home: &Path, id: &str) -> Result<Server, String> {
    list(home)?.into_iter().find(|server| server.id == id).ok_or_else(|| GONE.to_owned())
}

/// Reads the list, changes it and writes it, as one step.
fn change<T>(home: &Path, work: impl FnOnce(&mut Vec<Server>) -> Result<T, String>) -> Result<T, String> {
    let _changing = CHANGING.lock().map_err(|error| error.to_string())?;
    let mut servers = list(home)?;
    let result = work(&mut servers)?;
    let text = serde_json::to_string_pretty(&servers).map_err(|error| error.to_string())?;
    let draft = home.join(format!("{FILE}.new"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // An argument can still be private.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    fs::create_dir_all(home)
        .and_then(|()| options.open(&draft))
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&draft, home.join(FILE)))
        .map_err(|error| format!("Could not save the servers: {error}"))?;
    Ok(result)
}

fn change_one(home: &Path, id: &str, work: impl FnOnce(&mut Server)) -> Result<(), String> {
    change(home, |servers| servers.iter_mut().find(|server| server.id == id).map(work).ok_or_else(|| GONE.to_owned()))
}

pub fn new_id() -> Result<String, String> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Puts the draft on top of what is known. Returns the server with its values.
fn apply(draft: Draft, known: Option<&Server>, project: PathBuf) -> Result<(Server, Values), String> {
    let mut values = Values::new();
    let old = known.map(|known| vault::read(&known.id)).transpose()?.unwrap_or_default();
    let mut names = Vec::new();
    for (name, value) in draft.values {
        let name = name.trim().to_owned();
        let value = value.or_else(|| old.get(&name).cloned()).filter(|value| !value.is_empty());
        let value = value.ok_or_else(|| format!("Enter a value for {name}."))?;
        if value.len() > LONGEST_VALUE {
            return Err(format!("The value of {name} is too long."));
        }
        if values.insert(name.clone(), value).is_some() {
            return Err(format!("{name} is there twice."));
        }
        names.push(name);
    }
    let runs = match draft.runs {
        Runs::Command { program, args } => Runs::Command { program: added::with_home(program.trim()), args },
        Runs::Address { url } => Runs::Address { url: url.trim().to_owned() },
    };
    let server = Server {
        id: known.map_or_else(new_id, |known| Ok(known.id.clone()))?,
        name: draft.name.trim().to_owned(),
        // Its keys are for the address where the user signed in.
        is_signed_in: known.is_some_and(|known| known.is_signed_in && known.runs == runs),
        runs,
        values: names,
        is_on: known.is_none_or(|known| known.is_on),
        project: draft.is_for_project.then_some(project),
    };
    Ok((server, values))
}

/// The values come first, so that the list never has a server without them.
fn keep(home: &Path, server: Server, values: &Values) -> Result<(), String> {
    server.check(&list(home)?)?;
    vault::write(&server.id, values)?;
    if !server.is_signed_in {
        sign_in::forget(&server.id)?;
    }
    change(home, |servers| {
        match servers.iter_mut().find(|known| known.id == server.id) {
            Some(known) => *known = server,
            None => servers.push(server),
        }
        Ok(())
    })
}

/// What the user has to agree to.
fn question(servers: &[Server]) -> String {
    let one = |server: &Server| {
        let values = match (&server.runs, server.values.as_slice()) {
            (_, []) => String::new(),
            (Runs::Command { .. }, names) => format!("\nIt sets these variables: {}.", names.join(", ")),
            (Runs::Address { .. }, names) => format!("\nIt gets these values: {}.", names.join(", ")),
        };
        format!("{}:\n{}{values}", server.name, server.runs.whole())
    };
    let runs_programs = servers.iter().any(|server| matches!(server.runs, Runs::Command { .. }));
    let about = if runs_programs {
        "KrakenCode will run this for your agents. A program can use your files and your account."
    } else {
        "Your agents can send what they work on to this address."
    };
    let all = servers.iter().map(one).collect::<Vec<_>>().join("\n\n");
    format!("{about}\n\n{all}\n\nOnly add a server that you trust.")
}

/// Asks in a dialog that the page cannot answer. Do not call it on the main thread.
fn agrees(app: &AppHandle, title: &str, button: &str, servers: &[Server]) -> bool {
    app.dialog()
        .message(question(servers))
        .title(title)
        .buttons(MessageDialogButtons::OkCancelCustom(button.to_owned(), "Cancel".to_owned()))
        .blocking_show()
}

async fn slowly<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

/// Those of the project and of all projects.
#[tauri::command]
pub async fn server_list(
    app: AppHandle,
    projects: State<'_, Projects>,
    servers: State<'_, Servers>,
    project: String,
) -> Result<Vec<ServerInfo>, String> {
    let project = projects.root(&project)?;
    let seen = servers.seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let info = |server: Server| {
        let Seen { problem, needs_sign_in, tools } = seen.get(&server.id).cloned().unwrap_or_default();
        let install_command = (server.id == browser::ID).then(browser::install_command).flatten();
        ServerInfo { line: server.runs.line(), server, problem, needs_sign_in, tools, install_command }
    };
    Ok(list(&home(&app)?)?.into_iter().filter(|server| server.is_in(&project)).map(info).collect())
}

/// Adds one, or changes the one with this id. False when the user changed their mind.
#[tauri::command]
pub async fn server_save(
    app: AppHandle,
    projects: State<'_, Projects>,
    servers: State<'_, Servers>,
    project: String,
    id: Option<String>,
    draft: Draft,
) -> Result<bool, String> {
    let (home, project) = (home(&app)?, projects.root(&project)?);
    let changed = id.clone();
    let saved = slowly(move || {
        let known = id.map(|id| find(&home, &id)).transpose()?;
        let (server, values) = apply(draft, known.as_ref(), project)?;
        server.check(&list(&home)?)?;
        // Another name, project or value runs nothing new.
        let is_same = known.as_ref().is_some_and(|known| known.runs == server.runs && known.values == server.values);
        let (title, button) = if known.is_some() { ("Change", "Save") } else { ("Add", "Add") };
        if !is_same && !agrees(&app, &format!("{title} {}?", server.name), button, std::slice::from_ref(&server)) {
            return Ok(false);
        }
        keep(&home, server, &values).map(|()| true)
    })
    .await?;
    if let Some(id) = changed.filter(|_| saved) {
        servers.forget(&id);
    }
    Ok(saved)
}

#[tauri::command]
pub async fn server_switch(app: AppHandle, id: String, is_on: bool) -> Result<(), String> {
    change_one(&home(&app)?, &id, |server| server.is_on = is_on)
}

#[tauri::command]
pub async fn browser_settings(app: AppHandle) -> Result<browser::Settings, String> {
    browser::Settings::read(&home(&app)?)
}

/// For the browsers of new chats.
#[tauri::command]
pub async fn browser_change(app: AppHandle, settings: browser::Settings) -> Result<(), String> {
    let home = home(&app)?;
    slowly(move || settings.save(&home)).await
}

/// The user steers the browser of an agent.
#[tauri::command]
pub async fn browser_step(servers: State<'_, Servers>, port: u16, step: browser::Step) -> Result<(), String> {
    let browser = servers.browser_at(port).ok_or("The browser of the agent has closed.")?;
    slowly(move || browser.step(&step)).await
}

/// One that has closed already is no error.
#[tauri::command]
pub async fn browser_close(servers: State<'_, Servers>, port: u16) -> Result<(), String> {
    if let Some(browser) = servers.browser_at(port) {
        browser.close();
    }
    Ok(())
}

/// Also removes its values and its sign-in.
#[tauri::command]
pub async fn server_remove(app: AppHandle, servers: State<'_, Servers>, id: String) -> Result<(), String> {
    servers.forget(&id);
    let home = home(&app)?;
    slowly(move || {
        // Only those of the list, so that nothing else can be named.
        find(&home, &id)?;
        vault::remove(&id)?;
        sign_in::forget(&id)?;
        change(&home, |servers| {
            servers.retain(|server| server.id != id);
            Ok(())
        })
    })
    .await
}

/// Starts a server to ask for its tools. The list then has them, or what went wrong.
#[tauri::command]
pub async fn server_check(
    app: AppHandle,
    projects: State<'_, Projects>,
    servers: State<'_, Servers>,
    project: String,
    id: String,
) -> Result<(), String> {
    projects.root(&project)?;
    // It would also start what an unknown folder brings, such as a program with the same name.
    let root = projects.trusted_root(&project).or_else(|_| nowhere(&app))?;
    let (home, seen) = (home(&app)?, servers.seen.clone());
    slowly(move || {
        let server = find(&home, &id)?;
        // The reason is in `seen`, where also those of the sessions are.
        let _ = upstream::check(&server, &root, &seen);
        Ok(())
    })
    .await
}

/// The agents that do not get all servers, of those that the user keeps.
#[tauri::command]
pub async fn server_clashes(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    agents: Vec<String>,
) -> Result<Vec<Clash>, String> {
    let (home, root) = (home(&app)?, projects.root(&project)?);
    slowly(move || {
        let servers: Vec<_> = list(&home)?.into_iter().filter(|server| server.is_in(&root)).collect();
        // One that was removed meanwhile has no clash.
        let drivers = agents.iter().filter_map(|agent| added::find(&app, agent).ok());
        let clash = |driver: Driver| {
            let own = found::names_of(&driver, &root);
            let names = servers.iter().map(|server| server.name.clone()).filter(|name| has_name(&own, name)).collect();
            Clash { is_managed: is_managed(&driver), names, agent: driver.name }
        };
        Ok(drivers.map(clash).filter(|clash| clash.is_managed || !clash.names.is_empty()).collect())
    })
    .await
}

/// A server that the user can name in a message.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reachable {
    name: String,
    /// It is in the settings of the agent, and not in the list of the app.
    is_own: bool,
    needs_sign_in: bool,
}

/// All that a new session of this agent gets, from the app and from its own settings.
#[tauri::command]
pub async fn server_reachable(
    app: AppHandle,
    projects: State<'_, Projects>,
    servers: State<'_, Servers>,
    project: String,
    agent: String,
) -> Result<Vec<Reachable>, String> {
    let (home, root) = (home(&app)?, projects.root(&project)?);
    let seen = servers.seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    slowly(move || {
        let driver = added::find(&app, &agent)?;
        let known = if is_managed(&driver) { Vec::new() } else { list(&home)? };
        let known = known.into_iter().filter(|server| server.is_on && server.is_in(&root));
        let known = known.map(|server| (server.name, seen.get(&server.id).is_some_and(|seen| seen.needs_sign_in)));
        Ok(reachable(found::names_of(&driver, &root), known))
    })
    .await
}

/// The agent uses its own one when both have the same name.
fn reachable(own: Vec<String>, known: impl Iterator<Item = (String, bool)>) -> Vec<Reachable> {
    let mut all: Vec<Reachable> = Vec::new();
    let own = own.into_iter().map(|name| Reachable { name, is_own: true, needs_sign_in: false });
    let known = known.map(|(name, needs_sign_in)| Reachable { name, is_own: false, needs_sign_in });
    for server in own.chain(known) {
        if !all.iter().any(|other| other.name.eq_ignore_ascii_case(&server.name)) {
            all.push(server);
        }
    }
    all.sort_by_key(|server| server.name.to_lowercase());
    all
}

/// One server, although several agents can have it.
struct Candidate {
    sources: Vec<&'static str>,
    is_of_project: bool,
    entry: found::Entry,
}

impl Candidate {
    fn key(&self) -> String {
        format!("{}/{}", self.sources[0], self.entry.name)
    }
}

fn candidates(root: &Path) -> (Vec<Candidate>, Vec<String>) {
    let (all, problems) = found::all(root);
    let mut candidates: Vec<Candidate> = Vec::new();
    for found in all {
        let same = |known: &&mut Candidate| known.entry.name == found.entry.name && known.entry.runs == found.entry.runs;
        match candidates.iter_mut().find(same) {
            Some(known) if known.sources.contains(&found.source) => {}
            Some(known) => known.sources.push(found.source),
            None => candidates.push(Candidate { sources: vec![found.source], is_of_project: found.is_of_project, entry: found.entry }),
        }
    }
    (candidates, problems)
}

/// The servers that the agents of the user have. Only on a click, and without their values.
#[tauri::command]
pub async fn server_found(app: AppHandle, projects: State<'_, Projects>, project: String) -> Result<FoundList, String> {
    let (home, root) = (home(&app)?, projects.root(&project)?);
    slowly(move || {
        let known: Vec<_> = list(&home)?.into_iter().filter(|server| server.is_in(&root)).collect();
        let (candidates, problems) = candidates(&root);
        let info = |candidate: Candidate| {
            let runs = candidate.entry.runs.as_ref();
            FoundInfo {
                key: candidate.key(),
                line: runs.map(Runs::line).unwrap_or_default(),
                problem: runs.err().cloned(),
                is_known: runs.is_ok_and(|runs| known.iter().any(|server| server.runs == *runs)),
                name: candidate.entry.name,
                sources: candidate.sources,
            }
        };
        Ok(FoundList { servers: candidates.into_iter().map(info).collect(), problems })
    })
    .await
}

/// Copies the chosen ones. Returns how many, which are fewer after a cancel.
#[tauri::command]
pub async fn server_import(app: AppHandle, projects: State<'_, Projects>, project: String, keys: Vec<String>) -> Result<usize, String> {
    let (home, root) = (home(&app)?, projects.root(&project)?);
    slowly(move || {
        let chosen: Vec<_> = candidates(&root).0.into_iter().filter(|candidate| keys.contains(&candidate.key())).collect();
        let servers = copies(chosen, &list(&home)?, &root)?;
        let mut count = 0;
        for some in servers.chunks(MOST_AT_ONCE) {
            let shown: Vec<_> = some.iter().map(|(server, _)| server.clone()).collect();
            let title = if some.len() == 1 { format!("Add {}?", shown[0].name) } else { format!("Add {} servers?", some.len()) };
            if !agrees(&app, &title, "Add", &shown) {
                break;
            }
            for (server, values) in some {
                keep(&home, server.clone(), values)?;
                count += 1;
            }
        }
        Ok(count)
    })
    .await
}

/// New servers with a name that is free and sound.
fn copies(chosen: Vec<Candidate>, known: &[Server], root: &Path) -> Result<Vec<(Server, Values)>, String> {
    let mut all = known.to_vec();
    let mut copies = Vec::new();
    for Candidate { entry, is_of_project, .. } in chosen {
        let runs = entry.runs.map_err(|problem| format!("{}: {problem}", entry.name))?;
        let values: Values = entry.values.into_iter().filter(|(_, value)| !value.is_empty()).collect();
        let mut server = Server {
            id: new_id()?,
            name: sound_name(&entry.name),
            runs,
            values: values.keys().cloned().collect(),
            is_on: true,
            project: is_of_project.then(|| root.to_owned()),
            is_signed_in: false,
        };
        let name = server.name.clone();
        let mut count = 1;
        while all.iter().any(|other| other.meets(&server) && other.name.eq_ignore_ascii_case(&server.name)) {
            count += 1;
            server.name = format!("{name}-{count}");
        }
        server.check(&all).map_err(|problem| format!("{}: {problem}", entry.name))?;
        all.push(server.clone());
        copies.push((server, values));
    }
    Ok(copies)
}

fn sound_name(name: &str) -> String {
    let letters: String = name.chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '_' { letter } else { '-' }).collect();
    let mut name = letters.trim_matches('-').to_owned();
    while name.contains("__") {
        name = name.replace("__", "_");
    }
    // Leaves space for a number.
    name.truncate(LONGEST_NAME - 4);
    if name.is_empty() { "server".to_owned() } else { name }
}

/// Opens the browser. Ends when the user has signed in there.
#[tauri::command]
pub async fn server_sign_in(app: AppHandle, servers: State<'_, Servers>, id: String) -> Result<(), String> {
    let (home, turns) = (home(&app)?, servers.sign_in.clone());
    let turn = turns.fetch_add(1, Ordering::Relaxed) + 1;
    let changed = id.clone();
    slowly(move || {
        let Runs::Address { url } = find(&home, &id)?.runs else {
            return Err("Only a server with an address has a sign-in.".to_owned());
        };
        let show = |page: &str| app.opener().open_url(page, None::<&str>).map_err(|error| format!("Could not open the browser: {error}"));
        sign_in::sign_in(&id, &url, show, || turns.load(Ordering::Relaxed) == turn)?;
        change_one(&home, &id, |server| server.is_signed_in = true)
    })
    .await?;
    servers.forget(&changed);
    Ok(())
}

#[tauri::command]
pub fn server_cancel_sign_in(servers: State<'_, Servers>) {
    servers.sign_in.fetch_add(1, Ordering::Relaxed);
}

#[tauri::command]
pub async fn server_sign_out(app: AppHandle, servers: State<'_, Servers>, id: String) -> Result<(), String> {
    servers.forget(&id);
    let home = home(&app)?;
    slowly(move || {
        change_one(&home, &id, |server| server.is_signed_in = false)?;
        sign_in::forget(&id)
    })
    .await
}

#[cfg(test)]
mod tests;
