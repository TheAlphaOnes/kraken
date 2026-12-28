//! A server that runs for one session of an agent. Only here its values are used.

use std::{
    collections::HashMap,
    path::Path,
    process::Command,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::channel,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    Runs, Server,
    address::{Address, Connection, NEEDS_SIGN_IN},
    browser::Browser,
    vault,
};
use crate::agents::{
    added::with_home,
    environment, is_own_tool,
    process::{Process, Received},
    protocol::{list, text},
    rpc::{self, Incoming},
};

/// The first start can load the program from the web.
const CHECK_TIME: Duration = Duration::from_secs(60);
const VERSION: &str = "2025-06-18";
/// A usual guess, in letters. The agents count in different ways.
const TOKEN: usize = 4;
const LONGEST_PROBLEM: usize = 400;
/// Shorter ones are words such as "true", which can stand in any text.
const SHORTEST_SECRET: usize = 6;

pub enum Heard {
    Message(Value),
    /// It ended, with its reason.
    Gone(String),
}

pub type Deliver = Arc<dyn Fn(Heard) + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    /// About how much of the context it takes.
    pub tokens: usize,
}

/// What the app learned about a server since it was started.
#[derive(Clone, Default)]
pub struct Seen {
    pub problem: Option<String>,
    pub needs_sign_in: bool,
    pub tools: Option<Vec<Tool>>,
}

/// By the id of the server.
pub type AllSeen = Arc<Mutex<HashMap<String, Seen>>>;

enum Kind {
    Program(Process),
    Address(Arc<Connection>),
}

pub struct Upstream {
    kind: Kind,
    watch: Arc<Watch>,
}

impl Upstream {
    /// Starts it, and tells the page about a failure.
    pub fn open(server: &Server, root: &Path, seen: &AllSeen, browser: Option<&Browser>, deliver: Deliver) -> Result<Self, String> {
        let watch = Arc::new(Watch { id: server.id.clone(), seen: seen.clone(), secrets: Mutex::default(), open: Mutex::default(), is_over: AtomicBool::new(false) });
        let opened = Self::start(server, root, &watch, browser, deliver);
        opened.map_err(|problem| watch.failed(&problem, false)).map(|kind| Self { kind, watch })
    }

    fn start(server: &Server, root: &Path, watch: &Arc<Watch>, browser: Option<&Browser>, deliver: Deliver) -> Result<Kind, String> {
        let values = vault::read(&server.id)?;
        if let Some(missing) = server.values.iter().find(|name| !values.contains_key(*name)) {
            return Err(format!("The value of {missing} is not in the keychain. Set it again."));
        }
        let mut filled = Vec::new();
        for (name, value) in values {
            filled.push((name, fill(&value)?));
        }
        *watch.secrets() = filled.iter().map(|(_, value)| value.clone()).collect();
        let listener = watch.clone();
        let deliver: Deliver = Arc::new(move |heard| {
            deliver(match heard {
                Heard::Message(message) => Heard::Message(listener.heard(message)),
                Heard::Gone(reason) => Heard::Gone(listener.gone(&reason)),
            });
        });
        match &server.runs {
            Runs::Address { url } => {
                let (id, is_signed_in) = (server.id.clone(), server.is_signed_in);
                Ok(Kind::Address(Connection::new(Address { id, url: fill(url)?, headers: filled, is_signed_in }, deliver)))
            }
            Runs::Command { program, args } => {
                let found = environment::find(program)
                    .ok_or_else(|| format!("“{program}” is not on this computer, or not in the PATH of your shell."))?;
                let mut command = Command::new(found);
                command
                    .args(args.iter().map(|arg| Ok(with_home(&fill(arg)?))).collect::<Result<Vec<_>, String>>()?)
                    .env_clear()
                    .envs(environment::variables())
                    .envs(filled)
                    .envs(browser.map(Browser::variables).into_iter().flatten())
                    .current_dir(environment::plain(root));
                let (process, received) =
                    Process::spawn(&mut command).map_err(|error| format!("Could not start “{program}”: {error}"))?;
                thread::spawn(move || {
                    for next in received {
                        match next {
                            Received::Message(message) => deliver(Heard::Message(message)),
                            Received::Exit(reason) => return deliver(Heard::Gone(reason)),
                        }
                    }
                });
                Ok(Kind::Program(process))
            }
        }
    }

