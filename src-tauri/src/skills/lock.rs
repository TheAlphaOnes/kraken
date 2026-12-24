//! `skills-lock.json`: which skills of a project came from where, and what they
//! held. The `skills` program (<https://github.com/vercel-labs/skills>) reads
//! and writes the same file, so the format and the hashes are as it makes them.

use std::{
    fs, io,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::folder_name;
use crate::project::files::{describe, inside};

pub const FILE: &str = "skills-lock.json";
const VERSION: u64 = 2;
/// Not part of what is added or compared.
const LEFT_OUT_FILE: &str = "metadata.json";
const LEFT_OUT_FOLDERS: [&str; 3] = [".git", "__pycache__", "__pypackages__"];
/// A skill on the disk can be anything, also a link to a large folder.
const MOST_FILES: usize = 2000;
const LARGEST: u64 = 50 * 1024 * 1024;
/// The other program waits as long before it takes over what a crash left.
const STALE: Duration = Duration::from_secs(5);
const PATIENCE: Duration = Duration::from_secs(10);

pub fn is_left_out(path: &str) -> bool {
    let folders = path.rsplit_once('/').map_or("", |(folders, _)| folders);
    path.split('/').any(|part| part == LEFT_OUT_FILE) || folders.split('/').any(|part| LEFT_OUT_FOLDERS.contains(&part))
}

pub struct File {
    /// From the folder of the skill, with `/` between the parts.
    pub path: String,
    pub place: PathBuf,
}

/// The files of a skill. Follows links only inside its folder.
pub fn files_in(folder: &Path) -> Result<Vec<File>, String> {
    let root = folder.canonicalize().map_err(|error| describe("open", &folder.to_string_lossy(), &error))?;
    let mut files = Vec::new();
    let mut size = 0;
    let mut waiting = vec![(root.clone(), String::new())];
    while let Some((place, before)) = waiting.pop() {
        let entries = fs::read_dir(&place).map_err(|error| describe("open", &before, &error))?;
        for entry in entries.filter_map(Result::ok) {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let path = format!("{before}{name}");
            let Ok(real) = entry.path().canonicalize() else { continue };
            // One that holds itself would never end.
            if !real.starts_with(&root) || entry.path().starts_with(&real) && entry.path() != real {
                continue;
            }
            let Ok(details) = fs::metadata(&real) else { continue };
            if details.is_dir() {
                if !LEFT_OUT_FOLDERS.contains(&name.as_str()) && name != LEFT_OUT_FILE {
                    waiting.push((entry.path(), format!("{path}/")));
                }
            } else if details.is_file() && name != LEFT_OUT_FILE {
                size += details.len();
                files.push(File { path, place: real });
            }
            if files.len() + waiting.len() > MOST_FILES || size > LARGEST {
                return Err(format!("“{}” is too large for a skill.", folder.to_string_lossy()));
            }
        }
    }
    files.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    Ok(files)
}

fn read_all(files: Vec<File>) -> Result<Vec<(String, Vec<u8>)>, String> {
    let read = |file: File| match fs::read(&file.place) {
        Ok(content) => Ok((file.path, content)),
        Err(error) => Err(describe("open", &file.path, &error)),
    };
    files.into_iter().map(read).collect()
}

/// The hash of version 2, which does not depend on the language of the system.
fn hash(files: &[(String, Vec<u8>)]) -> String {
    let mut hash = Sha256::new();
    for (path, content) in files {
        let content = without_returns(content);
        hash.update(path);
        hash.update([0]);
        hash.update(content.len().to_string());
        hash.update([0]);
        hash.update(&content);
    }
    hex(&hash.finalize())
}

/// Git can write other line ends on Windows, which is no change.
fn without_returns(content: &[u8]) -> Vec<u8> {
    if content.contains(&0) {
        return content.to_vec();
    }
    let ends = |index: usize| content[index] == b'\r' && content.get(index + 1) == Some(&b'\n');
    (0..content.len()).filter(|index| !ends(*index)).map(|index| content[index]).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn hash_folder(folder: &Path) -> Result<String, String> {
    Ok(hash(&read_all(files_in(folder)?)?))
}

/// The hash of version 1. Its order is that of a dictionary.
fn old_hash(mut files: Vec<(String, Vec<u8>)>) -> String {
    const SIGNS: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let letters = |path: &str| -> Vec<(usize, char)> {
        let rank = |letter: char| SIGNS.find(letter).unwrap_or(SIGNS.len());
        path.chars().flat_map(char::to_lowercase).map(|letter| (rank(letter), letter)).collect()
    };
    let cases = |path: &str| -> Vec<bool> { path.chars().map(char::is_uppercase).collect() };
    files.sort_by_cached_key(|(path, _)| (letters(path), cases(path)));
    let mut hash = Sha256::new();
    for (path, content) in &files {
        hash.update(path);
        hash.update(content);
    }
    hex(&hash.finalize())
}

/// What the file says about one skill.
#[derive(Clone, Debug)]
pub struct Entry {
    /// The key in the file. The folder is made from it.
    pub name: String,
    /// Such as `owner/name` for one on GitHub.
    pub source: String,
    pub is_on_github: bool,
    /// Has the newest of the main branch, and not a version or a name that somebody chose.
    pub is_followed: bool,
    pub commit: Option<String>,
    /// The folder in the repository.
    pub folder: Option<String>,
    /// Empty when nobody knows what was added.
    hash: String,
    is_only_skill_file: bool,
}

impl Entry {
    /// Whether a folder still holds what was added.
    pub fn matches(&self, folder: &Path) -> bool {
        let files = files_in(folder).map(|mut files| {
            files.retain(|file| !self.is_only_skill_file || file.path == crate::project::kraken::SKILL_FILE);
            files
        });
        !self.hash.is_empty() && files.and_then(read_all).is_ok_and(|files| hash(&files) == self.hash)
    }
}

/// The file as it is, so that what other programs wrote stays.
#[derive(Debug)]
pub struct Lock {
    skills: Map<String, Value>,
}

impl Lock {
    pub fn read(root: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(place(root)?) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self { skills: Map::new() }),
            Err(error) => return Err(describe("open", FILE, &error)),
        };
        let damaged = |reason: &str| format!("“{FILE}” is damaged, so the skills cannot be changed: {reason}.");
        let whole: Value = serde_json::from_str(&text).map_err(|error| damaged(&error.to_string()))?;
        let skills = whole["skills"].as_object().ok_or_else(|| damaged("it has no list of skills"))?;
        if skills.values().any(|entry| !entry.is_object()) {
            return Err(damaged("one of its skills is not an object"));
        }
        let mut skills = skills.clone();
        match whole["version"].as_u64() {
            Some(VERSION) => {}
            Some(1) => skills.iter_mut().for_each(|(name, entry)| raise(root, name, entry)),
            _ => return Err(format!("“{FILE}” is from a newer version of the program “skills”.")),
        }
        Ok(Self { skills })
    }

    pub fn entries(&self) -> Vec<Entry> {
        let entry = |(name, entry): (&String, &Value)| {
            let text = |key: &str| entry[key].as_str().map(str::to_owned);
            let source = text("source").unwrap_or_default();
            Entry {
                name: name.clone(),
                is_on_github: text("sourceType").as_deref() == Some("github"),
                is_followed: entry.get("ref").is_none() && entry.get("skillName").is_none(),
                source,
                commit: text("commit").filter(|commit| super::repository::is_commit(commit)),
                folder: text("skillPath").map(|path| path.rsplit_once('/').map_or("", |(folder, _)| folder).to_owned()),
                hash: text("computedHash").unwrap_or_default(),
                is_only_skill_file: text("computedHashScope").as_deref() == Some("skill-file"),
            }
        };
        self.skills.iter().map(entry).collect()
    }

    /// The one that belongs to a folder.
    pub fn of(&self, folder: &str) -> Option<Entry> {
        self.entries().into_iter().find(|entry| folder_name(&entry.name).as_deref() == Ok(folder))
    }

    pub fn set(&mut self, name: &str, source: &str, commit: &str, folder: &str, hash: &str) {
        let file = crate::project::kraken::SKILL_FILE;
        let path = if folder.is_empty() { file.to_owned() } else { format!("{folder}/{file}") };
        let entry = json!({
            "source": source, "sourceType": "github", "commit": commit, "skillPath": path,
            // So that the other program makes no links at its next update.
            "computedHash": hash, "installMode": "copy",
        });
        self.skills.insert(name.to_owned(), entry);
    }

    pub fn remove(&mut self, name: &str) {
        self.skills.remove(name);
    }

    fn write(self, root: &Path) -> Result<(), String> {
        let whole = sorted(json!({ "version": VERSION, "skills": self.skills }));
        let text = serde_json::to_string_pretty(&whole).map_err(|error| error.to_string())?;
        let path = place(root)?;
        let draft = path.with_file_name(format!("{FILE}.{}.tmp", super::unique()?));
        let written = fs::write(&draft, text + "\n").and_then(|()| fs::rename(&draft, &path));
        written.map_err(|error| {
            let _ = fs::remove_file(&draft);
            describe("save", FILE, &error)
        })
    }
}

