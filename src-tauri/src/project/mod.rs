//! The folders the user works in.

pub mod begin;
mod chat_space;
pub mod clone;
pub mod files;
pub mod github;
mod git;
pub mod join;
pub mod kraken;
pub mod media;
pub mod parts;
mod program;
pub mod publish;
pub mod remote;
mod search;
pub mod trust;
pub mod unfinished;
pub mod worktrees;

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use files::{Entry, TextFile, Written};
use git::{Branch, Change, Commit, Earlier, Head, Look, Scope, Span, Touched};
use kraken::{Item, KrakenSkill, Shelf};
pub use program::run as run_program;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, State, Url,
    async_runtime::spawn_blocking,
    ipc::{InvokeBody, Request, Response},
};
use tauri_plugin_dialog::DialogExt;

use crate::saving;

const EVENT: &str = "project-changed";
const SAVED_NAME: &str = "projects.json";
const OLD_SAVED_NAME: &str = "project";
/// What is left of a list that cannot be read as one.
const DAMAGED_NAME: &str = "projects.damaged";
/// The folder for the chats without a project. The app shows it by this name.
const HOME_NAME: &str = "No project";
/// Tools write many files at once. One report is enough for all of them.
const QUIET_TIME: Duration = Duration::from_millis(200);
/// Full of changes that nobody looks at.
const NOISY: [&str; 4] = [".git", "node_modules", "target", "dist"];

/// The folders that the user opened. The webview can only name one of these.
#[derive(Default)]
pub struct Projects(Mutex<Contents>);

#[derive(Default)]
struct Contents {
    /// With the home.
    known: Vec<PathBuf>,
    /// A folder of the app, where the chats without a project work. It is always there, and nobody else writes in it.
    home: PathBuf,
    open: Option<Open>,
    /// The worktree of the chat in front.
    entered: Option<Open>,
    /// Where the app keeps the worktrees that it made.
    worktrees: PathBuf,
    /// Where agents may start.
    trusted: Vec<PathBuf>,
    /// The worktrees with the work of somebody else. The others follow their project.
    doubted: Vec<PathBuf>,
    /// Where the last new project went.
    place: Option<PathBuf>,
    /// The list of the last launch is in here or kept elsewhere, so it can be written over.
    is_read: bool,
    /// A list was lost once, and with it which worktrees hold the work of somebody else.
    is_rebuilt: bool,
    /// What went wrong at the start, until the page has it.
    problem: Option<String>,
}

impl Contents {
    /// When the start failed, the app has no place for worktrees, and then nothing is in it.
    fn in_worktrees(&self, path: &Path) -> bool {
        !self.worktrees.as_os_str().is_empty() && path.starts_with(&self.worktrees)
    }

    fn is_doubted(&self, root: &Path) -> bool {
        self.doubted.iter().any(|doubted| root.starts_with(doubted))
    }

    fn write(&self, config: &Path) -> Result<(), String> {
        let saved = Saved {
            projects: self.known.iter().filter(|known| **known != self.home).cloned().collect(),
            open: self.open.as_ref().map(|open| open.root.clone()),
            trusted: Some(self.trusted.clone()),
            doubted: self.doubted.clone(),
            place: self.place.clone(),
            is_rebuilt: self.is_rebuilt,
        };
        let text = serde_json::to_string_pretty(&saved).map_err(|error| error.to_string())?;
        saving::write(&config.join(SAVED_NAME), &text).map_err(|error| format!("Could not remember the projects: {error}"))
    }
}

/// A folder in front. Only its files are watched.
struct Open {
    root: PathBuf,
    /// Watches as long as it lives. `None` if the system cannot watch.
    _watcher: Option<RecommendedWatcher>,
}

/// What is kept between launches.
#[derive(Default, Deserialize, Serialize)]
struct Saved {
    projects: Vec<PathBuf>,
    open: Option<PathBuf>,
    /// `None` from a time before the question, when agents already worked in all of them.
    #[serde(default)]
    trusted: Option<Vec<PathBuf>>,
    #[serde(default)]
    doubted: Vec<PathBuf>,
    #[serde(default)]
    place: Option<PathBuf>,
    #[serde(default)]
    is_rebuilt: bool,
}

/// Why there is no list from the last launch, although there is a file.
enum Trouble {
    Damaged(Vec<u8>),
    Unreadable(PathBuf, io::Error),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    name: String,
    path: String,
    /// The folder was moved or deleted.
    is_missing: bool,
    /// The place of the chats without a project.
    is_home: bool,
}

#[derive(Serialize)]
pub struct ProjectList {
    projects: Vec<ProjectInfo>,
    open: Option<String>,
    /// Told once.
    problem: Option<String>,
}

