//! What changed in the project, and how it was before. It runs the Git of the
//! user and leaves their work alone: no commit, no branch, and everything that
//! would change the index works on a copy of it.
//!
//! A snapshot is a tree without a name in the user's repository. Git removes
//! such objects by itself after two weeks or more, so they never pile up.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{files, program, remote};
use crate::agents::environment;

/// A message waits for this before it goes to the agent.
const PATIENCE: Duration = Duration::from_secs(10);
/// Writing all files of a large repository takes longer.
pub(super) const LONG_PATIENCE: Duration = Duration::from_secs(120);
/// Larger files are never copied into the repository.
pub(super) const LARGEST_FILE: u64 = 10 * 1024 * 1024;
/// More than this is a folder that `.gitignore` forgot.
pub(super) const MOST_FILES: usize = 5000;
const LARGEST_PATCH: usize = 2 * 1024 * 1024;
const DIFF: [&str; 8] = [
    "--no-renames",
    "--relative",
    "--ignore-submodules",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    // The user can have others, or none, and a part of a patch has to be applied again.
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Added,
    Changed,
    Removed,
}

/// A file that is not as in the last commit.
#[derive(Debug, PartialEq, Serialize)]
pub struct Change {
    pub(super) path: String,
    /// The name that it had before.
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    pub(super) kind: Kind,
    /// Lines. `None` for a file that is large or not text.
    added: Option<u32>,
    removed: Option<u32>,
}

/// The snapshots around one reply. Without `after`, it did not end properly.
#[derive(Deserialize)]
pub struct Span {
    before: String,
    after: Option<String>,
}

