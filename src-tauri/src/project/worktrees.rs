//! The worktrees that the app makes for its chats: a folder of its own for each, in the
//! data folder of the app, on a branch that usually begins with `kraken/`.
//!
//! What a new one gets is a setting of the project. The app keeps it, and never reads it
//! from the repository, because a repository of somebody else could bring a harmful command.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Component, Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::{
    Projects, config_folder, files,
    git::{self, LONG_PATIENCE, check_branch, first_line, has_ref, head, run, run_for, slug, words},
    publish::plain_command,
    remote, with_root,
};
use crate::{
    agents::environment,
    machines::{self, places},
    saving,
};

const SETUPS: &str = "worktrees.json";
const PREFIX: &str = "kraken/";
/// The first message of a chat waits for this.
const FETCH_TIME: Duration = Duration::from_secs(15);
const SUBMODULES_TIME: Duration = Duration::from_secs(300);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub(super) path: String,
    pub(super) branch: String,
    /// What did not go as expected, for the user.
    notes: Vec<String>,
    /// The user wants it to run in the new folder.
    command: String,
    #[serde(skip)]
    pub(super) is_new: bool,
}

/// What a new worktree gets, because Git only brings what is committed.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Setup {
    /// Files that Git ignores, such as `.env`.
    files: Vec<String>,
    /// Runs in a terminal of the worktree.
    command: String,
}

#[derive(Debug, Serialize)]
pub struct Settings {
    #[serde(flatten)]
    setup: Setup,
    /// Files of the project that the user probably needs.
    suggestions: Vec<String>,
}

/// One that is there, or whose folder somebody deleted.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    path: String,
    /// `None` when a commit without a branch is open.
    branch: Option<String>,
    is_missing: bool,
    /// How many files are not committed.
    changes: usize,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Overview {
    worktrees: Vec<Kept>,
    /// Branches of the app that are open nowhere, and whose commits are all in the open branch.
    merged: Vec<String>,
}

/// The folder of a worktree that is gone.
#[derive(Debug, PartialEq, Serialize)]
pub struct Gone {
    /// The one to make it again from. `None` when that is gone too.
    branch: Option<String>,
}

// Making one

/// Makes a folder of its own for a chat, on a new branch that begins at `base`.
pub fn add(root: &Path, home: &Path, title: &str, base: &str) -> Result<Worktree, String> {
    check_branch(root, base)?;
    if head(root)?.is_none_or(|head| head.commit.is_none()) {
        return Err("Make a first commit. A worktree begins at one.".to_owned());
    }
    let (start, note) = latest(root, base)?;
    let (branch, folder) = free_place(root, home, &slug(title, "work"))?;
    let place = folder.to_string_lossy();
    run_for(LONG_PATIENCE, root, None, &["worktree", "add", "--no-track", "-b", &branch, &place, &start], b"")?;
    Ok(Worktree { notes: note.into_iter().collect(), ..made(root, &folder, branch)? })
}

