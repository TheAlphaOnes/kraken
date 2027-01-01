//! A browser for every agent: the `agent-browser` program, which the user installs. It is a
//! server like the others, but the app knows what it runs, and each chat has a browser of its own.

use std::{
    fs, io,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Runs, Server};
use crate::{agents::environment, saving, web_pages};

/// Also its name for the agents.
pub const ID: &str = "browser";
const PROGRAM: &str = "agent-browser";
const INSTALL: &str = "npm install -g agent-browser && agent-browser install";
/// `agent-browser` keeps the logins under this name, in its own folder.
const LOGINS: &str = "kraken";
const FILE: &str = "browser.json";
const LOOK_TIME: Duration = Duration::from_millis(200);

pub fn server(is_on: bool) -> Server {
    Server {
        id: ID.to_owned(),
        name: ID.to_owned(),
        runs: Runs::Command { program: PROGRAM.to_owned(), args: vec!["mcp".to_owned()] },
        values: Vec::new(),
        is_on,
        project: None,
        is_signed_in: false,
    }
}

/// For a terminal. `None` when it is there.
pub fn install_command() -> Option<&'static str> {
    environment::find(PROGRAM).is_none().then_some(INSTALL)
}

/// What the user chose for the browsers of all chats.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    shows_window: bool,
    keeps_logins: bool,
}

impl Settings {
    pub fn read(home: &Path) -> Result<Self, String> {
        match fs::read(home.join(FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| format!("The settings of the browser cannot be read: {error}")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("The settings of the browser cannot be read: {error}")),
        }
    }

    /// Without the choice to keep logins, those that were kept go too.
    pub fn save(self, home: &Path) -> Result<(), String> {
        if !self.keeps_logins && Self::read(home).unwrap_or_default().keeps_logins {
            let output = command(&["state", "clear", LOGINS])?.output().map_err(|error| error.to_string())?;
            if !output.status.success() {
                let reason = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                return Err(format!("The logins could not be removed. {reason}"));
            }
        }
        let text = serde_json::to_string_pretty(&self).map_err(|error| error.to_string())?;
        fs::create_dir_all(home)
            .and_then(|()| saving::write(&home.join(FILE), &text))
            .map_err(|error| format!("Could not save the settings of the browser: {error}"))
    }
}

/// What the user does with the browser of a chat, beside the mouse and the keys, which go to its picture.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Step {
    Go { url: String },
    Back,
    Forward,
    Reload,
    ShowTab { tab: String },
    CloseTab { tab: String },
}

impl Step {
    fn args(&self) -> Result<Vec<String>, String> {
        let args = match self {
            Self::Go { url } => vec!["open".to_owned(), web_pages::web_address(url)?.to_string()],
            Self::Back => vec!["back".to_owned()],
            Self::Forward => vec!["forward".to_owned()],
            Self::Reload => vec!["reload".to_owned()],
            Self::ShowTab { tab } => vec!["tab".to_owned(), tab_id(tab)?],
            Self::CloseTab { tab } => vec!["tab".to_owned(), "close".to_owned(), tab_id(tab)?],
        };
        Ok(args)
    }
}

/// Such as `t2`. Another word would be a command or an option.
fn tab_id(tab: &str) -> Result<String, String> {
    let is_id = tab.strip_prefix('t').is_some_and(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()));
    is_id.then(|| tab.to_owned()).ok_or_else(|| "There is no such tab.".to_owned())
}

/// The program, in the environment of the user.
fn command(args: &[&str]) -> Result<Command, String> {
    let mut command = Command::new(environment::find(PROGRAM).ok_or("agent-browser is not installed.")?);
    command.args(args).env_clear().envs(environment::variables()).stdin(Stdio::null());
    // It must not depend on a folder that can go away.
    command.current_dir(Path::new("/"));
    environment::hide_window(&mut command);
    Ok(command)
}

/// The browser of one chat, and of the agents that work for it. It closes with the chat.
pub struct Browser {
    /// Keeps its pages and logins apart from those of every other chat.
    session: String,
    settings: Settings,
    /// Where its picture comes from. `None` until an agent used it.
    port: Mutex<Option<u16>>,
    opened: Box<dyn Fn(u16) + Send + Sync>,
}

impl Browser {
    /// `opened` gets the port of the picture, each time that it is another one.
    pub fn new(settings: Settings, opened: Box<dyn Fn(u16) + Send + Sync>) -> Result<Self, String> {
        Ok(Self { session: format!("kraken-{}", super::new_id()?), settings, port: Mutex::default(), opened })
    }

    /// For all that the program starts.
    pub fn variables(&self) -> Vec<(&'static str, &str)> {
        let mut variables = vec![("AGENT_BROWSER_SESSION", self.session.as_str())];
        if self.settings.shows_window {
            variables.push(("AGENT_BROWSER_HEADED", "true"));
        }
        if self.settings.keeps_logins {
            variables.push(("AGENT_BROWSER_RESTORE", LOGINS));
        }
        variables
    }

    /// An agent did something with it, so it runs. It can have ended meanwhile, and then has another port.
    pub fn used(self: &Arc<Self>) {
        let browser = Arc::downgrade(self);
        thread::spawn(move || {
            let Some(browser) = browser.upgrade() else { return };
            // Another look is on its way.
            let Ok(mut port) = browser.port.try_lock() else { return };
            if port.is_some_and(is_there) {
                return;
            }
            match browser.look() {
                Ok(Some(found)) => {
                    *port = Some(found);
                    (browser.opened)(found);
                }
                Ok(None) => {}
                Err(error) => eprintln!("could not find the picture of the browser: {error}"),
            }
        });
    }