/// A file, and the snapshot to take it from.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Earlier {
    pub path: String,
    pub tree: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Touched {
    #[serde(flatten)]
    file: Earlier,
    /// What happened to the file since.
    kind: Kind,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    /// With the name of its remote when it is only there, such as `origin/main`.
    pub(super) name: String,
    pub(super) is_remote: bool,
    /// The folder that has it open. Git allows one for each branch.
    pub(super) folder: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Head {
    /// `None` when a commit without a branch is open.
    pub(super) branch: Option<String>,
    /// The short name of the commit. `None` before the first one.
    pub(super) commit: Option<String>,
}

/// What is open. `None` outside of a repository.
pub fn head(root: &Path) -> Result<Option<Head>, String> {
    if !has_git(root) {
        return Ok(None);
    }
    // Both fail when there is none, which is no problem.
    let ask = |args: &[&str]| run(root, None, args, b"").ok().map(|name| first_line(&name));
    let branch = ask(&["symbolic-ref", "--quiet", "--short", "HEAD"]);
    let commit = ask(&["rev-parse", "--verify", "--quiet", "--short", "HEAD^{commit}"]);
    if branch.is_none() && commit.is_none() {
        // Says why, for example that the folder belongs to another user.
        run(root, None, &["rev-parse", "--git-dir"], b"")?;
    }
    Ok(Some(Head { branch, commit }))
}

/// Every branch, the last used first. One of a remote only when there is no own one of that name.
pub fn branches(root: &Path) -> Result<Vec<Branch>, String> {
    let format = "--format=%(refname)%09%(symref)%09%(worktreepath)";
    let output = run(root, None, &["for-each-ref", "--sort=-committerdate", format, "refs/heads", "refs/remotes"], b"")?;
    let output = String::from_utf8_lossy(&output);
    let refs: Vec<_> = output.lines().filter_map(|line| line.split_once('\t')).collect();
    let own: HashSet<&str> = refs.iter().filter_map(|(name, _)| name.strip_prefix("refs/heads/")).collect();
    let branches = refs.iter().filter_map(|(name, rest)| {
        let (points_to, folder) = rest.split_once('\t')?;
        let folder = (!folder.is_empty()).then(|| folder.to_owned());
        if let Some(name) = name.strip_prefix("refs/heads/") {
            return Some(Branch { name: name.to_owned(), is_remote: false, folder });
        }
        let name = name.strip_prefix("refs/remotes/")?;
        let (_, short) = name.split_once('/')?;
        // `origin/HEAD` is another name for one of the others.
        let is_new = points_to.is_empty() && !own.contains(short);
        is_new.then(|| Branch { name: name.to_owned(), is_remote: true, folder })
    });
    Ok(branches.collect())
}

/// Opens a branch, or makes it from what is open. Git refuses when that would lose changes.
pub fn switch(root: &Path, name: &str, is_new: bool) -> Result<(), String> {
    check_branch(root, name)?;
    let remote = format!("refs/remotes/{name}");
    let is_remote = !is_new && !has_ref(root, &format!("refs/heads/{name}")) && has_ref(root, &remote);
    let how = if is_new { "--create" } else if is_remote { "--track" } else { "--no-guess" };
    run_for(LONG_PATIENCE, root, None, &["switch", how, name], b"").map(drop)
}

/// Where Git keeps what is open here, and what all worktrees of the repository share.
pub(super) fn folders(root: &Path) -> Option<[PathBuf; 2]> {
    if !has_git(root) {
        return None;
    }
    let args = ["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir"];
    let output = run(root, None, &args, b"").inspect_err(|error| eprintln!("cannot find the folder of Git: {error}")).ok()?;
    let output = String::from_utf8_lossy(&output);
    // The watcher tells the real path.
    let mut folders = output.lines().map(|line| Path::new(line).canonicalize().unwrap_or_else(|_| line.into()));
    Some([folders.next()?, folders.next()?])
}

/// The folder of the whole repository, or of the worktree.
pub(super) fn top(root: &Path) -> Result<PathBuf, String> {
    Ok(PathBuf::from(first_line(&run(root, None, &["rev-parse", "--show-toplevel"], b"")?)))
}

/// It comes from the page, and must not be read as an option.
pub(super) fn check_branch(root: &Path, name: &str) -> Result<(), String> {
    let is_name = !name.starts_with('-') && run(root, None, &["check-ref-format", &format!("refs/heads/{name}")], b"").is_ok();
    is_name.then_some(()).ok_or_else(|| format!("“{name}” cannot be the name of a branch."))
}

pub(super) fn has_ref(root: &Path, name: &str) -> bool {
    run(root, None, &["show-ref", "--verify", "--quiet", name], b"").is_ok()
}

/// Letters and digits with a `-` between the words, for a branch and a folder.
pub(super) fn slug(text: &str, or: &str) -> String {
    let lower = text.to_lowercase();
    let words = lower.split(|letter: char| !letter.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    let mut slug = String::new();
    for word in words {
        if slug.len() + word.len() > 40 {
            break;
        }
        if !slug.is_empty() {
            slug.push('-');
        }
        slug.push_str(word);
    }
    if slug.is_empty() { or.to_owned() } else { slug }
}

/// What the files are compared with, when it is not the last commit.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Scope {
    /// Where the branch began: everything that it adds, committed or not.
    Base { base: String },
    /// What one commit did.
    Commit { commit: String },
    /// What one reply did, by its snapshots.
    Reply { before: String, after: String },
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Commit {
    name: String,
    subject: String,
    author: String,
    /// In milliseconds.
    time: i64,
}

/// The last ones that changed the project, the newest first. The repository can be of a folder above it.
pub fn commits(root: &Path) -> Result<Vec<Commit>, String> {
    if head(root)?.is_none_or(|head| head.commit.is_none()) {
        return Ok(Vec::new());
    }
    // Only then, because a path leaves out the merges and the empty ones.
    let place: &[&str] = if root.join(".git").exists() { &[] } else { &["--", "."] };
    log(root, &[&["--max-count=50"], place].concat())
}

/// The commits that `git log` tells with these arguments.
pub(super) fn log(root: &Path, which: &[&str]) -> Result<Vec<Commit>, String> {
    let output = run(root, None, &[&["log", "-z", "--format=%H%x09%ct%x09%an%x09%s"], which].concat(), b"")?;
    let commits = words(&output).filter_map(|line| {
        let [name, time, author, subject] = line.splitn(4, '\t').collect::<Vec<_>>()[..] else { return None };
        let time = time.parse::<i64>().ok()? * 1000;
        Some(Commit { name: name.to_owned(), subject: subject.to_owned(), author: author.to_owned(), time })
    });
    Ok(commits.collect())
}

/// The two sides of a scope that no longer changes.
fn ends(root: &Path, scope: &Scope) -> Result<[String; 2], String> {
    match scope {
        Scope::Commit { commit } => around(root, commit),
        Scope::Reply { before, after } => {
            for tree in [before, after] {
                check_tree(tree)?;
                run(root, None, &["cat-file", "-e", &format!("{tree}^{{tree}}")], b"").map_err(|_| GONE.to_owned())?;
            }
            Ok([before.clone(), after.clone()])
        }
        Scope::Base { .. } => Err("The files can still change.".to_owned()),
    }
}

/// A commit, and the one before it. The first one has nothing before it.
fn around(root: &Path, commit: &str) -> Result<[String; 2], String> {
    check_tree(commit)?;
    let before = run(root, None, &["rev-parse", "--verify", "--quiet", &format!("{commit}^1^{{commit}}")], b"");
    let before = before.or_else(|_| run(root, None, &["hash-object", "-t", "tree", "--stdin"], b""))?;
    Ok([first_line(&before), commit.to_owned()])
}

fn beginning(root: &Path, base: &str) -> Result<String, String> {
    let base = remote::base_of(root, base)?;
    let start = run(root, None, &["merge-base", &base, "HEAD"], b"");
    start.map(|start| first_line(&start)).map_err(|_| "The two branches have nothing in common.".to_owned())
}

/// How the page shows the changes.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    ignores_space: bool,
}

/// A renamed file is one entry here. What commits or discards takes both of its names.
const RENAMES: &str = "--find-renames";

pub fn changes_in(root: &Path, scope: Option<&Scope>) -> Result<Option<Vec<Change>>, String> {
    match scope {
        None if !has_git(root) => Ok(None),
        None => changes_since(root, &last_commit(root)?, &[RENAMES]).map(Some),
        Some(Scope::Base { base }) => changes_since(root, &beginning(root, base)?, &[RENAMES]).map(Some),
        Some(scope @ (Scope::Commit { .. } | Scope::Reply { .. })) => {
            let [before, after] = ends(root, scope)?;
            let output = run(root, None, &with_diff(&[RENAMES, "--raw", "--numstat", "-z", &before, &after]), b"")?;
            let mut changes = read_changes(&output);
            changes.sort_by(|a, b| a.path.cmp(&b.path));
            Ok(Some(changes))
        }
    }
}

/// `from` is the name that the file had before.
pub fn patch_in(root: &Path, path: &str, from: Option<&str>, scope: Option<&Scope>, look: Look) -> Result<String, String> {
    let more: &[&str] = if look.ignores_space { &[RENAMES, "--ignore-all-space"] } else { &[RENAMES] };
    let paths: Vec<_> = [Some(path), from].into_iter().flatten().collect();
    match scope {
        // The same as for a part of it, because the two are compared.
        None if from.is_none() && !look.ignores_space => patch(root, path),
        None => patch_since(root, &paths, &last_commit(root)?, more).map(readable),
        Some(Scope::Base { base }) => patch_since(root, &paths, &beginning(root, base)?, more).map(readable),
        Some(scope @ (Scope::Commit { .. } | Scope::Reply { .. })) => {
            for path in &paths {
                files::join(root, path)?;
            }
            let [before, after] = ends(root, scope)?;
            Ok(readable(run(root, None, &with_diff(&[more, &[&before, &after, "--"], &paths].concat()), b"")?))
        }
    }
}

/// All that changed since the last commit. `None` outside of a repository.
pub fn changes(root: &Path) -> Result<Option<Vec<Change>>, String> {
    if !has_git(root) {
        return Ok(None);
    }
    changes_since(root, &last_commit(root)?, &[]).map(Some)
}

fn changes_since(root: &Path, base: &str, more: &[&str]) -> Result<Vec<Change>, String> {
    let index = Index::copy(root)?;
    let mut untracked = listed(root, &index, &["--others"])?;
    // Another repository inside this one. A commit would only keep its address, and a discard take all of it.
    untracked.retain(|path| !path.ends_with('/'));
    let (small, large): (Vec<_>, Vec<_>) = untracked.into_iter().partition(|path| is_small(root, path));
    index.announce(root, &small)?;
    let output = run(root, Some(&index), &with_diff(&[more, &["--raw", "--numstat", "-z", base]].concat()), b"")?;
    let mut changes = read_changes(&output);
    changes.extend(large.into_iter().map(|path| Change { path, from: None, kind: Kind::Added, added: None, removed: None }));
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(changes)
}

/// The changes of one file since the last commit, as Git writes them.
pub fn patch(root: &Path, path: &str) -> Result<String, String> {
    patch_bytes(root, path).map(readable)
}

pub(super) fn patch_bytes(root: &Path, path: &str) -> Result<Vec<u8>, String> {
    patch_since(root, &[path], &last_commit(root)?, &[])
}

fn patch_since(root: &Path, paths: &[&str], base: &str, more: &[&str]) -> Result<Vec<u8>, String> {
    for path in paths {
        files::join(root, path)?;
    }
    let index = Index::copy(root)?;
    let untracked = listed(root, &index, &[&["--others", "--"], paths].concat())?;
    if untracked.iter().any(|path| !is_small(root, path)) {
        return Ok(Vec::new());
    }
    index.announce(root, &untracked)?;
    run(root, Some(&index), &with_diff(&[more, &[base, "--"], paths].concat()), b"")
}

/// Nothing for one that nobody would read.
fn readable(patch: Vec<u8>) -> String {
    if patch.len() > LARGEST_PATCH { String::new() } else { String::from_utf8_lossy(&patch).into_owned() }
}

/// Remembers every file that Git does not ignore. `None` outside of a repository.
pub fn snapshot(root: &Path) -> Result<Option<String>, String> {
    snapshot_with(root, &HashSet::new())
}

/// With these files too when they are large, because they are about to change.
pub(super) fn snapshot_with(root: &Path, wanted: &HashSet<&String>) -> Result<Option<String>, String> {
    if !has_git(root) {
        return Ok(None);
    }
    let index = Index::copy(root)?;
    let mut changed = listed(root, &index, &["--others", "--modified", "--deleted"])?;
    changed.retain(|path| is_small(root, path) || wanted.contains(path) && !path.ends_with('/'));
    let patience = if wanted.is_empty() { PATIENCE } else { LONG_PATIENCE };
    run_for(patience, root, Some(&index), &["update-index", "-z", "--add", "--remove", "--replace", "--stdin"], &lines(&changed))?;
    Ok(Some(first_line(&run(root, Some(&index), &["write-tree"], b"")?)))
}

/// The files that changed during some replies and are not as before them. What
/// changed only between the replies is the work of the user.
pub fn touched(root: &Path, spans: &[Span]) -> Result<Vec<Touched>, String> {
    let now = snapshot(root)?.ok_or(NO_GIT)?;
    let mut known = HashSet::new();
    let mut earlier: Vec<Earlier> = Vec::new();
    for Span { before, after } in spans {
        let after = after.as_deref().unwrap_or(&now);
        for path in compare(root, before, after)?.into_keys() {
            // The first reply that changed a file knows how it was.
            if known.insert(path.clone()) {
                earlier.push(Earlier { path, tree: before.clone() });
            }
        }
    }
    let mut since: HashMap<String, HashMap<String, Kind>> = HashMap::new();
    let mut touched = Vec::new();
    for file in earlier {
        if !since.contains_key(&file.tree) {
            since.insert(file.tree.clone(), compare(root, &file.tree, &now)?);
        }
        let kind = since.get_mut(&file.tree).and_then(|files| files.remove(&file.path));
        if let Some(kind) = kind.filter(|_| is_small(root, &file.path)) {
            touched.push(Touched { file, kind });
        }
    }
    touched.sort_by(|a, b| a.file.path.cmp(&b.file.path));
    Ok(touched)
}

/// Makes files as they were. Returns a snapshot from just before, to take it back.
pub fn put_back(root: &Path, wanted: Vec<Earlier>) -> Result<String, String> {
    for Earlier { path, tree } in &wanted {
        files::join(root, path)?;
        check_tree(tree)?;
    }
    let now = snapshot_with(root, &wanted.iter().map(|file| &file.path).collect())?.ok_or(NO_GIT)?;
    let mut trees: HashMap<String, Vec<String>> = HashMap::new();
    for Earlier { path, tree } in wanted {
        trees.entry(tree).or_default().push(path);
    }
    for (tree, paths) in trees {
        let index = Index::empty()?;
        run(root, Some(&index), &["read-tree", &tree], b"")?;
        let there: HashSet<String> = words(&run(root, Some(&index), &["ls-files", "-z"], b"")?).collect();
        let (back, gone): (Vec<_>, Vec<_>) = paths.into_iter().partition(|path| there.contains(path));
        run(root, Some(&index), &["checkout-index", "--force", "-z", "--stdin"], &lines(&back))?;
        for path in gone {
            files::remove(root, &path)?;
        }
    }
    Ok(now)
}

/// A snapshot goes after two weeks or more.
const GONE: &str = "Git no longer has the files from before this message.";
pub(super) const NO_GIT: &str = "This folder is not in Git, so nothing remembers how its files were.";

pub(super) fn has_git(root: &Path) -> bool {
    root.ancestors().any(|folder| folder.join(".git").exists())
}

/// Not a folder, such as a repository inside this one. A file that is gone is small.
fn is_small(root: &Path, path: &str) -> bool {
    !path.ends_with('/')
        && fs::symlink_metadata(root.join(path)).map_or(true, |details| !details.is_dir() && details.len() <= LARGEST_FILE)
}

/// It comes from the page, and must not be read as an option.
pub(super) fn check_tree(tree: &str) -> Result<(), String> {
    let is_name = matches!(tree.len(), 40 | 64) && tree.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_name.then_some(()).ok_or_else(|| "This is not a snapshot.".to_owned())
}

/// Before the first commit, an empty tree takes its place.
pub(super) fn last_commit(root: &Path) -> Result<String, String> {
    match run(root, None, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"], b"") {
        Ok(name) => Ok(first_line(&name)),
        Err(_) => Ok(first_line(&run(root, None, &["hash-object", "-t", "tree", "--stdin"], b"")?)),
    }
}

/// The paths that differ between two snapshots.
pub(super) fn compare(root: &Path, before: &str, after: &str) -> Result<HashMap<String, Kind>, String> {
    check_tree(before)?;
    check_tree(after)?;
    let args = ["diff-tree", "-r", "-z", "--name-status", "--no-renames", "--relative", "--ignore-submodules", before, after];
    let output = run(root, None, &args, b"").map_err(|_| GONE.to_owned())?;
    let mut words = words(&output);
    let mut files = HashMap::new();
    while let (Some(status), Some(path)) = (words.next(), words.next()) {
        files.insert(path, kind_of(&status));
    }
    Ok(files)
}

fn kind_of(status: &str) -> Kind {
    match status {
        "A" => Kind::Added,
        "D" => Kind::Removed,
        _ => Kind::Changed,
    }
}

/// `:<modes and names> M` and the path, then `<added>\t<removed>\t<path>`. A renamed file
/// has both names after an `R` with a number, and after counts without a path.
pub(super) fn read_changes(output: &[u8]) -> Vec<Change> {
    let mut changes: Vec<Change> = Vec::new();
    let mut words = words(output);
    while let Some(word) = words.next() {
        if word.starts_with(':') {
            let status = word.rsplit(' ').next().unwrap_or_default();
            let from = if status.starts_with('R') { words.next() } else { None };
            let Some(path) = words.next() else { break };
            changes.push(Change { path, from, kind: kind_of(status), added: None, removed: None });
        } else if let [added, removed, path] = word.splitn(3, '\t').collect::<Vec<_>>()[..] {
            let path = if path.is_empty() { words.nth(1).unwrap_or_default() } else { path.to_owned() };
            let Some(change) = changes.iter_mut().find(|change| change.path == path) else { continue };
            // A file that is not text has a `-`.
            (change.added, change.removed) = (added.parse().ok(), removed.parse().ok());
        }
    }
    changes
}

fn listed(root: &Path, index: &Index, which: &[&str]) -> Result<Vec<String>, String> {
    let args = [&["ls-files", "-z", "--exclude-standard"], which].concat();
    let paths: HashSet<String> = words(&run(root, Some(index), &args, b"")?).collect();
    if paths.len() > MOST_FILES {
        return Err("Too many files changed. Add the folders that do not matter to .gitignore.".to_owned());
    }
    Ok(paths.into_iter().collect())
}

pub(super) fn with_diff<'a>(more: &[&'a str]) -> Vec<&'a str> {
    [&["diff"], &DIFF[..], more].concat()
}

