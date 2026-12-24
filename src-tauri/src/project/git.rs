//! What changed in the project, and how it was before. It runs the Git of the
//! user and leaves their work alone: no commit, no branch, and everything that
//! would change the index works on a copy of it.
//!
//! A snapshot is a tree without a name in the user's repository. Git removes
//! such objects by itself after two weeks or more, so they never pile up.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use super::files;

/// A message waits for this before it goes to the agent.
const PATIENCE: Duration = Duration::from_secs(10);
/// Larger files are never copied into the repository.
const LARGEST_FILE: u64 = 10 * 1024 * 1024;
/// More than this is a folder that `.gitignore` forgot.
const MOST_FILES: usize = 5000;
const LARGEST_PATCH: usize = 2 * 1024 * 1024;
const DIFF: [&str; 6] =
    ["--no-renames", "--relative", "--ignore-submodules", "--no-ext-diff", "--no-textconv", "--no-color"];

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
    path: String,
    kind: Kind,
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

/// All that changed since the last commit. `None` outside of a repository.
pub fn changes(root: &Path) -> Result<Option<Vec<Change>>, String> {
    if !has_git(root) {
        return Ok(None);
    }
    let index = Index::copy(root)?;
    let untracked = listed(root, &index, &["--others"])?;
    let (small, large): (Vec<_>, Vec<_>) = untracked.into_iter().partition(|path| is_small(root, path));
    index.announce(root, &small)?;
    let base = last_commit(root)?;
    let output = run(root, Some(&index), &with_diff(&["--raw", "--numstat", "-z", &base]), b"")?;
    let mut changes = read_changes(&output);
    changes.extend(large.into_iter().map(|path| Change { path, kind: Kind::Added, added: None, removed: None }));
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Some(changes))
}

