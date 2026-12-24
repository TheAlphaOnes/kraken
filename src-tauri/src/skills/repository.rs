//! Skills in repositories on GitHub. Their files are only copied, and nothing
//! of them ever runs. Everything in a repository is untrusted.

use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::lock::is_left_out;
use crate::{
    project::kraken::{SKILL_FILE, field},
    web::{self, Failure, curl, escape},
};

const MOST_FILES: usize = 200;
const LARGEST_SKILL: u64 = 5 * 1024 * 1024;
const LARGEST_TREE: usize = 40 * 1024 * 1024;
/// Of a repository with many skills, when no folder has the name of the skill.
const MOST_LOOKED_AT: usize = 300;
/// The files of a commit never change, so this only keeps the disk free.
const KEPT_FOR: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// Where repositories have their skills. The first ones win when a name is there twice.
const USUAL_FOLDERS: [&str; 4] = ["skills/", ".agents/skills/", ".claude/skills/", ""];

/// A skill in the list of skills.sh.
#[derive(Clone, Debug, PartialEq)]
pub struct Address {
    /// Such as `owner/name`.
    pub repository: String,
    pub skill: String,
}

impl Address {
    /// Both become parts of addresses and paths.
    pub fn new(repository: &str, skill: &str) -> Result<Self, String> {
        let is_name = |name: &str, more: &str| {
            let is_allowed = |letter: char| letter.is_ascii_alphanumeric() || more.contains(letter);
            (1..=128).contains(&name.len()) && !name.starts_with(['.', '-']) && name.chars().all(is_allowed)
        };
        let is_repository = |(owner, name): (&str, &str)| {
            // One on GitHub can begin with a dot, such as `.github`.
            is_name(owner, "-") && is_name(name.trim_start_matches('.'), "-._") && !name.contains("..")
        };
        if !repository.split_once('/').is_some_and(is_repository) || !is_name(skill, "-._:") {
            return Err(format!("“{repository}/{skill}” is not a skill on GitHub."));
        }
        Ok(Self { repository: repository.to_owned(), skill: skill.to_owned() })
    }
}

/// A file in a repository.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
struct Node {
    path: String,
    /// Such as `100644`. Git uses `120000` for a link and `160000` for another repository.
    mode: String,
    /// Changes when the content does.
    sha: String,
    #[serde(default)]
    size: u64,
}

/// The files of a skill as they are in one commit, on this computer.
#[derive(Debug, Deserialize, Serialize)]
pub struct Snapshot {
    #[serde(skip)]
    pub files: PathBuf,
    /// The folder of the skill in the repository. Empty when the whole repository is the skill.
    pub folder: String,
    pub license: Option<String>,
}

/// Looks at repositories and keeps what it saw in a folder of the cache.
pub struct Library {
    home: PathBuf,
}

