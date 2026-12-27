//! The `.kraken` folder of a project: what KrakenCode keeps for it, as plain
//! files that are still there, and readable, without the app.

use std::{
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::files::{TextFile, Written, describe, inside, version};

pub const FOLDER: &str = ".kraken";
/// Only the app writes these, and it does so all the time.
pub const PRIVATE: [&str; 2] = [".kraken/chats", ".kraken/notes"];
const SKILLS: &str = "skills";
/// Where every agent but Claude looks for the skills of a project.
const SHARED_SKILLS: &str = ".agents/skills";
pub const SKILL_FILE: &str = "SKILL.md";
const IGNORED: &str = "# These can hold private things. Remove a line to share what it names.\nchats/\nnotes/\n";
/// For drawings and notes. A chat grows with its use, and must still open.
const LARGEST: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Shelf {
    Chats,
    Drawings,
    Notes,
}

impl Shelf {
    fn folder(self) -> &'static str {
        match self {
            Self::Chats => "chats",
            Self::Drawings => "drawings",
            Self::Notes => "notes",
        }
    }

    fn ending(self) -> &'static str {
        match self {
            Self::Chats => ".jsonl",
            Self::Drawings => ".opendraw",
            Self::Notes => ".json",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Without the ending.
    pub name: String,
    pub version: String,
    /// The first line of a chat tells what it is about.
    pub first_line: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct KrakenSkill {
    pub id: String,
    pub description: String,
    /// From the project folder.
    pub path: String,
}

pub fn list(root: &Path, shelf: Shelf) -> Result<Vec<Item>, String> {
    let Some(folder) = folder(root, shelf.folder())? else { return Ok(Vec::new()) };
    let entries = fs::read_dir(&folder).map_err(|error| describe("open", FOLDER, &error))?;
    Ok(entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let name = file.strip_suffix(shelf.ending())?;
            check(name).ok()?;
            let details = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some(Item {
                name: name.to_owned(),
                version: version(&details),
                first_line: if shelf == Shelf::Chats { first_line(&entry.path()) } else { None },
            })
        })
        .collect())
}

pub fn read(root: &Path, shelf: Shelf, name: &str) -> Result<TextFile, String> {
    let path = existing(root, shelf, name)?;
    let details = fs::metadata(&path).map_err(|error| describe("open", name, &error))?;
    if shelf != Shelf::Chats && details.len() > LARGEST {
        return Err(format!("“{name}” is too large to open."));
    }
    let text = fs::read_to_string(&path).map_err(|error| describe("open", name, &error))?;
    Ok(TextFile { text, version: version(&details) })
}

/// Saves a file. With a `version`, only when the file is still that version.
pub fn write(
    root: &Path,
    shelf: Shelf,
    name: &str,
    text: &str,
    expected: Option<&str>,
) -> Result<Written, String> {
    check(name)?;
    let folder = created(root, shelf.folder())?;
    let path = folder.join(format!("{name}{}", shelf.ending()));
    if let Some(expected) = expected {
        let current = fs::metadata(&path).ok().map(|details| version(&details));
        if current.as_deref() != Some(expected) {
            return Ok(Written::Changed);
        }
    }
    // Written beside it first, so a crash cannot leave half a file.
    let draft = folder.join(format!(".{name}.tmp"));
    fs::write(&draft, text).map_err(|error| describe("save", name, &error))?;
    fs::rename(&draft, &path).map_err(|error| describe("save", name, &error))?;
    let details = fs::metadata(&path).map_err(|error| describe("save", name, &error))?;
    Ok(Written::Saved { version: version(&details) })
}

pub fn rename(root: &Path, shelf: Shelf, from: &str, to: &str) -> Result<(), String> {
    check(to)?;
    let source = existing(root, shelf, from)?;
    let place = source.with_file_name(format!("{to}{}", shelf.ending()));
    // A change of capitals only is the same file on most disks.
    if from.to_lowercase() != to.to_lowercase() && place.symlink_metadata().is_ok() {
        return Err(format!("“{to}” already exists."));
    }
    fs::rename(source, place).map_err(|error| describe("rename", from, &error))
}

pub fn move_to_trash(root: &Path, shelf: Shelf, name: &str) -> Result<(), String> {
    trash::delete(existing(root, shelf, name)?)
        .map_err(|error| format!("Could not move “{name}” to the Trash: {error}"))
}

/// The skills in `.kraken/skills`, one folder with a `SKILL.md` each, and then those
/// in `.agents/skills`, for the agents that do not tell which ones they know.
pub fn skills(root: &Path) -> Result<Vec<KrakenSkill>, String> {
    let mut skills = Vec::new();
    for place in [format!("{FOLDER}/{SKILLS}"), SHARED_SKILLS.to_owned()] {
        let folder = root.join(&place);
        // A link out of the project is not followed.
        if folder.canonicalize().is_ok_and(|real| real.starts_with(root)) {
            skills.extend(skills_in(&folder, &place)?);
        }
    }
    Ok(skills)
}