impl Projects {
    /// The folder of a project in the list, or a worktree that the app made for one of its chats.
    pub fn root(&self, project: &str) -> Result<PathBuf, String> {
        let state = self.lock()?;
        if state.in_worktrees(Path::new(project)) {
            return worktree(&state.worktrees, project);
        }
        let root = state.known.iter().find(|known| *known == Path::new(project));
        root.cloned().ok_or_else(|| "This project is not in the list. Open its folder again.".to_owned())
    }

    /// Whether agents may start in a folder that `root` gave.
    fn trusts(&self, root: &Path) -> Result<bool, String> {
        let state = self.lock()?;
        let is_own = state.in_worktrees(root) && !state.is_doubted(root);
        let is_chosen = is_own || root == state.home || state.trusted.iter().any(|trusted| trusted == root);
        // An empty path is what the home is before the start.
        Ok(root.is_absolute() && is_chosen)
    }

    fn trust(&self, app: &AppHandle, root: PathBuf) -> Result<(), String> {
        {
            let mut state = self.lock()?;
            state.doubted.retain(|doubted| *doubted != root);
            if !state.trusted.contains(&root) {
                state.trusted.push(root);
            }
        }
        self.save(app)
    }

    /// Asks for this worktree, unless the user was asked already.
    fn doubt(&self, app: &AppHandle, root: PathBuf) -> Result<(), String> {
        {
            let mut state = self.lock()?;
            if state.trusted.contains(&root) || state.doubted.contains(&root) {
                return Ok(());
            }
            state.doubted.push(root);
        }
        self.save(app)
    }

    /// A worktree with the work of somebody else, such as a pull request. The user was asked for it.
    fn is_foreign(&self, root: &Path) -> Result<bool, String> {
        let state = self.lock()?;
        Ok(state.in_worktrees(root) && (state.is_doubted(root) || state.trusted.iter().any(|trusted| trusted == root)))
    }

    /// A folder that is gone. Another one can take its place.
    fn forget_trust(&self, root: &Path) -> Result<(), String> {
        let mut state = self.lock()?;
        state.trusted.retain(|trusted| !trusted.starts_with(root));
        state.doubted.retain(|doubted| !doubted.starts_with(root));
        Ok(())
    }

    /// A worktree goes, but it can be made again from the same branch. So one that the user was
    /// asked for is asked for again.
    fn doubt_again(&self, app: &AppHandle, root: &Path) -> Result<(), String> {
        {
            let mut state = self.lock()?;
            let known = state.trusted.len();
            state.trusted.retain(|trusted| trusted != root);
            if state.trusted.len() == known {
                return Ok(());
            }
            state.doubted.push(root.to_owned());
        }
        self.save(app)
    }

    /// The folder of a project, for an agent to work in.
    pub fn trusted_root(&self, project: &str) -> Result<PathBuf, String> {
        let root = self.root(project)?;
        if self.trusts(&root)? { Ok(root) } else { Err("An agent starts here only after you trust the folder, in its chat.".to_owned()) }
    }

    /// The project that a folder from `root` belongs to. For a worktree, it is another one.
    pub fn owner(&self, folder: &Path) -> Result<PathBuf, String> {
        let state = self.lock()?;
        let owner = worktrees::project_of(&state.known, &state.worktrees, folder);
        Ok(owner.map_or_else(|| folder.to_owned(), PathBuf::clone))
    }

    /// Where the app keeps the worktrees that it made.
    fn worktrees(&self) -> Result<PathBuf, String> {
        let folder = self.lock()?.worktrees.clone();
        if folder.as_os_str().is_empty() {
            return Err("The app has no folder for worktrees. Restart the app.".to_owned());
        }
        Ok(folder)
    }

    fn is_rebuilt(&self) -> Result<bool, String> {
        Ok(self.lock()?.is_rebuilt)
    }

