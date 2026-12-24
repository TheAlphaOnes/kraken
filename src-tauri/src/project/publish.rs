//! What writes to the history of the user, always because they asked: commits,
//! and files that go back to the last commit. Unlike in `git.rs`, the hooks of the
//! repository run, in the user's own environment.

use std::{collections::HashSet, fs, path::Path, process::Command, time::Duration};

use serde::Serialize;
use tauri::State;

use super::{
    Projects, files,
    git::{self, Index, Kind, NO_GIT, first_line, lines, words},
    program, with_root,
};
use crate::agents::environment;

/// A hook can run all tests of the project.
const COMMIT_TIME: Duration = Duration::from_secs(600);
/// What an agent reads to write a message. In bytes.
pub(super) const LARGEST_SUMMARY: usize = 8_000;
pub(super) const LARGEST_DIFF: usize = 50_000;

/// What the user began and did not finish, often because of conflicts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Unfinished {
    Merge,
    CherryPick,
    Revert,
    Rebase,
}

impl Unfinished {
    fn name(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Rebase => "rebase",
        }
    }
}

/// What an agent has to know to write the message of a commit.
pub struct Outline {
    /// The first lines of the last commits, to write like them.
    pub earlier: String,
    pub summary: String,
    pub patch: String,
}

/// Commits these files as they are now, and nothing else. What the user staged of
/// other files stays staged. Returns the name of the commit.
pub fn commit(root: &Path, branch: &str, paths: &[String], message: &str) -> Result<String, String> {
    if message.trim().is_empty() {
        return Err("Write a message for the commit.".to_owned());
    }
    if paths.is_empty() {
        return Err("Choose the files to commit.".to_owned());
    }
    for path in paths {
        files::join(root, path)?;
    }
    expect_branch(root, branch)?;
    let message = format!("--message={}", message.trim());
    match unfinished(root)? {
        Some(what) => finish(root, what, paths, &message)?,
        None => commit_only(root, paths, &message)?,
    }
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
    run(root, Some(COMMIT_TIME), &args, &lines(paths)).map(drop).map_err(|error| {
        match run(root, None, &["update-index", "--force-remove", "-z", "--stdin"], &lines(&new)) {
            Ok(_) => error,
            Err(left) => format!("{error}\nThe new files stay staged. {left}"),
        }
    })
}

