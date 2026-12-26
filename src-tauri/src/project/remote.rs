//! The branch on the server: what is new there and here, and sending and getting it.
//! Nothing is ever overwritten there, and a pull only goes forward.

use std::{path::Path, process::Command, time::Duration};

use serde::Serialize;
use tauri::State;

use super::{
    Projects,
    git::{self, Commit, Head, first_line},
    program,
    publish::{self, expect_branch},
    unfinished::{Conflict, Unfinished, conflicts, unfinished},
    with_root,
};

/// Nobody waits for a look at the server.
const FETCH_TIME: Duration = Duration::from_secs(30);

/// How the open branch and the one on the server differ.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sync {
    /// The name of the server, such as `origin`. `None` when the repository has none.
    remote: Option<String>,
    /// The branch is there.
    is_published: bool,
    /// Commits that only one of them has.
    ahead: u32,
    behind: u32,
    /// The main branch, such as `main`. `None` when nobody told.
    default_branch: Option<String>,
    unfinished: Option<Unfinished>,
    /// The files that Git could not merge by itself.
    conflicts: Vec<Conflict>,
}

/// Where a branch goes to.
pub(super) struct Place {
    pub(super) remote: String,
    /// The name of the branch there.
    pub(super) target: String,
    /// What this computer last knew of it. `None` when it is not there.
    pub(super) known: Option<String>,
    /// The user tracks nothing yet, or the branch that this one was made from.
    is_new: bool,
}

pub fn sync(root: &Path) -> Result<Option<Sync>, String> {
    let Some(head) = git::head(root)? else { return Ok(None) };
    let place = match &head.branch {
        Some(branch) => place_of(root, branch)?,
        None => None,
    };
    let default_branch = place.as_ref().and_then(|place| default_branch(root, &place.remote));
    let (ahead, behind) = match (&place, &head.commit) {
        (Some(place), Some(_)) => count(root, place)?,
        _ => (0, 0),
    };
    Ok(Some(Sync {
        is_published: place.as_ref().is_some_and(|place| place.known.is_some()),
        remote: place.map(|place| place.remote),
        ahead,
        behind,
        default_branch,
        unfinished: unfinished(root)?,
        conflicts: conflicts(root)?,
    }))
}

/// The commits that the server does not have, the newest first. As many as `sync` counts.
fn unpushed(root: &Path) -> Result<Vec<Commit>, String> {
    let Some(Head { branch: Some(branch), commit: Some(_) }) = git::head(root)? else { return Ok(Vec::new()) };
    let Some(place) = place_of(root, &branch)? else { return Ok(Vec::new()) };
    match &place.known {
        Some(known) => git::log(root, &["HEAD", "--not", known, "--"]),
        None => git::log(root, &["HEAD", "--not", &format!("--remotes={}", place.remote), "--"]),
    }
}

fn count(root: &Path, place: &Place) -> Result<(u32, u32), String> {
    let number = |text: Option<&str>| text.and_then(|text| text.parse().ok()).unwrap_or(0);
    let Some(known) = &place.known else {
        let args = ["rev-list", "--count", "HEAD", "--not", &format!("--remotes={}", place.remote)];
        return Ok((number(Some(&first_line(&git::run(root, None, &args, b"")?))), 0));
    };
    let counts = first_line(&git::run(root, None, &["rev-list", "--left-right", "--count", &format!("HEAD...{known}")], b"")?);
    let mut counts = counts.split('\t');
    Ok((number(counts.next()), number(counts.next())))
}

/// `None` without a server.
pub(super) fn place_of(root: &Path, branch: &str) -> Result<Option<Place>, String> {
    let setting = |name: &str| git::run(root, None, &["config", "--get", name], b"").ok().map(|value| first_line(&value));
    let there = |remote: &str, target: &str| {
        Some(format!("refs/remotes/{remote}/{target}")).filter(|name| git::has_ref(root, name))
    };
    let format = "--format=%(upstream)%09%(upstream:remotename)%09%(upstream:remoteref)";
    let upstream = match branch {
        "" => String::new(),
        _ => first_line(&git::run(root, None, &["for-each-ref", format, &format!("refs/heads/{branch}")], b"")?),
    };
    let upstream: Vec<_> = upstream.split('\t').collect();
    // `.` is a branch on this computer.
    let upstream = match upstream[..] {
        [known, remote, target] if !remote.is_empty() && remote != "." => {
            Some((known, remote, target.strip_prefix("refs/heads/").unwrap_or(target)))
        }
        _ => None,
    };
    // Some get from one server and send to another, such as their fork.
    let sends_to = setting(&format!("branch.{branch}.pushRemote")).or_else(|| setting("remote.pushDefault"));
    if let Some(remote) = sends_to.filter(|to| upstream.is_none_or(|(_, remote, _)| remote != to)) {
        // The branch of a fork can have another name here.
        let target = setting(&format!("branch.{branch}.merge"))
            .filter(|_| setting(&format!("branch.{branch}.remote")).is_some_and(|from| from == remote))
            .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_owned))
            .unwrap_or_else(|| branch.to_owned());
        let known = there(&remote, &target);
        return Ok(Some(Place { remote, target, known, is_new: false }));
    }
    if let Some((known, remote, target)) = upstream
        // A branch made from the main one can track it, but does not belong there.
        && (target == branch || default_branch(root, remote).as_deref() != Some(target))
    {
        let known = Some(known.to_owned()).filter(|known| git::has_ref(root, known));
        return Ok(Some(Place { remote: remote.to_owned(), target: target.to_owned(), known, is_new: false }));
    }
    let remotes = String::from_utf8_lossy(&git::run(root, None, &["remote"], b"")?).into_owned();
    let remotes: Vec<_> = remotes.lines().collect();
    let remote = remotes.iter().find(|remote| **remote == "origin").or(remotes.first());
    Ok(remote.map(|remote| Place {
        remote: (*remote).to_owned(),
        target: branch.to_owned(),
        known: there(remote, branch),
        is_new: true,
    }))
}