fn skills_in(folder: &Path, place: &str) -> Result<Vec<KrakenSkill>, String> {
    let entries = fs::read_dir(folder).map_err(|error| describe("open", place, &error))?;
    let mut skills: Vec<KrakenSkill> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let id = entry.file_name().into_string().ok()?;
            let text = fs::read_to_string(entry.path().join(SKILL_FILE)).ok()?;
            let path = format!("{place}/{id}/{SKILL_FILE}");
            Some(KrakenSkill { description: field(&text, "description"), id, path })
        })
        .collect();
    skills.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(skills)
}

/// Writes a skill of the user. Its name is also the name of its folder.
pub fn make_skill(root: &Path, id: &str, description: &str, text: &str) -> Result<String, String> {
    check(id)?;
    let folder = created(root, SKILLS)?.join(id);
    fs::create_dir(&folder).map_err(|error| describe("create", id, &error))?;
    // Text in the way of JSON is also right in YAML, whatever is in it.
    let description = serde_json::Value::from(description);
    let whole = format!("---\nname: {id}\ndescription: {description}\n---\n\n{}\n", text.trim());
    fs::write(folder.join(SKILL_FILE), whole).map_err(|error| describe("save", id, &error))?;
    Ok(format!("{FOLDER}/{SKILLS}/{id}"))
}

/// A field between the `---` lines at the top of a skill, or nothing. It can go on in indented lines.
pub fn field(text: &str, name: &str) -> String {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim) != Some("---") {
        return String::new();
    }
    let mut lines = lines.take_while(|line| line.trim() != "---");
    let Some(first) = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(':')) else {
        return String::new();
    };
    let first = first.trim();
    let first = if first.starts_with(['>', '|']) { "" } else { first };
    let rest = lines.take_while(|line| line.starts_with([' ', '\t'])).map(str::trim);
    let whole = std::iter::once(first).chain(rest).collect::<Vec<_>>().join(" ");
    let whole = whole.trim();
    serde_json::from_str(whole).unwrap_or_else(|_| whole.trim_matches(['"', '\'']).to_owned())
}

fn first_line(path: &Path) -> Option<String> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?).read_line(&mut line).ok()?;
    Some(line)
}

/// A folder in `.kraken`, or nothing when it is not there yet.
fn folder(root: &Path, name: &str) -> Result<Option<PathBuf>, String> {
    let path = root.join(FOLDER).join(name);
    if !path.exists() {
        return Ok(None);
    }
    let real = path.canonicalize().map_err(|error| describe("open", FOLDER, &error))?;
    inside(root, FOLDER, &real)?;
    Ok(Some(real))
}

/// Made when the first thing is saved, so that only opening a project adds nothing to it.
fn created(root: &Path, name: &str) -> Result<PathBuf, String> {
    if let Some(folder) = folder(root, name)? {
        return Ok(folder);
    }
    let home = root.join(FOLDER);
    fs::create_dir_all(&home).map_err(|error| describe("create", FOLDER, &error))?;
    let real = home.canonicalize().map_err(|error| describe("create", FOLDER, &error))?;
    inside(root, FOLDER, &real)?;
    let ignored = real.join(".gitignore");
    if !ignored.exists() {
        fs::write(&ignored, IGNORED).map_err(|error| describe("create", FOLDER, &error))?;
    }
    fs::create_dir_all(real.join(name)).map_err(|error| describe("create", FOLDER, &error))?;
    folder(root, name)?.ok_or_else(|| format!("Could not create “{FOLDER}”."))
}

/// A file that is there and, after links are followed, inside the project.
fn existing(root: &Path, shelf: Shelf, name: &str) -> Result<PathBuf, String> {
    check(name)?;
    let folder = folder(root, shelf.folder())?.ok_or_else(|| format!("“{name}” does not exist."))?;
    let path = folder.join(format!("{name}{}", shelf.ending()));
    let real = path.canonicalize().map_err(|error| describe("open", name, &error))?;
    inside(root, name, &real)?;
    Ok(path)
}