impl Library {
    pub fn new(home: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&home).map_err(|error| format!("Could not keep the skills: {error}"))?;
        for entry in fs::read_dir(&home).into_iter().flatten().filter_map(Result::ok) {
            let changed = entry.metadata().and_then(|details| details.modified()).ok();
            let age = changed.and_then(|time| SystemTime::now().duration_since(time).ok());
            if age.is_some_and(|age| age > KEPT_FOR) {
                let path = entry.path();
                let removed = if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
                removed.unwrap_or_else(|error| eprintln!("could not remove an old skill from the cache: {error}"));
            }
        }
        Ok(Self { home })
    }

    /// The files of a skill in this commit. They are all there or none.
    pub fn snapshot(&self, address: &Address, commit: &str) -> Result<Snapshot, String> {
        let name = format!("{}--{commit}--{}", address.repository.replace('/', "--"), slug(&address.skill));
        let place = self.home.join(name);
        let about = place.join("about.json");
        if !about.is_file() {
            let draft = self.draft()?;
            let made = self.download(address, commit, &draft).and_then(|()| {
                fs::rename(&draft, &place).map_err(|error| format!("Could not keep the skill: {error}"))
            });
            if made.is_err() {
                let _ = fs::remove_dir_all(&draft);
            }
            // Another look can have been faster.
            if !about.is_file() {
                made?;
            }
        }
        let text = fs::read(&about).map_err(|error| format!("Could not read the skill: {error}"))?;
        let about: Snapshot = serde_json::from_slice(&text).map_err(|error| error.to_string())?;
        Ok(Snapshot { files: place.join("files"), ..about })
    }

    fn download(&self, address: &Address, commit: &str, draft: &Path) -> Result<(), String> {
        let nodes = self.nodes(&address.repository, commit)?;
        let folder = self.locate(address, commit, &nodes)?;
        let files = files_of(&nodes, &folder)?;
        let place = draft.join("files");
        let wanted: Vec<_> = files.iter().map(|(path, node)| (node.path.as_str(), place.join(path))).collect();
        fetch(&address.repository, commit, &wanted)?;
        for (path, node) in &files {
            let file = place.join(path);
            let size = fs::metadata(&file).map(|details| details.len());
            if size.as_ref().ok() != Some(&node.size) {
                return Err(format!("“{path}” did not arrive whole. Try again."));
            }
            #[cfg(unix)]
            if node.mode == "100755" {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).map_err(|error| error.to_string())?;
            }
        }
        let license = self.license(address, commit, &nodes, &folder, &place)?;
        let about = Snapshot { files: PathBuf::new(), folder, license };
        let about = serde_json::to_vec(&about).map_err(|error| error.to_string())?;
        fs::write(draft.join("about.json"), about).map_err(|error| format!("Could not keep the skill: {error}"))
    }

    /// What the skill says about itself, or the first line of the license next to it or of the repository.
    fn license(
        &self,
        address: &Address,
        commit: &str,
        nodes: &[Node],
        folder: &str,
        files: &Path,
    ) -> Result<Option<String>, String> {
        let short = |text: &str| {
            let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
            Some(line.trim_matches(['#', ' ']).chars().take(80).collect::<String>())
        };
        let skill = fs::read_to_string(files.join(SKILL_FILE)).unwrap_or_default();
        if let Some(license) = short(&field(&skill, "license")) {
            return Ok(Some(license));
        }
        let Some(path) = license_file(nodes, folder) else { return Ok(None) };
        Ok(self.texts(&address.repository, commit, &[path])?.first().and_then(|text| short(text)))
    }

    /// All files of a commit. GitHub allows few of these questions, so each answer is kept.
    fn nodes(&self, repository: &str, commit: &str) -> Result<Vec<Node>, String> {
        let kept = self.home.join(format!("{}--{commit}.json", repository.replace('/', "--")));
        if let Some(nodes) = fs::read(&kept).ok().and_then(|text| serde_json::from_slice(&text).ok()) {
            return Ok(nodes);
        }
        let place = format!("https://api.github.com/repos/{repository}/git/trees/{commit}?recursive=1");
        let answer = web::load(curl(LARGEST_TREE).arg(place)).map_err(|failure| explain(repository, failure))?;
        let nodes = read_nodes(&answer)?;
        let text = serde_json::to_vec(&nodes).map_err(|error| error.to_string())?;
        fs::write(kept, text).map_err(|error| format!("Could not keep the list of files: {error}"))?;
        Ok(nodes)
    }

    /// The folder of a skill. Its name is in the skill, and the folder often has another one.
    fn locate(&self, address: &Address, commit: &str, nodes: &[Node]) -> Result<String, String> {
        let (likely, others) = candidates(nodes, &address.skill);
        for paths in [likely, others] {
            let texts = self.texts(&address.repository, commit, &paths)?;
            let found = texts.iter().position(|text| slug(&field(text, "name")) == slug(&address.skill));
            if let Some(index) = found {
                return Ok(folder_of(paths[index]).to_owned());
            }
        }
        Err(format!("The skill “{}” is not in {} any more.", address.skill, address.repository))
    }

    fn texts(&self, repository: &str, commit: &str, paths: &[&str]) -> Result<Vec<String>, String> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let draft = self.draft()?;
        let wanted: Vec<_> = paths.iter().enumerate().map(|(i, path)| (*path, draft.join(i.to_string()))).collect();
        let texts = fetch(repository, commit, &wanted).map(|()| {
            let read = |(_, file): &(&str, PathBuf)| fs::read(file).map(|text| String::from_utf8_lossy(&text).into_owned());
            // An empty file is not written at all.
            wanted.iter().map(|one| read(one).unwrap_or_default()).collect()
        });
        let _ = fs::remove_dir_all(draft);
        texts
    }

    /// A new folder for something that is not whole yet.
    fn draft(&self) -> Result<PathBuf, String> {
        let draft = self.home.join(format!(".{}", super::unique()?));
        fs::create_dir(&draft).map_err(|error| format!("Could not keep the skill: {error}"))?;
        Ok(draft)
    }

    /// Whether the files of a skill are different in two commits. False when it moved away.
    pub fn is_different(&self, repository: &str, folder: &str, before: &str, now: &str) -> Result<bool, String> {
        let (before, now) = (self.nodes(repository, before)?, self.nodes(repository, now)?);
        let now = contents(&now, folder);
        Ok(!now.is_empty() && now != contents(&before, folder))
    }
}

