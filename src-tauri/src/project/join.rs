//! The branch here and the one on the server both have new commits. A merge or a rebase
//! brings them together here. Neither needs to overwrite anything on the server after that.

use std::{collections::HashSet, path::Path};

use serde::{Deserialize, Serialize};
use tauri::State;

use super::{
    Projects,
    git::{self, first_line, words},
    program,
    publish::{self, COMMIT_TIME, expect_branch, run},
    remote::{NO_REMOTE, place_of},
    unfinished::{expect_finished, unfinished},
    with_root,
};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Way {
    Merge,
    Rebase,
}

/// The branch on the server, as this computer knows it.
fn there(root: &Path, branch: &str) -> Result<(String, String, String), String> {
    let place = place_of(root, branch)?.ok_or(NO_REMOTE)?;
    let known = place.known.ok_or_else(|| format!("The branch “{branch}” is not on the server yet."))?;
    Ok((place.remote, place.target, known))
}

/// Why the commits of the user must not be made again. `None` when they can.
pub fn rebase_problem(root: &Path, branch: &str) -> Result<Option<&'static str>, String> {
    let (.., known) = there(root, branch)?;
    let count = |more: &[&str]| -> Result<String, String> {
        Ok(first_line(&git::run(root, None, &[&["rev-list", "--count", "HEAD"], more].concat(), b"")?))
    };
    let not_there = format!("^{known}");
    if count(&[&not_there])? != count(&["--not", "--remotes"])? {
        return Ok(Some("Some of your commits are also in another branch on the server. A rebase would make them twice, and that branch would need a forced push."));
    }
    if count(&["--merges", &not_there])? != "0" {
        return Ok(Some("One of your commits is a merge, which a rebase would take apart."));
    }
    Ok(None)
}

/// False when it stopped at a conflict.
pub fn join(root: &Path, branch: &str, way: Way) -> Result<bool, String> {
    expect_finished(root)?;
    expect_branch(root, branch)?;
    let (remote, target, known) = there(root, branch)?;
    // Without a limit, like a pull.
    publish::run_stoppable(root, None, &["fetch", "--", &remote], b"")?;
    let top = git::top(root)?;
    let done = match way {
        Way::Merge => {
            expect_room(&top, &known)?;
            let message = format!("Merge branch '{target}' of {remote}");
            // The settings of the user can forbid a merge commit, which this one needs.
            run(&top, Some(COMMIT_TIME), &["merge", "--no-ff", "--no-autostash", "-m", &message, &known], b"")
        }
        Way::Rebase => {
            if let Some(problem) = rebase_problem(root, branch)? {
                return Err(problem.to_owned());
            }
            if git::run(&top, None, &["diff", "--quiet", "--ignore-submodules", "HEAD"], b"").is_err() {
                return Err("Commit or discard your changes first. A rebase makes your commits again, which needs clean files.".to_owned());
            }
            // Only these commits, and no other branch that stands on them.
            let own = ["-c", "rebase.updateRefs=false", "-c", "rebase.autoSquash=false", "-c", "rebase.autoStash=false"];
            run(&top, Some(COMMIT_TIME), &[&own[..], &["rebase", &known]].concat(), b"")
        }
    };
    match done {
        Ok(_) => Ok(true),
        Err(_) if unfinished(root)?.is_some() => Ok(false),
        Err(error) => Err(error),
    }
}

/// Git would refuse too, but in words that say little.
fn expect_room(top: &Path, known: &str) -> Result<(), String> {
    if git::run(top, None, &["diff", "--cached", "--quiet", "HEAD"], b"").is_err() {
        return Err("Some changes are staged for the next commit. Commit them first.".to_owned());
    }
    let new: HashSet<_> = words(&git::run(top, None, &["diff", "--name-only", "-z", &format!("HEAD...{known}")], b"")?).collect();
    let own = git::changes(top)?.unwrap_or_default();
    match own.into_iter().find(|change| new.contains(&change.path)) {
        Some(change) => Err(format!("You changed “{}”, and so did the new commits of the server. Commit or discard your change first.", change.path)),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn git_rebase_problem(projects: State<'_, Projects>, project: String, branch: String) -> Result<Option<&'static str>, String> {
    with_root(projects, project, move |root| rebase_problem(root, &branch)).await
}

#[tauri::command]
pub async fn git_join(projects: State<'_, Projects>, project: String, branch: String, way: Way) -> Result<bool, String> {
    let key = project.clone();
    with_root(projects, project, move |root| program::stoppable(&key, || join(root, &branch, way))).await
}

#[cfg(all(test, unix))]
mod tests {
    use super::{super::remote::{push, tests::Pair}, *};

    fn parents(pair: &Pair) -> usize {
        pair.repo.git(&["log", "-1", "--format=%P"]).trim().split(' ').count()
    }

    #[test]
    fn brings_both_sides_together_without_force() {
        for (way, count) in [(Way::Merge, 2), (Way::Rebase, 1)] {
            let pair = Pair::new(&format!("join-{count}"));
            let root = pair.repo.root();
            pair.commit_there("main");
            pair.commit_here("mine\n");
            assert!(push(&root, "main").is_err());
            pair.repo.write("app/new.txt", "not in the way\n");
            assert!(join(&root, "main", way).unwrap());
            assert_eq!(parents(&pair), count);
            push(&root, "main").unwrap();
            assert_eq!(pair.repo.read("app/new.txt").unwrap(), "not in the way\n");
        }
    }

    #[test]
    fn stops_at_a_conflict_and_refuses_what_is_in_the_way() {
        let pair = Pair::new("join-stop");
        let root = pair.repo.root();
        pair.commit_here("theirs\n");
        push(&root, "main").unwrap();
        pair.repo.git(&["reset", "-q", "--hard", "HEAD~1"]);
        pair.repo.write("app/mine.txt", "mine\n");
        pair.repo.commit();
        pair.repo.write("app/a.txt", "not committed\n");
        assert!(join(&root, "main", Way::Merge).unwrap_err().contains("You changed “app/a.txt”"));
        assert!(join(&root, "main", Way::Rebase).unwrap_err().contains("Commit or discard"));
        pair.repo.git(&["add", "app/a.txt"]);
        assert!(join(&root, "main", Way::Merge).unwrap_err().contains("staged"));
        pair.repo.commit();
        for way in [Way::Rebase, Way::Merge] {
            assert!(!join(&root, "main", way).unwrap());
            assert!(join(&root, "main", way).unwrap_err().contains("not finished"));
            super::super::unfinished::cancel(&root).unwrap();
        }
    }

    #[test]
    fn a_rebase_leaves_shared_commits_and_merges_alone() {
        let pair = Pair::new("join-shared");
        let root = pair.repo.root();
        pair.commit_there("main");
        pair.commit_here("mine\n");
        super::super::remote::fetch(&root).unwrap();
        assert_eq!(rebase_problem(&root, "main").unwrap(), None);
        pair.repo.git(&["push", "-q", "origin", "main:other"]);
        assert!(rebase_problem(&root, "main").unwrap().unwrap().contains("another branch"));
        assert!(join(&root, "main", Way::Rebase).is_err());

        pair.repo.git(&["switch", "-qc", "side", "HEAD~1"]);
        pair.repo.write("app/side.txt", "side\n");
        pair.repo.commit();
        pair.repo.git(&["switch", "-q", "main"]);
        pair.repo.git(&["push", "-q", "origin", ":other"]);
        pair.repo.git(&["merge", "-q", "--no-edit", "side"]);
        assert!(rebase_problem(&root, "main").unwrap().unwrap().contains("a merge"));
    }
}