/// The same, but `fill` opens the branch. When it fails, the folder goes away again.
pub fn add_empty(
    root: &Path,
    home: &Path,
    name: &str,
    fill: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Worktree, String> {
    let (_, folder) = free_place(root, home, name)?;
    let place = folder.to_string_lossy();
    run_for(LONG_PATIENCE, root, None, &["worktree", "add", "--detach", &place], b"")?;
    let filled = fill(&folder).and_then(|()| {
        let branch = head(&folder)?.and_then(|head| head.branch).ok_or("No branch was opened.")?;
        made(root, &folder, branch)
    });
    filled.map_err(|error| match run_for(LONG_PATIENCE, root, None, &["worktree", "remove", "--force", &place], b"") {
        Ok(_) => error,
        Err(left) => format!("{error}\nThe folder “{place}” is left over. {left}"),
    })
}

fn made(root: &Path, folder: &Path, branch: String) -> Result<Worktree, String> {
    let path = project_in(root, folder, &branch)?;
    Ok(Worktree { path, branch, notes: Vec::new(), command: String::new(), is_new: true })
}

/// The folder that already has a branch open: a worktree of the app, or the project itself.
/// Git allows no second one, so a chat has to work there.
pub fn find(root: &Path, home: &Path, branch: &str) -> Result<Option<Worktree>, String> {
    let Some(folder) = open_in(root, branch)? else { return Ok(None) };
    if !folder.starts_with(home) && folder != git::top(root)? {
        return Err(format!("“{branch}” is already open in {}. Open that folder as a project to work on it.", folder.display()));
    }
    Ok(Some(Worktree { is_new: false, ..made(root, &folder, branch.to_owned())? }))
}

/// The folder that has a branch open.
fn open_in(root: &Path, branch: &str) -> Result<Option<PathBuf>, String> {
    let open = git::branches(root)?.into_iter().find(|open| !open.is_remote && open.name == branch);
    Ok(open.and_then(|open| open.folder).map(PathBuf::from).filter(|folder| folder.is_dir()))
}

/// Where a branch really is now: on the server, if nothing here is newer. It asks nobody
/// anything, and without an answer the branch of this computer has to do.
fn latest(root: &Path, base: &str) -> Result<(String, Option<String>), String> {
    let own = format!("refs/heads/{base}");
    let is_own = has_ref(root, &own);
    let known = if is_own {
        let upstream = run(root, None, &["rev-parse", "--symbolic-full-name", &format!("{base}@{{upstream}}")], b"");
        let upstream = upstream.ok().map(|name| first_line(&name));
        upstream.or_else(|| Some(format!("refs/remotes/{}/{base}", remote::remote_of(root, base).ok()??)))
    } else {
        Some(format!("refs/remotes/{base}"))
    };
    // A branch can track another one, such as the main one that it was made from.
    let known = known.filter(|known| has_ref(root, known) && (!is_own || known.ends_with(&format!("/{base}"))));
    let start = if is_own { own } else { base.to_owned() };
    let Some(known) = known else { return Ok((start, None)) };
    let remotes = run(root, None, &["remote"], b"")?;
    let place = known.trim_start_matches("refs/remotes/");
    let Some((server, target)) = String::from_utf8_lossy(&remotes)
        .lines()
        .find_map(|server| Some((server.to_owned(), place.strip_prefix(server)?.strip_prefix('/')?.to_owned())))
    else {
        return Ok((start, None));
    };
    let what = format!("+refs/heads/{target}:{known}");
    let offline = remote::fetch_quietly(root, FETCH_TIME, &["--no-tags", "--", &server, &what]).err().map(|error| {
        eprintln!("could not look at the server for a new worktree: {error}");
        format!("The server did not answer, so this began at the “{base}” that your computer knows.")
    });
    if !is_own {
        return Ok((known, offline));
    }
    let count = |range: &str| run(root, None, &["rev-list", "--count", range], b"").map(|count| first_line(&count) != "0");
    let (is_ahead, is_behind) = (count(&format!("{known}..{start}"))?, count(&format!("{start}..{known}"))?);
    Ok(match (is_ahead, is_behind) {
        (false, _) => (known, offline),
        (true, false) => (start, offline),
        (true, true) => {
            let note = format!("Your “{base}” and the one on the server both have new commits. This began at yours.");
            (start, offline.or(Some(note)))
        }
    })
}

/// Where the worktrees of a project are. Two projects can have the same name.
fn home_of(root: &Path, home: &Path) -> PathBuf {
    home.join(own_name(root))
}

/// A name for a project that no other one has.
pub fn own_name(root: &Path) -> String {
    let project = slug(&root.file_name().unwrap_or_default().to_string_lossy(), "project");
    format!("{project}-{:08x}", hash(root) as u32)
}

/// The same for the same folder, also in later versions of the app.
fn hash(path: &Path) -> u64 {
    path.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// A new branch and a new folder of that name.
fn free_place(root: &Path, home: &Path, name: &str) -> Result<(String, PathBuf), String> {
    let home = home_of(root, home);
    fs::create_dir_all(&home).map_err(|error| format!("Could not make the folder of the worktrees: {error}"))?;
    (1..)
        .map(|count| if count == 1 { name.to_owned() } else { format!("{name}-{count}") })
        .map(|name| (format!("{PREFIX}{name}"), home.join(name)))
        .find(|(branch, folder)| !folder.exists() && !has_ref(root, &format!("refs/heads/{branch}")))
        .ok_or_else(|| "There is no free name for the worktree.".to_owned())
}

/// The project can be a folder inside of the repository.
fn project_in(root: &Path, folder: &Path, branch: &str) -> Result<String, String> {
    let path = folder.join(prefix(root)?);
    if !path.is_dir() {
        return Err(format!("The branch “{branch}” does not have the folder of this project."));
    }
    Ok(path_text(&path))
}

fn prefix(root: &Path) -> Result<String, String> {
    Ok(first_line(&run(root, None, &["rev-parse", "--show-prefix"], b"")?).trim_end_matches('/').to_owned())
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().trim_end_matches('/').to_owned()
}

// What Git does not bring

/// Never fails: the worktree is there, and the user reads what is missing in it.
pub fn prepare(root: &Path, worktree: &mut Worktree, setup: Result<Setup, String>) {
    if !worktree.is_new {
        return;
    }
    let folder = PathBuf::from(&worktree.path);
    if let Err(error) = add_submodules(&folder) {
        worktree.notes.push(format!("The submodules are not complete. {error}"));
    }
    match setup {
        Ok(setup) => {
            for file in &setup.files {
                if let Err(error) = copy(root, &folder, file) {
                    worktree.notes.push(format!("“{file}” was not copied: {error}"));
                }
            }
            worktree.command = setup.command;
        }
        Err(error) => worktree.notes.push(error),
    }
}

/// The branch can hold the work of somebody else, and a command such as `pnpm install` runs
/// what its files say. So the user starts it, after a look at them.
pub fn hold_command(worktree: &mut Worktree) {
    let command = std::mem::take(&mut worktree.command);
    if !command.is_empty() {
        worktree.notes.push(format!("“{command}” did not run, because this can be the work of somebody else. Run it in a terminal if you trust it."));
    }
}

fn add_submodules(folder: &Path) -> Result<(), String> {
    let top = git::top(folder)?;
    if !top.join(".gitmodules").is_file() {
        return Ok(());
    }
    let mut command = remote::quiet_command(&top);
    command.args(["submodule", "--quiet", "update", "--init", "--recursive"]);
    super::run_program("Git", &mut command, Some(SUBMODULES_TIME), b"").map(drop)
}

/// Only a file of the project that Git ignores on both sides, so that no commit can take it along.
fn copy(root: &Path, folder: &Path, file: &str) -> Result<(), String> {
    let inside = |path: &Path, of: &Path| Some(path.canonicalize().ok()?).filter(|path| of.canonicalize().is_ok_and(|of| path.starts_with(of)));
    let source = files::join(root, file)?;
    if source.symlink_metadata().is_err() {
        return Err("The project does not have it any more.".to_owned());
    }
    let source = inside(&source, root).ok_or("It is a link to a place outside of the project.")?;
    if !source.is_file() {
        return Err("It is not a file.".to_owned());
    }
    if !is_ignored(root, file) || !is_ignored(folder, file) {
        return Err("Git does not ignore it there, and a commit could take it along.".to_owned());
    }
    let target = files::join(folder, file)?;
    // The repository can bring links too. The first folder that is there decides.
    let there = target.ancestors().skip(1).find(|parent| parent.symlink_metadata().is_ok());
    if there.and_then(|there| inside(there, folder)).is_none() {
        return Err("Its folder is a link to a place outside of the worktree.".to_owned());
    }
    if target.symlink_metadata().is_ok() {
        return Err("The worktree has one already.".to_owned());
    }
    target.parent().map_or(Ok(()), fs::create_dir_all).map_err(|error| error.to_string())?;
    fs::copy(source, target).map(drop).map_err(|error| error.to_string())
}

fn is_ignored(root: &Path, file: &str) -> bool {
    // This command refuses the option that takes the paths as they are. The `./` does the same.
    let mut command = plain_command(&environment::find("git").unwrap_or_else(|| "git".into()), root);
    command.args(["check-ignore", "--quiet", "--", &format!("./{file}")]);
    super::run_program("Git", &mut command, Some(LONG_PATIENCE), b"").is_ok()
}

// The setting

fn setups(config: &Path) -> Result<BTreeMap<String, Setup>, String> {
    let problem = |error: String| format!("Could not read what new worktrees get: {error}");
    match fs::read_to_string(config.join(SETUPS)) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| problem(error.to_string())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(problem(error.to_string())),
    }
}

pub fn setup_of(config: &Path, root: &Path) -> Result<Setup, String> {
    Ok(setups(config)?.remove(&path_text(root)).unwrap_or_default())
}

fn change_setup(config: &Path, root: &Path, mut setup: Setup) -> Result<(), String> {
    setup.command = setup.command.trim().to_owned();
    if setup.command.chars().any(char::is_control) {
        return Err("The command has to be one line.".to_owned());
    }
    for file in &setup.files {
        files::join(root, file)?;
        if !is_ignored(root, file) {
            return Err(format!("“{file}” is not ignored by Git. Commit it, or add it to .gitignore first."));
        }
    }
    let mut all = setups(config)?;
    if setup == Setup::default() { all.remove(&path_text(root)) } else { all.insert(path_text(root), setup) };
    let text = serde_json::to_string_pretty(&all).map_err(|error| error.to_string())?;
    saving::write(&config.join(SETUPS), &text).map_err(|error| format!("Could not save what new worktrees get: {error}"))
}

/// The files with the settings of this computer.
fn suggestions(root: &Path) -> Result<Vec<String>, String> {
    let args = ["ls-files", "--others", "--ignored", "--exclude-standard", "--directory", "-z"];
    let ignored = run(root, None, &args, b"")?;
    let is_wanted = |path: &String| !path.ends_with('/') && path.rsplit('/').next().is_some_and(|name| name.starts_with(".env"));
    Ok(words(&ignored).filter(is_wanted).take(20).collect())
}

/// The project that a worktree belongs to.
pub fn project_of<'a>(projects: &'a [PathBuf], home: &Path, worktree: &Path) -> Option<&'a PathBuf> {
    projects.iter().find(|project| worktree.starts_with(home_of(project, home)))
}

