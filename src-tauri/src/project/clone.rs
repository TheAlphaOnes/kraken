//! Gets a repository of the internet into a new folder, and tells the page how it goes.

use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, async_runtime::spawn_blocking};
use tauri_plugin_dialog::DialogExt;

use super::{
    Projects,
    github::{self, BAD_ADDRESS, full_address, parts_of},
};

const EVENT: &str = "clone-changed";
/// Git prints nothing while a transfer waits on the network.
const STALL_AFTER: Duration = Duration::from_secs(20);
const LONGEST_DETAIL: usize = 200;
const LONGEST_ERROR: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Connecting,
    Counting,
    Receiving,
    Resolving,
    Checkout,
}

/// What the page shows of one clone.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneSnapshot {
    id: String,
    /// The address that Git gets, such as `https://github.com/owner/name`.
    address: String,
    /// The folder name, such as `name`.
    name: String,
    destination: String,
    phase: Phase,
    stage: Stage,
    percent: Option<u8>,
    detail: Option<String>,
    stalled: bool,
    error: Option<String>,
    started_at: u64,
    ended_at: Option<u64>,
}

struct Tracked {
    snapshot: CloneSnapshot,
    child: Arc<Mutex<Option<Child>>>,
    cancel: Arc<AtomicBool>,
    last_activity: Arc<Mutex<Instant>>,
}

/// The clones of this run. They live in memory only.
#[derive(Clone, Default)]
pub struct Clones(Arc<Mutex<HashMap<String, Tracked>>>);

impl Clones {
    fn lock(&self) -> Result<MutexGuard<'_, HashMap<String, Tracked>>, String> {
        self.0.lock().map_err(|error| error.to_string())
    }

    fn list(&self) -> Vec<CloneSnapshot> {
        let mut all: Vec<_> = match self.lock() {
            Ok(map) => map.values().map(|tracked| tracked.snapshot.clone()).collect(),
            Err(error) => {
                eprintln!("could not read the clones: {error}");
                Vec::new()
            }
        };
        all.sort_by_key(|clone| clone.started_at);
        all
    }

    fn publish(&self, app: &AppHandle) {
        if let Err(error) = app.emit(EVENT, self.list()) {
            eprintln!("could not report a clone change: {error}");
        }
    }

    fn update(&self, app: &AppHandle, id: &str, change: impl FnOnce(&mut CloneSnapshot)) {
        match self.lock() {
            Ok(mut map) => {
                if let Some(tracked) = map.get_mut(id) {
                    change(&mut tracked.snapshot);
                }
            }
            Err(error) => eprintln!("could not update the clone: {error}"),
        }
        self.publish(app);
    }

    /// Ends what still runs, so that nothing outlives the app.
    pub fn quit(&self) {
        let Ok(map) = self.lock() else { return };
        for tracked in map.values() {
            if tracked.snapshot.phase == Phase::Running {
                tracked.cancel.store(true, Ordering::SeqCst);
                if let Ok(mut slot) = tracked.child.lock()
                    && let Some(child) = slot.as_mut()
                {
                    kill_tree(child);
                }
            }
        }
    }
}

#[derive(Debug, PartialEq)]
struct Progress {
    stage: Stage,
    percent: Option<u8>,
    detail: Option<String>,
}

type OnProgress = Arc<dyn Fn(Progress) + Send + Sync>;

struct Attempt {
    success: bool,
    cancelled: bool,
    reason: String,
}

enum Outcome {
    Done,
    Cancelled,
    Failed(String),
}

fn start_clone(app: &AppHandle, clones: &Clones, address: &str, home: &Path) -> Result<CloneSnapshot, String> {
    let address = full_address(address)?;
    let (host, _, name) = parts_of(&address).ok_or(BAD_ADDRESS)?;
    let (host, name) = (host.to_owned(), name.to_owned());
    let folder = home.join(&name);
    if folder.symlink_metadata().is_ok() {
        return Err(format!("There is already a folder “{name}” there."));
    }
    {
        let map = clones.lock()?;
        if let Some(existing) = map.values().find(|tracked| Path::new(&tracked.snapshot.destination) == folder) {
            return Err(if existing.snapshot.phase == Phase::Running {
                "That repository is already being cloned.".to_owned()
            } else {
                "There is already a clone for that folder. Retry it or dismiss it first.".to_owned()
            });
        }
    }
    let id = next_id();
    let snapshot = CloneSnapshot {
        id: id.clone(),
        address: address.clone(),
        name: name.clone(),
        destination: folder.to_string_lossy().into_owned(),
        phase: Phase::Running,
        stage: Stage::Connecting,
        percent: None,
        detail: None,
        stalled: false,
        error: None,
        started_at: now_ms(),
        ended_at: None,
    };
    let child = Arc::new(Mutex::new(None));
    let cancel = Arc::new(AtomicBool::new(false));
    let last_activity = Arc::new(Mutex::new(Instant::now()));
    clones.lock()?.insert(
        id.clone(),
        Tracked {
            snapshot: snapshot.clone(),
            child: child.clone(),
            cancel: cancel.clone(),
            last_activity: last_activity.clone(),
        },
    );
    clones.publish(app);
    spawn_runner(
        app.clone(),
        id,
        address,
        host,
        folder,
        home.to_owned(),
        child,
        cancel,
        last_activity,
    );
    Ok(snapshot)
}

