//! What writes to the history of the user, always because they asked: commits,
//! and files that go back to the last commit. Unlike in `git.rs`, the hooks of the
//! repository run, in the user's own environment.

use std::{collections::HashSet, path::Path, process::Command, time::Duration};

use tauri::State;

use super::{
    Projects, files,
    git::{self, Index, Kind, NO_GIT, first_line, lines, words},
    parts::{self, Part},
    program,
    unfinished::expect_finished,
    with_root,
};
use crate::agents::environment;

/// A hook can run all tests of the project.
pub(super) const COMMIT_TIME: Duration = Duration::from_secs(600);
/// What an agent reads to write a message. In bytes.
pub(super) const LARGEST_SUMMARY: usize = 8_000;
pub(super) const LARGEST_DIFF: usize = 50_000;

/// What an agent has to know to write the message of a commit.
pub struct Outline {
    /// The first lines of the last commits, to write like them.
    pub earlier: String,
    pub summary: String,
    pub patch: String,
}

/// Commits these files as they are now, or only some parts of them, and nothing else. What the user staged of
/// other files stays staged. Returns the name of the commit.
pub fn commit(root: &Path, branch: &str, paths: &[String], parts: &[Part], message: &str) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("Write a message for the commit.".to_owned());
    }
    if paths.is_empty() {
        return Err("Choose the files to commit.".to_owned());
    }
    for path in paths {
        files::join(root, path)?;
    }
    // First, because no branch is open during a rebase.
    expect_finished(root)?;
    expect_branch(root, branch)?;
    let message = format!("--message={}", message.trim());
    if parts.is_empty() { commit_only(root, paths, &message)? } else { commit_parts(root, paths, parts, &message)? }
    Ok(first_line(&git::run(root, None, &["rev-parse", "HEAD"], b"")?))
}

/// Git makes an index of its own for this, so a hook that fails changes nothing.
fn commit_only(root: &Path, paths: &[String], message: &str) -> Result<(), String> {
    // Git only takes files that it knows.
    let known = tracked(root)?;
    let new: Vec<_> =
        paths.iter().filter(|path| !known.contains(*path) && root.join(path).symlink_metadata().is_ok()).cloned().collect();
    if !new.is_empty() {
        run(root, None, &["add", "--intent-to-add", "--pathspec-from-file=-", "--pathspec-file-nul"], &lines(&new))?;
    }
    let args = ["commit", "--only", "--pathspec-from-file=-", "--pathspec-file-nul", message];
    run_stoppable(root, Some(COMMIT_TIME), &args, &lines(paths)).map(drop).map_err(|error| {
        match run(root, None, &["update-index", "--force-remove", "-z", "--stdin"], &lines(&new)) {
            Ok(_) => error,
            Err(left) => format!("{error}\nThe new files stay staged. {left}"),
        }
    })
}

/// Like `git commit --only`, which knows no parts: with an index of its own, that the hooks see too.
fn commit_parts(root: &Path, paths: &[String], parts: &[Part], message: &str) -> Result<(), String> {
    let index = parts::index_of(root, paths, parts)?;
    let mut command = command(root);
    command.env("GIT_INDEX_FILE", &index.0).args(["commit", message]);
    program::run_stoppable("Git", &mut command, Some(COMMIT_TIME), b"")?;
    unstage(root, paths).map_err(|error| format!("The commit is made, but Git still has the old state of its files staged. {error}"))
}

/// The index has these files as in the last commit again. The files stay as they are.
pub(super) fn unstage(root: &Path, paths: &[String]) -> Result<(), String> {
    git::run(root, None, &["reset", "--quiet", "--pathspec-from-file=-", "--pathspec-file-nul"], &lines(paths)).map(drop)
}

