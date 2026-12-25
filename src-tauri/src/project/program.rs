//! Runs a program such as Git to its end, and gives what it wrote.

use std::{
    cell::RefCell,
    io::{Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// A program that was asked to end cleans up first, such as the lock of the index.
const CLEAN_UP_TIME: Duration = Duration::from_secs(3);

/// The work that the user can stop now, by the key that the page gave it.
static STOPS: Mutex<Vec<(String, Arc<AtomicBool>)>> = Mutex::new(Vec::new());

thread_local! {
    /// What stops the work of this thread.
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Lets the user stop the programs that `work` starts with `run_stoppable`, and no others.
pub fn stoppable<T>(key: &str, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let stops = || STOPS.lock().unwrap_or_else(PoisonError::into_inner);
    let stop = Arc::new(AtomicBool::new(false));
    stops().push((key.to_owned(), stop.clone()));
    STOP.set(Some(stop.clone()));
    let result = work();
    STOP.set(None);
    stops().retain(|(_, other)| !Arc::ptr_eq(other, &stop));
    result
}

pub fn stop(key: &str) {
    let stops = STOPS.lock().unwrap_or_else(PoisonError::into_inner);
    stops.iter().filter(|(other, _)| other == key).for_each(|(_, stop)| stop.store(true, Ordering::Relaxed));
}

/// `name` is for the user. Without `patience` it can take as long as it wants, such as an upload.
pub fn run(name: &str, command: &mut Command, patience: Option<Duration>, input: &[u8]) -> Result<Vec<u8>, String> {
    run_until(name, command, patience, input, None)
}

/// Like `run`, but the user can end it. Only for what leaves nothing half done.
pub fn run_stoppable(name: &str, command: &mut Command, patience: Option<Duration>, input: &[u8]) -> Result<Vec<u8>, String> {
    let stop = STOP.with_borrow(Clone::clone);
    // Its hooks and transfers end with it.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    run_until(name, command, patience, input, Some(stop.unwrap_or_default()))
}

fn run_until(
    name: &str,
    command: &mut Command,
    patience: Option<Duration>,
    input: &[u8],
    stop: Option<Arc<AtomicBool>>,
) -> Result<Vec<u8>, String> {
    let is_stopped = || stop.as_ref().is_some_and(|stop| stop.load(Ordering::Relaxed));
    let stopped = || format!("{name}: Stopped.");
    if is_stopped() {
        return Err(stopped());
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000); // No window.
    let mut child = command.spawn().map_err(|error| format!("Could not start {name}: {error}"))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Err(format!("{name} has no input or output."));
    };
    let input = input.to_owned();
    // Fails when the program ends early, which its status tells.
    thread::spawn(move || drop(stdin.write_all(&input)));
    let (output, problem) = (read(stdout), read(stderr));
    let started = Instant::now();
    let mut asked_at: Option<Instant> = None;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if patience.is_some_and(|patience| started.elapsed() > patience) {
            end(&mut child, stop.is_some(), true);
            let _ = child.wait();
            return Err(format!("{name} took too long."));
        }
        match asked_at {
            None if is_stopped() => {
                asked_at = Some(Instant::now());
                end(&mut child, true, false);
            }
            Some(at) if at.elapsed() > CLEAN_UP_TIME => end(&mut child, true, true),
            _ => {}
        }
        // Short for Git, which is often done at once. Longer for what takes time anyway.
        thread::sleep(Duration::from_millis(if started.elapsed().as_secs() < 1 { 2 } else { 50 }));
    };
    // It can have been done just before. If not, what it started can still hold its output open.
    if asked_at.is_some() && !status.success() {
        return Err(stopped());
    }
    let unreadable = |_| format!("Could not read from {name}.");
    let output = output.join().map_err(unreadable)?;
    if status.success() {
        return Ok(output);
    }
    let problem = problem.join().map_err(unreadable)?;
    // Some reasons, such as "nothing to commit", are only in the output.
    let reason = [problem, output].iter().map(|text| String::from_utf8_lossy(text).trim().to_owned()).find(|text| !text.is_empty());
    Err(format!("{name}: {}", reason.unwrap_or_else(|| "It failed and gave no reason.".to_owned())))
}

/// Ends the program, and with `is_group` also what it started. `now` gives it no time to clean up.
fn end(child: &mut Child, is_group: bool, now: bool) {
    #[cfg(unix)]
    if is_group {
        use rustix::process::{Pid, Signal, kill_process_group};
        if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
            // Fails when all of them have ended.
            let _ = kill_process_group(group, if now { Signal::KILL } else { Signal::TERM });
        }
        return;
    }
    let _ = (is_group, now, child.kill());
}

fn read(mut from: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut all = Vec::new();
        // What came before a failure is still worth showing.
        let _ = from.read_to_end(&mut all);
        all
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_user_can_stop_a_program_with_all_that_it_started() {
        let work = thread::spawn(|| {
            stoppable("here", || {
                run_stoppable("Git", Command::new("sh").args(["-c", "sleep 30 & sleep 30"]), None, b"")
            })
        });
        let started = Instant::now();
        while !work.is_finished() && started.elapsed() < Duration::from_secs(10) {
            stop("elsewhere");
            stop("here");
            thread::sleep(Duration::from_millis(10));
        }
        assert!(work.is_finished());
        assert_eq!(work.join().unwrap(), Err("Git: Stopped.".to_owned()));
    }

    #[test]
    fn a_stop_does_not_touch_what_cannot_be_stopped() {
        let done = stoppable("safe", || {
            stop("safe");
            let done = run("Git", Command::new("echo").arg("done"), None, b"")?;
            assert!(run_stoppable("Git", Command::new("echo").arg("done"), None, b"").is_err());
            Ok(done)
        });
        assert_eq!(done, Ok(b"done\n".to_vec()));
    }
}