#[allow(clippy::too_many_arguments)]
fn spawn_runner(
    app: AppHandle,
    id: String,
    address: String,
    host: String,
    folder: PathBuf,
    home: PathBuf,
    child: Arc<Mutex<Option<Child>>>,
    cancel: Arc<AtomicBool>,
    last_activity: Arc<Mutex<Instant>>,
) {
    thread::spawn(move || {
        let finished = Arc::new(AtomicBool::new(false));
        let watcher = {
            let app = app.clone();
            let id = id.clone();
            let finished = finished.clone();
            let last_activity = last_activity.clone();
            thread::spawn(move || watch_stall(app, id, finished, last_activity))
        };
        let outcome = clone_into(&app, &id, &address, &host, &folder, &home, &child, &cancel, &last_activity);
        finished.store(true, Ordering::Relaxed);
        let _ = watcher.join();
        let clones = app.state::<Clones>();
        match outcome {
            Outcome::Done => {
                let projects = app.state::<Projects>();
                match projects.add(&app, &folder) {
                    Ok(info) => clones.update(&app, &id, |snapshot| {
                        snapshot.destination = info.path;
                        snapshot.phase = Phase::Done;
                        snapshot.stage = Stage::Checkout;
                        snapshot.percent = Some(100);
                        snapshot.detail = None;
                        snapshot.stalled = false;
                        snapshot.ended_at = Some(now_ms());
                    }),
                    Err(error) => fail(&app, &clones, &id, &folder, error),
                }
            }
            Outcome::Cancelled => {
                remove_partial(&folder);
                clones.update(&app, &id, |snapshot| {
                    snapshot.phase = Phase::Cancelled;
                    snapshot.stalled = false;
                    snapshot.ended_at = Some(now_ms());
                });
            }
            Outcome::Failed(error) => fail(&app, &clones, &id, &folder, error),
        }
    });
}

fn fail(app: &AppHandle, clones: &Clones, id: &str, folder: &Path, error: String) {
    remove_partial(folder);
    clones.update(app, id, |snapshot| {
        snapshot.phase = Phase::Failed;
        snapshot.stalled = false;
        snapshot.error = Some(clamp(error, LONGEST_ERROR));
        snapshot.ended_at = Some(now_ms());
    });
}

#[allow(clippy::too_many_arguments)]
fn clone_into(
    app: &AppHandle,
    id: &str,
    address: &str,
    host: &str,
    folder: &Path,
    home: &Path,
    child: &Arc<Mutex<Option<Child>>>,
    cancel: &Arc<AtomicBool>,
    last_activity: &Arc<Mutex<Instant>>,
) -> Outcome {
    let on_progress = {
        let app = app.clone();
        let id = id.to_owned();
        let last_activity = last_activity.clone();
        Arc::new(move |progress: Progress| {
            if let Ok(mut at) = last_activity.lock() {
                *at = Instant::now();
            }
            let clones = app.state::<Clones>();
            clones.update(&app, &id, |snapshot| {
                snapshot.stage = progress.stage;
                if progress.percent.is_some() {
                    snapshot.percent = progress.percent;
                }
                snapshot.detail = progress.detail;
                snapshot.stalled = false;
            });
        }) as OnProgress
    };
    let (mut command, is_gh) = github::clone_command(address, host, folder, home);
    let first = run_command(&mut command, child, cancel, on_progress.clone());
    if is_gh && !first.cancelled && !first.success && first.reason.contains("gh auth login") {
        // Without a login, Git can still get a public repository.
        remove_partial(folder);
        let mut command = github::git_clone_command(address, folder, home);
        let second = run_command(&mut command, child, cancel, on_progress);
        return outcome_of(second);
    }
    outcome_of(first)
}

