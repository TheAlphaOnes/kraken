//! Shows what a background task of an agent prints. Nobody can type into it.

use std::{
    sync::{Weak, mpsc::SyncSender},
    thread,
    time::Duration,
};

use super::session::Message;
use crate::agents::tasks::{Follower, Next, Status};

const LOOK_TIME: Duration = Duration::from_millis(250);
const WAITING: &str = "\x1b[2mNo output yet, or the agent keeps it to itself.\x1b[0m";
/// Takes the place of `WAITING`.
const CLEAR_LINE: &str = "\r\x1b[2K";

/// Ends with the task, or when `terminal` is gone.
pub fn follow<T: Send + Sync + 'static>(mut task: Follower, messages: SyncSender<Message>, terminal: Weak<T>) {
    thread::spawn(move || {
        let mut has_printed = false;
        let mut is_waiting = false;
        while terminal.strong_count() > 0 {
            let next = task.next();
            let is_quiet = matches!(next, Ok(Next::Nothing));
            let mut text = Vec::new();
            if is_waiting && !is_quiet {
                text.extend_from_slice(CLEAR_LINE.as_bytes());
                is_waiting = false;
            }
            let is_over = matches!(next, Ok(Next::Over(_)) | Err(_));
            match next {
                Ok(Next::Printed(bytes)) => {
                    has_printed = true;
                    add_lines(&bytes, &mut text);
                }
                Ok(Next::Nothing) if !has_printed && !is_waiting => {
                    is_waiting = true;
                    text.extend_from_slice(WAITING.as_bytes());
                }
                Ok(Next::Nothing) => {}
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