/// The last commit of the main branch. Asks as Git does, because GitHub does not limit that.
pub fn head(repository: &str) -> Result<String, String> {
    let mut command = curl(64 * 1024);
    command
        .args(["--post301", "--post302", "--header", "Git-Protocol: version=2"])
        .args(["--header", "Content-Type: application/x-git-upload-pack-request"])
        .args(["--data", "0014command=ls-refs\n00010014ref-prefix HEAD\n0000"])
        .arg(format!("https://github.com/{repository}.git/git-upload-pack"));
    let answer = web::load(&mut command).map_err(|failure| explain(repository, failure))?;
    let answer = String::from_utf8_lossy(&answer);
    // Four digits with the length come first.
    let commit = answer.lines().find(|line| line.ends_with(" HEAD")).and_then(|line| line.get(4..44));
    commit.filter(|commit| is_commit(commit)).map(str::to_owned).ok_or_else(|| format!("{repository} is empty."))
}

pub fn is_commit(commit: &str) -> bool {
    commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn explain(repository: &str, failure: Failure) -> String {
    match failure {
        Failure::Status(403 | 429) => {
            "GitHub allows 60 looks an hour without a login, and they are used up. Try again in an hour.".to_owned()
        }
        Failure::Status(401 | 404) => format!("{repository} is not on GitHub any more, or it is private now."),
        Failure::Status(status) => format!("GitHub does not work right now (error {status}). Try again later."),
        Failure::TooLarge => format!("{repository} is too large to look at."),
        Failure::Unreachable(reason) => format!("Could not reach GitHub. Check your connection. {reason}"),
    }
}

/// Gets many files at once, each into its own place.
fn fetch(repository: &str, commit: &str, wanted: &[(&str, PathBuf)]) -> Result<(), String> {
    let mut command = curl(LARGEST_SKILL as usize);
    command.args(["--globoff", "--create-dirs", "--parallel", "--parallel-max", "8", "--fail-early"]);
    for (path, place) in wanted {
        command.arg("--output").arg(place);
        command.arg(format!("https://raw.githubusercontent.com/{repository}/{commit}/{}", escape(path)));
        // An empty answer makes no file by itself.
        if let Some(folder) = place.parent() {
            fs::create_dir_all(folder).map_err(|error| format!("Could not keep the skill: {error}"))?;
        }
        fs::write(place, "").map_err(|error| format!("Could not keep the skill: {error}"))?;
    }
    web::load(&mut command).map(drop).map_err(|failure| explain(repository, failure))
}

fn read_nodes(answer: &[u8]) -> Result<Vec<Node>, String> {
    let answer: Value = serde_json::from_slice(answer).map_err(|error| format!("The list of files is damaged: {error}"))?;
    if answer["truncated"] == true {
        return Err("This repository has too many files to look at.".to_owned());
    }
    let tree = answer["tree"].as_array().ok_or("The list of files is damaged.")?;
    // Folders are in the paths of their files.
    let files = tree.iter().filter(|entry| entry["type"] != "tree");
    files.map(|entry| Node::deserialize(entry).map_err(|error| format!("The list of files is damaged: {error}"))).collect()
}

/// The files with the instructions of skills: those in a folder with this name, and the others.
fn candidates<'a>(nodes: &'a [Node], skill: &str) -> (Vec<&'a str>, Vec<&'a str>) {
    let is_skill = |node: &&Node| node.path.rsplit('/').next() == Some(SKILL_FILE) && node.mode.starts_with("100");
    let mut paths: Vec<&str> = nodes.iter().filter(is_skill).map(|node| node.path.as_str()).collect();
    let rank = |path: &str| USUAL_FOLDERS.iter().position(|folder| path.starts_with(folder));
    paths.sort_by_key(|path| (rank(path), path.matches('/').count(), *path));
    let name = |path: &str| slug(folder_of(path).rsplit('/').next().unwrap_or_default());
    let (likely, mut others): (Vec<&str>, Vec<&str>) = paths.into_iter().partition(|path| name(path) == slug(skill));
    others.truncate(MOST_LOOKED_AT);
    (likely, others)
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn within<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    if folder.is_empty() { Some(path) } else { path.strip_prefix(folder)?.strip_prefix('/') }
}