/// Changes the file while the other program waits.
pub fn change(root: &Path, change: impl FnOnce(&mut Lock)) -> Result<(), String> {
    let _turn = Turn::take(&place(root)?.with_file_name(format!("{FILE}.lock")))?;
    let mut lock = Lock::read(root)?;
    change(&mut lock);
    lock.write(root)
}

/// The file, also when it is a link to another one in the project.
fn place(root: &Path) -> Result<PathBuf, String> {
    let path = root.join(FILE);
    if path.symlink_metadata().is_err() {
        return Ok(path);
    }
    let real = path.canonicalize().map_err(|error| describe("open", FILE, &error))?;
    inside(root, FILE, &real)?;
    Ok(real)
}

/// A file that is there while one program changes the lock.
struct Turn(PathBuf);

impl Turn {
    fn take(path: &Path) -> Result<Self, String> {
        let begun = Instant::now();
        loop {
            match fs::File::create_new(path) {
                Ok(_) => return Ok(Self(path.to_owned())),
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(describe("save", FILE, &error)),
                Err(_) => {}
            }
            let details = fs::symlink_metadata(path).ok();
            let changed = details.as_ref().and_then(|details| details.modified().ok());
            if changed.is_some_and(|time| time.elapsed().is_ok_and(|age| age > STALE)) {
                let _ = fs::remove_file(path);
            }
            // Something else has the name. Waiting does not help.
            if details.is_some_and(|details| !details.is_file()) || begun.elapsed() > PATIENCE {
                return Err(format!("Another program changes “{FILE}”. Try again when it is done."));
            }
            sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Makes an entry of version 1 one of version 2. One whose files are not as they
/// were gets no hash, because nobody can tell what was added.
fn raise(root: &Path, name: &str, entry: &mut Value) {
    let new_hash = || {
        let folder = root.join(".agents/skills").join(folder_name(name).ok()?);
        inside(root, name, &folder.canonicalize().ok()?).ok()?;
        let files = read_all(files_in(&folder).ok()?).ok()?;
        let new = hash(&files);
        (entry["computedHash"].as_str() == Some(old_hash(files).as_str())).then_some(new)
    };
    let new = new_hash().unwrap_or_default();
    entry["computedHash"] = new.into();
}

/// The order of the keys, so that the file changes only where a skill did.
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.into_iter().map(|(key, value)| (key, sorted(value))).collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(entries.into_iter().collect())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Folder, *};

    fn files(files: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        files.iter().map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec())).collect()
    }

    /// The examples in the README of the `skills` program.
    #[test]
    fn hashes_as_the_other_program_does() {
        assert_eq!(hash(&[]), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        let one = "93c36952d8843b33e68ae970ebabcc03e1687c9bb0dd1ecaf357060318952f55";
        assert_eq!(hash(&files(&[("SKILL.md", "# hi\n")])), one);
        assert_eq!(hash(&files(&[("SKILL.md", "# hi\r\n")])), one);
        let two = "b22c4d22aa319d2924312fa18fcbfedc88fa89c74dbd8f298c683e1caf7b7f24";
        assert_eq!(hash(&files(&[("SKILL.md", "a\n"), ("docs/b.md", "b\n")])), two);
        let folder = Folder::new("hash");
        for (path, text) in [("SKILL.md", "a\n"), ("docs/b.md", "b\n"), ("metadata.json", "x"), ("a/__pycache__/c", "x")] {
            folder.write(path, text);
        }
        assert_eq!(hash_folder(&folder.0).unwrap(), two);
        assert!(is_left_out("a/__pycache__/c") && is_left_out("metadata.json") && !is_left_out("docs/b.md"));
    }

    #[test]
    fn sorts_the_old_hash_like_a_dictionary() {
        let given = files(&[("SKILL.md", "1"), ("rules/b.md", "2"), ("rules/_a.md", "3"), ("README.md", "4")]);
        let mut expected = Sha256::new();
        for part in ["README.md", "4", "rules/_a.md", "3", "rules/b.md", "2", "SKILL.md", "1"] {
            expected.update(part);
        }
        assert_eq!(old_hash(given), hex(&expected.finalize()));
    }

    #[test]
    fn keeps_what_others_wrote() {
        let folder = Folder::new("lock");
        let other = json!({ "source": "./x", "sourceType": "local", "computedHash": "1", "later": [1] });
        folder.write(FILE, &json!({ "version": 2, "skills": { "zed": other } }).to_string());
        change(&folder.0, |lock| lock.set("abc", "a/b", &"1".repeat(40), "skills/abc", "2")).unwrap();
        let text = fs::read_to_string(folder.0.join(FILE)).unwrap();
        let expected = format!(
            "{{\n  \"skills\": {{\n    \"abc\": {{\n      \"commit\": \"{}\",\n      \"computedHash\": \"2\",\n      \
             \"installMode\": \"copy\",\n      \"skillPath\": \"skills/abc/SKILL.md\",\n      \"source\": \"a/b\",\n      \
             \"sourceType\": \"github\"\n    }},\n    \"zed\": {{\n      \"computedHash\": \"1\",\n      \"later\": [\n        \
             1\n      ],\n      \"source\": \"./x\",\n      \"sourceType\": \"local\"\n    }}\n  }},\n  \"version\": 2\n}}\n",
            "1".repeat(40)
        );
        assert_eq!(text, expected);
        assert!(!folder.0.join("skills-lock.json.lock").exists());
        let lock = Lock::read(&folder.0).unwrap();
        assert_eq!(lock.of("abc").unwrap().folder.as_deref(), Some("skills/abc"));
        assert!(!lock.of("zed").unwrap().is_on_github);
        change(&folder.0, |lock| lock.remove("abc")).unwrap();
        assert!(Lock::read(&folder.0).unwrap().of("abc").is_none());
    }

    #[test]
    fn never_replaces_a_file_that_it_cannot_read() {
        let folder = Folder::new("lock-damaged");
        for text in ["{", "[]", "{\"version\":2}", "{\"version\":3,\"skills\":{}}", "{\"version\":2,\"skills\":{\"a\":1}}"] {
            folder.write(FILE, text);
            assert!(change(&folder.0, |lock| lock.remove("a")).is_err(), "{text}");
            assert_eq!(fs::read_to_string(folder.0.join(FILE)).unwrap(), text);
        }
    }

    #[test]
    fn raises_the_first_version() {
        let folder = Folder::new("lock-old");
        folder.write(".agents/skills/a/SKILL.md", "a\n");
        folder.write(".agents/skills/b/SKILL.md", "changed\n");
        let old = old_hash(files(&[("SKILL.md", "a\n")]));
        let entry = json!({ "source": "o/r", "sourceType": "github", "computedHash": old });
        folder.write(FILE, &json!({ "version": 1, "skills": { "a": entry, "b": entry } }).to_string());
        let lock = Lock::read(&folder.0).unwrap();
        assert!(lock.of("a").unwrap().matches(&folder.0.join(".agents/skills/a")));
        assert!(!lock.of("b").unwrap().matches(&folder.0.join(".agents/skills/b")));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_never_leads_out_or_around() {
        use std::os::unix::fs::symlink;
        let (folder, other) = (Folder::new("lock-link"), Folder::new("lock-link-other"));
        other.write("secret", "x");
        folder.write("SKILL.md", "a");
        symlink(&other.0, folder.0.join("out")).unwrap();
        symlink(&folder.0, folder.0.join("around")).unwrap();
        let paths: Vec<String> = files_in(&folder.0).unwrap().into_iter().map(|file| file.path).collect();
        assert_eq!(paths, ["SKILL.md"]);
        symlink(other.0.join("secret"), folder.0.join(FILE)).unwrap();
        assert!(change(&folder.0, |_| ()).is_err());
        assert_eq!(fs::read_to_string(other.0.join("secret")).unwrap(), "x");
    }
}
