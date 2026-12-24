//! A browser for every agent: the `agent-browser` program, which the user installs. It is a
//! server like the others, but the app knows what it runs, and each chat has a browser of its own.

use std::{
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use serde_json::Value;

use super::{Runs, Server};
use crate::agents::environment;

/// Also its name for the agents.
pub const ID: &str = "browser";
const PROGRAM: &str = "agent-browser";
const INSTALL: &str = "npm install -g agent-browser && agent-browser install";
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

/// The browser of one chat, and of the agents that work for it. It closes with the chat.
pub struct Browser {
    /// Keeps its pages and logins apart from those of every other chat.
    session: String,
    /// Where its picture comes from. `None` until an agent used it.
    port: Mutex<Option<u16>>,
    opened: Box<dyn Fn(u16) + Send + Sync>,
}

impl Browser {
    /// `opened` gets the port of the picture, each time that it is another one.
    pub fn new(opened: Box<dyn Fn(u16) + Send + Sync>) -> Result<Self, String> {
        Ok(Self { session: format!("kraken-{}", super::new_id()?), port: Mutex::default(), opened })
    }

    /// For all that the program starts.
    pub fn variables(&self) -> [(&'static str, &str); 1] {
        [("AGENT_BROWSER_SESSION", &self.session)]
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

    fn command(&self, args: &[&str]) -> Result<Command, String> {
        let mut command = Command::new(environment::find(PROGRAM).ok_or("agent-browser is not installed.")?);
        command.args(args).env_clear().envs(environment::variables()).envs(self.variables()).stdin(Stdio::null());
        // It must not depend on a folder that can go away.
        command.current_dir(Path::new("/"));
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

    /// Opens an empty page in a real browser, without the internet.
    #[test]
    #[ignore = "needs agent-browser"]
    fn a_chat_has_a_browser_until_it_ends() {
        let (sender, ports) = channel();
        let browser = Arc::new(Browser::new(Box::new(move |port| sender.send(port).unwrap())).unwrap());
        assert!(browser.command(&["open", "about:blank"]).unwrap().output().unwrap().status.success());
        browser.used();
        let port = ports.recv_timeout(Duration::from_secs(20)).unwrap();
        browser.used();
        assert!(ports.recv_timeout(Duration::from_secs(2)).is_err(), "it is still the same");
        assert!(is_there(port));
        drop(browser);
        assert!((0..50).any(|_| {
            thread::sleep(Duration::from_millis(200));
            !is_there(port)
        }));
    }
}