/// The files of a skill by their path in it, when all of them can be copied.
fn files_of<'a>(nodes: &'a [Node], folder: &str) -> Result<Vec<(&'a str, &'a Node)>, String> {
    let files = nodes.iter().filter_map(|node| Some((within(&node.path, folder)?, node)));
    let files: Vec<_> = files.filter(|(path, _)| !is_left_out(path)).collect();
    for (path, node) in &files {
        // The usual parts only: no `..`, no root, and nothing that Windows reads in its own way.
        let is_plain = Path::new(path).components().all(|part| matches!(part, Component::Normal(_)))
            && !path.contains(['\\', ':'])
            && !path.contains(char::is_control)
            && !path.split('/').any(|part| part.eq_ignore_ascii_case(".git"));
        if !is_plain {
            return Err(format!("This skill has a file with a path that is not safe: “{path}”."));
        }
        match node.mode.as_str() {
            "100644" | "100755" | "100664" => {}
            "120000" => return Err(format!("“{path}” in this skill is a link to another file, so it cannot be copied.")),
            _ => return Err(format!("“{path}” in this skill is another repository, so it cannot be copied.")),
        }
    }
    let size = files.iter().try_fold(0_u64, |sum, (_, node)| sum.checked_add(node.size));
    if files.len() > MOST_FILES || size.is_none_or(|size| size > LARGEST_SKILL) {
        let limit = LARGEST_SKILL / 1024 / 1024;
        return Err(format!("This skill is too large. The limit is {MOST_FILES} files and {limit} MB."));
    }
    Ok(files)
}

fn contents<'a>(nodes: &'a [Node], folder: &str) -> BTreeMap<&'a str, (&'a str, &'a str)> {
    let files = nodes.iter().filter_map(|node| Some((within(&node.path, folder)?, node)));
    files.filter(|(path, _)| !is_left_out(path)).map(|(path, node)| (path, (&*node.sha, &*node.mode))).collect()
}

fn license_file<'a>(nodes: &'a [Node], folder: &str) -> Option<&'a str> {
    let is_license = |path: &&str| {
        let name = path.to_lowercase();
        !name.contains('/') && ["license", "licence", "copying"].iter().any(|start| name.starts_with(start))
    };
    let files = || nodes.iter().filter(|node| node.mode.starts_with("100") && node.size < 256 * 1024);
    let in_folder = |folder: &str| files().find(|node| within(&node.path, folder).filter(is_license).is_some());
    in_folder(folder).or_else(|| in_folder("")).map(|node| node.path.as_str())
}