// Those that are there, and those that are gone

/// Every folder of a worktree, of all projects. When they cannot be listed, the place of all of them.
pub fn all_there(home: &Path) -> Vec<PathBuf> {
    let inside = |folder: &Path| -> io::Result<Vec<PathBuf>> {
        fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).filter(|path| path.as_ref().map_or(true, |path| path.is_dir())).collect()
    };
    let all = inside(home).and_then(|projects| projects.iter().map(|project| inside(project)).collect::<io::Result<Vec<_>>>());
    all.map_or_else(|_| vec![home.to_owned()], |all| all.concat())
}

/// The folder that Git knows, from the path that a chat remembers. It need not be there.
fn top_of(root: &Path, home: &Path, path: &str) -> Result<PathBuf, String> {
    let home = home_of(root, home);
    let name = Path::new(path).strip_prefix(&home).ok().and_then(|rest| match rest.components().collect::<Vec<_>>()[..] {
        [Component::Normal(name), ref more @ ..] if more.iter().all(|part| matches!(part, Component::Normal(_))) => Some(name),
        _ => None,
    });
    name.map(|name| home.join(name)).ok_or_else(|| "This is not a worktree of this project.".to_owned())
}

/// Every worktree of the repository, with its branch.
fn known(root: &Path) -> Result<Vec<(PathBuf, Option<String>)>, String> {
    let output = run(root, None, &["worktree", "list", "--porcelain"], b"")?;
    let output = String::from_utf8_lossy(&output);
    Ok(output
        .split("\n\n")
        .filter_map(|part| {
            let folder = part.lines().find_map(|line| line.strip_prefix("worktree "))?;
            let branch = part.lines().find_map(|line| line.strip_prefix("branch refs/heads/"));
            Some((PathBuf::from(folder), branch.map(str::to_owned)))
        })
        .collect())
}