/// Names come from the webview and become file names.
fn check(name: &str) -> Result<(), String> {
    let is_plain = !name.trim().is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && !name.contains(char::is_control);
    if is_plain { Ok(()) } else { Err(format!("“{name}” cannot be used as a name.")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kraken-home-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn keeps_chats_out_of_git_and_drawings_in() {
        let folder = Folder::new("git");
        assert!(list(&folder.0, Shelf::Chats).unwrap().is_empty());
        assert!(!folder.0.join(FOLDER).exists());
        write(&folder.0, Shelf::Chats, "one", "{\"title\":\"Hi\"}\n{}", None).unwrap();
        write(&folder.0, Shelf::Drawings, "Plan", "{}", None).unwrap();
        assert_eq!(list(&folder.0, Shelf::Chats).unwrap()[0].first_line.as_deref(), Some("{\"title\":\"Hi\"}\n"));
        let mut files = super::super::files::all(&folder.0);
        files.sort();
        assert_eq!(files, [".kraken/.gitignore", ".kraken/drawings/Plan.opendraw"]);
    }

    #[test]
    fn does_not_overwrite_what_changed() {
        let folder = Folder::new("version");
        write(&folder.0, Shelf::Drawings, "Plan", "1", None).unwrap();
        let before = read(&folder.0, Shelf::Drawings, "Plan").unwrap();
        write(&folder.0, Shelf::Drawings, "Plan", "by an agent", None).unwrap();
        let written = write(&folder.0, Shelf::Drawings, "Plan", "mine", Some(&before.version)).unwrap();
        assert_eq!(written, Written::Changed);
        write(&folder.0, Shelf::Drawings, "Other", "2", None).unwrap();
        assert!(rename(&folder.0, Shelf::Drawings, "Other", "Plan").is_err());
        rename(&folder.0, Shelf::Drawings, "Other", "New").unwrap();
        assert_eq!(read(&folder.0, Shelf::Drawings, "New").unwrap().text, "2");
    }

    #[test]
    fn opens_a_chat_of_any_size() {
        let folder = Folder::new("large");
        write(&folder.0, Shelf::Chats, "one", "", None).unwrap();
        write(&folder.0, Shelf::Notes, "one", "", None).unwrap();
        // Sparse, so it takes no room on the disk.
        for path in [".kraken/chats/one.jsonl", ".kraken/notes/one.json"] {
            File::options().write(true).open(folder.0.join(path)).unwrap().set_len(LARGEST + 1).unwrap();
        }
        assert_eq!(read(&folder.0, Shelf::Chats, "one").unwrap().text.len() as u64, LARGEST + 1);
        assert!(read(&folder.0, Shelf::Notes, "one").is_err());
    }

    #[test]
    fn never_leaves_the_folder() {
        let folder = Folder::new("leave");
        for name in ["../x", "a/b", "", ".hidden", "..", "a\\b"] {
            assert!(write(&folder.0, Shelf::Chats, name, "x", None).is_err(), "{name}");
            assert!(read(&folder.0, Shelf::Chats, name).is_err(), "{name}");
            assert!(move_to_trash(&folder.0, Shelf::Chats, name).is_err(), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_a_linked_folder_out() {
        let (folder, other) = (Folder::new("link"), Folder::new("link-other"));
        std::os::unix::fs::symlink(&other.0, folder.0.join(FOLDER)).unwrap();
        assert!(write(&folder.0, Shelf::Chats, "one", "x", None).is_err());
        assert!(!other.0.join("chats").exists());
    }

    #[test]
    fn finds_skills() {
        let folder = Folder::new("skills");
        let place = folder.0.join(".kraken/skills");
        for (id, text) in [
            ("b", "---\nname: b\ndescription: \"Does b\"\n---\nText"),
            ("a", "---\ndescription: >\n  Does a\n  well\nother: x\n---\n"),
            ("c", "No header"),
        ] {
            fs::create_dir_all(place.join(id)).unwrap();
            fs::write(place.join(id).join(SKILL_FILE), text).unwrap();
        }
        fs::create_dir_all(place.join("empty")).unwrap();
        let shared = folder.0.join(SHARED_SKILLS).join("a");
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join(SKILL_FILE), "---\ndescription: From others\n---\n").unwrap();
        let found = skills(&folder.0).unwrap();
        let found: Vec<_> = found.iter().map(|skill| (&*skill.id, &*skill.description)).collect();
        assert_eq!(found, [("a", "Does a well"), ("b", "Does b"), ("c", ""), ("a", "From others")]);
    }

    #[test]
    fn makes_a_skill_once() {
        let folder = Folder::new("make-skill");
        let words = "Says \"hi\": and # more";
        assert_eq!(make_skill(&folder.0, "greet", words, " Say hi. ").unwrap(), ".kraken/skills/greet");
        assert_eq!(skills(&folder.0).unwrap()[0].description, words);
        assert!(make_skill(&folder.0, "greet", "x", "y").is_err());
        assert!(make_skill(&folder.0, "../greet", "x", "y").is_err());
    }
}
