//! What KrakenCode needs of this computer, with everything that it started: now, and over
//! the last 30 days. It stays on this computer.

mod history;
mod processes;

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tauri::{AppHandle, Manager, async_runtime::spawn_blocking};

use crate::agents::Agents;
use history::{History, Minute, Minutes};
pub use history::Summary;
pub use processes::Program;
use processes::{Look, Looker};

/// Between two looks while nobody watches. One takes a few milliseconds.
const PAUSE: Duration = Duration::from_secs(20);
/// Two looks that are closer say nothing about the processor.
const SHORTEST: Duration = Duration::from_millis(500);

static BEGAN: OnceLock<Instant> = OnceLock::new();

#[derive(Default)]
pub struct Performance(Mutex<State>);

#[derive(Default)]
struct State {
    looker: Looker,
    last: Option<(Instant, Look)>,
    minutes: Minutes,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Now {
    #[serde(flatten)]
    look: Look,
    /// The memory of this computer, in bytes.
    machine_memory: u64,
    /// Such as "macOS 26.1".
    system: String,
    version: &'static str,
}

impl Performance {
    fn state(&self) -> MutexGuard<'_, State> {
        // A look that panicked left nothing that the next one cannot use.
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The first thing that the app does, to know how long its start takes.
pub fn begin() {
    BEGAN.get_or_init(Instant::now);
}

/// The window can be seen now.
pub fn started(app: &AppHandle) {
    let Some(began) = BEGAN.get() else { return };
    app.state::<Performance>().state().minutes.started(u32::try_from(began.elapsed().as_millis()).unwrap_or(u32::MAX));
}

/// Looks now and then until the app ends.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let mut has_failed = false;
        loop {
            // A full disk fails each time, and one line about it is enough.
            match look(&app) {
                Err(error) if !has_failed => {
                    eprintln!("could not keep the performance: {error}");
                    has_failed = true;
                }
                _ => {}
            }
            thread::sleep(PAUSE);
        }
    });
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// A development build has its own, because its numbers are not those of the app.
fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().app_data_dir().map_err(|error| error.to_string())?;
    Ok(data.join(if cfg!(debug_assertions) { "performance-dev" } else { "performance" }))
}

fn look(app: &AppHandle) -> Result<Look, String> {
    let agents = app.state::<Agents>().programs();
    let performance = app.state::<Performance>();
    let mut state = performance.state();
    if let Some((_, look)) = state.last.as_ref().filter(|(time, _)| time.elapsed() < SHORTEST) {
        return Ok(look.clone());
    }
    let elapsed = state.last.as_ref().map(|(time, _)| time.elapsed());
    let look = state.looker.look(&agents, elapsed).ok_or("This system does not tell about its processes.")?;
    state.last = Some((Instant::now(), look.clone()));
    let Some(minute) = state.minutes.add(&look, now()) else { return Ok(look) };
    drop(state);
    history::keep(&folder(app)?, &minute)?;
    Ok(look)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn performance_now(app: AppHandle) -> Result<Now, String> {
    blocking(move || {
        let system = [sysinfo::System::name(), sysinfo::System::os_version()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        Ok(Now { look: look(&app)?, machine_memory: processes::machine_memory(), system, version: env!("CARGO_PKG_VERSION") })
    })
    .await
}

#[tauri::command]
pub async fn performance_history(app: AppHandle, hours: u32) -> Result<History, String> {
    blocking(move || {
        let current: Option<Minute> = app.state::<Performance>().state().minutes.current();
        history::read(&folder(&app)?, u64::from(hours.clamp(1, 24 * 30)), now(), current)
    })
    .await
}

/// The page did not answer for so long.
#[tauri::command]
pub fn performance_freeze(app: AppHandle, milliseconds: u32) {
    app.state::<Performance>().state().minutes.froze(milliseconds);
}

#[tauri::command]
pub async fn performance_forget(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        app.state::<Performance>().state().minutes = Minutes::default();
        history::forget(&folder(&app)?)
    })
    .await
}

/// A short look at the minute that is going on, for the reports that the user allows.
pub fn summary(app: &AppHandle) -> Option<Summary> {
    let performance = app.state::<Performance>();
    let state = performance.state();
    state.minutes.current().map(|minute| minute.summary())
}