/// `None` while the folder is there.
pub fn gone(root: &Path, home: &Path, path: &str) -> Result<Option<Gone>, String> {
    let top = top_of(root, home, path)?;
    if Path::new(path).is_dir() {
        return Ok(None);
    }
    let remembered = known(root)?.into_iter().find(|(folder, _)| *folder == top).and_then(|(_, branch)| branch);
    // Git forgets it after some months, or after `git worktree prune`.
    let usual = top.file_name().map(|name| format!("{PREFIX}{}", name.to_string_lossy()));
    let branch = remembered.or(usual).filter(|branch| has_ref(root, &format!("refs/heads/{branch}")));
    Ok(Some(Gone { branch }))
}

/// Makes the folder again, with everything that is committed in its branch.
pub fn restore(root: &Path, home: &Path, path: &str) -> Result<Worktree, String> {
    let branch = match gone(root, home, path)? {
        None => return Err("The worktree is there again.".to_owned()),
        Some(Gone { branch }) => branch.ok_or("The branch of this worktree is gone too.")?,
    };
    if let Some(folder) = open_in(root, &branch)? {
        return Err(format!("The branch “{branch}” is open in {}. Open another one there first.", folder.display()));
    }
    let top = top_of(root, home, path)?;
    // Git still remembers the old one, which `--force` allows.
    run_for(LONG_PATIENCE, root, None, &["worktree", "add", "--force", &top.to_string_lossy(), &branch], b"")?;
    made(root, &top, branch)
}

/// Removes the folder. Its branch stays. Git refuses when it has changes that are not
/// committed, unless `force` says that the user knows.
pub fn remove(root: &Path, home: &Path, path: &str, force: bool) -> Result<(), String> {
    let top = top_of(root, home, path)?;
    let place = top.to_string_lossy();
    // Git refuses every worktree with submodules, so its own look at the changes is not enough.
    let has_submodules = top.join(".gitmodules").is_file();
    if has_submodules && !force && changes_in(&top)? > 0 {
        return Err("It has changes that are not committed.".to_owned());
    }
    // The user can hide new files from the status, and Git would not see them here either.
    let mut args = vec!["-c", "status.showUntrackedFiles=all", "worktree", "remove"];
    if force || has_submodules {
        args.push("--force");
    }
    args.push(&place);
    run_for(LONG_PATIENCE, root, None, &args, b"").map(drop)
}

