//! Keeps a worktree here the same as the folder on a machine where the agent of its chat works.
//! So everything else in the app only knows the worktree, also while the machine is offline.
//!
//! Both sides are Git snapshots. The last one that both had is a commit under `Place::mark`, and only what is
//! new since then travels, as one pack. What the user and the agent both changed is merged, and where that
//! cannot be done, the file of the user stays.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        PoisonError,
        atomic::{AtomicU32, Ordering},
    },
};

use serde::Serialize;

use super::git::{self, Earlier, LARGEST_FILE, LONG_PATIENCE, MOST_FILES, NO_GIT, check_tree, compare, first_line, run, run_for};
use crate::machines::{hop, places::{self, Place}};

const SEND: &str = include_str!("../machines/send.sh");
const BRING: &str = include_str!("../machines/bring.sh");
const LEAVE: &str = include_str!("../machines/leave.sh");
/// Each time, the agent changed the same files in between.
const TRIES: usize = 4;
/// What `find` counts in.
const BLOCK: u64 = 512;

/// What did not go as the user expects.
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brought {
    /// The user and the agent changed the same lines. The file of the user is here.
    kept: Vec<String>,
    /// Only on the machine, because they are too large.
    large: Vec<String>,
    /// A branch with the commits of the agent, when both sides have new ones.
    branch: Option<String>,
}

/// The whole worktree that a folder is in.
pub fn top(folder: &Path) -> Result<PathBuf, String> {
    git::top(folder)?.canonicalize().map_err(|error| format!("Could not open the worktree: {error}"))
}

/// Brings here what the agent did on the machine. Nothing before the first `send`.
pub fn bring(place: &Place) -> Result<Brought, String> {
    let turn = places::turn(&place.top);
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    bring_now(place)
}

fn bring_now(place: &Place) -> Result<Brought, String> {
    let top = place.top.as_path();
    let Some(known) = commit(top, &place.mark()) else { return Ok(Brought::default()) };
    let limits = [(LARGEST_FILE / BLOCK).to_string(), MOST_FILES.to_string()];
    let output = hop::run_script(&place.machine, BRING, &[&place.folder(), &known, &limits[0], &limits[1]])?;
    let (told, pack) = split(&output).ok_or("The machine gave an answer that the app does not understand.")?;
    let mut lines = told.lines();
    let (now, head) = lines.next().and_then(|line| line.split_once(' ')).ok_or("The machine did not tell its files.")?;
    check_tree(now)?;
    check_tree(head)?;
    let mut brought = Brought { large: lines.map(str::to_owned).collect(), ..Brought::default() };
    if now == known {
        return Ok(brought);
    }
    run_for(LONG_PATIENCE, top, None, &["unpack-objects", "-q"], pack)?;
    let [before, theirs] = [tree(top, &known)?, tree(top, now)?];
    brought.kept = take(top, &before, &theirs)?;
    let (was, own) = (parent(top, &known)?, open_commit(top)?);
    if head != was && head != own {
        if own == was {
            // The files are here already, so only the branch moves.
            run(top, None, &["reset", "--quiet", "--mixed", head], b"")?;
        } else {
            brought.branch = Some(beside(place));
            run(top, None, &["branch", "--force", &beside(place), head], b"")?;
        }
    }
    run(top, None, &["update-ref", &place.mark(), now], b"")?;
    Ok(brought)
}

/// Changes the files here as they changed from one snapshot to the other. Returns those of the user that stay.
fn take(top: &Path, before: &str, theirs: &str) -> Result<Vec<String>, String> {
    let changed = compare(top, before, theirs)?;
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let ours = git::snapshot(top)?.ok_or(NO_GIT)?;
    let (edited, different) = (compare(top, before, &ours)?, compare(top, &ours, theirs)?);
    let (both, only): (Vec<_>, Vec<_>) =
        changed.into_keys().filter(|path| different.contains_key(path)).partition(|path| edited.contains_key(path));
    let wanted: Vec<_> = only.into_iter().map(|path| Earlier { path, tree: theirs.to_owned() }).collect();
    if !wanted.is_empty() {
        git::put_back(top, wanted)?;
    }
    let mut kept = Vec::new();
    for path in both {
        match merged(top, &path, [&ours, before, theirs])? {
            Some(text) => fs::write(super::files::existing(top, &path)?, text).map_err(|error| format!("Could not write “{path}”: {error}"))?,
            None => kept.push(path),
        }
    }
    kept.sort();
    Ok(kept)
}

