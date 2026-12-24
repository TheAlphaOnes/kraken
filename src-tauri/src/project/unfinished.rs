//! What the user, or their agent, began in Git and did not finish: a merge, a rebase,
//! a cherry-pick or a revert that stopped, often because of conflicts.

use std::{fs, path::Path};

use serde::Serialize;
use tauri::State;

use super::{
    Projects,
    git::{self, Index, first_line, lines, words},
    publish::{COMMIT_TIME, run},
    with_root,
};

/// Nobody resolves a larger file by hand.
const LARGEST_FILE: u64 = 10 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Unfinished {
    Merge,
    CherryPick,
    Revert,
    Rebase,
}

impl Unfinished {
    /// Also the command of Git.
    fn name(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Rebase => "rebase",
        }
    }
}

/// A file that Git could not merge by itself.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    path: String,
    /// The marks of Git are still in it. One that is not text, or that one side removed, never has them.
    has_marks: bool,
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

/// For what cannot be done in the middle of one.
pub fn expect_finished(root: &Path) -> Result<(), String> {
    match unfinished(root)? {
        Some(what) => Err(format!("A {} is not finished. Finish or cancel it first.", what.name())),
        None => Ok(()),
    }
}

pub fn conflicts(root: &Path) -> Result<Vec<Conflict>, String> {
    let output = git::run(root, None, &["diff", "--name-only", "--diff-filter=U", "--relative", "-z"], b"")?;
    Ok(words(&output).map(|path| Conflict { has_marks: has_marks(&root.join(&path)), path }).collect())
}

fn has_marks(file: &Path) -> bool {
    if !file.symlink_metadata().is_ok_and(|details| details.is_file() && details.len() <= LARGEST_FILE) {
        return false;
    }
    let Ok(text) = fs::read(file) else { return false };
    let mut lines = text.split(|byte| *byte == b'\n');
    // In this order, because a line of `=` alone is a heading in some files.
    lines.any(|line| line.starts_with(b"<<<<<<< "))
        && lines.any(|line| line.trim_ascii_end() == b"=======")
        && lines.any(|line| line.starts_with(b">>>>>>> "))
}

/// Takes the files as they are now and goes on. False when it stopped again, at the next commit.
pub fn finish(root: &Path) -> Result<bool, String> {
    let what = unfinished(root)?.ok_or("Nothing is left to finish.")?;
    // A conflict can be outside of the folder of the project.
    let top = git::top(root)?;
    // An agent can have staged a file that still has them.
    let changed: Vec<_> = words(&git::run(&top, None, &["diff", "--name-only", "-z", "HEAD"], b"")?).collect();
    if let Some(path) = changed.iter().find(|path| has_marks(&top.join(path))) {
        return Err(format!("“{path}” still has the marks of a conflict. Decide which lines stay."));
    }
    let head = || git::last_commit(&top);
    let (before, start) = (Index::copy(&top)?, head()?);
    if what == Unfinished::Rebase {
        // It begins with clean files, so every change belongs to it.
        run(&top, None, &["add", "--update"], b"")?;
    } else {
        let paths: Vec<_> = conflicts(&top)?.into_iter().map(|conflict| conflict.path).collect();
        run(&top, None, &["add", "--all", "--pathspec-from-file=-", "--pathspec-file-nul"], &lines(&paths))?;
    }
    let is_empty = git::run(&top, None, &["diff", "--cached", "--quiet", "HEAD"], b"").is_ok();
    // Git would ask what to do with a commit that changes nothing.
    let step = if is_empty && matches!(what, Unfinished::CherryPick | Unfinished::Revert) { "--skip" } else { "--continue" };
    match run(&top, Some(COMMIT_TIME), &[what.name(), step], b"") {
        Ok(_) => Ok(unfinished(root)?.is_none()),
        // All were staged, so these are new.
        Err(_) if !conflicts(&top)?.is_empty() => Ok(false),
        Err(error) if head()? != start => Err(error),
        // Such as a hook that found something.
        Err(error) => {
            let own = first_line(&git::run(&top, None, &["rev-parse", "--git-path", "index"], b"")?);
            match fs::copy(&before.0, top.join(own)) {
                Ok(_) => Err(error),
                Err(left) => Err(format!("{error}\nThe files stay staged: {left}")),
            }
        }
    }
}

/// Goes back to how it was before.
pub fn cancel(root: &Path) -> Result<(), String> {
    let what = unfinished(root)?.ok_or("Nothing is left to cancel.")?;
    run(root, None, &[what.name(), "--abort"], b"").map(drop)
}

#[tauri::command]
pub async fn git_finish(projects: State<'_, Projects>, project: String) -> Result<bool, String> {
    with_root(projects, project, finish).await
}

#[tauri::command]
pub async fn git_cancel(projects: State<'_, Projects>, project: String) -> Result<(), String> {
    with_root(projects, project, cancel).await
}