fn changes_in(top: &Path) -> Result<usize, String> {
    let args = ["status", "--porcelain", "-z", "--no-renames", "--untracked-files=all", "--ignore-submodules=none"];
    Ok(words(&run(top, None, &args, b"")?).count())
}

pub fn overview(root: &Path, home: &Path) -> Result<Overview, String> {
    let (home, prefix) = (home_of(root, home), prefix(root)?);
    let mut worktrees = Vec::new();
    for (top, branch) in known(root)?.into_iter().filter(|(top, _)| top.starts_with(&home)) {
        let is_missing = !top.is_dir();
        let changes = if is_missing { 0 } else { changes_in(&top)? };
        worktrees.push(Kept { path: path_text(&top.join(&prefix)), branch, is_missing, changes });
    }
    // Before the first commit nothing is merged.
    let format = "--format=%(refname:strip=2)%09%(worktreepath)";
    let merged = run(root, None, &["for-each-ref", "--merged=HEAD", format, &format!("refs/heads/{PREFIX}")], b"").unwrap_or_default();
    let merged = String::from_utf8_lossy(&merged);
    let merged = merged.lines().filter_map(|line| line.strip_suffix('\t')).map(str::to_owned).collect();
    Ok(Overview { worktrees, merged })
}

/// Only one whose commits are somewhere else too.
pub fn delete_branch(root: &Path, branch: &str) -> Result<(), String> {
    check_branch(root, branch)?;
    run(root, None, &["branch", "-d", "--", branch], b"").map(drop).map_err(|error| match error.contains("not fully merged") {
        true => format!("“{branch}” has commits that are in no other branch, so it stays."),
        false => error,
    })
}

/// Also while it is open.
pub fn rename_branch(root: &Path, from: &str, to: &str) -> Result<(), String> {
    git::check_branch(root, from)?;
    git::check_branch(root, to)?;
    run(root, None, &["branch", "-m", "--", from, to], b"").map(drop)
}

#[tauri::command]
pub async fn git_rename_branch(projects: State<'_, Projects>, project: String, from: String, to: String) -> Result<(), String> {
    with_root(projects, project, move |root| rename_branch(root, &from, &to)).await
}

/// `source` is the folder that the chat comes from. What it holds of somebody else is also in the new one.
#[tauri::command]
pub async fn git_add_worktree(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    title: String,
    base: String,
    source: String,
) -> Result<Worktree, String> {
    let (home, config) = (projects.worktrees()?, config_folder(&app)?);
    let source = projects.root(&source)?;
    let is_foreign = projects.is_foreign(&source)?;
    let made = with_root(projects.clone(), project, move |root| {
        let mut made = add(root, &home, &title, &base)?;
        prepare(root, &mut made, setup_of(&config, root));
        if is_foreign {
            hold_command(&mut made);
        }
        Ok(made)
    })
    .await?;
    // The folder of an earlier one can have had the same name.
    let folder = projects.root(&made.path)?;
    projects.forget_trust(&folder)?;
    if is_foreign {
        // The answer of the user holds for the same files here.
        if projects.trusts(&source)? { projects.trust(&app, folder)? } else { projects.doubt(&app, folder)? }
    }
    projects.save(&app)?;
    Ok(made)
}

#[tauri::command]
pub async fn git_restore_worktree(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    worktree: String,
) -> Result<Worktree, String> {
    let (home, config) = (projects.worktrees()?, config_folder(&app)?);
    let made = with_root(projects.clone(), project, move |root| {
        let mut made = restore(root, &home, &worktree)?;
        prepare(root, &mut made, setup_of(&config, root));
        hold_command(&mut made);
        Ok(made)
    })
    .await?;
    // With a lost list, nobody knows whether it was somebody else's work.
    if projects.is_rebuilt()? {
        projects.doubt(&app, projects.root(&made.path)?)?;
    }
    Ok(made)
}

#[tauri::command]
pub async fn git_gone_worktree(projects: State<'_, Projects>, project: String, worktree: String) -> Result<Option<Gone>, String> {
    let home = projects.worktrees()?;
    with_root(projects, project, move |root| gone(root, &home, &worktree)).await
}

