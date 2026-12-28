//! JSON-RPC, which Codex and the agents behind `acp.rs` speak.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::protocol::text;

const METHOD_NOT_FOUND: i32 = -32601;

/// The calls that still wait for a reply, with what each one was for.
pub struct Calls<K> {
    last_id: u64,
    open: HashMap<u64, K>,
}

impl<K> Default for Calls<K> {
    fn default() -> Self {
        Self { last_id: 0, open: HashMap::new() }
    }
}

impl<K> Calls<K> {
    pub fn call(&mut self, purpose: K, method: &str, params: Value) -> Value {
        self.last_id += 1;
        self.open.insert(self.last_id, purpose);
        json!({ "jsonrpc": "2.0", "id": self.last_id, "method": method, "params": params })
    }

    pub fn finish(&mut self, id: &Value) -> Option<K> {
        self.open.remove(&id.as_u64()?)
    }
}

pub enum Incoming<'a> {
    Request { id: &'a Value, method: &'a str, params: &'a Value },
    Notice { method: &'a str, params: &'a Value },
    Reply { id: &'a Value, result: Result<&'a Value, String> },
}

pub fn read(message: &Value) -> Option<Incoming<'_>> {
    let params = message.get("params").unwrap_or(&Value::Null);
    match (message.get("id"), message.get("method").and_then(Value::as_str)) {
        (Some(id), Some(method)) => Some(Incoming::Request { id, method, params }),
        (None, Some(method)) => Some(Incoming::Notice { method, params }),
        (Some(id), None) => {
            let result = match message.get("error") {
                Some(error) => Err(error_text(error)),
                None => Ok(message.get("result").unwrap_or(&Value::Null)),
            };
            Some(Incoming::Reply { id, result })
        }
        (None, None) => None,
    }
}

/// The detail says more than the message, which is often "Internal error".
fn error_text(error: &Value) -> String {
    [text(error, "/data/message"), text(error, "/data/details"), text(error, "/message")]
        .into_iter()
        .map(|text| text.strip_prefix("Internal error: ").unwrap_or(text))
        .find(|text| !text.is_empty())
        .unwrap_or("The agent reported an error without a reason.")
        .to_owned()
}

pub fn notice(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

pub fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Answers a request this app does not know, so the agent does not wait for it.
pub fn refuse(id: &Value, method: &str) -> Value {
    let message = format!("KrakenCode does not support {method}.");
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": METHOD_NOT_FOUND, "message": message } })
}