/// A name as skills.sh writes it in its addresses.
pub fn slug(name: &str) -> String {
    let name = name.to_lowercase();
    let letters = name.chars().map(|letter| if letter.is_whitespace() || letter == '_' { '-' } else { letter });
    let letters: String = letters.filter(|letter| letter.is_ascii_alphanumeric() || *letter == '-').collect();
    letters.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn node(path: &str, mode: &str) -> Node {
        Node { path: path.to_owned(), mode: mode.to_owned(), sha: format!("of {path}"), size: 10 }
    }

    #[test]
    fn refuses_names_that_are_not_names() {
        assert!(Address::new("vercel-labs/agent-skills", "web-design").is_ok());
        assert!(Address::new("a/.github", "ckm:design").is_ok());
        for (repository, skill) in [
            ("a", "x"), ("a/b/c", "x"), ("../b", "x"), ("a/..", "x"), ("a/b?x", "x"), ("-a/b", "x"), ("a/", "x"),
            ("a/b", ""), ("a/b", ".."), ("a/b", "x/y"), ("a/b", "--x"), ("a/b", "x y"), ("open.example.cn", "x"),
        ] {
            assert!(Address::new(repository, skill).is_err(), "{repository} {skill}");
        }
        assert!(is_commit(&"a1".repeat(20)) && !is_commit("HEAD") && !is_commit(&"g1".repeat(20)));
    }

    #[test]
    fn reads_the_list_of_files() {
        let answer = json!({ "sha": "x", "truncated": false, "tree": [
            { "path": "a", "mode": "040000", "type": "tree", "sha": "1" },
            { "path": "a/SKILL.md", "mode": "100644", "type": "blob", "sha": "2", "size": 5 },
            { "path": "b", "mode": "160000", "type": "commit", "sha": "3" },
        ] });
        let nodes = read_nodes(answer.to_string().as_bytes()).unwrap();
        assert_eq!(nodes.iter().map(|node| &*node.path).collect::<Vec<_>>(), ["a/SKILL.md", "b"]);
        assert!(read_nodes(b"{\"truncated\":true,\"tree\":[]}").is_err());
        assert!(read_nodes(b"{}").is_err());
    }

    #[test]
    fn looks_in_the_usual_places_first() {
        let nodes = [
            node("examples/pdf/SKILL.md", "100644"),
            node("skills/deep/pdf/SKILL.md", "100644"),
            node("skills/pdf/SKILL.md", "100644"),
            node("skills/other/SKILL.md", "100644"),
            node("SKILL.md", "120000"),
            node("skills/pdf/readme.md", "100644"),
        ];
        let (likely, others) = candidates(&nodes, "PDF");
        assert_eq!(likely, ["skills/pdf/SKILL.md", "skills/deep/pdf/SKILL.md", "examples/pdf/SKILL.md"]);
        assert_eq!(others, ["skills/other/SKILL.md"]);
    }

    #[test]
    fn takes_only_files_that_are_safe_to_copy() {
        let good = [node("s/x/SKILL.md", "100644"), node("s/x/run.sh", "100755"), node("s/xy/SKILL.md", "100644")];
        let paths: Vec<&str> = files_of(&good, "s/x").unwrap().into_iter().map(|(path, _)| path).collect();
        assert_eq!(paths, ["SKILL.md", "run.sh"]);
        for (path, mode) in [
            ("s/x/../../y", "100644"), ("s/x//etc/passwd", "100644"), ("s/x/a\\b", "100644"), ("s/x/c:d", "100644"),
            ("s/x/link", "120000"), ("s/x/module", "160000"), ("s/x/.GIT/config", "100644"),
        ] {
            assert!(files_of(&[node(path, mode)], "s/x").is_err(), "{path} {mode}");
        }
        let many: Vec<Node> = (0..=MOST_FILES).map(|i| node(&format!("s/x/{i}"), "100644")).collect();
        assert!(files_of(&many, "s/x").is_err());
        let large = Node { size: LARGEST_SKILL + 1, ..node("s/x/a", "100644") };
        assert!(files_of(&[large], "s/x").is_err());
        // Links elsewhere in the repository do not matter.
        assert!(files_of(&[node("CLAUDE.md", "120000"), node("s/x/SKILL.md", "100644")], "s/x").is_ok());
    }

    #[test]
    fn finds_the_license() {
        let nodes = [node("LICENSE", "100644"), node("s/x/LICENSE.txt", "100644"), node("s/y/a", "100644")];
        assert_eq!(license_file(&nodes, "s/x"), Some("s/x/LICENSE.txt"));
        assert_eq!(license_file(&nodes, "s/y"), Some("LICENSE"));
        assert_eq!(license_file(&nodes[2..], "s/y"), None);
    }

    #[test]
    fn compares_names_as_the_site_does() {
        assert_eq!(slug("PDF Merge & Split"), "pdf-merge-split");
        assert_eq!(slug("react:components"), slug("reactcomponents"));
        assert_eq!(slug("a__b - c"), "a-b-c");
    }

    #[test]
    #[ignore = "needs the network"]
    fn gets_a_real_skill() {
        let home = std::env::temp_dir().join(format!("kraken-library-{}", std::process::id()));
        let library = Library::new(home.clone()).unwrap();
        let address = Address::new("vercel-labs/agent-skills", "vercel-react-best-practices").unwrap();
        let commit = head(&address.repository).unwrap();
        let snapshot = library.snapshot(&address, &commit).unwrap();
        println!("{snapshot:?}");
        assert!(snapshot.files.join(SKILL_FILE).is_file());
        assert!(!library.is_different(&address.repository, &snapshot.folder, &commit, &commit).unwrap());
        assert!(head("nobody-xx/none").unwrap_err().contains("not on GitHub"));
        fs::remove_dir_all(home).unwrap();
    }
}
