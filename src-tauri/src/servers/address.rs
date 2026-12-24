//! A server with an address, through the streamable HTTP of the Model Context Protocol:
//! <https://modelcontextprotocol.io/specification/2025-06-18/basic/transports>

use std::{
    io::{BufRead, Read},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    curl::{self, Call, Request, Response},
    sign_in,
    upstream::{Deliver, Heard},
};
use crate::agents::protocol::text;

/// For what is answered at once. A tool may take as long as it needs.
const SHORT: Duration = Duration::from_secs(45);
const GOODBYE: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_secs(2);
/// Those that this file sends by itself.
const OWN_HEADERS: [&str; 2] = ["accept", "content-type"];
/// Marks an error that ends with a sign-in.
pub const NEEDS_SIGN_IN: i32 = -32001;
const FAILED: i32 = -32000;

pub struct Address {
    /// Of the server in the list, for its sign-in.
    pub id: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub is_signed_in: bool,
}

pub struct Connection {
    address: Address,
    deliver: Deliver,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    session: Option<String>,
    version: Option<String>,
    /// The first message of the agent, for when the server forgets the session.
    hello: Option<Value>,
    calls: Vec<Call>,
    is_over: bool,
}

/// Why a message got no answer.
struct Refusal {
    code: i32,
    message: String,
    status: u16,
}

impl From<String> for Refusal {
    fn from(message: String) -> Self {
        Self { code: FAILED, message, status: 0 }
    }
}