    /// For the programs in a terminal: the worktree that they are in, and its project.
    pub fn places(&self, root: &Path) -> Result<Vec<(&'static str, PathBuf)>, String> {
        let state = self.lock()?;
        let project = worktrees::project_of(&state.known, &state.worktrees, root);
        let places = project.map(|project| [("KRAKEN_PROJECT_ROOT", project.clone()), ("KRAKEN_WORKTREE_PATH", root.to_owned())]);
        Ok(places.into_iter().flatten().collect())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Contents>, String> {
        self.0.lock().map_err(|error| error.to_string())
    }

    /// Opens what was open last time. Call it once, at the start.
    pub fn restore(&self, app: &AppHandle) -> Result<(), String> {
        let data = app.path().app_data_dir().map_err(|error| error.to_string());
        let (contents, open) = match config_folder(app).and_then(|config| Ok((config, data?))) {
            Ok((config, data)) => load(&config, &data),
            Err(error) => (closed(&error), None),
        };
        if let Some(problem) = &contents.problem {
            eprintln!("{problem}");
        }
        *self.lock()? = contents;
        if let Some(open) = open {
            self.open(app, open)?;
        }
        Ok(())
    }

    fn open(&self, app: &AppHandle, root: PathBuf) -> Result<(), String> {
        let watcher = watch(app.clone(), &root)
            .inspect_err(|error| eprintln!("cannot watch the project: {error}"))
            .ok();
        let mut state = self.lock()?;
        state.open = Some(Open { root, _watcher: watcher });
        state.entered = None;
        Ok(())
    }

    fn add(&self, app: &AppHandle, folder: &Path) -> Result<ProjectInfo, String> {
        let root = folder.canonicalize().map_err(|error| format!("Could not open this folder: {error}"))?;
        {
            let mut state = self.lock()?;
            if !state.known.contains(&root) {
                state.known.push(root.clone());
            }
        }
        self.save(app)?;
        Ok(info(&root))
    }

    fn save(&self, app: &AppHandle) -> Result<(), String> {
        let state = self.lock()?;
        let config = config_folder(app)?;
        if !state.is_read {
            let file = config.join(SAVED_NAME);
            return Err(format!("The projects are not saved, so that “{}” stays as it is. Restart the app.", file.display()));
        }
        state.write(&config)
    }
}

/// Nothing is known or trusted, and nothing is written.
fn closed(error: &str) -> Contents {
    let problem = format!("Could not open your projects. {error}. Restart the app.");
    Contents { problem: Some(problem), ..Contents::default() }
}

/// What the last launch left, and the project to open. Whatever goes wrong,
/// nothing is trusted that the user did not choose.
fn load(config: &Path, data: &Path) -> (Contents, Option<PathBuf>) {
    // As Git tells the paths in it.
    let made = |name: &str| {
        let folder = data.join(name);
        fs::create_dir_all(&folder)
            .and_then(|()| folder.canonicalize())
            .map_err(|error| format!("Could not make the folder “{}”: {error}", folder.display()))
    };
    let (worktrees, home) = match made("worktrees").and_then(|worktrees| Ok((worktrees, made(HOME_NAME)?))) {
        Ok(folders) => folders,
        Err(error) => return (closed(&error), None),
    };
    let (mut saved, trouble) = match read_list(config) {
        Ok(saved) => (saved, None),
        Err(trouble) => {
            // Which of them held the work of somebody else is lost, so the user is asked for all.
            let doubted = worktrees::all_there(&worktrees);
            (Saved { doubted, is_rebuilt: true, ..Saved::default() }, Some(trouble))
        }
    };
    // An empty or relative path is no folder that the user chose.
    saved.projects.retain(|project| project.is_absolute());
    let mut contents = Contents {
        trusted: saved.trusted.unwrap_or_else(|| saved.projects.clone()),
        doubted: saved.doubted,
        place: saved.place,
        known: saved.projects,
        is_read: trouble.is_none(),
        is_rebuilt: saved.is_rebuilt,
        worktrees,
        ..Contents::default()
    };
    contents.known.push(home.clone());
    contents.home = home;
    let open = saved.open.filter(|open| open.is_dir() && contents.known.contains(open));
    contents.problem = trouble.map(|trouble| match trouble {
        Trouble::Unreadable(file, error) => format!(
            "Could not read your projects from “{}”: {error}. Check the file and restart the app.",
            file.display()
        ),
        Trouble::Damaged(bytes) => match keep(config, &bytes) {
            Err(error) => format!(
                "Your list of projects in “{}” is damaged and could not be copied: {error}. Restart the app.",
                config.join(SAVED_NAME).display()
            ),
            Ok(kept) => {
                contents.is_read = true;
                let told = format!(
                    "Your list of projects was damaged. The old file is kept at “{}”. Open your folders again.",
                    kept.display()
                );
                // Now, so that the next launch does not take a list from before this one.
                match contents.write(config) {
                    Ok(()) => told,
                    Err(error) => format!("{told} {error}"),
                }
            }
        },
    });
    (contents, open)
}

fn read_list(config: &Path) -> Result<Saved, Trouble> {
    let file = config.join(SAVED_NAME);
    match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Trouble::Damaged(bytes)),
        // Before there was a list, the file held the path of the one project.
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let file = config.join(OLD_SAVED_NAME);
            let only = match fs::read_to_string(&file) {
                Ok(path) => Some(PathBuf::from(path)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(Trouble::Unreadable(file, error)),
            };
            Ok(Saved { projects: only.clone().into_iter().collect(), open: only, ..Saved::default() })
        }
        Err(error) => Err(Trouble::Unreadable(file, error)),
    }
}