#[tauri::command]
pub async fn git_remove_worktree(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    worktree: String,
    force: bool,
) -> Result<(), String> {
    let home = projects.worktrees()?;
    // Its folder can be gone already.
    let folder = projects.root(&worktree).unwrap_or_else(|_| PathBuf::from(&worktree));
    let place = places::of(&folder);
    with_root(projects.clone(), project, move |root| {
        remove(root, &home, &worktree, force)?;
        // The other side goes too, when its machine answers.
        if let Some(place) = place {
            run(root, None, &["update-ref", "-d", &place.mark()], b"")?;
            machines::give_up(place)?;
        }
        Ok(())
    })
    .await?;
    projects.doubt_again(&app, &folder)
}

#[tauri::command]
pub async fn git_worktrees(projects: State<'_, Projects>, project: String) -> Result<Overview, String> {
    let home = projects.worktrees()?;
    with_root(projects, project, move |root| overview(root, &home)).await
}

#[tauri::command]
pub async fn git_delete_branch(projects: State<'_, Projects>, project: String, branch: String) -> Result<(), String> {
    with_root(projects, project, move |root| delete_branch(root, &branch)).await
}

#[tauri::command]
pub async fn git_worktree_setup(app: AppHandle, projects: State<'_, Projects>, project: String) -> Result<Settings, String> {
    let config = config_folder(&app)?;
    with_root(projects, project, move |root| Ok(Settings { setup: setup_of(&config, root)?, suggestions: suggestions(root)? })).await
}

#[tauri::command]
pub async fn git_change_worktree_setup(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    setup: Setup,
) -> Result<(), String> {
    let config = config_folder(&app)?;
    with_root(projects, project, move |root| change_setup(&config, root, setup)).await
}

#[cfg(all(test, unix))]
mod tests {
    use std::{os::unix::fs::symlink, process::Command};

    use super::{
        super::{git::{Earlier, Scope, changes, changes_in as compared, put_back, snapshot, tests::Repo}, publish::tests::ready, remote::tests::Pair},
        *,
    };

    /// Where the app would keep its worktrees, which goes away with it.
    struct Home(PathBuf);

    impl Home {
        fn of(repo: &Repo) -> Self {
            Self(repo.0.with_extension("worktrees"))
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn setup(files: &[&str], command: &str) -> Setup {
        Setup { files: files.iter().map(|file| (*file).to_owned()).collect(), command: command.to_owned() }
    }

    /// What `worktrees-store.ts` does for a chat that moves with its changes.
    #[test]
    fn a_new_one_can_get_what_is_not_committed() {
        let repo = Repo::new("worktree-changes");
        let (root, home) = (repo.root(), Home::of(&repo));
        repo.commit();
        repo.write("app/a.txt", "changed\n");
        repo.write("app/src/new.txt", "new\n");
        fs::remove_file(root.join("src/b.txt")).unwrap();
        let commit = head(&root).unwrap().unwrap().commit.unwrap();
        let made = add(&root, &home.0, "Move", &commit).unwrap();
        let place = Path::new(&made.path);
        let (before, after) = (snapshot(place).unwrap().unwrap(), snapshot(&root).unwrap().unwrap());
        let scope = Scope::Reply { before, after: after.clone() };
        let paths = compared(place, Some(&scope)).unwrap().unwrap().into_iter().map(|change| change.path);
        put_back(place, paths.map(|path| Earlier { path, tree: after.clone() }).collect()).unwrap();
        assert_eq!(changes(place).unwrap(), changes(&root).unwrap());
        assert_eq!(fs::read_to_string(place.join("src/new.txt")).unwrap(), "new\n");
        assert!(!place.join("src/b.txt").exists());
    }

    #[test]
    fn makes_and_removes_them() {
        let repo = Repo::new("worktrees");
        let (root, home) = (repo.root(), Home::of(&repo));
        assert!(add(&root, &home.0, "x", "main").is_err(), "there is no commit yet");
        repo.commit();
        repo.git(&["branch", "-M", "main"]);
        let first = add(&root, &home.0, "Fix the login: page!", "main").unwrap();
        let second = add(&root, &home.0, "Fix the login page", "main").unwrap();
        assert_eq!((first.branch.as_str(), second.branch.as_str()), ("kraken/fix-the-login-page", "kraken/fix-the-login-page-2"));
        assert!(first.notes.is_empty(), "there is no server to ask");
        let path = Path::new(&first.path);
        assert!(path.ends_with("fix-the-login-page/app"));
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), "one\ntwo\n");
        assert_eq!(changes(path).unwrap(), Some(vec![]));
        fs::write(path.join("a.txt"), "work").unwrap();
        assert_eq!(changes(path).unwrap().unwrap().len(), 1);
        assert!(snapshot(path).unwrap().is_some());