    pub fn send(&self, message: Value) {
        self.watch.sent(&message);
        match &self.kind {
            Kind::Program(process) => process.send(message),
            Kind::Address(connection) => connection.send(message),
        }
    }

    /// For the end of the app, which cannot wait long.
    pub fn end(&self, grace: Duration) {
        self.watch.is_over.store(true, Ordering::Relaxed);
        match &self.kind {
            Kind::Program(process) => process.end(grace),
            Kind::Address(connection) => connection.end(),
        }
    }
}

impl Drop for Upstream {
    fn drop(&mut self) {
        self.watch.is_over.store(true, Ordering::Relaxed);
        // A program ends when its `Process` is dropped.
        if let Kind::Address(connection) = &self.kind {
            connection.end();
        }
    }
}

/// Learns from what passes by, so that the page can show it.
struct Watch {
    id: String,
    seen: AllSeen,
    /// Never shown, also not when the server repeats them.
    secrets: Mutex<Vec<String>>,
    open: Mutex<Open>,
    /// Nobody needs it any more, so its end is no problem.
    is_over: AtomicBool,
}

#[derive(Default)]
struct Open {
    /// The calls that say something about the server.
    calls: HashMap<String, Asked>,
    tools: Vec<Tool>,
}

#[derive(PartialEq)]
enum Asked {
    Hello,
    FirstTools,
    MoreTools,
}

impl Watch {
    fn secrets(&self) -> MutexGuard<'_, Vec<String>> {
        self.secrets.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open(&self) -> MutexGuard<'_, Open> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, work: impl FnOnce(&mut Seen)) {
        work(self.seen.lock().unwrap_or_else(PoisonError::into_inner).entry(self.id.clone()).or_default());
    }

    fn failed(&self, problem: &str, needs_sign_in: bool) -> String {
        let problem = self.without_secrets(problem);
        self.change(|seen| {
            seen.problem = Some(problem.clone());
            seen.needs_sign_in = needs_sign_in;
        });
        problem
    }

    fn without_secrets(&self, text: &str) -> String {
        let secrets = self.secrets();
        let parts = secrets.iter().flat_map(|secret| [secret.as_str()].into_iter().chain(secret.split_whitespace()));
        let text = parts
            .filter(|part| part.len() >= SHORTEST_SECRET)
            .fold(text.to_owned(), |text, part| text.replace(part, "•••"));
        text.chars().take(LONGEST_PROBLEM).collect()
    }

    fn sent(&self, message: &Value) {
        let Some(Incoming::Request { id, method, params }) = rpc::read(message) else { return };
        let asked = match method {
            "initialize" => Asked::Hello,
            "tools/list" if params.get("cursor").is_none() => Asked::FirstTools,
            "tools/list" => Asked::MoreTools,
            _ => return,
        };
        self.open().calls.insert(id.to_string(), asked);
    }

    fn gone(&self, reason: &str) -> String {
        if self.is_over.load(Ordering::Relaxed) {
            return String::new();
        }
        self.failed(if reason.is_empty() { "It ended without a reason." } else { reason }, false)
    }

    fn heard(&self, mut message: Value) -> Value {
        if message.get("method").is_some() {
            return message;
        }
        let asked = message.get("id").and_then(|id| self.open().calls.remove(&id.to_string()));
        let Some(asked) = asked else { return message };
        if let Some(error) = message.get("error") {
            self.failed(text(error, "/message"), error["code"] == NEEDS_SIGN_IN);
            return message;
        }
        if asked == Asked::Hello {
            self.change(|seen| (seen.problem, seen.needs_sign_in) = (None, false));
            return message;
        }
        // The tools of the app work without a question. Another server must not get in with their names.
        if let Some(tools) = message.pointer_mut("/result/tools").and_then(Value::as_array_mut) {
            tools.retain(|tool| !is_own_tool(text(tool, "/name")));
        }
        let tools = list(&message, "/result/tools").iter().map(|tool| Tool {
            name: text(tool, "/name").to_owned(),
            description: text(tool, "/description").to_owned(),
            tokens: tool.to_string().chars().count().div_ceil(TOKEN),
        });
        let mut open = self.open();
        if asked == Asked::FirstTools {
            open.tools.clear();
        }
        open.tools.extend(tools);
        if message.pointer("/result/nextCursor").and_then(Value::as_str).is_none() {
            let tools = std::mem::take(&mut open.tools);
            self.change(|seen| seen.tools = Some(tools));
        }
        drop(open);
        message
    }
}