/// The changes of one file since the last commit, as Git writes them.
pub fn patch(root: &Path, path: &str) -> Result<String, String> {
    files::join(root, path)?;
    let index = Index::copy(root)?;
    let untracked = listed(root, &index, &["--others", "--", path])?;
    if untracked.iter().any(|path| !is_small(root, path)) {
        return Ok(String::new());
    }
    index.announce(root, &untracked)?;
    let output = run(root, Some(&index), &with_diff(&[&last_commit(root)?, "--", path]), b"")?;
    if output.len() > LARGEST_PATCH {
        return Ok(String::new());
    }
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// Remembers every file that Git does not ignore. `None` outside of a repository.
pub fn snapshot(root: &Path) -> Result<Option<String>, String> {
    if !has_git(root) {
        return Ok(None);
    }
    let index = Index::copy(root)?;
    let mut changed = listed(root, &index, &["--others", "--modified", "--deleted"])?;
    changed.retain(|path| is_small(root, path));
    run(root, Some(&index), &["update-index", "-z", "--add", "--remove", "--replace", "--stdin"], &lines(&changed))?;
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
    let now = snapshot(root)?.ok_or(NO_GIT)?;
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

const NO_GIT: &str = "This folder is not in Git, so nothing remembers how its files were.";

fn has_git(root: &Path) -> bool {
    root.ancestors().any(|folder| folder.join(".git").exists())
}

/// Not a folder, such as a repository inside this one. A file that is gone is small.
fn is_small(root: &Path, path: &str) -> bool {
    !path.ends_with('/')
        && fs::symlink_metadata(root.join(path)).map_or(true, |details| !details.is_dir() && details.len() <= LARGEST_FILE)
}

/// It comes from the page, and must not be read as an option.
fn check_tree(tree: &str) -> Result<(), String> {
    let is_name = matches!(tree.len(), 40 | 64) && tree.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_name.then_some(()).ok_or_else(|| "This is not a snapshot.".to_owned())
}

/// Before the first commit, an empty tree takes its place.
fn last_commit(root: &Path) -> Result<String, String> {
    match run(root, None, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"], b"") {
        Ok(name) => Ok(first_line(&name)),
        Err(_) => Ok(first_line(&run(root, None, &["hash-object", "-t", "tree", "--stdin"], b"")?)),
    }
}

/// The paths that differ between two snapshots.
fn compare(root: &Path, before: &str, after: &str) -> Result<HashMap<String, Kind>, String> {
    check_tree(before)?;
    check_tree(after)?;
    let args = ["diff-tree", "-r", "-z", "--name-status", "--no-renames", "--relative", "--ignore-submodules", before, after];
    let output = run(root, None, &args, b"").map_err(|_| "Git no longer has the files from before this message.".to_owned())?;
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

/// `:<modes and names> M` and the path, then `<added>\t<removed>\t<path>`.
fn read_changes(output: &[u8]) -> Vec<Change> {
    let mut changes: Vec<Change> = Vec::new();
    let mut words = words(output);
    while let Some(word) = words.next() {
        if word.starts_with(':') {
            let kind = kind_of(word.rsplit(' ').next().unwrap_or_default());
            let Some(path) = words.next() else { break };
            changes.push(Change { path, kind, added: None, removed: None });
        } else if let [added, removed, path] = word.splitn(3, '\t').collect::<Vec<_>>()[..]
            && let Some(change) = changes.iter_mut().find(|change| change.path == path)
        {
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

fn with_diff<'a>(more: &[&'a str]) -> Vec<&'a str> {
    [&["diff"], &DIFF[..], more].concat()
}

fn words(output: &[u8]) -> impl Iterator<Item = String> + '_ {
    // A name that is not UTF-8 cannot come back from the page, so it is left out.
    output.split(|byte| *byte == 0).filter(|word| !word.is_empty()).filter_map(|word| String::from_utf8(word.to_vec()).ok())
}

fn lines(paths: &[String]) -> Vec<u8> {
    paths.iter().flat_map(|path| [path.as_bytes(), &[0]].concat()).collect()
}

fn first_line(output: &[u8]) -> String {
    String::from_utf8_lossy(output).trim().to_owned()
}

/// A copy of what the user has staged, which goes away with it.
struct Index(PathBuf);

impl Index {
    fn empty() -> Result<Self, String> {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let name = format!("kraken-index-{}-{}", std::process::id(), LAST.fetch_add(1, Ordering::Relaxed));
        Ok(Self(std::env::temp_dir().join(name)))
    }

    /// Knows the unchanged files already, so that Git does not read them all.
    fn copy(root: &Path) -> Result<Self, String> {
        let index = Self::empty()?;
        let own = root.join(first_line(&run(root, None, &["rev-parse", "--git-path", "index"], b"")?));
        if own.exists() {
            fs::copy(own, &index.0).map_err(|error| format!("Could not read the index of Git: {error}"))?;
        }
        Ok(index)
    }

    /// Names new files without their content, so that a diff shows them.
    fn announce(&self, root: &Path, paths: &[String]) -> Result<(), String> {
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

fn run(root: &Path, index: Option<&Index>, args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        // Nothing of the repository may run here.
        .args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "--no-optional-locks", "--literal-pathspecs"])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(Index(path)) = index {
        command.env("GIT_INDEX_FILE", path);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // No window.
    let mut child = command.spawn().map_err(|error| format!("Could not start Git: {error}"))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Err("Git has no input or output.".to_owned());
    };
    let input = input.to_owned();
    // Fails when Git ends early, which its status tells.
    thread::spawn(move || drop(stdin.write_all(&input)));
    let (output, problem) = (read(stdout), read(stderr));
    let deadline = Instant::now() + PATIENCE;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Git took too long.".to_owned());
        }
        thread::sleep(Duration::from_millis(2));
    };
    let output = output.join().map_err(|_| "Could not read from Git.")?;
    if status.success() {
        return Ok(output);
    }
    let problem = problem.join().map_err(|_| "Could not read from Git.")?;
    Err(format!("Git: {}", String::from_utf8_lossy(&problem).trim()))
}

fn read(mut from: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut all = Vec::new();
        // What came before a failure is still worth showing.
        let _ = from.read_to_end(&mut all);
        all
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Repo(PathBuf);

    impl Repo {
        fn new(name: &str) -> Self {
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
        fn root(&self) -> PathBuf {
            self.0.join("app")
        }

        fn write(&self, path: &str, text: &str) {
            fs::write(self.0.join(path), text).unwrap();
        }

        fn read(&self, path: &str) -> Option<String> {
            fs::read_to_string(self.0.join(path)).ok()
        }

        fn git(&self, args: &[&str]) -> String {
            let own = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
            let output = Command::new("git").current_dir(&self.0).args(own).args(args).output().unwrap();
            assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stderr));
            String::from_utf8(output.stdout).unwrap()
        }

        fn commit(&self) {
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
        Change { path: path.into(), kind, added: Some(added), removed: Some(removed) }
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
        assert_eq!(snapshot(&repo.root()).unwrap(), before);
        let listed = changes(&repo.root()).unwrap().unwrap();
        assert_eq!(listed, [Change { path: "video".into(), kind: Kind::Added, added: None, removed: None }]);
        assert_eq!(patch(&repo.root(), "video").unwrap(), "");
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