        let remove = |path: &str, force| remove(&root, &home.0, path, force);
        assert!(remove(&first.path, false).is_err(), "it has changes");
        repo.git(&["config", "status.showUntrackedFiles", "no"]);
        fs::write(Path::new(&second.path).join("new.txt"), "work").unwrap();
        assert!(remove(&second.path, false).is_err(), "it has a new file");
        let kept = overview(&root, &home.0).unwrap().worktrees;
        assert_eq!(kept.iter().map(|kept| kept.changes).collect::<Vec<_>>(), [1, 1]);
        fs::remove_file(Path::new(&second.path).join("new.txt")).unwrap();
        remove(&second.path, false).unwrap();
        assert!(!Path::new(&second.path).exists());
        assert!(has_ref(&root, "refs/heads/kraken/fix-the-login-page-2"), "the branch stays");
        remove(&first.path, true).unwrap();
        assert!(!path.exists());
        for path in [root.to_string_lossy().into_owned(), format!("{}/../../x", first.path), home.0.to_string_lossy().into_owned()] {
            assert!(remove(&path, true).is_err(), "{path}");
        }
    }

    #[test]
    fn makes_one_again_and_deletes_merged_branches() {
        let repo = ready("again");
        let (root, home) = (repo.root(), Home::of(&repo));
        let made = add(&root, &home.0, "work", "main").unwrap();
        assert_eq!(gone(&root, &home.0, &made.path).unwrap(), None);
        fs::write(Path::new(&made.path).join("a.txt"), "committed\n").unwrap();
        let inside = |args: &[&str]| assert!(Command::new("git").current_dir(&made.path).args(args).status().unwrap().success());
        inside(&["commit", "-qam", "x"]);
        inside(&["branch", "-qm", "kraken/renamed"]);
        fs::remove_dir_all(top_of(&root, &home.0, &made.path).unwrap()).unwrap();
        assert_eq!(gone(&root, &home.0, &made.path).unwrap(), Some(Gone { branch: Some("kraken/renamed".into()) }));
        assert!(overview(&root, &home.0).unwrap().worktrees[0].is_missing);
        let again = restore(&root, &home.0, &made.path).unwrap();
        assert_eq!((&again.path, again.branch.as_str()), (&made.path, "kraken/renamed"));
        assert_eq!(fs::read_to_string(Path::new(&made.path).join("a.txt")).unwrap(), "committed\n");
        assert!(restore(&root, &home.0, &made.path).is_err(), "it is there");

        // The user opened the branch somewhere else meanwhile.
        fs::remove_dir_all(top_of(&root, &home.0, &made.path).unwrap()).unwrap();
        repo.git(&["worktree", "prune"]);
        assert_eq!(gone(&root, &home.0, &made.path).unwrap(), Some(Gone { branch: None }), "nothing knows the new name");
        repo.git(&["branch", "-m", "kraken/renamed", "kraken/work"]);
        repo.git(&["switch", "-q", "kraken/work"]);
        assert!(restore(&root, &home.0, &made.path).unwrap_err().contains("is open in"));

        repo.git(&["switch", "-q", "main"]);
        assert!(delete_branch(&root, "kraken/work").unwrap_err().contains("in no other branch"));
        assert!(delete_branch(&root, "-D").is_err());
        assert_eq!(overview(&root, &home.0).unwrap(), Overview { worktrees: vec![], merged: vec![] });
        assert!(rename_branch(&root, "kraken/work", "main").is_err() && rename_branch(&root, "kraken/work", "-f").is_err());
        rename_branch(&root, "kraken/work", "kraken/other").unwrap();
        rename_branch(&root, "kraken/other", "kraken/work").unwrap();
        repo.git(&["merge", "-q", "kraken/work"]);
        assert_eq!(overview(&root, &home.0).unwrap().merged, ["kraken/work"]);
        delete_branch(&root, "kraken/work").unwrap();
        assert!(!has_ref(&root, "refs/heads/kraken/work"));
    }