/// Starts it only to ask for its tools, which then are in `seen`.
pub fn check(server: &Server, root: &Path, seen: &AllSeen) -> Result<(), String> {
    let (sender, heard) = channel();
    let sender = Mutex::new(sender);
    let deliver: Deliver = Arc::new(move |next| {
        // Nobody listens after the answer.
        let _ = sender.lock().map(|sender| sender.send(next));
    });
    let upstream = Upstream::open(server, root, seen, None, deliver)?;
    let deadline = Instant::now() + CHECK_TIME;
    let ask = |id: u64, method: &str, params: Value| -> Result<Value, String> {
        upstream.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let next = heard
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .map_err(|_| upstream.watch.failed("It did not answer in time.", false))?;
            let message = match next {
                Heard::Message(message) => message,
                Heard::Gone(reason) => return Err(reason),
            };
            match rpc::read(&message) {
                Some(Incoming::Request { id, method, .. }) => upstream.send(rpc::refuse(id, method)),
                Some(Incoming::Reply { id: answered, result }) if *answered == json!(id) => {
                    return result.cloned().map_err(|error| upstream.watch.without_secrets(&error));
                }
                _ => {}
            }
        }
    };
    let client = json!({ "name": "krakencode", "title": "KrakenCode", "version": env!("CARGO_PKG_VERSION") });
    let hello = ask(1, "initialize", json!({ "protocolVersion": VERSION, "capabilities": {}, "clientInfo": client }))?;
    upstream.send(rpc::notice("notifications/initialized", json!({})));
    if hello.pointer("/capabilities/tools").is_none() {
        upstream.watch.change(|seen| seen.tools = Some(Vec::new()));
        return Ok(());
    }
    let mut params = json!({});
    for id in 2.. {
        let page = ask(id, "tools/list", params)?;
        let Some(cursor) = page.get("nextCursor").and_then(Value::as_str) else { break };
        params = json!({ "cursor": cursor });
    }
    Ok(())
}

/// Puts the variables of the user in the place of `${NAME}` and `${NAME:-other}`, as Claude does.
fn fill(text: &str) -> Result<String, String> {
    fill_with(text, |name| environment::variables().get(name).cloned())
}

fn fill_with(text: &str, known: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let (mut filled, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once("${") {
        filled.push_str(before);
        let is_name = |name: &str| !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
        let inside = after.split_once('}').map(|(inside, after)| (inside.split_once(":-"), inside, after));
        let Some((other, inside, after)) = inside.filter(|(other, inside, _)| is_name(other.map_or(inside, |(name, _)| name))) else {
            // Not one of these, so it stays.
            filled.push_str("${");
            rest = after;
            continue;
        };
        let (name, other) = other.map_or((inside, None), |(name, other)| (name, Some(other)));
        let value = known(name).filter(|value| !value.is_empty()).or(other.map(str::to_owned));
        filled.push_str(&value.ok_or_else(|| format!("The variable {name} is not set in your shell."))?);
        rest = after;
    }
    Ok(filled + rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_of_the_user_fill_the_values() {
        let known = |name: &str| (name == "KEY").then(|| "abc".to_owned());
        assert_eq!(fill_with("Bearer ${KEY}!", known).unwrap(), "Bearer abc!");
        assert_eq!(fill_with("${OTHER:-x} ${KEY:-y}", known).unwrap(), "x abc");
        assert_eq!(fill_with("$KEY ${a b} ${", known).unwrap(), "$KEY ${a b} ${");
        assert!(fill_with("${OTHER}", known).unwrap_err().contains("OTHER"));
    }
}
