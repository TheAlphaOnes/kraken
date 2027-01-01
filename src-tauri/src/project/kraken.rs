//! The `.kraken` folder of a project: what KrakenCode keeps for it, as plain
//! files that are still there, and readable, without the app.

use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::files::{TextFile, Written, describe, inside, version};

pub const FOLDER: &str = ".kraken";
/// Only the app writes these, and it does so all the time.
pub const PRIVATE: [&str; 2] = [".kraken/chats", ".kraken/notes"];
/// After the id of a chat: the folder with its pictures and other attached files.
const FILES: &str = ".files";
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
    replace(&path, name, |file| file.write_all(text.as_bytes()).map(|()| true))?;
    saved(&path, name)
}

/// Saves a chat from its end: a new first line, the first `kept` lines after the old one as they are, then `lines`.
/// Changes nothing when the file is not that version any more, or has fewer lines.
pub fn append(
    root: &Path,
    name: &str,
    header: &str,
    kept: usize,
    lines: &str,
    expected: &str,
) -> Result<Written, String> {
    check(name)?;
    if header.contains('\n') {
        return Err(format!("Could not save “{name}”: its first line is broken."));
    }
    let Some(folder) = folder(root, Shelf::Chats.folder())? else { return Ok(Written::Changed) };
    let path = folder.join(format!("{name}{}", Shelf::Chats.ending()));
    if fs::metadata(&path).ok().map(|details| version(&details)).as_deref() != Some(expected) {
        return Ok(Written::Changed);
    }
    let source = existing(root, Shelf::Chats, name)?;
    let old = File::open(&source).map_err(|error| describe("open", name, &error))?;
    let Some((room, end)) = places(&old, kept).map_err(|error| describe("open", name, &error))? else {
        return Ok(Written::Changed);
    };
    if header.len() < room {
        // A long chat is saved many times, so only what changed is written. The copy shares the rest with the file
        // where the disk can do that, such as on every Mac.
        put(&path, name, |draft| {
            fs::copy(&source, draft)?;
            let mut draft = File::options().write(true).open(draft)?;
            draft.write_all(padded(header, room).as_bytes())?;
            draft.set_len(end)?;
            draft.seek(SeekFrom::Start(end))?;
            draft.write_all(lines.as_bytes())?;
            Ok(Some(draft))
        })?;
        return saved(&path, name);
    }
    let mut old = BufReader::with_capacity(1 << 16, old);
    replace(&path, name, |draft| {
        old.seek(SeekFrom::Start(room as u64))?;
        // With room to grow, so that the next saves need not move the lines.
        draft.write_all(padded(header, header.len() + header.len() / 4 + HEADER_ROOM).as_bytes())?;
        io::copy(&mut old.take(end - room as u64), draft)?;
        draft.write_all(lines.as_bytes())?;
        Ok(true)
    })?;
    saved(&path, name)
}

/// What a first line gets to grow in, at least.
const HEADER_ROOM: usize = 1024;

/// The first line with its end, in so many bytes. JSON allows spaces after it.
fn padded(header: &str, room: usize) -> String {
    format!("{header}{}\n", " ".repeat(room - header.len() - 1))
}

/// How long the first line is, and where the `kept` lines after it end. `None` when there are fewer.
fn places(file: &File, kept: usize) -> io::Result<Option<(usize, u64)>> {
    let mut lines = BufReader::with_capacity(1 << 16, file);
    if !copy_lines(&mut lines, &mut io::sink(), 1)? {
        return Ok(None);
    }
    let room = lines.stream_position()?;
    if !copy_lines(&mut lines, &mut io::sink(), kept)? {
        return Ok(None);
    }
    Ok(Some((room as usize, lines.stream_position()?)))
}

/// Copies so many whole lines, and tells whether there were as many. A line is never held in memory as a whole.
fn copy_lines(from: &mut impl BufRead, into: &mut impl Write, mut count: usize) -> io::Result<bool> {
    while count > 0 {
        let buffer = from.fill_buf()?;
        if buffer.is_empty() {
            return Ok(false);
        }
        let end = buffer.iter().position(|&byte| byte == b'\n');
        let length = end.map_or(buffer.len(), |end| end + 1);
        into.write_all(&buffer[..length])?;
        from.consume(length);
        count -= usize::from(end.is_some());
    }
    Ok(true)
}

