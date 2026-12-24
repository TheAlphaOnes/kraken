//! The way from an agent to a server of the user. The agent only starts a bridge, see
//! `agents/bridge.rs`. The server itself runs here, so the agent never gets its values.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, Weak},
    time::Duration,
};

use serde_json::Value;

use super::{
    list,
    upstream::{AllSeen, Deliver, Heard, Upstream},
};

pub type Running = Arc<Mutex<Vec<Weak<Upstream>>>>;

/// One server for one session of an agent.
pub struct Relay {
    /// The folder with the list.
    pub home: PathBuf,
    pub id: String,
    /// Where the agent works.
    pub root: PathBuf,
    pub seen: AllSeen,
    pub running: Running,
}

impl Relay {
    /// Passes the messages on, until one of both sides ends.
    pub fn serve(
        &self,
        messages: impl Iterator<Item = Value>,
        send: impl Fn(Value) + Send + Sync + 'static,
        close: impl Fn() + Send + Sync + 'static,
    ) {
        let close = Arc::new(close);
        let ended = close.clone();
        let deliver: Deliver = Arc::new(move |heard| match heard {
            Heard::Message(message) => send(message),
            Heard::Gone(reason) => {
                if !reason.is_empty() {
                    eprintln!("a tool server ended: {reason}");
                }
                ended();
            }
        });
        // It is read again, because the user can turn it off or change it meanwhile.
        let servers = list(&self.home).unwrap_or_else(|error| {
            eprintln!("{error}");
            Vec::new()
        });
        let server = servers.into_iter().find(|server| server.id == self.id && server.is_on);
        let upstream = server.and_then(|server| Upstream::open(&server, &self.root, &self.seen, deliver).ok());
        if let Some(upstream) = upstream.map(Arc::new) {
            let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
            running.retain(|known| known.strong_count() > 0);
            running.push(Arc::downgrade(&upstream));
            drop(running);
            messages.for_each(|message| upstream.send(message));
        }
        // The agent sees a server that failed. The page shows why.
        close();
    }
}

pub fn quit(running: &Running, grace: Duration) {
    let running = std::mem::take(&mut *running.lock().unwrap_or_else(PoisonError::into_inner));
    running.iter().filter_map(Weak::upgrade).for_each(|upstream| upstream.end(grace));
}