/// A merge is one commit with everything in it. Git refuses to take a part.
fn finish(root: &Path, what: Unfinished, paths: &[String], message: &str) -> Result<(), String> {
    let all = git::changes(root)?.ok_or(NO_GIT)?;
    let chosen: HashSet<_> = paths.iter().collect();
    if all.iter().any(|change| !chosen.contains(&change.path)) {
        return Err(format!("A {} is not finished. Choose all files to finish it.", what.name()));
    }
    let marked = conflicts(root)?.into_iter().find(|path| {
        fs::read(root.join(path)).is_ok_and(|text| text.split(|byte| *byte == b'\n').any(|line| line.starts_with(b"<<<<<<< ")))
    });
    if let Some(path) = marked {
        return Err(format!("“{path}” still has the marks of a conflict. Decide which lines stay."));
    }
    let known = tracked(root)?;
    let there: Vec<_> =
        paths.iter().filter(|path| known.contains(*path) || root.join(path).symlink_metadata().is_ok()).cloned().collect();
    let before = Index::copy(root)?;
    let done = run(root, None, &["add", "--all", "--pathspec-from-file=-", "--pathspec-file-nul"], &lines(&there))
        .and_then(|_| run(root, Some(COMMIT_TIME), &["commit", message], b""));
    done.map(drop).map_err(|error| {
        let own = first_line(&git::run(root, None, &["rev-parse", "--git-path", "index"], b"").unwrap_or_default());
        match fs::copy(&before.0, root.join(own)) {
            Ok(_) => error,
            Err(left) => format!("{error}\nThe files stay staged: {left}"),
        }
    })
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
    if let Some(what) = unfinished(root)? {
        return Err(format!("A {} is not finished. Finish it first.", what.name()));
    }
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
pub fn outline(root: &Path, paths: &[String]) -> Result<Outline, String> {
    for path in paths {
        files::join(root, path)?;
    }
    let known = tracked(root)?;
    let new: Vec<_> = paths.iter().filter(|path| !known.contains(*path)).cloned().collect();
    let index = Index::copy(root)?;
    index.announce(root, &new.into_iter().filter(|path| root.join(path).is_file()).collect::<Vec<_>>())?;
    let base = git::last_commit(root)?;
    let diff = |more: &[&str]| -> Result<String, String> {
        let args = git::with_diff(&[more, &[&base, "--"], &paths.iter().map(String::as_str).collect::<Vec<_>>()].concat());
        Ok(String::from_utf8_lossy(&git::run(root, Some(&index), &args, b"")?).into_owned())
    };
    // Fails before the first commit.
    let earlier = git::run(root, None, &["log", "--max-count=20", "--no-merges", "--format=%s"], b"").unwrap_or_default();
    Ok(Outline {
        earlier: String::from_utf8_lossy(&earlier).into_owned(),
        summary: cut(diff(&["--stat"])?, LARGEST_SUMMARY),
        patch: cut(diff(&["--minimal"])?, LARGEST_DIFF),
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

pub fn unfinished(root: &Path) -> Result<Option<Unfinished>, String> {
    let marks = [
        ("rebase-merge", Unfinished::Rebase),
        ("rebase-apply", Unfinished::Rebase),
        ("MERGE_HEAD", Unfinished::Merge),
        ("CHERRY_PICK_HEAD", Unfinished::CherryPick),
        ("REVERT_HEAD", Unfinished::Revert),
    ];
    let args: Vec<_> = ["rev-parse"].into_iter().chain(marks.iter().flat_map(|(mark, _)| ["--git-path", *mark])).collect();
    let output = git::run(root, None, &args, b"")?;
    let output = String::from_utf8_lossy(&output);
    Ok(output.lines().zip(marks).find(|(path, _)| root.join(path).exists()).map(|(_, (_, what))| what))
}

/// The files that Git could not merge by itself.
pub fn conflicts(root: &Path) -> Result<Vec<String>, String> {
    let output = git::run(root, None, &["diff", "--name-only", "--diff-filter=U", "--relative", "-z"], b"")?;
    Ok(words(&output).collect())
}

fn tracked(root: &Path) -> Result<HashSet<String>, String> {
    Ok(words(&git::run(root, None, &["ls-files", "-z"], b"")?).collect())
}

/// The Git of the user, as in their terminal, but nobody can answer it.
pub(super) fn run(root: &Path, patience: Option<Duration>, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    program::run("Git", command(root).args(args), patience, input)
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
        .current_dir(root)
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
    message: String,
) -> Result<String, String> {
    with_root(projects, project, move |root| commit(root, &branch, &paths, &message)).await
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

    fn hook(repo: &Repo, name: &str, script: &str) {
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
        assert!(commit(&root, "other", &chosen, "x").unwrap_err().contains("now “main”"));
        assert!(commit(&root, "main", &paths(&["../outside.txt"]), "x").is_err());
        let name = commit(&root, "main", &chosen, "Add it\n\n# why\n").unwrap();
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
        let error = commit(&root, "main", &paths(&["a.txt", "new.txt"]), "x").unwrap_err();
        assert!(error.contains("the linter found something"), "{error}");
        assert_eq!(repo.git(&["status", "--porcelain"]), before);
    }

    #[test]
    fn finishes_a_merge_as_a_whole() {
        let repo = ready("merge");
        let root = repo.root();
        repo.git(&["switch", "-qc", "side"]);
        repo.write("app/a.txt", "side\n");
        repo.write("app/side.txt", "side\n");
        repo.commit();
        repo.git(&["switch", "-q", "main"]);
        repo.write("app/a.txt", "main\n");
        repo.commit();
        let merge = Command::new("git").current_dir(&repo.0).args(["merge", "side"]).output().unwrap();
        assert!(!merge.status.success());
        assert_eq!(unfinished(&root).unwrap(), Some(Unfinished::Merge));
        assert_eq!(conflicts(&root).unwrap(), ["a.txt"]);
        let all = paths(&["a.txt", "side.txt"]);
        assert!(commit(&root, "main", &all[..1], "x").unwrap_err().contains("Choose all files"));
        assert!(commit(&root, "main", &all, "x").unwrap_err().contains("marks of a conflict"));
        assert!(discard(&root, &all).is_err());
        repo.write("app/a.txt", "both\n");
        hook(&repo, "pre-commit", "#!/bin/sh\nexit 1\n");
        assert!(commit(&root, "main", &all, "x").is_err());
        assert_eq!(conflicts(&root).unwrap(), ["a.txt"], "the index is as before");
        fs::remove_file(repo.0.join(".git/hooks/pre-commit")).unwrap();
        commit(&root, "main", &all, "Merge side").unwrap();
        assert_eq!(repo.git(&["log", "-1", "--format=%P"]).split(' ').count(), 2);
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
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
        let found = outline(&repo.root(), &paths(&["new.txt"])).unwrap();
        assert!(found.patch.contains("+brand new") && !found.patch.contains("secret"));
        assert!(found.summary.contains("new.txt"));
        assert_eq!(found.earlier, "x\n");
        assert_eq!(cut("aü".repeat(3), 2), "a\n[The rest is left out.]");
    }
}