/// The server where a branch goes, or the one of the repository.
pub fn remote_of(root: &Path, branch: &str) -> Result<Option<String>, String> {
    Ok(place_of(root, branch)?.map(|place| place.remote))
}

/// What a branch is compared with: the one on the server, because the one here can be old.
pub fn base_of(root: &Path, base: &str) -> Result<String, String> {
    git::check_branch(root, base)?;
    let branch = git::head(root)?.and_then(|head| head.branch).unwrap_or_default();
    let remote = remote_of(root, &branch)?.map(|remote| format!("refs/remotes/{remote}/{base}"));
    let all = [remote, Some(format!("refs/heads/{base}")), Some(format!("refs/remotes/{base}"))];
    all.into_iter().flatten().find(|name| git::has_ref(root, name)).ok_or_else(|| format!("There is no branch “{base}”."))
}

pub fn default_branch(root: &Path, remote: &str) -> Option<String> {
    let start = format!("refs/remotes/{remote}/");
    let head = git::run(root, None, &["symbolic-ref", "--quiet", &format!("{start}HEAD")], b"").ok();
    let head = head.and_then(|name| first_line(&name).strip_prefix(&start).map(str::to_owned));
    head.or_else(|| ["main", "master"].into_iter().find(|name| git::has_ref(root, &format!("{start}{name}"))).map(str::to_owned))
}

/// Looks at the server without a question to anybody. It fails when a password is needed.
pub fn fetch(root: &Path) -> Result<(), String> {
    let branch = git::head(root)?.and_then(|head| head.branch);
    let Some(place) = branch.map(|branch| place_of(root, &branch)).transpose()?.flatten() else { return Ok(()) };
    fetch_quietly(root, FETCH_TIME, &["--", &place.remote])
}

pub(super) fn fetch_quietly(root: &Path, patience: Duration, what: &[&str]) -> Result<(), String> {
    let mut command = quiet_command(root);
    command.args(["fetch", "--quiet", "--no-write-fetch-head", "--no-auto-maintenance"]).args(what);
    super::run_program("Git", &mut command, Some(patience), b"").map(drop)
}

/// For what the user did not ask for: it runs no hooks, and fails when a password is needed.
pub(super) fn quiet_command(root: &Path) -> Command {
    let mut command = publish::command(root);
    command.args(["-c", "core.hooksPath=/dev/null"]);
    for name in ["GIT_ASKPASS", "SSH_ASKPASS"] {
        command.env(name, "");
    }
    command.env("SSH_ASKPASS_REQUIRE", "never").env("GCM_INTERACTIVE", "never");
    command
}

/// Sends the branch. A server that has something newer refuses.
pub fn push(root: &Path, branch: &str) -> Result<(), String> {
    expect_branch(root, branch)?;
    let place = place_of(root, branch)?.ok_or(NO_REMOTE)?;
    let what = format!("refs/heads/{branch}:refs/heads/{}", place.target);
    let mut args = vec!["push"];
    if place.is_new {
        args.push("--set-upstream");
    }
    args.extend(["--", &place.remote, &what]);
    // Without a limit: an upload takes as long as it takes.
    publish::run_stoppable(root, None, &args, b"").map(drop)
}

/// Gets what is new on the server, if nothing here is in the way.
pub fn pull(root: &Path, branch: &str) -> Result<(), String> {
    expect_branch(root, branch)?;
    let place = place_of(root, branch)?.ok_or(NO_REMOTE)?;
    let from = format!("refs/heads/{}", place.target);
    // In two steps, because a stop while Git changes the files would leave them half done.
    publish::run_stoppable(root, None, &["fetch", "--", &place.remote, &from], b"")?;
    publish::run(root, None, &["merge", "--ff-only", "FETCH_HEAD"], b"").map(drop)
}

pub(super) const NO_REMOTE: &str = "This repository has no server to send to.";

#[tauri::command]
pub async fn git_sync(projects: State<'_, Projects>, project: String) -> Result<Option<Sync>, String> {
    with_root(projects, project, sync).await
}