pub(super) fn words(output: &[u8]) -> impl Iterator<Item = String> + '_ {
    // A name that is not UTF-8 cannot come back from the page, so it is left out.
    output.split(|byte| *byte == 0).filter(|word| !word.is_empty()).filter_map(|word| String::from_utf8(word.to_vec()).ok())
}

pub(super) fn lines(paths: &[String]) -> Vec<u8> {
    paths.iter().flat_map(|path| [path.as_bytes(), &[0]].concat()).collect()
}

pub(super) fn first_line(output: &[u8]) -> String {
    String::from_utf8_lossy(output).trim().to_owned()
}

/// A copy of what the user has staged, which goes away with it.
pub(super) struct Index(pub(super) PathBuf);

impl Index {
    fn empty() -> Result<Self, String> {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let name = format!("kraken-index-{}-{}", std::process::id(), LAST.fetch_add(1, Ordering::Relaxed));
        Ok(Self(std::env::temp_dir().join(name)))
    }

    /// Knows the unchanged files already, so that Git does not read them all.
    pub(super) fn copy(root: &Path) -> Result<Self, String> {
        let index = Self::empty()?;
        let own = root.join(first_line(&run(root, None, &["rev-parse", "--git-path", "index"], b"")?));
        if own.exists() {
            fs::copy(own, &index.0).map_err(|error| format!("Could not read the index of Git: {error}"))?;
        }
        Ok(index)
    }