fn saved(path: &Path, name: &str) -> Result<Written, String> {
    let details = fs::metadata(path).map_err(|error| describe("save", name, &error))?;
    Ok(Written::Saved { version: version(&details), size: details.len() })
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

/// Fills a draft beside a file and puts it in its place, so a crash cannot leave half a file.
/// False from `fill` changes nothing.
pub(super) fn replace(path: &Path, name: &str, fill: impl FnOnce(&mut File) -> io::Result<bool>) -> Result<bool, String> {
    put(path, name, |draft| {
        let mut open = File::options().read(true).write(true).create_new(true).open(draft)?;
        Ok(fill(&mut open)?.then_some(open))
    })
}

/// As `replace`, but `make` also makes the draft. Nothing is there before, and `None` changes nothing.
fn put(path: &Path, name: &str, make: impl FnOnce(&Path) -> io::Result<Option<File>>) -> Result<bool, String> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let draft = path.with_file_name(format!(".{file}.tmp"));
    let replaced = (|| {
        // A project can bring a link in the place of the draft, which must not be written through.
        match fs::remove_file(&draft) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let Some(open) = make(&draft)? else { return Ok(false) };
        open.sync_all()?;
        fs::rename(&draft, path)?;
        Ok(true)
    })();
    if !matches!(replaced, Ok(true)) {
        // What stays is a hidden draft, which the next save removes.
        let _ = fs::remove_file(&draft);
    }
    replaced.map_err(|error| describe("save", name, &error))
}

pub fn move_to_trash(root: &Path, shelf: Shelf, name: &str) -> Result<(), String> {
    check(name)?;
    // A link in the place of the folder is left alone.
    let files = if shelf == Shelf::Chats { chat_files(root, name).ok().flatten() } else { None };
    let delete = |path: PathBuf| {
        trash::delete(path).map_err(|error| format!("Could not move “{name}” to the Trash: {error}"))
    };
    let is_there = folder(root, shelf.folder())?
        .is_some_and(|folder| folder.join(format!("{name}{}", shelf.ending())).symlink_metadata().is_ok());
    // The chat goes first, so that a crash never leaves one without its pictures.
    if is_there || files.is_none() {
        delete(existing(root, shelf, name)?)?;
    }
    files.map_or(Ok(()), delete)
}