#[tauri::command]
pub async fn git_unpushed(projects: State<'_, Projects>, project: String) -> Result<Vec<Commit>, String> {
    with_root(projects, project, unpushed).await
}

#[tauri::command]
pub async fn git_fetch(projects: State<'_, Projects>, project: String) -> Result<(), String> {
    with_root(projects, project, fetch).await
}

#[tauri::command]
pub async fn git_push(projects: State<'_, Projects>, project: String, branch: String) -> Result<(), String> {
    let key = project.clone();
    with_root(projects, project, move |root| program::stoppable(&key, || push(root, &branch))).await
}

#[tauri::command]
pub async fn git_pull(projects: State<'_, Projects>, project: String, branch: String) -> Result<(), String> {
    let key = project.clone();
    with_root(projects, project, move |root| program::stoppable(&key, || pull(root, &branch))).await
}

#[cfg(all(test, unix))]
pub(super) mod tests {
    use std::{fs, path::PathBuf};

    use super::{super::{git::tests::Repo, publish::tests::ready}, *};

    /// A repository with a server, which is a folder.
    pub struct Pair {
        pub repo: Repo,
        pub server: PathBuf,
    }

    impl Pair {
        pub fn new(name: &str) -> Self {
            let repo = ready(name);
            let server = repo.0.with_extension("server");
            repo.git(&["clone", "-q", "--bare", ".", &server.to_string_lossy()]);
            repo.git(&["remote", "add", "origin", &server.to_string_lossy()]);
            repo.git(&["push", "-q", "-u", "origin", "main"]);
            Self { repo, server }
        }

        /// Somebody else commits.
        pub fn commit_there(&self, branch: &str) {
            let run = |args: &[&str]| {
                let own = ["-c", "user.name=o", "-c", "user.email=o@o"];
                let output = Command::new("git").current_dir(&self.server).args(own).args(args).output().unwrap();
                assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
                String::from_utf8(output.stdout).unwrap().trim().to_owned()
            };
            let name = format!("refs/heads/{branch}");
            let commit = run(&["commit-tree", &format!("{name}^{{tree}}"), "-p", &name, "-m", "there"]);
            run(&["update-ref", &name, &commit]);
        }

        pub fn commit_here(&self, text: &str) {
            self.repo.write("app/a.txt", text);
            self.repo.commit();
        }
    }

    impl Drop for Pair {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.server);
        }
    }

    fn counts(root: &Path) -> (bool, u32, u32) {
        let sync = sync(root).unwrap().unwrap();
        assert_eq!(unpushed(root).unwrap().len(), sync.ahead as usize);
        (sync.is_published, sync.ahead, sync.behind)
    }

    #[test]
    fn sends_gets_and_never_overwrites() {
        let pair = Pair::new("sync");
        let root = pair.repo.root();
        assert_eq!(counts(&root), (true, 0, 0));
        pair.commit_here("1\n");
        assert_eq!(counts(&root), (true, 1, 0));
        assert!(push(&root, "other").is_err());
        push(&root, "main").unwrap();
        assert_eq!(counts(&root), (true, 0, 0));

        pair.commit_there("main");
        fetch(&root).unwrap();
        assert_eq!(counts(&root), (true, 0, 1));
        pull(&root, "main").unwrap();
        assert_eq!(counts(&root), (true, 0, 0));

        pair.commit_there("main");
        pair.commit_here("2\n");
        fetch(&root).unwrap();
        assert_eq!(counts(&root), (true, 1, 1));
        assert!(push(&root, "main").is_err());
        assert!(pull(&root, "main").is_err());
        assert_eq!(counts(&root), (true, 1, 1));
    }

    #[test]
    fn a_new_branch_gets_its_own_name_there() {
        let pair = Pair::new("publish");
        let root = pair.repo.root();
        // It tracks the main branch, and must not end up in it.
        pair.repo.git(&["switch", "-q", "-c", "kraken/x", "--track", "origin/main"]);
        pair.commit_here("x\n");
        let found = sync(&root).unwrap().unwrap();
        assert_eq!((found.is_published, found.ahead, found.default_branch.as_deref()), (false, 1, Some("main")));
        assert_eq!(unpushed(&root).unwrap().len(), 1);
        push(&root, "kraken/x").unwrap();
        assert_eq!(counts(&root), (true, 0, 0));
        assert_eq!(pair.repo.git(&["rev-parse", "--abbrev-ref", "@{upstream}"]).trim(), "origin/kraken/x");
        assert_ne!(pair.repo.git(&["rev-parse", "origin/main"]), pair.repo.git(&["rev-parse", "HEAD"]));
    }

    #[test]
    fn works_without_a_server() {
        let repo = ready("alone");
        let found = sync(&repo.root()).unwrap().unwrap();
        assert_eq!((found.remote, found.is_published, found.ahead), (None, false, 0));
        assert!(unpushed(&repo.root()).unwrap().is_empty());
        fetch(&repo.root()).unwrap();
        assert_eq!(push(&repo.root(), "main").unwrap_err(), NO_REMOTE);
    }
}