fn outcome_of(attempt: Attempt) -> Outcome {
    if attempt.cancelled {
        Outcome::Cancelled
    } else if attempt.success {
        Outcome::Done
    } else {
        Outcome::Failed(attempt.reason)
    }
}

fn run_command(
    command: &mut Command,
    child_slot: &Arc<Mutex<Option<Child>>>,
    cancel: &Arc<AtomicBool>,
    on_progress: OnProgress,
) -> Attempt {
    if cancel.load(Ordering::SeqCst) {
        return Attempt { success: false, cancelled: true, reason: String::new() };
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000); // No window.
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Attempt { success: false, cancelled: false, reason: format!("Could not start Git: {error}") },
    };
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        return Attempt { success: false, cancelled: false, reason: "Git has no output.".to_owned() };
    };
    match child_slot.lock() {
        Ok(mut slot) => *slot = Some(child),
        Err(error) => return Attempt { success: false, cancelled: false, reason: format!("Could not watch Git: {error}") },
    }
    let progress = thread::spawn(move || read_progress(stderr, on_progress));
    let output = thread::spawn(move || {
        let mut all = Vec::new();
        let mut stdout = stdout;
        let _ = stdout.read_to_end(&mut all);
        all
    });
    let status = loop {
        let mut slot = match child_slot.lock() {
            Ok(slot) => slot,
            Err(_) => break None,
        };
        let Some(child) = slot.as_mut() else { break None };
        match child.try_wait() {
            Ok(Some(status)) => {
                slot.take();
                break Some(status);
            }
            Ok(None) => {
                if cancel.load(Ordering::SeqCst) {
                    kill_tree(child);
                }
            }
            Err(_) => {
                kill_tree(child);
                let _ = child.wait();
                slot.take();
                break None;
            }
        }
        drop(slot);
        thread::sleep(Duration::from_millis(50));
    };
    let complaints = progress.join().unwrap_or_default();
    let output = output.join().unwrap_or_default();
    let cancelled = cancel.load(Ordering::SeqCst);
    let success = status.is_some_and(|status| status.success()) && !cancelled;
    let reason = if success || cancelled {
        String::new()
    } else {
        let output = String::from_utf8_lossy(&output).trim().to_owned();
        [complaints, output].into_iter().find(|text| !text.is_empty()).unwrap_or_else(|| "Git failed and gave no reason.".to_owned())
    };
    Attempt { success, cancelled, reason }
}

/// Reads Git's progress, which it separates with `\r` as well as `\n`. Returns what it complained about.
fn read_progress(stderr: impl Read, on_progress: OnProgress) -> String {
    let mut reader = stderr;
    let mut pending = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut complaints: Vec<String> = Vec::new();
    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(_) => break,
        };
        pending.extend_from_slice(&chunk[..read]);
        while let Some(at) = pending.iter().position(|byte| *byte == b'\r' || *byte == b'\n') {
            let line: Vec<u8> = pending.drain(..=at).collect();
            let line = String::from_utf8_lossy(&line[..line.len() - 1]).trim().to_owned();
            if line.is_empty() {
                continue;
            }
            if let Some(progress) = parse_progress(&line) {
                on_progress(progress);
            } else {
                complaints.push(line);
                if complaints.len() > 8 {
                    complaints.remove(0);
                }
            }
        }
    }
    if !pending.is_empty() {
        let line = String::from_utf8_lossy(&pending).trim().to_owned();
        if !line.is_empty() {
            complaints.push(line);
        }
    }
    complaints.join("\n")
}

fn parse_progress(line: &str) -> Option<Progress> {
    let trimmed = line.trim();
    let stage = if trimmed.starts_with("remote: Enumerating objects")
        || trimmed.starts_with("remote: Counting objects")
        || trimmed.starts_with("remote: Compressing objects")
    {
        Stage::Counting
    } else if trimmed.starts_with("Receiving objects") {
        Stage::Receiving
    } else if trimmed.starts_with("Resolving deltas") {
        Stage::Resolving
    } else if trimmed.starts_with("Updating files")
        || trimmed.starts_with("Checking out files")
        || trimmed.starts_with("Filtering content")
    {
        Stage::Checkout
    } else if trimmed.starts_with("Cloning into") {
        return Some(Progress { stage: Stage::Connecting, percent: None, detail: None });
    } else {
        return None;
    };
    let Some(percent_at) = trimmed.find('%') else {
        return Some(Progress { stage, percent: None, detail: None });
    };
    let Some((_, percent_text)) = trimmed[..percent_at].rsplit_once(':') else {
        return Some(Progress { stage, percent: None, detail: None });
    };
    let percent = percent_text.trim().parse::<u8>().ok().map(|percent| percent.min(100));
    let detail = trimmed[percent_at + 1..]
        .split_once(',')
        .map(|(_, detail)| detail.trim())
        .filter(|detail| !detail.is_empty() && !detail.starts_with("done"))
        .map(|detail| clamp(detail.to_owned(), LONGEST_DETAIL));
    Some(Progress { stage, percent, detail })
}

