//! The other computers of the user, which they reach with `hop`. The agent of a chat can work on one of them,
//! while the worktree of the chat stays here as well, see `project/mirror.rs`.

pub mod door;
pub mod hop;
pub mod places;
pub mod start;

use std::{path::{Path, PathBuf}, process::Command, sync::PoisonError, thread};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, State, async_runtime::spawn_blocking};

use crate::{
    agents::{driver::built_in, environment},
    dropped_files::DroppedFiles,
    project::{Projects, config_folder, mirror::{self, Brought}, with_root, worktrees},
};
use places::Place;

/// In the shared folder of each machine.
const HOME: &str = "krakencode";
const FULL: &str = "full";
const GIVE: &str = r#"mkdir -p "$1" && cd "$1" && tar -xf - && pwd -P"#;
const LONGEST_COMMAND: usize = 300;
const MOST_JOBS: usize = 50;

/// One that is paired.
#[derive(Debug, Deserialize, Serialize)]
pub struct Machine {
    name: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    user: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machines {
    is_installed: bool,
    machines: Vec<Machine>,
}

/// How one is now. Asked apart, because one that is asleep takes a while.
#[derive(Debug, Deserialize, Serialize)]
pub struct MachineState {
    name: String,
    #[serde(default)]
    online: bool,
    #[serde(default)]
    mode: Option<String>,
    /// Why it is not online.
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct About {
    #[serde(default)]
    system: String,
    #[serde(default)]
    arch: String,
    #[serde(default)]
    hop: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    cores: Option<u32>,
    #[serde(default)]
    memory: Option<u64>,
    #[serde(default)]
    agents: Vec<AgentThere>,
}

/// One that the app knows.
#[derive(Debug, Deserialize, Serialize)]
pub struct AgentThere {
    id: String,
    name: String,
    /// `ready`, `signedOut` or `missing`.
    state: String,
    /// Signs in to it, or installs it. For a terminal there.
    command: Option<String>,
}

/// What this computer started there and still runs.
#[derive(Debug, Serialize)]
pub struct Job {
    id: String,
    command: String,
    started: String,
    folder: String,
}

#[derive(Debug, Serialize)]
pub struct PlaceInfo {
    /// The worktree here.
    folder: PathBuf,
    machine: String,
}

/// Call it once, at the start.
pub fn restore(app: &AppHandle) -> Result<(), String> {
    places::restore(&config_folder(app)?)?;
    clear_left(|_| true);
    Ok(())
}

/// Removes what could not be removed when its machine did not answer.
fn clear_left(answers: impl Fn(&str) -> bool) {
    let left: Vec<_> = places::all().into_iter().filter(|place| place.is_left && answers(&place.machine)).collect();
    if !left.is_empty() {
        thread::spawn(move || left.iter().for_each(clear));
    }
}

/// The worktree is gone, so its folder on the machine goes too. When the machine does not answer, at a later start.
pub fn give_up(place: Place) -> Result<(), String> {
    let place = Place { is_left: true, ..place };
    places::keep(place.clone())?;
    thread::spawn(move || clear(&place));
    Ok(())
}

fn clear(place: &Place) {
    let turn = places::turn(&place.top);
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    // It can be in use again.
    if !places::all().contains(place) {
        return;
    }
    if let Err(error) = stop_all(place).and_then(|()| mirror::leave(place)).and_then(|()| places::forget(place)) {
        eprintln!("the folder of a chat is still on {}: {error}", place.machine);
    }
}

/// Runs what waits for another computer, away from the async threads.
async fn far<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn machine_list() -> Result<Machines, String> {
    far(|| {
        if environment::find(hop::PROGRAM).is_none() {
            return Ok(Machines { is_installed: false, machines: Vec::new() });
        }
        Ok(Machines { is_installed: true, machines: hop::read::<Option<_>>(&["list", "--json"])?.unwrap_or_default() })
    })
    .await
}

#[tauri::command]
pub async fn machine_states() -> Result<Vec<MachineState>, String> {
    #[derive(Deserialize)]
    struct Status {
        #[serde(default)]
        machines: Vec<MachineState>,
    }
    far(|| {
        let machines = hop::read::<Status>(&["status", "--json"])?.machines;
        clear_left(|name| machines.iter().any(|machine| machine.online && machine.name == name));
        Ok(machines)
    })
    .await
}

/// What it is, and which agents work there.
#[tauri::command]
pub async fn machine_look(machine: String) -> Result<About, String> {
    far(move || {
        hop::check_name(&machine)?;
        let mut about: About = hop::read(&["info", &machine, "--json"])?;
        // In a sandbox, an agent of the user can neither be found nor asked.
        if about.mode == FULL {
            let drivers = built_in();
            let wanted = drivers.each_ref().map(|driver| {
                let check = driver.login.as_ref().map(|login| login.check.join(" ")).unwrap_or_default();
                [driver.id.clone(), driver.program.clone(), check]
            });
            let states = start::agents(&machine, &wanted)?;
            // In the usual order, because each one is told when it is known.
            let there = drivers.into_iter().filter_map(|driver| {
                let (_, state) = states.iter().find(|(id, _)| *id == driver.id)?;
                let command = match state.as_str() {
                    "missing" => driver.install_command.map(str::to_owned),
                    "signedOut" => driver.login.map(|login| login.far_command.unwrap_or(login.command)),
                    _ => None,
                };
                Some(AgentThere { id: driver.id, name: driver.name, state: state.clone(), command })
            });
            about.agents = there.collect();
        }
        Ok(about)
    })
    .await
}

/// With the code that `hop share` told on it. The code is like a password, so it is in no argument.
#[tauri::command]
pub async fn machine_add(code: String, name: String) -> Result<(), String> {
    far(move || {
        let code = code.trim();
        if code.is_empty() || code.contains(char::is_whitespace) {
            return Err("This is not a code. Copy all of what “hop share” shows, from “hop_” on.".to_owned());
        }
        let mut request = json!({ "v": 1, "op": "add", "code": code });
        if !name.trim().is_empty() {
            hop::check_name(name.trim())?;
            request["name"] = Value::from(name.trim());
        }
        hop::ask(&request).map(drop)
    })
    .await
}

#[tauri::command]
pub async fn machine_rename(machine: String, name: String) -> Result<(), String> {
    far(move || {
        let name = name.trim();
        hop::check_name(&machine)?;
        hop::check_name(name)?;
        hop::run(&["rename", &machine, name])?;
        for place in places::all().into_iter().filter(|place| place.machine == machine) {
            places::keep(Place { machine: name.to_owned(), ..place.clone() })?;
            places::forget(&place)?;
        }
        Ok(())
    })
    .await
}

/// Its chats go on here, with the files that they have here.
#[tauri::command]
pub async fn machine_remove(machine: String) -> Result<(), String> {
    far(move || {
        hop::check_name(&machine)?;
        hop::run(&["remove", &machine])?;
        places::all().iter().filter(|place| place.machine == machine).try_for_each(places::forget)
    })
    .await
}

/// What this computer started there.
#[derive(Debug, Deserialize)]
struct Session {
    id: String,
    #[serde(default)]
    command: Vec<String>,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    started: String,
}

fn running(machine: &str) -> Result<impl Iterator<Item = Session>, String> {
    hop::check_name(machine)?;
    let all: Option<Vec<Session>> = hop::read(&["jobs", machine, "--json"])?;
    Ok(all.unwrap_or_default().into_iter().filter(|session| session.state == "running"))
}

/// An agent goes on there when the connection was lost, and could not be told that its chat left.
fn stop_all(place: &Place) -> Result<(), String> {
    let folder = place.folder();
    for session in running(&place.machine)? {
        if Path::new(&session.dir).ancestors().any(|dir| dir.ends_with(&folder)) {
            // It can end by itself in this moment. What does not end shows in the settings.
            if let Err(error) = hop::run(&["stop", &place.machine, &session.id]) {
                eprintln!("could not stop {} on {}: {error}", session.id, place.machine);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn machine_jobs(machine: String) -> Result<Vec<Job>, String> {
    far(move || {
        Ok(running(&machine)?
            .filter(|session| !hop::is_script(&session.command))
            .take(MOST_JOBS)
            .map(|Session { id, command, dir, started, .. }| Job { id, command: spoken(&command), started, folder: dir })
            .collect())
    })
    .await
}

/// Without the script that starts an agent of the app in the shell of the user.
fn spoken(command: &[String]) -> String {
    let own = command.iter().position(|word| word == "sh").filter(|_| command.first().is_some_and(|word| word == "/bin/sh"));
    let words = own.map_or(command, |at| &command[at + 1..]);
    let words: Vec<_> = words.iter().map(String::as_str).filter(|word| !word.starts_with("kraken-") && !word.is_empty()).collect();
    let line = words.join(" ").replace(char::is_control, " ");
    if line.is_empty() { "Terminal of the app".to_owned() } else { line.chars().take(LONGEST_COMMAND).collect() }
}

#[tauri::command]
pub async fn machine_stop_job(machine: String, job: String) -> Result<(), String> {
    far(move || {
        hop::check_name(&machine)?;
        if !job.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("There is no such job.".to_owned());
        }
        hop::run(&["stop", &machine, &job]).map(drop)
    })
    .await
}

#[tauri::command]
pub fn machine_places() -> Vec<PlaceInfo> {
    let known = places::all().into_iter().filter(|place| !place.is_left);
    known.map(|Place { top, machine, .. }| PlaceInfo { folder: top, machine }).collect()
}

/// Lets the agent of a worktree work on a machine from now on, and sends all files there.
#[tauri::command]
pub async fn machine_place(projects: State<'_, Projects>, project: String, worktree: String, machine: String) -> Result<Brought, String> {
    let (home, folder) = (projects.worktrees()?, projects.root(&worktree)?);
    with_root(projects, project, move |root| {
        hop::check_name(&machine)?;
        let top = mirror::top(&folder)?;
        if !top.starts_with(&home) {
            return Err("Only a chat with a worktree of its own can work on a machine.".to_owned());
        }
        if let Some(before) = places::of(&top) {
            if before.machine == machine {
                return mirror::send(&before);
            }
            leave(&before, false)?;
        }
        let about: About = hop::read(&["info", &machine, "--json"])?;
        if about.mode != FULL {
            return Err(format!(
                "“{machine}” does not let agents of this computer work there yet. Run “hop mode full” on it, if they may do all that you can do there."
            ));
        }
        // What is left from before would be in the way.
        if let Some(left) = places::all().iter().find(|place| place.top == top && place.machine == machine) {
            clear(left);
        }
        let name = top.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let place = Place { top, machine, project: format!("{HOME}/{}", worktrees::own_name(root)), name, there: None, is_left: false };
        places::keep(place.clone())?;
        mirror::send(&place).inspect_err(|_| {
            if let Err(error) = give_up(place.clone()) {
                eprintln!("{error}");
            }
        })
    })
    .await
}

/// Works here again. What is only on the machine comes here first, unless `force` says that it can go.
#[tauri::command]
pub async fn machine_leave(projects: State<'_, Projects>, worktree: String, force: bool) -> Result<Brought, String> {
    let folder = projects.root(&worktree)?;
    far(move || places::of(&folder).map_or_else(|| Ok(Brought::default()), |place| leave(&place, force))).await
}

fn leave(place: &Place, force: bool) -> Result<Brought, String> {
    let brought = if force { Brought::default() } else { mirror::bring(place)? };
    mirror::unmark(place)?;
    give_up(place.clone())?;
    Ok(brought)
}

#[tauri::command]
pub async fn machine_send(projects: State<'_, Projects>, worktree: String) -> Result<Brought, String> {
    let folder = projects.root(&worktree)?;
    far(move || places::of(&folder).map_or_else(|| Ok(Brought::default()), |place| mirror::send(&place))).await
}

#[tauri::command]
pub async fn machine_bring(projects: State<'_, Projects>, worktree: String) -> Result<Brought, String> {
    let folder = projects.root(&worktree)?;
    far(move || places::of(&folder).map_or_else(|| Ok(Brought::default()), |place| mirror::bring(&place))).await
}

/// Copies a file or a folder that a message names to the machine, beside the worktree. Returns its path there.
#[tauri::command]
pub async fn machine_give(
    projects: State<'_, Projects>,
    dropped: State<'_, DroppedFiles>,
    worktree: String,
    path: PathBuf,
) -> Result<String, String> {
    let folder = projects.root(&worktree)?;
    let place = places::of(&folder).ok_or("This chat works on this computer.")?;
    let is_in_project = path.canonicalize().is_ok_and(|real| projects.owner(&folder).is_ok_and(|owner| real.starts_with(owner)));
    if !is_in_project && !dropped.has(&path) {
        return Err(format!("Attach “{}” again, so that it can be copied to {}.", path.display(), place.machine));
    }
    far(move || {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return Err("This path has no name.".to_owned()) };
        let mut pack = Command::new("tar");
        pack.current_dir(parent).args(["-cf", "-", "--"]).arg(name);
        let into = format!("{}/files/{}", place.project, worktrees::own_name(parent));
        let output = mirror::pipe(&mut pack, b"", &mut hop::script(&place.machine, GIVE, &[&into])?)?;
        let there = String::from_utf8_lossy(&output).trim().to_owned();
        Ok(format!("{there}/{}", name.to_string_lossy()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_is_told_without_our_script() {
        let words = |words: &[&str]| spoken(&words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>());
        assert_eq!(words(&["/bin/sh", "-c", "s=…\nexec", "sh", "codex", "app-server"]), "codex app-server");
        assert_eq!(words(&["/bin/sh", "-c", "s=…", "sh", "kraken-0a", "npm run dev"]), "npm run dev");
        assert_eq!(words(&["/bin/sh", "-c", "s=…", "sh", "kraken-0a", ""]), "Terminal of the app");
        assert_eq!(words(&["cargo", "test"]), "cargo test");
    }
}