/// Takes the last commit back. Its changes stay in the files.
pub fn undo_commit(root: &Path, commit: &str) -> Result<(), String> {
    git::check_tree(commit)?;
    let parents = first_line(&git::run(root, None, &["rev-list", "--parents", "--max-count=1", "HEAD"], b"")?);
    let [last, parent] = parents.split(' ').collect::<Vec<_>>()[..] else {
        return Err("This commit has not exactly one before it, so it cannot be taken back here.".to_owned());
    };
    if last != commit {
        return Err("There is a newer commit, so this one stays.".to_owned());
    }
    if !git::run(root, None, &["branch", "--remotes", "--contains", commit], b"")?.is_empty() {
        return Err("This commit is already pushed, so it stays.".to_owned());
    }
    run(root, None, &["reset", "--soft", parent], b"").map(drop)
}

/// Makes files as in the last commit. New ones go to the Trash. Returns a snapshot
/// from just before, to take it back.
pub fn discard(root: &Path, paths: &[String]) -> Result<String, String> {
    for path in paths {
        files::join(root, path)?;
    }
    expect_finished(root)?;
    let chosen: HashSet<_> = paths.iter().collect();
    let changes = git::changes(root)?.ok_or(NO_GIT)?;
    let before = git::snapshot_with(root, &chosen)?.ok_or(NO_GIT)?;
    let (new, old): (Vec<_>, Vec<_>) =
        changes.into_iter().filter(|change| chosen.contains(&change.path)).partition(|change| change.kind == Kind::Added);
    let (new, old) = (paths_of(new), paths_of(old));
    for path in &new {
        if root.join(path).symlink_metadata().is_ok() {
            files::move_to_trash(root, path)?;
        }
    }
    // They can be staged, and would then stay as removed ones.
    run(root, None, &["update-index", "--force-remove", "-z", "--stdin"], &lines(&new))?;
    if !old.is_empty() {
        let args = ["restore", "--source=HEAD", "--staged", "--worktree", "--pathspec-from-file=-", "--pathspec-file-nul"];
        run(root, None, &args, &lines(&old))?;
    }
    Ok(before)
}

fn paths_of(changes: Vec<git::Change>) -> Vec<String> {
    changes.into_iter().map(|change| change.path).collect()
}

/// These files, for an agent that writes the message.
pub fn outline(root: &Path, paths: &[String], parts: &[Part]) -> Result<Outline, String> {
    for path in paths {
        files::join(root, path)?;
    }
    let mut chosen = Vec::new();
    for part in parts {
        chosen.extend(part.chosen(root, false)?);
    }
    let paths: Vec<_> = paths.iter().filter(|path| !parts.iter().any(|part| part.path == **path)).collect();
    let known = tracked(root)?;
    let new: Vec<_> = paths.iter().copied().filter(|path| !known.contains(*path)).cloned().collect();
    let index = Index::copy(root)?;
    index.announce(root, &new.into_iter().filter(|path| root.join(path).is_file()).collect::<Vec<_>>())?;
    let base = git::last_commit(root)?;
    let diff = |more: &[&str]| -> Result<String, String> {
        // Without a path, it would be all of them.
        if paths.is_empty() {
            return Ok(String::new());
        }
        let args = git::with_diff(&[more, &[&base, "--"], &paths.iter().map(|path| path.as_str()).collect::<Vec<_>>()].concat());
        Ok(String::from_utf8_lossy(&git::run(root, Some(&index), &args, b"")?).into_owned())
    };
    // Fails before the first commit.
    let earlier = git::run(root, None, &["log", "--max-count=20", "--no-merges", "--format=%s"], b"").unwrap_or_default();
    Ok(Outline {
        earlier: String::from_utf8_lossy(&earlier).into_owned(),
        summary: cut(diff(&["--stat"])?, LARGEST_SUMMARY),
        patch: cut(String::from_utf8_lossy(&chosen).into_owned() + &diff(&["--minimal"])?, LARGEST_DIFF),
    })
}