/// Under a name of its own, so that no earlier one is lost.
fn keep(config: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let mut count = 1;
    loop {
        let number = if count == 1 { String::new() } else { format!("-{count}") };
        let path = config.join(format!("{DAMAGED_NAME}{number}.json"));
        match fs::File::create_new(&path) {
            Ok(mut file) => return file.write_all(bytes).and_then(|()| file.sync_all()).map(|()| path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => count += 1,
            Err(error) => return Err(error),
        }
    }
}

fn worktree(home: &Path, path: &str) -> Result<PathBuf, String> {
    let gone = || "The worktree of this chat is not there any more.".to_owned();
    let folder = Path::new(path).canonicalize().map_err(|_| gone())?;
    (folder.starts_with(home) && folder != home && folder.is_dir()).then_some(folder).ok_or_else(gone)
}

fn info(root: &Path) -> ProjectInfo {
    let path = root.to_string_lossy().into_owned();
    let name = root.file_name().map_or(path.clone(), |name| name.to_string_lossy().into_owned());
    ProjectInfo { name, path, is_missing: !root.is_dir(), is_home: false }
}

fn watch(app: AppHandle, root: &Path) -> notify::Result<RecommendedWatcher> {
    let project = root.to_string_lossy().into_owned();
    watch_for(root, move || {
        if let Err(error) = app.emit(EVENT, &project) {
            eprintln!("could not report a project change: {error}");
        }
    })
}

/// Reports changes of the files, and of the commits here and those that the server is known to have.
fn watch_for(root: &Path, report: impl Fn() + Send + 'static) -> notify::Result<RecommendedWatcher> {
    let (changes, inbox) = mpsc::channel();
    let base = root.to_owned();
    let own = git::folders(root);
    let git = own.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        let matters = event.paths.iter().any(|path| {
            // Git writes these with each commit, for another branch, and with a push or a fetch.
            git.as_ref().is_some_and(|[own, shared]| {
                [own.join("HEAD"), own.join("logs/HEAD")].contains(path) || path.starts_with(shared.join("logs/refs/remotes"))
            }) || files::relative(&base, path).is_some_and(|path| {
                !kraken::PRIVATE.iter().any(|private| path.starts_with(private))
                    && !path.split('/').any(|part| NOISY.contains(&part))
            })
        });
        if matters && !event.kind.is_access() {
            let _ = changes.send(());
        }
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    // They are elsewhere for a worktree, and for a project in a folder of its repository.
    if let Some([own, shared]) = own.filter(|[own, _]| !own.starts_with(root)) {
        for (folder, mode) in [
            (own.clone(), RecursiveMode::NonRecursive),
            (own.join("logs"), RecursiveMode::NonRecursive),
            (shared.join("logs"), RecursiveMode::Recursive),
        ] {
            if folder.is_dir()
                && let Err(error) = watcher.watch(&folder, mode)
            {
                eprintln!("cannot watch the commits: {error}");
            }
        }
    }
    // Ends with the watcher, which holds the sender.
    thread::spawn(move || {
        while inbox.recv().is_ok() {
            while inbox.recv_timeout(QUIET_TIME).is_ok() {}
            report();
        }
    });
    Ok(watcher)
}

fn config_folder(app: &AppHandle) -> Result<PathBuf, String> {
    let folder = app.path().app_config_dir().map_err(|error| error.to_string())?;
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    Ok(folder)
}

/// Runs file work away from the async threads.
async fn with_root<T: Send + 'static>(
    projects: State<'_, Projects>,
    project: String,
    work: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let root = projects.root(&project)?;
    spawn_blocking(move || work(&root)).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn project_list(projects: State<'_, Projects>) -> Result<ProjectList, String> {
    let mut state = projects.lock()?;
    let problem = state.problem.take();
    let open = state.open.as_ref().map(|open| open.root.to_string_lossy().into_owned());
    let projects = state.known.iter().map(|root| ProjectInfo { is_home: *root == state.home, ..info(root) }).collect();
    Ok(ProjectList { projects, open, problem })
}

/// Asks for a folder and adds it to the list. Only a folder chosen here can be
/// read, so the webview cannot pick one by itself. Nothing after a cancel.
#[tauri::command]
pub async fn project_choose(
    app: AppHandle,
    projects: State<'_, Projects>,
) -> Result<Option<ProjectInfo>, String> {
    let dialog = app.dialog().file().set_title("Open a project folder");
    let choice = spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(|error| error.to_string())?;
    let Some(choice) = choice else { return Ok(None) };
    let folder = choice.into_path().map_err(|error| error.to_string())?;
    projects.add(&app, &folder).map(Some)
}

/// Puts a project in front.
#[tauri::command]
pub async fn project_open(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
) -> Result<(), String> {
    let root = projects.root(&project)?;
    if !root.is_dir() {
        return Err(format!("The folder “{project}” is not there any more."));
    }
    projects.open(&app, root)?;
    projects.save(&app)
}

/// Watches the worktree of the chat in front too, or none.
#[tauri::command]
pub async fn project_enter(app: AppHandle, projects: State<'_, Projects>, worktree: Option<String>) -> Result<(), String> {
    let root = worktree.map(|worktree| projects.root(&worktree)).transpose()?;
    let entered = root.map(|root| {
        let watcher = watch(app, &root).inspect_err(|error| eprintln!("cannot watch the worktree: {error}")).ok();
        Open { root, _watcher: watcher }
    });
    projects.lock()?.entered = entered;
    Ok(())
}

/// Takes a project out of the list. Its files stay.
#[tauri::command]
pub async fn project_remove(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
) -> Result<(), String> {
    let root = projects.root(&project)?;
    {
        let mut state = projects.lock()?;
        if root == state.home {
            return Err("The chats without a project have to stay somewhere, so this folder cannot be removed.".to_owned());
        }
        state.known.retain(|known| *known != root);
        if state.open.as_ref().is_some_and(|open| open.root == root) {
            state.open = None;
        }
        state.trusted.retain(|trusted| *trusted != root);
    }
    projects.save(&app)
}

#[tauri::command]
pub async fn project_entries(
    projects: State<'_, Projects>,
    project: String,
    folder: String,
) -> Result<Vec<Entry>, String> {
    with_root(projects, project, move |root| files::entries(root, &folder)).await
}

#[tauri::command]
pub async fn project_files(projects: State<'_, Projects>, project: String) -> Result<Vec<String>, String> {
    with_root(projects, project, |root| Ok(files::all(root))).await
}

#[tauri::command]
pub async fn project_read(projects: State<'_, Projects>, project: String, path: String) -> Result<TextFile, String> {
    with_root(projects, project, move |root| files::read(root, &path)).await
}

/// A picture as an address that an image element can show.
#[tauri::command]
pub async fn project_picture(projects: State<'_, Projects>, project: String, path: String) -> Result<String, String> {
    with_root(projects, project, move |root| files::picture(root, &path)).await
}

/// Counts the searches of each kind. A new one ends the one before.
#[derive(Default)]
pub struct Searches {
    files: Arc<AtomicU32>,
    chats: Arc<AtomicU32>,
}

#[tauri::command]
pub async fn project_search(
    projects: State<'_, Projects>,
    searches: State<'_, Searches>,
    project: String,
    query: search::Query,
) -> Result<search::Found, String> {
    let latest = searches.files.clone();
    let this = latest.fetch_add(1, Ordering::Relaxed) + 1;
    with_root(projects, project, move |root| {
        search::search(root, &query, || latest.load(Ordering::Relaxed) != this)
    })
    .await
}

#[tauri::command]
pub async fn project_write(
    projects: State<'_, Projects>,
    project: String,
    path: String,
    text: String,
    version: Option<String>,
) -> Result<Written, String> {
    with_root(projects, project, move |root| files::write(root, &path, &text, version.as_deref())).await
}

#[tauri::command]
pub async fn project_create(
    projects: State<'_, Projects>,
    project: String,
    path: String,
    is_folder: bool,
) -> Result<(), String> {
    with_root(projects, project, move |root| files::create(root, &path, is_folder)).await
}

#[tauri::command]
pub async fn project_rename(
    projects: State<'_, Projects>,
    project: String,
    from: String,
    to: String,
) -> Result<(), String> {
    with_root(projects, project, move |root| files::rename(root, &from, &to)).await
}

#[tauri::command]
pub async fn project_duplicate(projects: State<'_, Projects>, project: String, path: String) -> Result<String, String> {
    with_root(projects, project, move |root| files::duplicate(root, &path)).await
}

#[tauri::command]
pub async fn project_trash(projects: State<'_, Projects>, project: String, path: String) -> Result<(), String> {
    with_root(projects, project, move |root| files::move_to_trash(root, &path)).await
}

#[tauri::command]
pub async fn git_head(projects: State<'_, Projects>, project: String) -> Result<Option<Head>, String> {
    with_root(projects, project, git::head).await
}

#[tauri::command]
pub async fn git_branches(projects: State<'_, Projects>, project: String) -> Result<Vec<Branch>, String> {
    with_root(projects, project, git::branches).await
}

#[tauri::command]
pub async fn git_switch(projects: State<'_, Projects>, project: String, branch: String, is_new: bool) -> Result<(), String> {
    with_root(projects, project, move |root| git::switch(root, &branch, is_new)).await
}

#[tauri::command]
pub async fn git_changes(
    projects: State<'_, Projects>,
    project: String,
    scope: Option<Scope>,
) -> Result<Option<Vec<Change>>, String> {
    with_root(projects, project, move |root| git::changes_in(root, scope.as_ref())).await
}

#[tauri::command]
pub async fn git_commits(projects: State<'_, Projects>, project: String) -> Result<Vec<Commit>, String> {
    with_root(projects, project, git::commits).await
}

#[tauri::command]
pub async fn git_patch(
    projects: State<'_, Projects>,
    project: String,
    path: String,
    from: Option<String>,
    scope: Option<Scope>,
    look: Look,
) -> Result<String, String> {
    with_root(projects, project, move |root| git::patch_in(root, &path, from.as_deref(), scope.as_ref(), look)).await
}

#[tauri::command]
pub async fn git_snapshot(projects: State<'_, Projects>, project: String) -> Result<Option<String>, String> {
    with_root(projects, project, git::snapshot).await
}

#[tauri::command]
pub async fn git_touched(projects: State<'_, Projects>, project: String, spans: Vec<Span>) -> Result<Vec<Touched>, String> {
    with_root(projects, project, move |root| git::touched(root, &spans)).await
}

#[tauri::command]
pub async fn git_put_back(projects: State<'_, Projects>, project: String, files: Vec<Earlier>) -> Result<String, String> {
    with_root(projects, project, move |root| git::put_back(root, files)).await
}

#[tauri::command]
pub async fn kraken_list(
    projects: State<'_, Projects>,
    project: String,
    shelf: Shelf,
) -> Result<Vec<Item>, String> {
    with_root(projects, project, move |root| kraken::list(root, shelf)).await
}

/// Where something was said, in the chats of several projects.
#[tauri::command]
pub async fn kraken_search(
    projects: State<'_, Projects>,
    searches: State<'_, Searches>,
    folders: Vec<String>,
    text: String,
) -> Result<Vec<search::Said>, String> {
    let roots = folders.iter().map(|folder| projects.root(folder)).collect::<Result<Vec<_>, _>>()?;
    let latest = searches.chats.clone();
    let this = latest.fetch_add(1, Ordering::Relaxed) + 1;
    spawn_blocking(move || search::search_chats(&roots, &text, || latest.load(Ordering::Relaxed) != this))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn kraken_read(
    projects: State<'_, Projects>,
    project: String,
    shelf: Shelf,
    name: String,
) -> Result<TextFile, String> {
    with_root(projects, project, move |root| kraken::read(root, shelf, &name)).await
}

#[tauri::command]
pub async fn kraken_write(
    projects: State<'_, Projects>,
    project: String,
    shelf: Shelf,
    name: String,
    text: String,
    version: Option<String>,
) -> Result<Written, String> {
    with_root(projects, project, move |root| {
        kraken::write(root, shelf, &name, &text, version.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn kraken_append(
    projects: State<'_, Projects>,
    project: String,
    name: String,
    header: String,
    kept: usize,
    lines: String,
    version: String,
) -> Result<Written, String> {
    with_root(projects, project, move |root| kraken::append(root, &name, &header, kept, &lines, &version)).await
}

/// The page sends the bytes as they are, and what they are for in a header, written as in an address.
#[tauri::command]
pub async fn kraken_file_write(projects: State<'_, Projects>, request: Request<'_>) -> Result<(), String> {
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        // Where the engine cannot send bytes, they come as numbers.
        InvokeBody::Json(numbers) => serde_json::from_value(numbers.clone())
            .map_err(|error| format!("The file did not arrive: {error}. Try again."))?,
    };
    let named = request.headers().get("kraken-file").and_then(|value| value.to_str().ok()).unwrap_or_default();
    let named = Url::parse(&format!("kraken:?{named}")).map_err(|error| format!("The file has no name: {error}."))?;
    let value = |name: &str| named.query_pairs().find(|(key, _)| key == name).map_or_else(String::new, |(_, value)| value.into_owned());
    let (chat, file) = (value("chat"), value("file"));
    with_root(projects, value("project"), move |root| kraken::write_file(root, &chat, &file, &bytes)).await
}

#[tauri::command]
pub async fn kraken_file_read(
    projects: State<'_, Projects>,
    project: String,
    chat: String,
    file: String,
) -> Result<Response, String> {
    with_root(projects, project, move |root| kraken::read_file(root, &chat, &file).map(Response::new)).await
}

#[tauri::command]
pub async fn kraken_files_copy(
    projects: State<'_, Projects>,
    project: String,
    chat: String,
    into_project: String,
    into_chat: String,
) -> Result<(), String> {
    let into = projects.root(&into_project)?;
    with_root(projects, project, move |root| kraken::copy_files(root, &chat, &into, &into_chat)).await
}

/// How much the chats of a project take.
#[tauri::command]
pub async fn kraken_space(projects: State<'_, Projects>, project: String) -> Result<u64, String> {
    with_root(projects, project, chat_space::usage).await
}

#[tauri::command]
pub async fn kraken_waits(projects: State<'_, Projects>, project: String, chat: String) -> Result<bool, String> {
    with_root(projects, project, move |root| chat_space::waits(root, &chat)).await
}

#[tauri::command]
pub async fn kraken_tidy(
    projects: State<'_, Projects>,
    project: String,
    chat: String,
    before: Option<u64>,
    is_dry: bool,
) -> Result<u64, String> {
    with_root(projects, project, move |root| chat_space::tidy(root, &chat, before, is_dry)).await
}

#[tauri::command]
pub async fn kraken_rename(
    projects: State<'_, Projects>,
    project: String,
    shelf: Shelf,
    from: String,
    to: String,
) -> Result<(), String> {
    with_root(projects, project, move |root| kraken::rename(root, shelf, &from, &to)).await
}

#[tauri::command]
pub async fn kraken_trash(
    projects: State<'_, Projects>,
    project: String,
    shelf: Shelf,
    name: String,
) -> Result<(), String> {
    with_root(projects, project, move |root| kraken::move_to_trash(root, shelf, &name)).await
}

#[tauri::command]
pub async fn kraken_skills(
    projects: State<'_, Projects>,
    project: String,
) -> Result<Vec<KrakenSkill>, String> {
    with_root(projects, project, kraken::skills).await
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{git::tests::Repo, *};

    #[test]
    fn agents_start_without_a_question_where_no_project_is() {
        let [home, project, worktrees] = ["/data/No project", "/code/project", "/data/worktrees"].map(PathBuf::from);
        let projects = Projects(Mutex::new(Contents { known: vec![project, home.clone()], home, worktrees, ..Contents::default() }));
        assert!(projects.trusted_root("/data/No project").is_ok());
        assert!(projects.trusted_root("/code/project").is_err());
        // Only the folder itself, and not what is beside it, such as the settings of the app.
        assert!(projects.root("/data").is_err());
        assert!(projects.root("/data/No project/..").is_err());
    }

    /// A config and a data folder of their own, with a project of the user.
    struct Launch(PathBuf);

    impl Launch {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("kraken-launch-{name}-{}", std::process::id()));
            fs::create_dir_all(folder.join("config")).unwrap();
            fs::create_dir_all(folder.join("project")).unwrap();
            Self(folder.canonicalize().unwrap())
        }

        fn write(&self, name: &str, text: &str) {
            fs::write(self.0.join("config").join(name), text).unwrap();
        }

        fn read(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.0.join("config").join(name)).ok()
        }

        fn run(&self) -> (Projects, Option<PathBuf>) {
            let (contents, open) = load(&self.0.join("config"), &self.0.join("data"));
            (Projects(Mutex::new(contents)), open)
        }

        fn project(&self) -> String {
            self.0.join("project").to_string_lossy().into_owned()
        }

        fn worktree(&self, name: &str) -> String {
            let folder = self.0.join("data/worktrees/project-1").join(name);
            fs::create_dir_all(folder.join("inner")).unwrap();
            folder.to_string_lossy().into_owned()
        }
    }

    impl Drop for Launch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn assert_closed(projects: &Projects) {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        for folder in [String::new(), "/".to_owned(), ".".to_owned(), temp.to_string_lossy().into_owned()] {
            assert!(projects.root(&folder).is_err(), "{folder}");
            assert!(projects.trusted_root(&folder).is_err(), "{folder}");
            assert!(!projects.trusts(Path::new(&folder)).unwrap(), "{folder}");
            assert!(!projects.is_foreign(Path::new(&folder)).unwrap(), "{folder}");
        }
    }

    #[test]
    fn knows_and_trusts_nothing_before_the_start_and_when_it_fails() {
        assert_closed(&Projects::default());
        assert!(Projects::default().worktrees().is_err());
        let launch = Launch::new("no-folders");
        launch.write(SAVED_NAME, &format!(r#"{{ "projects": [{:?}], "open": null }}"#, launch.project()));
        // A file where the folder of the app has to be.
        fs::write(launch.0.join("data"), "").unwrap();
        let (projects, open) = launch.run();
        assert_closed(&projects);
        assert!(projects.root(&launch.project()).is_err() && open.is_none());
        let state = projects.lock().unwrap();
        assert!(!state.is_read && state.problem.is_some());
    }

    #[test]
    fn keeps_a_damaged_list_and_stays_closed() {
        let launch = Launch::new("damaged");
        let own = launch.worktree("chat");
        // Not to be taken again after the newer list is lost.
        launch.write(OLD_SAVED_NAME, &launch.project());
        for (count, damaged) in [(1, r#"{ "projects": ["#), (2, "")] {
            launch.write(SAVED_NAME, damaged);
            let (projects, open) = launch.run();
            assert_closed(&projects);
            assert!(open.is_none());
            let kept = if count == 1 { "projects.damaged.json".to_owned() } else { format!("projects.damaged-{count}.json") };
            assert_eq!(launch.read(&kept).as_deref(), Some(damaged));
            assert!(projects.lock().unwrap().problem.as_ref().unwrap().contains(&kept));
            // And at the next launch, with the list that took its place.
            for projects in [projects, launch.run().0] {
                assert!(projects.root(&launch.project()).is_err());
                assert!(projects.trusted_root(&own).is_err());
                assert!(projects.trusted_root(&format!("{own}/inner")).is_err());
                assert!(projects.is_foreign(&Path::new(&own).join("inner")).unwrap());
                assert!(projects.is_rebuilt().unwrap());
            }
            assert!(launch.run().0.lock().unwrap().problem.is_none());
        }
        assert_eq!(launch.read("projects.damaged.json").as_deref(), Some(r#"{ "projects": ["#));
    }

    #[test]
    fn never_writes_over_a_list_that_cannot_be_read() {
        let launch = Launch::new("unreadable");
        launch.write(OLD_SAVED_NAME, &launch.project());
        // A folder in its place cannot be read, whoever runs the test.
        fs::create_dir(launch.0.join("config").join(SAVED_NAME)).unwrap();
        let own = launch.worktree("chat");
        let (projects, open) = launch.run();
        assert_closed(&projects);
        assert!(open.is_none() && projects.root(&launch.project()).is_err() && projects.trusted_root(&own).is_err());
        let state = projects.lock().unwrap();
        assert!(!state.is_read && state.problem.as_ref().unwrap().contains(SAVED_NAME));
    }

    #[test]
    fn takes_the_old_file_and_trusts_what_was_there_before_the_question() {
        let launch = Launch::new("old");
        let (projects, open) = launch.run();
        assert!(open.is_none() && projects.lock().unwrap().problem.is_none());
        launch.write(OLD_SAVED_NAME, &launch.project());
        let (projects, open) = launch.run();
        assert_eq!(open, Some(PathBuf::from(launch.project())));
        assert!(projects.trusted_root(&launch.project()).is_ok());
        launch.write(SAVED_NAME, &format!(r#"{{ "projects": [{:?}, ""], "open": "/" }}"#, launch.project()));
        let (projects, open) = launch.run();
        assert!(open.is_none() && projects.trusted_root(&launch.project()).is_ok());
        assert_closed(&projects);
    }

    #[test]
    fn opens_the_home_again() {
        let launch = Launch::new("home");
        let (projects, _) = launch.run();
        let home = {
            let mut state = projects.lock().unwrap();
            let home = state.home.clone();
            state.open = Some(Open { root: home.clone(), _watcher: None });
            state.write(&launch.0.join("config")).unwrap();
            home
        };
        assert_eq!(launch.run().1, Some(home));
    }

    #[test]
    fn trusts_its_own_worktrees_but_not_a_doubted_one() {
        let launch = Launch::new("worktrees");
        let [own, foreign] = ["own", "pull-request-1"].map(|name| launch.worktree(name));
        launch.write(SAVED_NAME, &format!(r#"{{ "projects": [], "open": null, "trusted": [], "doubted": [{foreign:?}] }}"#));
        let (projects, _) = launch.run();
        assert!(projects.trusted_root(&own).is_ok());
        assert!(projects.root(&foreign).is_ok() && projects.trusted_root(&foreign).is_err());
        assert!(!projects.is_rebuilt().unwrap());
    }

    #[test]
    fn hears_of_commits_and_pushes_also_in_a_worktree() {
        let repo = Repo::new("watch");
        repo.commit();
        let server = repo.0.join("target/server");
        repo.git(&["init", "-q", "--bare", &server.to_string_lossy()]);
        repo.git(&["remote", "add", "origin", &server.to_string_lossy()]);
        repo.git(&["push", "-q", "origin", "HEAD:refs/heads/first"]);
        let tree = repo.0.join("target/tree");
        repo.git(&["worktree", "add", "-q", "-b", "other", &tree.to_string_lossy()]);
        for root in [repo.root(), repo.0.clone(), tree] {
            let (sender, heard) = mpsc::channel();
            let _watcher = watch_for(&root, move || sender.send(()).unwrap_or_default()).unwrap();
            // What was before it can still arrive.
            while heard.recv_timeout(Duration::from_millis(1500)).is_ok() {}
            let at = root.to_string_lossy().into_owned();
            let branch = format!("HEAD:refs/heads/b{}", at.len());
            for args in [&["commit", "-q", "--allow-empty", "-m", "x"][..], &["push", "-q", "origin", &branch]] {
                let began = Instant::now();
                repo.git(&[&["-C", at.as_str()], args].concat());
                assert!(heard.recv_timeout(Duration::from_secs(5)).is_ok(), "{at}: {args:?} after {:?}", began.elapsed());
                while heard.recv_timeout(Duration::from_millis(600)).is_ok() {}
            }
        }
    }
}