fn watch_stall(app: AppHandle, id: String, finished: Arc<AtomicBool>, last_activity: Arc<Mutex<Instant>>) {
    while !finished.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_secs(1));
        if finished.load(Ordering::Relaxed) {
            break;
        }
        let idle = last_activity.lock().map(|at| at.elapsed()).unwrap_or_default();
        if idle < STALL_AFTER {
            continue;
        }
        let clones = app.state::<Clones>();
        let already = clones.lock().ok().and_then(|map| map.get(&id).map(|tracked| tracked.snapshot.stalled)).unwrap_or(true);
        if !already {
            clones.update(&app, &id, |snapshot| snapshot.stalled = true);
        }
    }
}

fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
    let _ = child.kill();
}

fn remove_partial(folder: &Path) {
    if folder.symlink_metadata().is_ok_and(|meta| meta.is_dir())
        && let Err(error) = fs::remove_dir_all(folder)
    {
        eprintln!("could not remove the unfinished clone at {}: {error}", folder.display());
    }
}

fn clamp(text: String, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text;
    }
    let mut cut: String = text.chars().take(longest.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

fn next_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("clone-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.as_millis() as u64).unwrap_or(0)
}

/// Opens the folder dialog, then starts the clone. Nothing after a cancel.
#[tauri::command]
pub async fn project_clone_start(
    app: AppHandle,
    clones: State<'_, Clones>,
    address: String,
) -> Result<Option<CloneSnapshot>, String> {
    let clones = clones.inner().clone();
    spawn_blocking(move || {
        let dialog = app.dialog().file().set_title("Choose where the new folder goes");
        let Some(home) = dialog.blocking_pick_folder() else { return Ok(None) };
        let home = home.into_path().map_err(|error| error.to_string())?;
        start_clone(&app, &clones, &address, &home).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Ends the clone and removes what it wrote so far.
#[tauri::command]
pub async fn project_clone_cancel(clones: State<'_, Clones>, id: String) -> Result<bool, String> {
    let clones = clones.inner().clone();
    spawn_blocking(move || {
        let map = clones.lock()?;
        let Some(tracked) = map.get(&id) else { return Ok(false) };
        if tracked.snapshot.phase != Phase::Running {
            return Ok(false);
        }
        tracked.cancel.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = tracked.child.lock()
            && let Some(child) = slot.as_mut()
        {
            kill_tree(child);
        }
        Ok(true)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Starts the same clone again, into the same folder.
#[tauri::command]
pub async fn project_clone_retry(
    app: AppHandle,
    clones: State<'_, Clones>,
    id: String,
) -> Result<CloneSnapshot, String> {
    let clones = clones.inner().clone();
    spawn_blocking(move || {
        let (address, destination, host) = {
            let map = clones.lock()?;
            let tracked = map.get(&id).ok_or("This clone is not there any more.")?;
            if tracked.snapshot.phase == Phase::Running {
                return Err("It is still cloning.".to_owned());
            }
            let destination = PathBuf::from(&tracked.snapshot.destination);
            let host = parts_of(&tracked.snapshot.address).map(|(host, _, _)| host.to_owned()).ok_or(BAD_ADDRESS)?;
            (tracked.snapshot.address.clone(), destination, host)
        };
        remove_partial(&destination);
        {
            let map = clones.lock()?;
            if map.values().any(|other| {
                other.snapshot.id != id
                    && other.snapshot.phase == Phase::Running
                    && Path::new(&other.snapshot.destination) == destination
            }) {
                return Err("That folder is already being cloned.".to_owned());
            }
        }
        let home = destination.parent().ok_or("The folder is not there any more.")?.to_owned();
        let child = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let last_activity = Arc::new(Mutex::new(Instant::now()));
        let snapshot = {
            let mut map = clones.lock()?;
            let tracked = map.get_mut(&id).ok_or("This clone is not there any more.")?;
            tracked.snapshot.phase = Phase::Running;
            tracked.snapshot.stage = Stage::Connecting;
            tracked.snapshot.percent = None;
            tracked.snapshot.detail = None;
            tracked.snapshot.stalled = false;
            tracked.snapshot.error = None;
            tracked.snapshot.started_at = now_ms();
            tracked.snapshot.ended_at = None;
            tracked.child = child.clone();
            tracked.cancel = cancel.clone();
            tracked.last_activity = last_activity.clone();
            tracked.snapshot.clone()
        };
        clones.publish(&app);
        spawn_runner(app.clone(), id, address, host, destination, home, child, cancel, last_activity);
        Ok(snapshot)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_clone_list(clones: State<'_, Clones>) -> Result<Vec<CloneSnapshot>, String> {
    Ok(clones.list())
}

/// Forgets a clone that has ended. Its folder stays.
#[tauri::command]
pub async fn project_clone_discard(app: AppHandle, clones: State<'_, Clones>, id: String) -> Result<(), String> {
    let clones = clones.inner().clone();
    spawn_blocking(move || {
        {
            let mut map = clones.lock()?;
            if map.get(&id).is_some_and(|tracked| tracked.snapshot.phase == Phase::Running) {
                return Err("It is still cloning.".to_owned());
            }
            map.remove(&id);
        }
        clones.publish(&app);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_git_progress() {
        assert_eq!(
            parse_progress("Cloning into 'name'..."),
            Some(Progress { stage: Stage::Connecting, percent: None, detail: None })
        );
        assert_eq!(
            parse_progress("remote: Enumerating objects: 123, done."),
            Some(Progress { stage: Stage::Counting, percent: None, detail: None })
        );
        assert_eq!(
            parse_progress("remote: Counting objects: 100% (123/123), done."),
            Some(Progress { stage: Stage::Counting, percent: Some(100), detail: None })
        );
        assert_eq!(
            parse_progress("Receiving objects:  42% (123/456), 1.23 MiB | 2.34 MiB/s"),
            Some(Progress { stage: Stage::Receiving, percent: Some(42), detail: Some("1.23 MiB | 2.34 MiB/s".to_owned()) })
        );
        assert_eq!(
            parse_progress("Resolving deltas: 100% (12/12), done."),
            Some(Progress { stage: Stage::Resolving, percent: Some(100), detail: None })
        );
        assert_eq!(
            parse_progress("Updating files: 100% (12/12), done."),
            Some(Progress { stage: Stage::Checkout, percent: Some(100), detail: None })
        );
        assert_eq!(
            parse_progress("Filtering content:  50% (1/2), 1.00 MiB | 2.00 MiB/s"),
            Some(Progress { stage: Stage::Checkout, percent: Some(50), detail: Some("1.00 MiB | 2.00 MiB/s".to_owned()) })
        );
        assert_eq!(parse_progress("fatal: repository not found"), None);
    }

    #[cfg(unix)]
    #[test]
    fn reads_progress_while_the_program_runs() {
        let mut command = Command::new("/bin/sh");
        command.args([
            "-c",
            "printf 'Receiving objects:  42%% (1/2), 1.00 MiB | 2.00 MiB/s\\r' >&2; sleep 0.1; printf 'Receiving objects: 100%% (2/2), done.\\n' >&2",
        ]);
        let slot = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_for_thread = seen.clone();
        let attempt = run_command(
            &mut command,
            &slot,
            &cancel,
            Arc::new(move |progress| seen_for_thread.lock().unwrap().push(progress)),
        );
        assert!(attempt.success);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].stage, Stage::Receiving);
        assert_eq!(seen[0].percent, Some(42));
        assert_eq!(seen[0].detail.as_deref(), Some("1.00 MiB | 2.00 MiB/s"));
        assert_eq!(seen[1].percent, Some(100));
        assert_eq!(seen[1].detail, None);
    }

    #[cfg(unix)]
    #[test]
    fn cancel_ends_the_program_and_what_it_started() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 60 & echo $!; wait"]);
        let slot = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let (slot_for_thread, cancel_for_thread) = (slot.clone(), cancel.clone());
        let handle = thread::spawn(move || {
            run_command(&mut command, &slot_for_thread, &cancel_for_thread, Arc::new(|_| {}))
        });
        let mut pid = None;
        for _ in 0..100 {
            if let Ok(slot) = slot.lock()
                && let Some(child) = slot.as_ref()
            {
                pid = Some(child.id());
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let pid = pid.expect("the program did not start");
        cancel.store(true, Ordering::SeqCst);
        let attempt = handle.join().unwrap();
        assert!(attempt.cancelled);
        assert!(!attempt.success);
        thread::sleep(Duration::from_millis(100));
        let lives = Command::new("/bin/kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status();
        assert!(!lives.unwrap().success());
    }
}