pub(super) fn cut(mut text: String, most: usize) -> String {
    if text.len() > most {
        let end = (0..=most).rev().find(|end| text.is_char_boundary(*end)).unwrap_or(0);
        text.truncate(end);
        text.push_str("\n[The rest is left out.]");
    }
    text
}

/// The user looked at this one. Another chat or a terminal can have opened another since.
pub fn expect_branch(root: &Path, branch: &str) -> Result<(), String> {
    match git::head(root)?.ok_or(NO_GIT)?.branch {
        Some(open) if open == branch => Ok(()),
        Some(open) => Err(format!("The branch is now “{open}”, not “{branch}”. Look at it again.")),
        None => Err("No branch is open. Make one first, so that nothing gets lost.".to_owned()),
    }
}

fn tracked(root: &Path) -> Result<HashSet<String>, String> {
    Ok(words(&git::run(root, None, &["ls-files", "-z"], b"")?).collect())
}

/// The Git of the user, as in their terminal, but nobody can answer it.
pub(super) fn run(root: &Path, patience: Option<Duration>, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    program::run("Git", command(root).args(args), patience, input)
}

/// Like `run`, but the user can end it.
pub(super) fn run_stoppable(root: &Path, patience: Option<Duration>, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    program::run_stoppable("Git", command(root).args(args), patience, input)
}

pub(super) fn command(root: &Path) -> Command {
    let program = environment::find("git").unwrap_or_else(|| "git".into());
    let mut command = plain_command(&program, root);
    command.arg("--literal-pathspecs");
    command
}

/// Also for a program that starts Git by itself.
pub(super) fn plain_command(program: &Path, root: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(environment::plain(root))
        .env_clear()
        .envs(environment::variables())
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("NO_COLOR", "1");
    command
}

#[tauri::command]
pub async fn git_commit(
    projects: State<'_, Projects>,
    project: String,
    branch: String,
    paths: Vec<String>,
    parts: Vec<Part>,
    message: String,
) -> Result<String, String> {
    let key = project.clone();
    with_root(projects, project, move |root| {
        program::stoppable(&key, || commit(root, &branch, &paths, &parts, &message))
    })
    .await
}

/// Ends the commit, push, pull or publishing that goes on. `key` is the path of its project, or with `#` and a
/// number a pull request that gets its worktree.
#[tauri::command]
pub fn git_stop(key: String) {
    program::stop(&key);
}

/// Begins a repository in a folder that is in none.
#[tauri::command]
pub async fn git_init(projects: State<'_, Projects>, project: String) -> Result<(), String> {
    with_root(projects, project, |root| match git::has_git(root) {
        true => Err("This folder is already in Git.".to_owned()),
        false => run(root, None, &["init"], b"").map(drop),
    })
    .await
}

#[tauri::command]
pub async fn git_undo_commit(projects: State<'_, Projects>, project: String, commit: String) -> Result<(), String> {
    with_root(projects, project, move |root| undo_commit(root, &commit)).await
}

#[tauri::command]
pub async fn git_discard(projects: State<'_, Projects>, project: String, paths: Vec<String>) -> Result<String, String> {
    with_root(projects, project, move |root| discard(root, &paths)).await
}

#[cfg(all(test, unix))]
pub(super) mod tests {
    use std::os::unix::fs::PermissionsExt;

    use std::fs;

    use super::{super::git::tests::Repo, *};