    #[test]
    fn copies_only_ignored_files_and_never_through_a_link() {
        let repo = ready("copies");
        let (root, home) = (repo.root(), Home::of(&repo));
        repo.write("app/.gitignore", ".env*\nsecret/\nlinked/\n");
        symlink("/tmp", root.join("way-out")).unwrap();
        repo.commit();
        repo.write("app/.env", "KEY=1\n");
        repo.write("app/.env.local", "");
        repo.write("outside.txt", "outside\n");
        fs::create_dir(root.join("secret")).unwrap();
        repo.write("app/secret/key", "k\n");
        symlink("../outside.txt", root.join(".env.link")).unwrap();
        assert_eq!(suggestions(&root).unwrap().len(), 3);

        let config = home.0.join("config");
        fs::create_dir_all(&config).unwrap();
        let change = |setup| change_setup(&config, &root, setup);
        for bad in [setup(&["../outside.txt"], ""), setup(&["a.txt"], ""), setup(&[], "a\nb"), setup(&[], "a\u{3}")] {
            assert!(change(bad).is_err());
        }
        let wanted = setup(&[".env", "secret/key", ".env.link", ".env.none"], " pnpm install ");
        change(wanted.clone()).unwrap();
        assert_eq!(setup_of(&config, &root).unwrap().command, "pnpm install");
        assert_eq!(setup_of(&config, &repo.0).unwrap(), Setup::default());

        let mut made = add(&root, &home.0, "work", "main").unwrap();
        prepare(&root, &mut made, setup_of(&config, &root));
        let there = |path: &str| fs::read_to_string(Path::new(&made.path).join(path)).ok();
        assert_eq!((there(".env").as_deref(), there("secret/key").as_deref()), (Some("KEY=1\n"), Some("k\n")));
        assert_eq!((there(".env.link"), made.notes.len(), made.command.as_str()), (None, 2, "pnpm install"), "{:?}", made.notes);
        hold_command(&mut made);
        assert!(made.command.is_empty() && made.notes[2].contains("pnpm install"));
        assert_eq!(changes(Path::new(&made.path)).unwrap(), Some(vec![]));
        assert!(copy(&root, Path::new(&made.path), "way-out/x").is_err());

        // A branch from before the file was ignored would commit it.
        repo.git(&["branch", "old", "HEAD~1"]);
        let old = add(&root, &home.0, "old", "old").unwrap();
        assert!(copy(&root, Path::new(&old.path), ".env").unwrap_err().contains("does not ignore"));
        change(Setup::default()).unwrap();
        assert_eq!(fs::read_to_string(config.join(SETUPS)).unwrap(), "{}");
    }

    #[test]
    fn begins_at_what_is_on_the_server() {
        let pair = Pair::new("latest");
        let (root, home) = (pair.repo.root(), Home::of(&pair.repo));
        let commit = |name: &str| pair.repo.git(&["rev-parse", name]).trim().to_owned();
        pair.commit_there("main");
        let made = add(&root, &home.0, "one", "main").unwrap();
        assert!(made.notes.is_empty());
        assert_ne!(commit("main"), commit("origin/main"), "the branch of the user stays where it is");
        assert_eq!(commit(&made.branch), commit("origin/main"));

        pair.commit_here("mine\n");
        let made = add(&root, &home.0, "two", "main").unwrap();
        assert_eq!((commit(&made.branch), made.notes.len()), (commit("main"), 1), "both have new ones");

        pair.repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
        fs::rename(&pair.server, pair.server.with_extension("away")).unwrap();
        let made = add(&root, &home.0, "three", "origin/main").unwrap();
        fs::rename(pair.server.with_extension("away"), &pair.server).unwrap();
        assert_eq!(commit(&made.branch), commit("origin/main"));
        assert!(made.notes[0].contains("did not answer"));
    }

    #[test]
    fn a_submodule_that_cannot_come_does_not_stop_it() {
        let repo = ready("submodules");
        let (root, home) = (repo.root(), Home::of(&repo));
        let inner = ready("submodules-inner");
        repo.git(&["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", &inner.0.to_string_lossy(), "app/inner"]);
        repo.commit();
        let mut made = add(&root, &home.0, "work", "main").unwrap();
        // Git does not allow a folder as the server of a submodule.
        prepare(&root, &mut made, Ok(Setup::default()));
        assert!(made.notes[0].contains("submodules are not complete"), "{:?}", made.notes);
        let own = ["-c", "protocol.file.allow=always", "submodule", "--quiet", "update", "--init"];
        assert!(Command::new("git").current_dir(&made.path).args(own).status().unwrap().success());
        let file = Path::new(&made.path).join("inner/app/a.txt");
        assert!(file.is_file());
        fs::write(&file, "work").unwrap();
        assert!(remove(&root, &home.0, &made.path, false).is_err(), "the submodule has changes");
        fs::write(&file, "one\ntwo\n").unwrap();
        remove(&root, &home.0, &made.path, false).unwrap();
    }
}
