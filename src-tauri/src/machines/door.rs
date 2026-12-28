//! How an agent on a machine reaches the tools of the app, and the servers of the user. The secrets for them
//! stay here: the agent only knows a number.

use std::{
    io::{BufRead, BufReader, Write},
    net::{Ipv4Addr, Shutdown, TcpStream},
    process::{Child, Stdio},
    thread,
    time::{Duration, Instant},
};

use super::{hop, places::Place, start::{self, Paths}};
use crate::agents::bridge::Bridge;

const DOOR: &str = include_str!("door.sh");
const CARRY: &str = include_str!("carry.sh");
const GRACE: Duration = Duration::from_secs(3);

/// Closes with the session of the agent.
pub struct Door(Option<Child>);

impl Door {
    /// Returns the bridges as the agent there has to start them.
    pub fn open(place: &Place, bridges: &[Bridge]) -> Result<(Self, Vec<Bridge>), String> {
        let mut child = hop::script_in(&place.machine, &place.folder(), DOOR, &[])?
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Could not start hop: {error}"))?;
        let output = child.stdout.take();
        let door = Self(Some(child));
        let mut lines = BufReader::new(output.ok_or("hop has no output.")?).lines().map_while(Result::ok);
        let folder = lines.next().ok_or_else(|| format!("{} gives the agent no way to the tools of the app.", place.machine))?;
        let there = bridges.iter().enumerate().map(|(index, bridge)| Bridge {
            name: bridge.name.clone(),
            number: bridge.number,
            program: format!("{folder}/bridge"),
            port: bridge.port,
            token: index.to_string(),
        });
        let there = there.collect();
        let secrets: Vec<_> = bridges.iter().map(|bridge| (bridge.port, bridge.token.clone())).collect();
        let (machine, paths) = (place.machine.clone(), start::paths(place));
        thread::spawn(move || {
            for ring in lines {
                let Some((name, index)) = ring.split_once(' ').filter(|(name, _)| name.bytes().all(|byte| byte.is_ascii_alphanumeric())) else { continue };
                let Some((port, token)) = index.parse().ok().and_then(|index: usize| secrets.get(index)).cloned() else { continue };
                let (machine, paths, folder) = (machine.clone(), paths.clone(), format!("{folder}/{name}"));
                thread::spawn(move || {
                    if let Err(error) = carry(&machine, &folder, port, &token, paths.as_ref()) {
                        eprintln!("a tool server does not reach {machine}: {error}");
                    }
                });
            }
        });
        Ok((door, there))
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        if let Some(child) = self.0.take() {
            thread::spawn(move || close(child));
        }
    }
}

/// The end of its input tells the script there to clean up.
fn close(mut child: Child) {
    drop(child.stdin.take());
    let started = Instant::now();
    while started.elapsed() < GRACE && matches!(child.try_wait(), Ok(None)) {
        thread::sleep(Duration::from_millis(50));
    }
    // Both fail when it has ended.
    let _ = child.kill();
    let _ = child.wait();
}

/// Passes the messages of one tool server on, until one side ends.
fn carry(machine: &str, folder: &str, port: u16, token: &str, paths: Option<&Paths>) -> Result<(), String> {
    let told = |error: std::io::Error| error.to_string();
    let mut app = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).map_err(told)?;
    writeln!(app, "{token}").map_err(told)?;
    let mut child =
        hop::script(machine, CARRY, &[folder])?.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(told)?;
    let (input, output) = (child.stdin.take().ok_or("no input")?, child.stdout.take().ok_or("no output")?);
    let (answers, own) = (app.try_clone().map_err(told)?, paths.cloned());
    let back = thread::spawn(move || copy(answers, input, |message| own.iter().for_each(|paths| paths.to_there(message))));
    copy(output, &app, |message| paths.iter().for_each(|paths| paths.to_here(message)));
    // The agent has closed it. This also ends the other direction, and with it the program there.
    let _ = app.shutdown(Shutdown::Both);
    let _ = back.join();
    close(child);
    Ok(())
}

/// Each message is one line.
fn copy(from: impl std::io::Read, mut to: impl Write, change: impl Fn(&mut serde_json::Value)) {
    for line in BufReader::new(from).lines().map_while(Result::ok) {
        let line = match serde_json::from_str(&line) {
            Ok(mut message) => {
                change(&mut message);
                message.to_string()
            }
            Err(_) => line,
        };
        if writeln!(to, "{line}").and_then(|()| to.flush()).is_err() {
            return;
        }
    }
}