    pub fn ready(name: &str) -> Repo {
        let repo = Repo::new(name);
        repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        repo.git(&["config", "user.name", "t"]);
        repo.git(&["config", "user.email", "t@t"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.commit();
        repo
    }

    fn paths(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    pub fn hook(repo: &Repo, name: &str, script: &str) {
        let path = repo.0.join(".git/hooks").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, script).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn commits_only_the_chosen_files() {
        let repo = ready("commit");
        let root = repo.root();
        repo.write("app/a.txt", "chosen\n");
        repo.write("app/:(top) ü.txt", "new\n");
        repo.write("app/other.txt", "not chosen\n");
        repo.write("outside.txt", "staged by the user\n");
        repo.git(&["add", "outside.txt"]);
        fs::remove_file(root.join("src/b.txt")).unwrap();
        let chosen = paths(&["a.txt", ":(top) ü.txt", "src/b.txt"]);
        assert!(commit(&root, "other", &chosen, &[], "x").unwrap_err().contains("now “main”"));
        assert!(commit(&root, "main", &paths(&["../outside.txt"]), &[], "x").is_err());
        let name = commit(&root, "main", &chosen, &[], "Add it\n\n# why\n").unwrap();
        assert_eq!(repo.git(&["log", "-1", "--format=%B"]).trim(), "Add it\n\n# why");
        assert_eq!(repo.git(&["status", "--porcelain"]), "M  outside.txt\n?? app/other.txt\n");

        undo_commit(&root, &name).unwrap();
        assert!(undo_commit(&root, &name).is_err());
        assert_eq!(repo.read("app/a.txt").unwrap(), "chosen\n");
        assert_eq!(git::changes(&root).unwrap().unwrap().len(), 4);
    }

    #[test]
    fn a_hook_that_fails_leaves_the_index_as_it_was() {
        let repo = ready("hook");
        let root = repo.root();
        repo.write("app/a.txt", "staged\n");
        repo.git(&["add", "app/a.txt"]);
        repo.write("app/a.txt", "staged, then more\n");
        repo.write("app/new.txt", "new\n");
        let before = repo.git(&["status", "--porcelain"]);
        hook(&repo, "pre-commit", "#!/bin/sh\necho 'the linter found something'\nexit 1\n");
        let error = commit(&root, "main", &paths(&["a.txt", "new.txt"]), &[], "x").unwrap_err();
        assert!(error.contains("the linter found something"), "{error}");
        assert_eq!(repo.git(&["status", "--porcelain"]), before);
    }

    #[test]
    fn discards_and_takes_it_back() {
        let repo = ready("discard");
        let root = repo.root();
        repo.write("app/a.txt", "work\n");
        repo.git(&["add", "app/a.txt"]);
        repo.write("app/other.txt", "stays\n");
        fs::remove_file(root.join("src/b.txt")).unwrap();
        let before = discard(&root, &paths(&["a.txt", "src/b.txt"])).unwrap();
        assert_eq!(repo.git(&["status", "--porcelain"]), "?? app/other.txt\n");
        let back = serde_json::from_value(serde_json::json!([{ "path": "a.txt", "tree": before }])).unwrap();
        git::put_back(&root, back).unwrap();
        assert_eq!(repo.read("app/a.txt").unwrap(), "work\n");

        // One that is too large for the other snapshots is not lost either.
        repo.write("app/a.txt", &"work\n".repeat(3 << 20));
        let before = discard(&root, &paths(&["a.txt"])).unwrap();
        assert_ne!(repo.read("app/a.txt").unwrap().len(), 15 << 20);
        let back = serde_json::from_value(serde_json::json!([{ "path": "a.txt", "tree": before }])).unwrap();
        git::put_back(&root, back).unwrap();
        assert_eq!(repo.read("app/a.txt").unwrap().len(), 15 << 20);
    }

    #[test]
    fn an_outline_has_new_files_and_no_others() {
        let repo = ready("outline");
        repo.write("app/new.txt", "brand new\n");
        repo.write("app/a.txt", "secret\n");
        let found = outline(&repo.root(), &paths(&["new.txt"]), &[]).unwrap();
        assert!(found.patch.contains("+brand new") && !found.patch.contains("secret"));
        assert!(found.summary.contains("new.txt"));
        assert_eq!(found.earlier, "x\n");
        assert_eq!(cut("aü".repeat(3), 2), "a\n[The rest is left out.]");
    }
}