/// `None` when the changes meet in the same lines, or when one side removed the file.
fn merged(top: &Path, path: &str, trees: [&str; 3]) -> Result<Option<Vec<u8>>, String> {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!("kraken-merge-{}-{}", std::process::id(), LAST.fetch_add(1, Ordering::Relaxed)));
    if top.join(path).is_symlink() {
        return Ok(None);
    }
    let work = || {
        fs::create_dir(&folder).map_err(|error| format!("Could not make a folder to merge in: {error}"))?;
        for (name, tree) in ["ours", "before", "theirs"].into_iter().zip(trees) {
            let Ok(text) = run(top, None, &["cat-file", "blob", &format!("{tree}:{path}")], b"") else { return Ok(None) };
            fs::write(folder.join(name), text).map_err(|error| format!("Could not merge “{path}”: {error}"))?;
        }
        // Fails with each conflict, and for what is not text.
        Ok(run(&folder, None, &["merge-file", "-p", "ours", "before", "theirs"], b"").ok())
    };
    let result = work();
    let _ = fs::remove_dir_all(&folder);
    result
}

/// Makes the folder on the machine like the worktree here, the first time with the whole repository. What the
/// agent did meanwhile comes here first.
pub fn send(place: &Place) -> Result<Brought, String> {
    let turn = places::turn(&place.top);
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    let top = place.top.as_path();
    let mut all = Brought::default();
    for _ in 0..TRIES {
        let brought = bring_now(place)?;
        all.kept.extend(brought.kept);
        all.large = brought.large;
        all.branch = brought.branch.or(all.branch);
        check_branches(place)?;
        let (files, head) = (git::snapshot(top)?.ok_or(NO_GIT)?, open_commit(top)?);
        let known = commit(top, &place.mark());
        if let Some(known) = &known
            && tree(top, known)? == files
            && parent(top, known)? == head
        {
            return Ok(all);
        }
        let own = ["-c", "user.name=KrakenCode", "-c", "user.email=app@kraken.invalid"];
        let now = first_line(&run(top, None, &[&own[..], &["commit-tree", &files, "-p", &head, "-m", "KrakenCode"]].concat(), b"")?);
        if let Some(there) = carry(place, known.as_deref(), &now, &head)? {
            run(top, None, &["update-ref", &place.mark(), &now], b"")?;
            if place.there.as_ref() != Some(&there) {
                places::keep(Place { there: Some(there), ..place.clone() })?;
            }
            return Ok(all);
        }
    }
    Err(format!("The agent keeps changing the same files on {}. Send the message again when it is done.", place.machine))
}

/// The path there, or `None` when the machine has other changes in the same files.
fn carry(place: &Place, known: Option<&str>, now: &str, head: &str) -> Result<Option<String>, String> {
    let top = place.top.as_path();
    let branch = git::head(top)?.and_then(|head| head.branch).ok_or("Open a branch in the worktree first.")?;
    // The machine gets the name and the address for the commits of the agent, if it has none.
    let person = |what: &str| run(top, None, &["config", what], b"").map(|value| first_line(&value)).unwrap_or_default();
    let values = [&place.project, &place.name, &branch, known.unwrap_or("-"), now, head, &person("user.name"), &person("user.email")];
    let mut wanted = format!("{now}\n");
    match known {
        Some(known) => wanted.push_str(&format!("^{known}\n")),
        // Another chat of the project brought the repository there already.
        None => places::all()
            .iter()
            .filter(|other| other.machine == place.machine && other.project == place.project && !other.is_left)
            .filter_map(|other| commit(top, &format!("{}^", other.mark())))
            .for_each(|commit| wanted.push_str(&format!("^{commit}\n"))),
    }
    let mut pack = Command::new(crate::agents::environment::find("git").unwrap_or_else(|| "git".into()));
    pack.current_dir(top).args(["pack-objects", "--revs", "--thin", "--stdout", "-q"]);
    let output = pipe(&mut pack, wanted.as_bytes(), &mut hop::script(&place.machine, SEND, &values)?)?;
    let output = String::from_utf8_lossy(&output);
    let mut lines = output.lines();
    match lines.next() {
        Some("done") => Ok(Some(lines.next().unwrap_or_default().to_owned())),
        Some("moved") => Ok(None),
        _ => Err(format!("{} did not take the files, and gave no reason.", place.machine)),
    }
}

