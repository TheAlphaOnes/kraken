//! Shows what a background task of an agent prints. Nobody can type into it.

use std::{
    sync::{Weak, mpsc::SyncSender},
    thread,
    time::{Duration, SystemTime},
};

use super::session::Message;
use crate::agents::tasks::{Follower, Next, Status};

const LOOK_TIME: Duration = Duration::from_millis(250);
/// Takes the place of what `waiting` wrote.
const CLEAR_LINE: &str = "\r\x1b[2K";

/// Ends with the task, or when `terminal` is gone.
pub fn follow<T: Send + Sync + 'static>(mut task: Follower, messages: SyncSender<Message>, terminal: Weak<T>) {
    thread::spawn(move || {
        let mut has_printed = false;
        // What stands there while nothing was printed.
        let mut waits = String::new();
        let began = task.about().map(|(command, began)| {
            let _ = messages.send(Message::Output(heading(&command).into_bytes()));
            began
        });
        while terminal.strong_count() > 0 {
            let next = task.next();
            let is_quiet = matches!(next, Ok(Next::Nothing | Next::Unknown));
            let mut text = Vec::new();
            if !waits.is_empty() && !is_quiet {
                text.extend_from_slice(CLEAR_LINE.as_bytes());
                waits.clear();
            }
            let is_over = matches!(next, Ok(Next::Over(_)) | Err(_));
            match next {
                Ok(Next::Printed(bytes)) => {
                    has_printed = true;
                    add_lines(&bytes, &mut text);
                }
                Ok(quiet @ (Next::Nothing | Next::Unknown)) => {
                    let now = waiting(began, quiet == Next::Nothing);
                    if !has_printed && now != waits {
                        text.extend_from_slice(format!("{CLEAR_LINE}{now}").as_bytes());
                        waits = now;
                    }
                }
                Ok(Next::Over(status)) => text.extend_from_slice(last_words(status, has_printed).as_bytes()),
                Err(problem) => text.extend_from_slice(format!("\x1b[0m\r\n\x1b[31m{problem}\x1b[0m").as_bytes()),
            }
            // Fails when the terminal was closed.
            if !text.is_empty() && messages.send(Message::Output(text)).is_err() || is_over {
                return;
            }
            if is_quiet {
                thread::sleep(LOOK_TIME);
            }
        }
    });
}

/// The command, as after a prompt.
fn heading(command: &str) -> String {
    let command: String = command.chars().map(|letter| if letter.is_control() { ' ' } else { letter }).collect();
    format!("\x1b[2m$\x1b[0m \x1b[1m{command}\x1b[0m\r\n\r\n")
}

/// Counts the time, so that it is clear that the task works. Never wraps, because only one line is cleared.
fn waiting(began: Option<u64>, is_known: bool) -> String {
    let began = SystemTime::UNIX_EPOCH + Duration::from_millis(began.unwrap_or_default());
    let seconds = began.elapsed().unwrap_or_default().as_secs();
    let time = match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds}s"),
        (0, minutes, seconds) => format!("{minutes}m {seconds}s"),
        (hours, minutes, _) => format!("{hours}h {minutes}m"),
    };
    let what = if is_known { "Nothing printed yet." } else { "The agent has not shared any output." };
    format!("\x1b[?7l\x1b[2mRunning for {time}. {what}\x1b[0m\x1b[?7h")
}

/// In a file, a new line does not say that it begins at the left.
fn add_lines(bytes: &[u8], out: &mut Vec<u8>) {
    for &byte in bytes {
        if byte == b'\n' {
            out.push(b'\r');
        }
        out.push(byte);
    }
}

fn last_words(status: Status, has_printed: bool) -> String {
    let end = match status {
        Status::Failed => "This task failed.",
        Status::Stopped => "This task was stopped.",
        _ => "This task has ended.",
    };
    if has_printed { format!("\x1b[0m\r\n\x1b[2m{end}\x1b[0m") } else { format!("\x1b[2m{end} There is no output to show.\x1b[0m") }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc::sync_channel};

    use super::*;
    use crate::agents::{
        protocol::{Event, Preview, ToolKind},
        tasks::{Tasks, Told},
    };

    #[test]
    fn shows_the_command_then_the_wait_then_the_output() {
        let path = std::env::temp_dir().join(format!("kraken-follow-{}.txt", std::process::id()));
        std::fs::write(&path, "").unwrap();
        let tasks = Tasks::new(u32::MAX, "m".into(), None, Arc::new(|_| {}));
        tasks.watch(&Event::ToolStart { id: "t".into(), kind: ToolKind::Run, target: "npm run dev".into() });
        tasks.hear(Told::Detached { tool: "t".into(), task: "b".into(), title: "Serve".into() });
        let output = Some(Preview { output: format!("Output is being written to: {}. You", path.display()), language: None });
        tasks.watch(&Event::ToolEnd { id: "t".into(), failed: false, output });

        let (sender, inbox) = sync_channel(16);
        let terminal = Arc::new(());
        follow(Follower::new(&tasks, "1".into()), sender, Arc::downgrade(&terminal));
        let read = || match inbox.recv_timeout(Duration::from_secs(5)).unwrap() {
            Message::Output(bytes) => String::from_utf8(bytes).unwrap(),
            _ => panic!("only output"),
        };
        assert!(read().contains("npm run dev"));
        assert!(read().contains("Nothing printed yet."));
        std::fs::write(&path, "ready\n").unwrap();
        // The clock can go on once before that.
        let shown = std::iter::repeat_with(read).find(|text| !text.contains("Nothing printed yet.")).unwrap();
        assert_eq!(shown, format!("{CLEAR_LINE}ready\r\n"));
        std::fs::remove_file(&path).unwrap();
    }
}