impl Connection {
    pub fn new(address: Address, deliver: Deliver) -> Arc<Self> {
        Arc::new(Self { address, deliver, state: Mutex::default() })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn send(self: &Arc<Self>, message: Value) {
        let method = text(&message, "/method").to_owned();
        let is_request = message.get("id").is_some() && !method.is_empty();
        if is_request && method != "initialize" {
            // Others go on meanwhile.
            let connection = self.clone();
            thread::spawn(move || connection.pass_on(&message));
            return;
        }
        // In order, because the session begins with them.
        self.pass_on(&message);
        if method == "notifications/initialized" {
            let connection = self.clone();
            thread::spawn(move || connection.listen());
        }
    }

    /// Also stops what still runs.
    pub fn end(self: &Arc<Self>) {
        let (calls, session) = {
            let mut state = self.state();
            state.is_over = true;
            (std::mem::take(&mut state.calls), state.session.take())
        };
        calls.iter().for_each(Call::end);
        if let Some(session) = session {
            let Ok(mut headers) = self.headers("DELETE") else { return };
            headers.push(("Mcp-Session-Id".to_owned(), session));
            let url = self.address.url.clone();
            // The server may keep the session, so nobody waits for the answer.
            thread::spawn(move || {
                let _ = curl::send(&Request { method: "DELETE", url: &url, headers, body: None, limit: Some(GOODBYE) }, |_| ());
            });
        }
    }

    fn pass_on(&self, message: &Value) {
        let is_hello = text(message, "/method") == "initialize";
        if is_hello {
            let mut state = self.state();
            (state.session, state.version, state.hello) = (None, None, Some(message.clone()));
        }
        let had_session = self.state().session.is_some();
        let result = match self.exchange(message, true) {
            Err(refusal) if refusal.status == 404 && had_session => self.renew().and_then(|()| self.exchange(message, true)),
            result => result,
        };
        let Err(refusal) = result else { return };
        // Only a request can be told that it failed.
        let Some(id) = message.get("id").filter(|_| message.get("method").is_some()) else {
            return eprintln!("a tool server refused a message: {}", refusal.message);
        };
        let reason = match refusal.status {
            400 | 404 | 405 if is_hello => {
                format!("{} It may be one of the old kind (SSE), which KrakenCode does not support.", refusal.message)
            }
            _ => refusal.message,
        };
        (self.deliver)(Heard::Message(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": refusal.code, "message": reason } })));
    }

    /// The server forgot the session, for example after it was started again.
    fn renew(&self) -> Result<(), Refusal> {
        let hello = {
            let mut state = self.state();
            state.session = None;
            state.hello.clone().ok_or_else(|| "The session is over.".to_owned())?
        };
        self.exchange(&hello, false)?;
        self.exchange(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), false)
    }

    /// Sends one message, and delivers what comes back.
    fn exchange(&self, message: &Value, delivers: bool) -> Result<(), Refusal> {
        let method = text(message, "/method");
        let is_long = message.get("id").is_some() && !method.is_empty() && method != "initialize";
        let limit = if is_long { None } else { Some(SHORT) };
        let mut response = self.call("POST", Some(message.to_string()), limit)?;
        if response.status == 401 && self.address.is_signed_in {
            // The key can end before its time.
            sign_in::renew(&self.address.id)?;
            response = self.call("POST", Some(message.to_string()), limit)?;
        }
        match response.status {
            200..=299 => {}
            401 => {
                let message = "It needs you to sign in. Open the toolbox of KrakenCode.".to_owned();
                return Err(Refusal { code: NEEDS_SIGN_IN, message, status: 401 });
            }
            status @ 300..=399 => {
                let message = "It moved to another address. Enter the new one in the toolbox of KrakenCode.".to_owned();
                return Err(Refusal { code: FAILED, message, status });
            }
            status => return Err(Refusal { code: FAILED, message: format!("It answered with the status {status}."), status }),
        }
        if method == "initialize" {
            let session = Some(response.header("mcp-session-id").to_owned()).filter(|session| !session.is_empty());
            self.state().session = session;
        }
        let wanted = message.get("id").filter(|_| !method.is_empty());
        let mut is_answered = wanted.is_none();
        self.read(&mut response, |answer| {
            is_answered |= answer.get("method").is_none() && answer.get("id") == wanted;
            if method == "initialize"
                && let Some(version) = answer.pointer("/result/protocolVersion").and_then(Value::as_str)
            {
                self.state().version = Some(version.to_owned());
            }
            if delivers {
                (self.deliver)(Heard::Message(answer));
            }
        })?;
        if is_answered || self.state().is_over {
            return Ok(());
        }
        let reason = response.complaint();
        Err(if reason.is_empty() { "It ended without an answer.".to_owned() } else { reason }.into())
    }

    /// What the server says by itself. Many never do, and then refuse this.
    fn listen(&self) {
        loop {
            let Ok(mut response) = self.call("GET", None, None) else { return };
            if response.status != 200 || !is_stream(&response) {
                return;
            }
            if self.read(&mut response, |message| (self.deliver)(Heard::Message(message))).is_err() {
                return;
            }
            drop(response);
            thread::sleep(PAUSE);
        }
    }

    fn call(&self, method: &str, body: Option<String>, limit: Option<Duration>) -> Result<Response, String> {
        let headers = self.headers(method)?;
        let result = curl::send(&Request { method, url: &self.address.url, headers, body, limit }, |call| {
            let mut state = self.state();
            if state.is_over {
                call.end();
            } else {
                state.calls.retain(|call| !call.is_over());
                state.calls.push(call);
            }
        });
        if self.state().is_over { Err("The session is over.".to_owned()) } else { result }
    }

    fn headers(&self, method: &str) -> Result<Vec<(String, String)>, String> {
        let key = if self.address.is_signed_in { sign_in::key(&self.address.id)? } else { None };
        let is_own = |name: &str| OWN_HEADERS.contains(&name) || key.is_some() && name == "authorization";
        let mut headers = self.address.headers.clone();
        headers.retain(|(name, _)| !is_own(&name.to_lowercase()));
        let mut add = |name: &str, value: &str| headers.push((name.to_owned(), value.to_owned()));
        if let Some(key) = &key {
            add("Authorization", &format!("Bearer {key}"));
        }
        match method {
            "POST" => {
                add("Content-Type", "application/json");
                add("Accept", "application/json, text/event-stream");
            }
            "GET" => add("Accept", "text/event-stream"),
            _ => {}
        }
        let state = self.state();
        if let Some(version) = &state.version {
            add("MCP-Protocol-Version", version);
        }
        if let Some(session) = &state.session {
            add("Mcp-Session-Id", session);
        }
        Ok(headers)
    }

    fn read(&self, response: &mut Response, mut each: impl FnMut(Value)) -> Result<(), String> {
        if is_stream(response) {
            let mut data = String::new();
            for line in response.body.by_ref().lines().map_while(Result::ok) {
                if let Some(more) = line.strip_prefix("data:") {
                    if !data.is_empty() {
                        data.push('\n');
                    }
                    data.push_str(more.strip_prefix(' ').unwrap_or(more));
                } else if line.is_empty() && !data.is_empty() {
                    // An event without a message only keeps the connection open.
                    if let Ok(message) = serde_json::from_str(&data) {
                        each(message);
                    }
                    data.clear();
                }
            }
            return Ok(());
        }
        let text = response.text()?;
        if text.trim().is_empty() {
            return Ok(());
        }
        match serde_json::from_str(&text).map_err(|_| "Its answer is not one of a tool server. Check the address.".to_owned())? {
            Value::Array(messages) => messages.into_iter().for_each(each),
            message => each(message),
        }
        Ok(())
    }
}

fn is_stream(response: &Response) -> bool {
    response.header("content-type").starts_with("text/event-stream")
}