#[cfg(all(test, unix))]
mod tests {
    use std::process::Command;

    use super::{
        super::{
            git::tests::Repo,
            publish::{commit, discard, tests::{hook, ready}},
        },
        *,
    };

    /// Both branches change the same line, `side` in two commits.
    fn apart(name: &str) -> Repo {
        let repo = ready(name);
        repo.git(&["switch", "-qc", "side"]);
        for text in ["side\n", "side 2\n"] {
            repo.write("app/a.txt", text);
            repo.write("app/side.txt", text);
            repo.commit();
        }
        repo.git(&["switch", "-q", "main"]);
        repo.write("app/a.txt", "main\n");
        repo.commit();
        repo
    }

    fn stops(repo: &Repo, args: &[&str]) {
        let own = ["-c", "user.name=t", "-c", "user.email=t@t"];
        assert!(!Command::new("git").current_dir(&repo.0).args(own).args(args).output().unwrap().status.success());
    }

    fn found(root: &Path) -> (Option<Unfinished>, Vec<(String, bool)>) {
        let conflicts = conflicts(root).unwrap().into_iter().map(|conflict| (conflict.path, conflict.has_marks));
        (unfinished(root).unwrap(), conflicts.collect())
    }

    #[test]
    fn finishes_a_merge() {
        let repo = apart("merge");
        let root = repo.root();
        stops(&repo, &["merge", "side"]);
        assert_eq!(found(&root), (Some(Unfinished::Merge), vec![("a.txt".into(), true)]));
        let listed = git::changes(&root).unwrap().unwrap();
        assert_eq!(listed.len(), 2, "each file once: {listed:?}");
        let all = ["a.txt".to_owned(), "side.txt".to_owned()];
        assert!(commit(&root, "main", &all, &[], "x").unwrap_err().contains("A merge is not finished"));
        assert!(discard(&root, &all).is_err());
        assert!(finish(&root).unwrap_err().contains("marks of a conflict"));
        repo.git(&["add", "app/a.txt"]);
        assert!(finish(&root).unwrap_err().contains("marks of a conflict"), "also when it is staged");
        repo.git(&["checkout", "-q", "--merge", "app/a.txt"]);

        repo.write("app/a.txt", "both\n");
        assert_eq!(found(&root).1, [("a.txt".into(), false)]);
        repo.write("app/new.txt", "not a part of it\n");
        hook(&repo, "pre-commit", "#!/bin/sh\necho 'the linter found something'\nexit 1\n");
        assert!(finish(&root).unwrap_err().contains("the linter"));
        assert_eq!(found(&root).1, [("a.txt".into(), false)], "the index is as before");
        fs::remove_file(repo.0.join(".git/hooks/pre-commit")).unwrap();
        assert!(finish(&root).unwrap());
        assert_eq!(repo.git(&["log", "-1", "--format=%P %B"]).trim().split(' ').count(), 5, "two parents, “Merge branch 'side'”");
        assert_eq!(repo.git(&["status", "--porcelain"]), "?? app/new.txt\n");
        assert!(finish(&root).is_err());
    }

    #[test]
    fn goes_through_a_rebase_with_two_stops() {
        let repo = apart("rebase");
        let root = repo.root();
        repo.git(&["switch", "-q", "side"]);
        stops(&repo, &["rebase", "main"]);
        assert_eq!(found(&root).0, Some(Unfinished::Rebase));
        assert!(commit(&root, "side", &["a.txt".to_owned()], &[], "x").unwrap_err().contains("A rebase is not finished"));
        repo.write("app/a.txt", "main and side\n");
        assert!(!finish(&root).unwrap(), "the second commit has a conflict too");
        assert_eq!(found(&root).1, [("a.txt".into(), true)]);
        repo.write("app/a.txt", "main and side 2\n");
        assert!(finish(&root).unwrap());
        assert_eq!(git::head(&root).unwrap().unwrap().branch.as_deref(), Some("side"));
        assert_eq!(repo.git(&["rev-list", "--count", "main..side"]).trim(), "2");
    }

    #[test]
    fn cancels_and_skips_what_is_empty() {
        let repo = apart("cancel");
        let root = repo.root();
        let before = repo.git(&["rev-parse", "HEAD"]);
        stops(&repo, &["cherry-pick", "side"]);
        assert_eq!(found(&root).0, Some(Unfinished::CherryPick));
        cancel(&root).unwrap();
        assert_eq!(found(&root), (None, vec![]));
        assert_eq!(repo.read("app/a.txt").unwrap(), "main\n");
        assert!(cancel(&root).is_err());

        stops(&repo, &["cherry-pick", "side"]);
        repo.write("app/a.txt", "main\n");
        repo.git(&["rm", "-qf", "app/side.txt"]);
        assert!(finish(&root).unwrap());
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), before, "nothing was left to commit");
    }
}