/// A repository can be larger than the memory, so it goes from one program right into the other.
pub fn pipe(from: &mut Command, input: &[u8], to: &mut Command) -> Result<Vec<u8>, String> {
    use std::io::Write;
    crate::agents::environment::hide_window(from);
    let mut from = from
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not read the files to send: {error}"))?;
    let (Some(mut stdin), Some(stdout)) = (from.stdin.take(), from.stdout.take()) else {
        return Err("The program that reads the files has no input or output.".to_owned());
    };
    // It reads all of it before it writes. When it ends early, its status tells.
    let _ = stdin.write_all(input);
    drop(stdin);
    let output = to.stdin(stdout).output();
    let packed = from.wait().map_err(|error| error.to_string())?;
    let output = output.map_err(|error| format!("Could not start hop: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if reason.is_empty() { "The machine did not take the files.".to_owned() } else { hop::plain(&reason) });
    }
    if packed.success() { Ok(output.stdout) } else { Err("Not all files could be read to send them.".to_owned()) }
}

/// Removes the folder on the machine. What was not brought here is lost.
pub fn leave(place: &Place) -> Result<(), String> {
    hop::run_script(&place.machine, LEAVE, &[&place.project, &place.name]).map(drop)
}

/// Forgets what the machine had.
pub fn unmark(place: &Place) -> Result<(), String> {
    run(&place.top, None, &["update-ref", "-d", &place.mark()], b"").map(drop)
}

/// Commits of the agent that are not in the branch here would be lost there.
fn check_branches(place: &Place) -> Result<(), String> {
    let (top, beside) = (place.top.as_path(), beside(place));
    if commit(top, &format!("refs/heads/{beside}")).is_none() || run(top, None, &["merge-base", "--is-ancestor", &beside, "HEAD"], b"").is_ok() {
        return Ok(());
    }
    Err(format!(
        "There are new commits here and on {}. Those of the agent are in the branch “{beside}”. Merge it, or delete it if you do not need them, and send the message again.",
        place.machine
    ))
}

fn beside(place: &Place) -> String {
    format!("kraken/{}-there", place.name)
}

fn split(output: &[u8]) -> Option<(&str, &[u8])> {
    let end = output.windows(2).position(|two| two == b"\n\n")?;
    Some((str::from_utf8(&output[..end]).ok()?, &output[end + 2..]))
}

fn commit(top: &Path, name: &str) -> Option<String> {
    run(top, None, &["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")], b"").ok().map(|name| first_line(&name))
}

fn open_commit(top: &Path) -> Result<String, String> {
    commit(top, "HEAD").ok_or_else(|| "Make a first commit. A machine gets the project from Git.".to_owned())
}

fn tree(top: &Path, commit: &str) -> Result<String, String> {
    Ok(first_line(&run(top, None, &["rev-parse", &format!("{commit}^{{tree}}")], b"")?))
}

fn parent(top: &Path, commit: &str) -> Result<String, String> {
    Ok(first_line(&run(top, None, &["rev-parse", &format!("{commit}^")], b"")?))
}

/// With a real machine: `HOP_HOME=… KRAKEN_MACHINE=<name> cargo test mirror -- --ignored`.
#[cfg(test)]
mod tests {
    use super::{super::git::tests::Repo, *};

    fn there(place: &Place, script: &str) -> String {
        let script = format!("set -e; cd \"$1\"; {script}");
        String::from_utf8(hop::run_script(&place.machine, &script, &[&place.folder()]).unwrap()).unwrap()
    }