/// The folder with the files of a chat. A link in its place is refused, because it can lead anywhere.
fn chat_files(root: &Path, chat: &str) -> Result<Option<PathBuf>, String> {
    check(chat)?;
    let Some(chats) = folder(root, Shelf::Chats.folder())? else { return Ok(None) };
    let path = chats.join(format!("{chat}{FILES}"));
    match path.symlink_metadata() {
        Ok(details) if details.is_dir() => Ok(Some(path)),
        Ok(_) => Err(format!("“{chat}{FILES}” in “.kraken/chats” is not a folder. Move it away, and try again.")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(describe("open", chat, &error)),
    }
}

fn created_chat_files(root: &Path, chat: &str) -> Result<PathBuf, String> {
    check(chat)?;
    let path = created(root, Shelf::Chats.folder())?.join(format!("{chat}{FILES}"));
    match fs::create_dir(&path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(describe("create", chat, &error)),
        _ => {}
    }
    chat_files(root, chat)?.ok_or_else(|| format!("Could not create the files folder of “{chat}”."))
}

pub fn write_file(root: &Path, chat: &str, file: &str, bytes: &[u8]) -> Result<(), String> {
    check(file)?;
    let path = created_chat_files(root, chat)?.join(file);
    replace(&path, file, |open| open.write_all(bytes).map(|()| true))?;
    // A chat drops its own copy of the content after this, so it must really be there.
    if fs::read(&path).map_err(|error| describe("save", file, &error))? != bytes {
        return Err(format!("“{file}” was not saved whole. Try again."));
    }
    Ok(())
}

pub fn read_file(root: &Path, chat: &str, file: &str) -> Result<Vec<u8>, String> {
    check(file)?;
    let folder = chat_files(root, chat)?.ok_or_else(|| format!("“{file}” does not exist."))?;
    let path = folder.join(file);
    let details = path.symlink_metadata().map_err(|error| describe("open", file, &error))?;
    if !details.is_file() {
        return Err(format!("“{file}” is not a file."));
    }
    fs::read(path).map_err(|error| describe("open", file, &error))
}

/// Gives another chat, or the same one in another project, copies of the files. Links are not followed.
pub fn copy_files(root: &Path, chat: &str, into_root: &Path, into_chat: &str) -> Result<(), String> {
    let Some(source) = chat_files(root, chat)? else { return Ok(()) };
    let was_there = chat_files(into_root, into_chat)?.is_some();
    let target = created_chat_files(into_root, into_chat)?;
    let copied = (|| {
        for entry in fs::read_dir(&source).map_err(|error| describe("open", chat, &error))? {
            let entry = entry.map_err(|error| describe("open", chat, &error))?;
            let Ok(file) = entry.file_name().into_string() else { continue };
            // Drafts begin with a dot.
            if check(&file).is_err() || !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let mut from = File::open(entry.path()).map_err(|error| describe("open", &file, &error))?;
            replace(&target.join(&file), &file, |open| io::copy(&mut from, open).map(|_| true))?;
        }
        Ok(())
    })();
    if copied.is_err() && !was_there {
        // Only copies are in it. The error of the copy is the one to tell.
        let _ = fs::remove_dir_all(&target);
    }
    copied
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
pub(super) fn folder(root: &Path, name: &str) -> Result<Option<PathBuf>, String> {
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
pub(super) fn existing(root: &Path, shelf: Shelf, name: &str) -> Result<PathBuf, String> {
    check(name)?;
    let folder = folder(root, shelf.folder())?.ok_or_else(|| format!("“{name}” does not exist."))?;
    let path = folder.join(format!("{name}{}", shelf.ending()));
    let real = path.canonicalize().map_err(|error| describe("open", name, &error))?;
    inside(root, name, &real)?;
    Ok(path)
}

/// Names come from the webview and become file names.
pub(super) fn check(name: &str) -> Result<(), String> {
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
    fn keeps_the_files_of_a_chat() {
        let (folder, other) = (Folder::new("files"), Folder::new("files-other"));
        write(&folder.0, Shelf::Chats, "one", "{}", None).unwrap();
        write_file(&folder.0, "one", "a.png", b"picture").unwrap();
        assert_eq!(read_file(&folder.0, "one", "a.png").unwrap(), b"picture");
        assert_eq!(list(&folder.0, Shelf::Chats).unwrap().len(), 1);
        assert_eq!(super::super::files::all(&folder.0), [".kraken/.gitignore"]);
        copy_files(&folder.0, "one", &other.0, "one").unwrap();
        copy_files(&folder.0, "one", &folder.0, "two").unwrap();
        write_file(&folder.0, "one", "a.png", b"changed").unwrap();
        assert_eq!(read_file(&other.0, "one", "a.png").unwrap(), b"picture");
        assert_eq!(read_file(&folder.0, "two", "a.png").unwrap(), b"picture");
        copy_files(&folder.0, "none", &other.0, "none").unwrap();
    }

    #[test]
    fn takes_only_plain_names_for_files() {
        let folder = Folder::new("files-names");
        for name in ["../x", "a/b", "", ".hidden", "..", "a\\b", "c:x"] {
            assert!(write_file(&folder.0, "one", name, b"x").is_err(), "{name}");
            assert!(write_file(&folder.0, name, "a", b"x").is_err(), "{name}");
            assert!(read_file(&folder.0, "one", name).is_err(), "{name}");
            assert!(copy_files(&folder.0, "one", &folder.0, name).is_err() || chat_files(&folder.0, "one").unwrap().is_none());
        }
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_a_link_among_the_files() {
        use std::os::unix::fs::symlink;
        let (folder, other) = (Folder::new("files-link"), Folder::new("files-link-other"));
        fs::write(other.0.join("secret"), "secret").unwrap();
        write_file(&folder.0, "one", "a", b"x").unwrap();
        let chats = folder.0.join(".kraken/chats");
        symlink(other.0.join("secret"), chats.join("one.files/link")).unwrap();
        symlink(&other.0, chats.join("two.files")).unwrap();
        assert!(read_file(&folder.0, "one", "link").is_err());
        assert!(read_file(&folder.0, "two", "secret").is_err());
        assert!(write_file(&folder.0, "two", "a", b"x").is_err());
        assert!(copy_files(&folder.0, "two", &folder.0, "three").is_err());
        copy_files(&folder.0, "one", &folder.0, "three").unwrap();
        assert!(read_file(&folder.0, "three", "link").is_err());
        // Neither the draft nor the file is written through a link.
        symlink(other.0.join("secret"), chats.join("one.files/.b.tmp")).unwrap();
        symlink(other.0.join("secret"), chats.join("one.files/b")).unwrap();
        write_file(&folder.0, "one", "b", b"mine").unwrap();
        assert_eq!(fs::read_to_string(other.0.join("secret")).unwrap(), "secret");
    }

    fn version_of(written: Written) -> String {
        match written {
            Written::Saved { version, .. } => version,
            Written::Changed => panic!("not saved"),
        }
    }

    #[test]
    fn appends_after_the_kept_lines() {
        let folder = Folder::new("append");
        // Longer than the buffer of the reader.
        let long = "x".repeat(200_000);
        let text = format!("head\n{long}\ntwo\nthree\n");
        let first = version_of(write(&folder.0, Shelf::Chats, "one", &text, None).unwrap());
        let second = version_of(append(&folder.0, "one", "new head", 2, "3\n4\n", &first).unwrap());
        let file = read(&folder.0, Shelf::Chats, "one").unwrap();
        assert_eq!(file.version, second);
        let (head, rest) = file.text.split_once('\n').unwrap();
        assert_eq!((head.trim_end(), rest), ("new head", format!("{long}\ntwo\n3\n4\n").as_str()));
        // The next one has room, and moves nothing.
        let room = head.len();
        let second = version_of(append(&folder.0, "one", "größer", 2, "drei\n", &second).unwrap());
        let text = read(&folder.0, Shelf::Chats, "one").unwrap().text;
        let (head, rest) = text.split_once('\n').unwrap();
        assert_eq!((head.trim_end(), head.len(), rest), ("größer", room, format!("{long}\ntwo\ndrei\n").as_str()));
        let third = version_of(append(&folder.0, "one", "head", 0, "", &second).unwrap());
        assert_eq!(read(&folder.0, Shelf::Chats, "one").unwrap().text.trim_end(), "head");
        assert_eq!(append(&folder.0, "one", "h", 0, "", &first).unwrap(), Written::Changed);
        assert_eq!(append(&folder.0, "one", "h", 1, "", &third).unwrap(), Written::Changed);
        assert_eq!(append(&folder.0, "gone", "h", 0, "", &third).unwrap(), Written::Changed);
        assert_eq!(read(&folder.0, Shelf::Chats, "one").unwrap().text.trim_end(), "head");
        // A line that was cut off is not one to keep.
        let cut = version_of(write(&folder.0, Shelf::Chats, "cut", "head\nhalf", None).unwrap());
        assert_eq!(append(&folder.0, "cut", "h", 1, "", &cut).unwrap(), Written::Changed);
        assert_eq!(fs::read_dir(folder.0.join(".kraken/chats")).unwrap().count(), 2);
        assert!(append(&folder.0, "../one", "h", 0, "", &third).is_err());
        assert!(append(&folder.0, "one", "h\nh", 0, "", &third).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_append_through_a_link_out() {
        let (folder, other) = (Folder::new("append-link"), Folder::new("append-link-other"));
        write(&folder.0, Shelf::Chats, "one", "head\n", None).unwrap();
        fs::write(other.0.join("secret"), "secret\n").unwrap();
        let link = folder.0.join(".kraken/chats/two.jsonl");
        std::os::unix::fs::symlink(other.0.join("secret"), &link).unwrap();
        let version = version(&fs::metadata(&link).unwrap());
        assert!(append(&folder.0, "two", "h", 0, "", &version).is_err());
        assert_eq!(fs::read_to_string(other.0.join("secret")).unwrap(), "secret\n");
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