    fn look(&self) -> Result<Option<u16>, String> {
        let output = self.command(&["stream", "status", "--json"])?.output().map_err(|error| error.to_string())?;
        Ok(port_in(&serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?))
    }

    /// Whether its picture comes from this port.
    pub fn is_at(&self, port: u16) -> bool {
        *self.port.lock().unwrap_or_else(PoisonError::into_inner) == Some(port)
    }

    /// Waits until it is done, such as until a page has loaded.
    pub fn step(&self, step: &Step) -> Result<(), String> {
        let args = step.args()?;
        let args: Vec<_> = args.iter().map(String::as_str).chain(["--json"]).collect();
        let output = self.command(&args)?.output().map_err(|error| error.to_string())?;
        let told: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        if output.status.success() && told["success"] != false {
            return Ok(());
        }
        let reason = told["error"].as_str().map_or_else(|| String::from_utf8_lossy(&output.stderr).trim().to_owned(), str::to_owned);
        // The page was gone before it could answer, which is what the user asked for.
        if matches!(step, Step::Back | Step::Forward) && reason.contains("target navigated") {
            return Ok(());
        }
        Err(if reason.is_empty() { "The browser of the agent did not do this.".to_owned() } else { reason })
    }

    fn command(&self, args: &[&str]) -> Result<Command, String> {
        let mut command = command(args)?;
        command.envs(self.variables());
        Ok(command)
    }

    /// It is a program of its own, and would stay. This does not wait, so it also works at the end of the app.
    pub fn close(&self) {
        if self.port.lock().unwrap_or_else(PoisonError::into_inner).take().is_none() {
            return;
        }
        let started = self.command(&["close"]).and_then(|mut command| {
            command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|error| error.to_string())
        });
        match started {
            Ok(mut child) => drop(thread::spawn(move || child.wait())),
            Err(error) => eprintln!("could not close the browser of a chat: {error}"),
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.close();
    }
}

/// Only of a browser that is open.
fn port_in(status: &Value) -> Option<u16> {
    let data = &status["data"];
    data["port"].as_u64().filter(|_| data["connected"] == true).and_then(|port| u16::try_from(port).ok())
}

fn is_there(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), LOOK_TIME).is_ok()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use serde_json::json;

    use super::*;

    #[test]
    fn only_an_open_browser_has_a_picture() {
        let status = |connected: bool| json!({ "success": true, "data": { "connected": connected, "port": 58829 } });
        assert_eq!((port_in(&status(true)), port_in(&status(false)), port_in(&json!({}))), (Some(58829), None, None));
    }

    #[test]
    fn only_pages_and_tabs_become_arguments() {
        let args = |step: Value| serde_json::from_value::<Step>(step).unwrap().args();
        assert_eq!(args(json!({ "type": "go", "url": "https://example.com" })).unwrap(), ["open", "https://example.com/"]);
        assert_eq!(args(json!({ "type": "closeTab", "tab": "t12" })).unwrap(), ["tab", "close", "t12"]);
        for url in ["--headed", "file:///etc/passwd", "javascript:alert(1)", "data:text/html,x"] {
            assert!(args(json!({ "type": "go", "url": url })).is_err(), "{url}");
        }
        for tab in ["", "t", "new", "close", "--all", "t1 x"] {
            assert!(args(json!({ "type": "showTab", "tab": tab })).is_err(), "{tab}");
        }
    }

    #[test]
    fn the_settings_become_variables_and_stay() {
        let home = std::env::temp_dir().join(format!("kraken-browser-{}", std::process::id()));
        assert_eq!(Settings::read(&home), Ok(Settings::default()));
        let chosen = Settings { shows_window: true, keeps_logins: true };
        chosen.save(&home).unwrap();
        assert_eq!(Settings::read(&home), Ok(chosen));
        fs::remove_dir_all(&home).unwrap();
        let names = |settings| Browser::new(settings, Box::new(|_| ())).unwrap().variables().into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert_eq!(names(Settings::default()), ["AGENT_BROWSER_SESSION"]);
        assert_eq!(names(chosen), ["AGENT_BROWSER_SESSION", "AGENT_BROWSER_HEADED", "AGENT_BROWSER_RESTORE"]);
    }

    /// Opens an empty page in a real browser, without the internet.
    #[test]
    #[ignore = "needs agent-browser"]
    fn a_chat_has_a_browser_until_it_ends() {
        let (sender, ports) = channel();
        let browser = Arc::new(Browser::new(Settings::default(), Box::new(move |port| sender.send(port).unwrap())).unwrap());
        assert!(browser.command(&["open", "about:blank"]).unwrap().output().unwrap().status.success());
        browser.used();
        let port = ports.recv_timeout(Duration::from_secs(20)).unwrap();
        browser.used();
        assert!(ports.recv_timeout(Duration::from_secs(2)).is_err(), "it is still the same");
        assert!(is_there(port) && browser.is_at(port));
        browser.step(&Step::Reload).unwrap();
        let missing = browser.step(&Step::ShowTab { tab: "t99".to_owned() }).unwrap_err();
        assert!(!missing.is_empty() && !missing.contains("did not do this"), "{missing}");
        drop(browser);
        assert!((0..50).any(|_| {
            thread::sleep(Duration::from_millis(200));
            !is_there(port)
        }));
    }
}
