//! How an agent reaches the tools of the app. Agents start the program of a tool
//! server by themselves, so they start KrakenCode once more, which then only
//! passes the messages on to the app that runs.

use std::{
    env,
    io::{self, Write},
    net::{Ipv4Addr, Shutdown, TcpStream},
    process::Command,
    thread,
    time::Duration,
};

use serde_json::{Value, json};

pub const ARGUMENT: &str = "agent-bridge";
/// Not only "kraken", which could be a server of the user.
pub const SERVER: &str = "krakencode";
/// For agents that can be told how long a server of the user may take to start.
pub const START_TIME: Duration = Duration::from_secs(60);
const PORT: &str = "KRAKENCODE_BRIDGE_PORT";
const TOKEN: &str = "KRAKENCODE_BRIDGE_TOKEN";

/// What an agent needs to start one.
pub struct Bridge {
    /// `SERVER`, or one of the user, see `servers/`.
    pub name: String,
    /// Tells the bridges of one session apart.
    pub number: usize,
    pub program: String,
    pub port: u16,
    /// Only for one session. It never goes into arguments, which others can see.
    pub token: String,
}

impl Bridge {
    /// The tools of the app itself need no question. Those of the user's servers do.
    pub fn is_own(&self) -> bool {
        self.name == SERVER
    }

    /// Such as `[("PORT", "1234")]`.
    pub fn environment(&self) -> [(&'static str, String); 2] {
        [(PORT, self.port.to_string()), (TOKEN, self.token.clone())]
    }

    /// For agents that read variables in the settings of a server.
    pub fn add_to_environment(&self, command: &mut Command) -> Value {
        let token = format!("{TOKEN}_{}", self.number);
        command.env(PORT, self.port.to_string()).env(&token, &self.token);
        json!({ PORT: format!("${{{PORT}}}"), TOKEN: format!("${{{token}}}") })
    }
}

/// True when this start of the program was only a bridge, which is now over.
pub fn run_if_asked() -> bool {
    if env::args().nth(1).as_deref() != Some(ARGUMENT) {
        return false;
    }
    if let Err(error) = run() {
        eprintln!("KrakenCode does not answer: {error}");
    }
    true
}

fn run() -> io::Result<()> {
    let variable = |name| env::var(name).map_err(io::Error::other);
    let port: u16 = variable(PORT)?.parse().map_err(io::Error::other)?;
    let mut app = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    writeln!(app, "{}", variable(TOKEN)?)?;
    let mut answers = app.try_clone()?;
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin(), &mut app);
        // The agent is gone. This also ends the copy below.
        let _ = app.shutdown(Shutdown::Both);
    });
    // Standard output keeps whole lines, and each message is one.
    io::copy(&mut answers, &mut io::stdout()).map(drop)
}
