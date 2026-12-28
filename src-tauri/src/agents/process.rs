//! A program that exchanges JSON messages, one per line. It gets a process group
//! of its own, so that what it started ends with it.

use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

use super::environment;
use crate::machines::start::{self, Paths};

/// How long a closed agent may take to save its work.
pub const GRACE: Duration = Duration::from_secs(2);
const ANSWER_TIME: Duration = Duration::from_secs(20);
const LONGEST_REASON: usize = 600;

pub enum Received {
    Message(Value),
    /// The program ended. Holds the last thing it complained about.
    Exit(String),
}

pub struct Process {
    /// `None` after closing. The program sees the end of its input.
    input: Mutex<Option<Sender<Value>>>,
    child: SharedChild,
    id: u32,
}

/// `None` once it has ended, so that its id is never used for another program.
type SharedChild = Arc<Mutex<Option<Child>>>;

impl Process {
    pub fn spawn(command: &mut Command) -> Result<(Self, Receiver<Received>), String> {
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(command, 0);
        environment::hide_window(command);
        let paths = start::paths_of(command);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        let (Some(input), Some(output), Some(errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err("The program has no input or output.".to_owned());
        };
        let id = child.id();
        let child = Arc::new(Mutex::new(Some(child)));
        let received = start_reader(output, errors, child.clone(), paths.clone());
        Ok((Self { input: Mutex::new(Some(start_writer(input, paths))), child, id }, received))
    }

    /// Also that of its group. It is used again after the program has ended.
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn send(&self, message: Value) {
        if let Ok(input) = self.input.lock()
            && let Some(input) = input.as_ref()
        {
            // Fails only after the program has ended, which is reported separately.
            let _ = input.send(message);
        }
    }

    /// Closes the input, then waits for the program and ends it if it stays.
    pub fn end(&self, grace: Duration) {
        self.close_input();
        end(&self.child, grace);
    }

    fn close_input(&self) {
        if let Ok(mut input) = self.input.lock() {
            input.take();
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.close_input();
        let child = self.child.clone();
        thread::spawn(move || end(&child, GRACE));
    }
}

fn end(child: &Mutex<Option<Child>>, grace: Duration) {
    let deadline = Instant::now() + grace;
    loop {
        let Ok(mut slot) = child.lock() else { return };
        let Some(child) = slot.as_mut() else { return };
        if matches!(child.try_wait(), Ok(Some(_))) || Instant::now() >= deadline {
            kill_group(child.id());
            // Both fail when the program has already ended.
            let _ = child.kill();
            let _ = child.wait();
            *slot = None;
            return;
        }
        drop(slot);
        thread::sleep(Duration::from_millis(20));
    }
}

/// Also ends what the program left behind, such as a server it started.
fn kill_group(id: u32) {
    #[cfg(unix)]
    // Fails when nothing is left, which is the usual case.
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{id}")])
        .stderr(Stdio::null())
        .status();
    // What npm installed is only a launcher, and the agent would stay without it.
    #[cfg(not(unix))]
    {
        let mut command = Command::new("taskkill");
        command.args(["/PID", &id.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
        environment::hide_window(&mut command);
        let _ = command.status();
    }
}

/// Writes on its own thread, so a program that does not read cannot block the app.
fn start_writer(mut input: ChildStdin, paths: Option<Paths>) -> Sender<Value> {
    let (sender, messages) = channel::<Value>();
    thread::spawn(move || {
        for mut message in messages {
            paths.iter().for_each(|paths| paths.to_there(&mut message));
            if writeln!(input, "{message}").and_then(|()| input.flush()).is_err() {
                return;
            }
        }
    });
    sender
}

fn start_reader(
    output: impl Read + Send + 'static,
    errors: impl Read + Send + 'static,
    child: SharedChild,
    paths: Option<Paths>,
) -> Receiver<Received> {
    let (complaints, last_complaint) = channel();
    thread::spawn(move || {
        let mut last = String::new();
        for line in BufReader::new(errors).lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                last = line.trim().chars().take(LONGEST_REASON).collect();
            }
        }
        let _ = complaints.send(last);
    });

    let (sender, received) = channel();
    thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            // Some programs also print plain text, which is not for this app.
            if let Ok(mut message) = serde_json::from_str(&line)
                && {
                    paths.iter().for_each(|paths| paths.to_here(&mut message));
                    true
                }
                && sender.send(Received::Message(message)).is_err()
            {
                break;
            }
        }
        end(&child, GRACE);
        let reason = last_complaint.recv_timeout(Duration::from_millis(500)).unwrap_or_default();
        let _ = sender.send(Received::Exit(reason));
    });
    received
}

/// Starts a program only to get one answer from it.
pub fn ask<T>(
    command: &mut Command,
    messages: Vec<Value>,
    pick: impl Fn(&Value) -> Option<T>,
) -> Result<T, String> {
    ask_for_latest(command, messages, Duration::ZERO, pick)
}

/// Waits a little longer for a program that answers at once and then knows more.
pub fn ask_for_latest<T>(
    command: &mut Command,
    messages: Vec<Value>,
    patience: Duration,
    pick: impl Fn(&Value) -> Option<T>,
) -> Result<T, String> {
    let (process, received) = Process::spawn(command)?;
    messages.into_iter().for_each(|message| process.send(message));
    let mut deadline = Instant::now() + ANSWER_TIME;
    let mut latest = None;
    loop {
        match received.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Received::Message(message)) => {
                let Some(answer) = pick(&message) else { continue };
                if patience.is_zero() || latest.is_some() {
                    return Ok(answer);
                }
                latest = Some(answer);
                deadline = Instant::now() + patience;
            }
            _ if latest.is_some() => return latest.ok_or_else(String::new),
            Ok(Received::Exit(reason)) if !reason.is_empty() => return Err(reason),
            Ok(Received::Exit(_)) | Err(RecvTimeoutError::Disconnected) => {
                return Err("It ended without an answer.".to_owned());
            }
            Err(RecvTimeoutError::Timeout) => return Err("It did not answer in time.".to_owned()),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn what_the_program_started_ends_with_it() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 60 >/dev/null 2>&1 & echo $!; read line"]);
        let (process, received) = Process::spawn(&mut command).unwrap();
        let Ok(Received::Message(started)) = received.recv() else { panic!("no process id") };
        process.end(Duration::from_secs(2));
        thread::sleep(Duration::from_millis(100));
        let lives = Command::new("/bin/kill").args(["-0", &started.to_string()]).stderr(Stdio::null()).status();
        assert!(!lives.unwrap().success());
    }
}