    /// Names new files without their content, so that a diff shows them.
    pub(super) fn announce(&self, root: &Path, paths: &[String]) -> Result<(), String> {
        if paths.is_empty() {
            return Ok(());
        }
        let args = ["add", "--intent-to-add", "--pathspec-from-file=-", "--pathspec-file-nul"];
        run(root, Some(self), &args, &lines(paths)).map(drop)
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        // Not there when Git never wrote it.
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) fn run(root: &Path, index: Option<&Index>, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    run_for(PATIENCE, root, index, args, input)
}

pub(super) fn run_for(patience: Duration, root: &Path, index: Option<&Index>, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut command = Command::new(environment::find("git").unwrap_or_else(|| "git".into()));
    command
        // An app that Finder starts would miss the filters of the user, such as Git LFS.
        .env("PATH", environment::variables().get("PATH").map_or("", String::as_str))
        .current_dir(environment::plain(root))
        // Nothing of the repository may run here.
        .args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "--no-optional-locks", "--literal-pathspecs"])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        // Nobody could answer.
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(Index(path)) = index {
        command.env("GIT_INDEX_FILE", path);
    }
    program::run("Git", &mut command, Some(patience), input)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub struct Repo(pub PathBuf);

    impl Repo {
        pub fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kraken-git-{name}-{}", std::process::id()));
            fs::create_dir_all(path.join("app/src")).unwrap();
            let repo = Self(path.canonicalize().unwrap());
            repo.git(&["init", "-q"]);
            repo.write("app/.gitignore", "ignored\n");
            repo.write("app/a.txt", "one\ntwo\n");
            repo.write("app/src/b.txt", "b\n");
            repo.write("outside.txt", "outside\n");
            repo
        }

        /// The project is a folder of the repository.
        pub fn root(&self) -> PathBuf {
            self.0.join("app")
        }

        pub fn write(&self, path: &str, text: &str) {
            fs::write(self.0.join(path), text).unwrap();
        }

        pub fn read(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.0.join(path)).ok()
        }

        pub fn git(&self, args: &[&str]) -> String {
            let own = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
            let output = Command::new("git").current_dir(&self.0).args(own).args(args).output().unwrap();
            assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
            String::from_utf8(output.stdout).unwrap()
        }

        pub fn commit(&self) {
            self.git(&["add", "-A"]);
            self.git(&["commit", "-qm", "x"]);
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn change(path: &str, kind: Kind, added: u32, removed: u32) -> Change {
        Change { path: path.into(), from: None, kind, added: Some(added), removed: Some(removed) }
    }

    #[test]
    fn lists_what_changed() {
        let repo = Repo::new("changes");
        let root = repo.root();
        assert_eq!(changes(&root).unwrap().unwrap().len(), 3, "all is new before the first commit");
        repo.commit();
        assert_eq!(changes(&root).unwrap(), Some(vec![]));
        repo.write("app/a.txt", "one\n2\n");
        repo.git(&["add", "app/a.txt"]);
        repo.write("app/:(top) ü.txt", "new\n");
        repo.write("app/ignored", "x");
        repo.write("outside.txt", "changed\n");
        fs::remove_file(repo.0.join("app/src/b.txt")).unwrap();
        let before = repo.git(&["status", "--porcelain"]);
        let expected = vec![
            change(":(top) ü.txt", Kind::Added, 1, 0),
            change("a.txt", Kind::Changed, 1, 1),
            change("src/b.txt", Kind::Removed, 0, 1),
        ];
        assert_eq!(changes(&root).unwrap(), Some(expected));
        assert!(patch(&root, "a.txt").unwrap().contains("-two\n+2\n"));
        assert!(patch(&root, ":(top) ü.txt").unwrap().contains("+new\n"));
        assert!(patch(&root, "../outside.txt").is_err());
        assert_eq!(repo.git(&["status", "--porcelain"]), before, "what the user staged is as it was");
    }

    #[test]
    fn compares_with_the_base_and_shows_one_commit() {
        let repo = Repo::new("scope");
        let root = repo.root();
        repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        repo.commit();
        repo.git(&["switch", "-qc", "work"]);
        repo.write("app/a.txt", "one\n2\n");
        repo.commit();
        repo.write("app/new.txt", "new\n");
        let base = Scope::Base { base: "main".into() };
        let expected = vec![change("a.txt", Kind::Changed, 1, 1), change("new.txt", Kind::Added, 1, 0)];
        assert_eq!(changes_in(&root, Some(&base)).unwrap(), Some(expected));
        assert!(patch_in(&root, "a.txt", None, Some(&base), Look::default()).unwrap().contains("+2"));
        assert!(changes_in(&root, Some(&Scope::Base { base: "--output=x".into() })).is_err());

        let all = commits(&root).unwrap();
        assert_eq!((all.len(), all[0].subject.as_str(), all[0].author.as_str()), (2, "x", "t"));
        let of = |i: usize| Scope::Commit { commit: all[i].name.clone() };
        assert_eq!(changes_in(&root, Some(&of(0))).unwrap(), Some(vec![change("a.txt", Kind::Changed, 1, 1)]));
        assert_eq!(changes_in(&root, Some(&of(1))).unwrap().unwrap().len(), 3, "the first commit");
        assert!(patch_in(&root, "a.txt", None, Some(&of(0)), Look::default()).unwrap().contains("-two\n+2"));

        // The project is a folder of the repository, so a commit elsewhere says nothing about it.
        repo.commit();
        repo.write("elsewhere.txt", "x\n");
        repo.commit();
        assert_eq!(commits(&root).unwrap().len(), 3);
        assert_eq!(commits(&repo.0).unwrap().len(), 4);
    }

    #[test]
    fn shows_what_one_reply_did() {
        let repo = Repo::new("reply");
        let root = repo.root();
        repo.commit();
        let before = snapshot(&root).unwrap().unwrap();
        repo.write("app/new.txt", "new\n");
        repo.write("app/a.txt", "one\n2\n");
        // Also when it is committed on the way.
        repo.commit();
        let after = snapshot(&root).unwrap().unwrap();
        repo.write("app/a.txt", "later\n");
        let reply = Scope::Reply { before: before.clone(), after };
        let expected = vec![change("a.txt", Kind::Changed, 1, 1), change("new.txt", Kind::Added, 1, 0)];
        assert_eq!(changes_in(&root, Some(&reply)).unwrap(), Some(expected));
        assert!(patch_in(&root, "a.txt", None, Some(&reply), Look::default()).unwrap().contains("-two\n+2"));
        let gone = Scope::Reply { before, after: "0".repeat(40) };
        assert_eq!(changes_in(&root, Some(&gone)).unwrap_err(), GONE);
    }

    #[test]
    fn a_renamed_file_is_one_entry() {
        let repo = Repo::new("renames");
        let root = repo.root();
        let text = (1..20).map(|n| format!("line {n}\n")).collect::<String>();
        repo.write("app/a.txt", &text);
        repo.commit();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::rename(root.join("a.txt"), root.join("src/ü.txt")).unwrap();
        repo.write("app/src/ü.txt", &text.replace("line 5", "  line 5").replace("line 9", "nine"));
        let renamed = Change { from: Some("a.txt".into()), ..change("src/ü.txt", Kind::Changed, 2, 2) };
        assert_eq!(changes_in(&root, None).unwrap().unwrap(), [renamed]);
        assert_eq!(changes(&root).unwrap().unwrap().len(), 2, "a commit needs both names");
        let shown = |ignores_space| patch_in(&root, "src/ü.txt", Some("a.txt"), None, Look { ignores_space }).unwrap();
        assert!(shown(false).contains("+  line 5\n") && shown(false).contains("-line 9\n"));
        assert!(!shown(true).contains("+  line 5\n") && shown(true).contains("+nine\n"));
        assert!(patch_in(&root, "src/ü.txt", Some("../outside.txt"), None, Look::default()).is_err());
        repo.commit();
        let last = Scope::Commit { commit: commits(&root).unwrap()[0].name.clone() };
        assert_eq!(changes_in(&root, Some(&last)).unwrap().unwrap().len(), 1);
        assert!(patch_in(&root, "src/ü.txt", Some("a.txt"), Some(&last), Look::default()).unwrap().contains("+nine"));
    }

    #[test]
    fn puts_back_only_what_the_replies_changed() {
        let repo = Repo::new("back");
        let root = repo.root();
        repo.commit();
        repo.write("app/a.txt", "mine, not committed\n");
        let before = snapshot(&root).unwrap().unwrap();
        // The agent works, and even commits.
        repo.write("app/a.txt", "agent\n");
        fs::create_dir_all(root.join("new/deep")).unwrap();
        repo.write("app/new/deep/c.txt", "c\n");
        fs::remove_file(root.join("src/b.txt")).unwrap();
        repo.commit();
        let after = snapshot(&root).unwrap().unwrap();
        repo.write("app/user.txt", "by hand\n");
        repo.write("app/a.txt", "agent, then me\n");
        let status = repo.git(&["status", "--porcelain"]);

        let spans = [Span { before: before.clone(), after: Some(after) }];
        let found = touched(&root, &spans).unwrap();
        let kinds: Vec<_> = found.iter().map(|touched| (touched.file.path.as_str(), &touched.kind)).collect();
        assert_eq!(kinds, [("a.txt", &Kind::Changed), ("new/deep/c.txt", &Kind::Added), ("src/b.txt", &Kind::Removed)]);
        assert_eq!(repo.git(&["status", "--porcelain"]), status, "looking changes nothing");

        let files: Vec<Earlier> = found.into_iter().map(|touched| touched.file).collect();
        let undo = put_back(&root, files.clone()).unwrap();
        assert_eq!(repo.read("app/a.txt").unwrap(), "mine, not committed\n");
        assert_eq!(repo.read("app/src/b.txt").unwrap(), "b\n");
        assert!(!root.join("new").exists(), "an empty folder goes too");
        assert_eq!(repo.read("app/user.txt").unwrap(), "by hand\n");
        assert_eq!(touched(&root, &spans).unwrap(), []);

        let again = files.into_iter().map(|file| Earlier { tree: undo.clone(), ..file }).collect();
        put_back(&root, again).unwrap();
        assert_eq!(repo.read("app/a.txt").unwrap(), "agent, then me\n");
        assert_eq!(repo.read("app/new/deep/c.txt").unwrap(), "c\n");
        assert!(repo.read("app/src/b.txt").is_none());
    }

    #[test]
    fn refuses_what_is_not_a_snapshot_or_not_in_the_project() {
        let repo = Repo::new("refuses");
        let tree = snapshot(&repo.root()).unwrap().unwrap();
        let file = |path: &str, tree: &str| vec![Earlier { path: path.into(), tree: tree.into() }];
        assert!(put_back(&repo.root(), file("../outside.txt", &tree)).is_err());
        assert!(put_back(&repo.root(), file("a.txt", "--output=x")).is_err());
        assert!(put_back(&repo.root(), file("a.txt", &"0".repeat(40))).is_err());
        assert_eq!(repo.read("app/a.txt").unwrap(), "one\ntwo\n");
        assert!(repo.read("outside.txt").is_some());
    }

    #[test]
    fn a_large_file_is_named_but_never_copied() {
        let repo = Repo::new("large");
        repo.commit();
        let before = snapshot(&repo.root()).unwrap();
        fs::File::create(repo.root().join("video")).unwrap().set_len(LARGEST_FILE + 1).unwrap();
        fs::create_dir_all(repo.root().join("inner")).unwrap();
        repo.git(&["init", "-q", "app/inner"]);
        assert_eq!(snapshot(&repo.root()).unwrap(), before);
        let listed = changes(&repo.root()).unwrap().unwrap();
        assert_eq!(listed, [Change { path: "video".into(), from: None, kind: Kind::Added, added: None, removed: None }]);
        assert_eq!(patch(&repo.root(), "video").unwrap(), "");
    }

    #[test]
    fn lists_and_opens_branches() {
        let repo = Repo::new("branches");
        let root = repo.root();
        repo.commit();
        repo.git(&["branch", "-M", "main"]);
        repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        repo.git(&["update-ref", "refs/remotes/origin/other", "HEAD"]);
        repo.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
        let names = || branches(&root).unwrap().into_iter().map(|branch| branch.name).collect::<HashSet<_>>();
        assert_eq!(names(), HashSet::from(["main".to_owned(), "origin/other".to_owned()]));

        switch(&root, "feature/a", true).unwrap();
        assert_eq!(head(&root).unwrap().unwrap().branch.as_deref(), Some("feature/a"));
        assert!(switch(&root, "--detach", false).is_err());
        assert!(switch(&root, "a b", true).is_err());
        repo.write("app/a.txt", "other\n");
        repo.commit();
        repo.write("app/a.txt", "not committed\n");
        assert!(switch(&root, "main", false).unwrap_err().contains("a.txt"), "nothing is lost");
        assert_eq!(repo.read("app/a.txt").unwrap(), "not committed\n");
    }

    #[test]
    fn a_folder_without_git_has_no_snapshot() {
        let folder = std::env::temp_dir().join(format!("kraken-plain-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(snapshot(&folder), Ok(None));
        assert!(changes(&folder).unwrap().is_none());
        fs::remove_dir_all(folder).unwrap();
    }
}