    #[test]
    #[ignore = "needs a machine"]
    fn both_sides_stay_the_same() {
        let machine = std::env::var("KRAKEN_MACHINE").expect("KRAKEN_MACHINE");
        let config = std::env::temp_dir().join(format!("kraken-machines-{}", std::process::id()));
        fs::create_dir_all(&config).unwrap();
        places::restore(&config).unwrap();
        let repo = Repo::new("mirror");
        repo.write("same.txt", "1\n2\n3\n4\n5\n6\n7\n8\n9\n");
        repo.commit();
        repo.git(&["config", "user.name", "Someone"]);
        repo.git(&["config", "user.email", "someone@example.invalid"]);
        let project = format!("krakencode-test/{}", std::process::id());
        let place = |name: &str| Place { top: repo.0.clone(), machine: machine.clone(), project: project.clone(), name: name.into(), there: None, is_left: false };
        let place = place("first");
        places::keep(place.clone()).unwrap();

        // What is not committed goes along, and what Git ignores does not.
        repo.write("new file.txt", "new\n");
        repo.write("app/ignored", "secret");
        assert_eq!(send(&place).unwrap(), Brought::default());
        assert_eq!(there(&place, "cat 'new file.txt'; ls app; git status --porcelain"), "new\na.txt\nsrc\n?? \"new file.txt\"\n");
        assert!(places::of(&repo.root()).unwrap().there.unwrap().ends_with("/first"));
        assert_eq!(bring(&place).unwrap(), Brought::default());

        // The agent changes, adds and removes, also while the user edits something else.
        there(&place, "echo b2 > app/src/b.txt; mkdir deep; echo x > 'deep/ü y'; rm 'new file.txt'; echo s > app/ignored");
        repo.write("outside.txt", "of the user\n");
        assert_eq!(bring(&place).unwrap(), Brought::default());
        assert_eq!(repo.read("app/src/b.txt").unwrap(), "b2\n");
        assert_eq!(repo.read("deep/ü y").unwrap(), "x\n");
        assert_eq!(repo.read("new file.txt"), None);
        assert_eq!(repo.read("outside.txt").unwrap(), "of the user\n");
        assert_eq!(repo.read("app/ignored").unwrap(), "secret");
        assert_eq!(send(&place).unwrap(), Brought::default());
        assert_eq!(there(&place, "cat outside.txt"), "of the user\n");

        // The same file: other lines are merged, and the same lines stay as the user has them.
        there(&place, "sed -i.bak 's/^9$/agent/' same.txt; rm same.txt.bak; echo agent > outside.txt");
        repo.write("same.txt", "user\n2\n3\n4\n5\n6\n7\n8\n9\n");
        repo.write("outside.txt", "user again\n");
        assert_eq!(send(&place).unwrap().kept, ["outside.txt"]);
        assert_eq!(repo.read("same.txt").unwrap(), "user\n2\n3\n4\n5\n6\n7\n8\nagent\n");
        assert_eq!(there(&place, "cat outside.txt; head -1 same.txt"), "user again\nuser\n");

        // A commit of the agent, then one of the user.
        there(&place, "git add -A; git commit -qm agent");
        bring(&place).unwrap();
        assert_eq!(repo.git(&["log", "-1", "--format=%s %an"]), "agent Someone\n");
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
        repo.write("app/a.txt", "user\n");
        repo.commit();
        send(&place).unwrap();
        assert_eq!(there(&place, "git log -1 --format=%s; git status --porcelain"), "x\n");

        // Both at once: nothing is lost, and nothing goes on before they are merged.
        there(&place, "echo 1 > c.txt; git add -A; git commit -qm theirs");
        repo.write("d.txt", "d\n");
        repo.commit();
        assert_eq!(bring(&place).unwrap().branch.unwrap(), "kraken/first-there");
        assert_eq!(repo.read("c.txt").unwrap(), "1\n");
        assert!(send(&place).unwrap_err().contains("kraken/first-there"));
        fs::remove_file(repo.0.join("c.txt")).unwrap();
        repo.git(&["merge", "-q", "--no-edit", "kraken/first-there"]);
        send(&place).unwrap();
        assert_eq!(there(&place, "git status --porcelain; git log --format=%s -4 | sort | tr '\\n' ' '; cat d.txt").matches("theirs").count(), 1);

        // Large files stay there, and the user hears of them.
        there(&place, "head -c 11000000 /dev/zero > large.bin");
        assert_eq!(bring(&place).unwrap().large, ["large.bin"]);

        unmark(&place).unwrap();
        leave(&place).unwrap();
        assert!(bring(&place).is_ok(), "nothing is known any more");
        let left = hop::run_script(&machine, "ls krakencode-test; rmdir krakencode-test", &[]).unwrap();
        assert_eq!(String::from_utf8(left).unwrap(), "");
        fs::remove_dir_all(config).unwrap();
    }
}
