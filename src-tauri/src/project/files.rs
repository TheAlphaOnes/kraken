//! Reads and changes files inside the project folder, and nowhere else.
//! Paths come from the webview, so each one is checked here.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};

const LARGEST_FILE: u64 = 5 * 1024 * 1024;
const MOST_FILES: usize = 50_000;
/// Not part of the work, and confusing to edit.
const HIDDEN: [&str; 2] = [".git", ".DS_Store"];

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    /// From the project folder, with `/` between the parts.
    pub path: String,
    pub is_folder: bool,
}

#[derive(Debug, Serialize)]
pub struct TextFile {
    pub text: String,
    pub version: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Written {
    Saved { version: String, size: u64 },
    /// Something else changed the file since it was read.
    Changed,
}

/// The entries of one folder: folders first, then files, each by name.
pub fn entries(root: &Path, folder: &str) -> Result<Vec<Entry>, String> {
    let path = existing(root, folder)?;
    let mut entries: Vec<Entry> = fs::read_dir(&path)
        .map_err(|error| describe("open", folder, &error))?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if HIDDEN.contains(&name.as_str()) {
                return None;
            }
            let path = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
            // Follows links, so a linked folder can be opened.
            Some(Entry { name, path, is_folder: entry.path().is_dir() })
        })
        .collect();
    entries.sort_by_cached_key(|entry| (!entry.is_folder, entry.name.to_lowercase()));
    Ok(entries)
}

/// Every file that Git does not ignore.
pub fn all(root: &Path) -> Vec<String> {
    ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(|entry| entry.file_name().to_str().is_none_or(|name| !HIDDEN.contains(&name)))
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter_map(|entry| relative(root, entry.path()))
        .take(MOST_FILES)
        .collect()
}

pub fn read(root: &Path, file: &str) -> Result<TextFile, String> {
    let path = existing(root, file)?;
    let details = fs::metadata(&path).map_err(|error| describe("open", file, &error))?;
    if !details.is_file() {
        return Err(format!("“{file}” is not a file."));
    }
    if details.len() > LARGEST_FILE {
        return Err(format!("“{file}” is too large to edit here. The limit is 5 MB."));
    }
    let bytes = fs::read(&path).map_err(|error| describe("open", file, &error))?;
    if bytes.contains(&0) {
        return Err(format!("“{file}” is not a text file."));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("“{file}” is not in UTF-8, so editing it here could damage it."))?;
    Ok(TextFile { text, version: version(&details) })
}

/// The page cannot open files by itself, so it gets the whole picture as text.
pub fn picture(root: &Path, file: &str) -> Result<String, String> {
    let ending = file.rsplit('.').next().unwrap_or_default().to_lowercase();
    let kind = match ending.as_str() {
        "png" | "gif" | "webp" | "avif" | "bmp" => ending.as_str(),
        "jpg" | "jpeg" => "jpeg",
        "svg" => "svg+xml",
        _ => return Err(format!("“{file}” is not a picture.")),
    };
    let path = existing(root, file)?;
    let details = fs::metadata(&path).map_err(|error| describe("open", file, &error))?;
    if !details.is_file() || details.len() > LARGEST_FILE {
        return Err(format!("“{file}” is too large to show here. The limit is 5 MB."));
    }
    let bytes = fs::read(&path).map_err(|error| describe("open", file, &error))?;
    Ok(format!("data:image/{kind};base64,{}", STANDARD.encode(bytes)))
}

/// Saves a file. With a `version`, only when the file is still that version.
pub fn write(root: &Path, file: &str, text: &str, expected: Option<&str>) -> Result<Written, String> {
    let path = target(root, file)?;
    if let Some(expected) = expected {
        let current = fs::metadata(&path).ok().map(|details| version(&details));
        if current.as_deref() != Some(expected) {
            return Ok(Written::Changed);
        }
    }
    fs::write(&path, text).map_err(|error| describe("save", file, &error))?;
    let details = fs::metadata(&path).map_err(|error| describe("save", file, &error))?;
    Ok(Written::Saved { version: version(&details), size: details.len() })
}

pub fn create(root: &Path, path: &str, is_folder: bool) -> Result<(), String> {
    let place = target(root, path)?;
    let result = if is_folder {
        fs::create_dir(&place)
    } else {
        fs::File::create_new(&place).map(drop)
    };
    result.map_err(|error| describe("create", path, &error))
}

pub fn rename(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let source = target(root, from)?;
    let place = target(root, to)?;
    // A change of capitals only is the same file on most disks.
    let same = from.to_lowercase() == to.to_lowercase();
    if !same && place.symlink_metadata().is_ok() {
        return Err(format!("“{to}” already exists."));
    }
    fs::rename(source, place).map_err(|error| describe("rename", from, &error))
}

/// Copies a file next to itself. Returns the path of the copy.
pub fn duplicate(root: &Path, file: &str) -> Result<String, String> {
    let source = existing(root, file)?;
    if !source.is_file() {
        return Err(format!("“{file}” is not a file."));
    }
    let (folder, name) = file.rsplit_once('/').map_or(("", file), |(folder, name)| (folder, name));
    // A name that starts with its only dot, such as `.env`, has no ending.
    let (stem, ending) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    for number in 1..1000 {
        let count = if number == 1 { String::new() } else { format!(" {number}") };
        let copy = format!("{stem} copy{count}{ending}");
        let path = if folder.is_empty() { copy } else { format!("{folder}/{copy}") };
        let place = target(root, &path)?;
        if place.symlink_metadata().is_err() {
            fs::copy(&source, place).map_err(|error| describe("copy", file, &error))?;
            return Ok(path);
        }
    }
    Err(format!("There are too many copies of “{file}”."))
}

pub fn move_to_trash(root: &Path, path: &str) -> Result<(), String> {
    let place = target(root, path)?;
    trash::delete(place).map_err(|error| format!("Could not move “{path}” to the Trash: {error}"))
}

/// Removes a file for good, and the folders that are empty without it.
pub(super) fn remove(root: &Path, path: &str) -> Result<(), String> {
    if join(root, path)?.symlink_metadata().is_err() {
        return Ok(()); // Already gone.
    }
    let place = target(root, path)?;
    fs::remove_file(&place).map_err(|error| describe("remove", path, &error))?;
    let folders = place.ancestors().skip(1).take_while(|folder| *folder != root);
    // Stops at the first one that still has something in it.
    folders.map(fs::remove_dir).take_while(Result::is_ok).for_each(drop);
    Ok(())
}

/// The path from the project folder, with `/` between the parts.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> =
        path.strip_prefix(root).ok()?.components().map(|part| part.as_os_str().to_str()).collect();
    Some(parts?.join("/"))
}

/// A path that is there and, after links are followed, inside the project.
pub(super) fn existing(root: &Path, path: &str) -> Result<PathBuf, String> {
    let joined = join(root, path)?;
    let real = joined.canonicalize().map_err(|error| describe("open", path, &error))?;
    inside(root, path, &real)?;
    Ok(real)
}

/// A path to change. It may not exist yet, but its folder must.
fn target(root: &Path, path: &str) -> Result<PathBuf, String> {
    let joined = join(root, path)?;
    let (Some(folder), Some(name)) = (joined.parent(), joined.file_name()) else {
        return Err("Choose a file in the project.".into());
    };
    if path.is_empty() {
        return Err("Choose a file in the project.".into());
    }
    let folder = folder.canonicalize().map_err(|error| describe("find the folder of", path, &error))?;
    inside(root, path, &folder)?;
    let place = folder.join(name);
    // Writing to a link would change the file it points to.
    if let Ok(real) = place.canonicalize() {
        inside(root, path, &real)?;
    }
    Ok(place)
}

pub(super) fn join(root: &Path, path: &str) -> Result<PathBuf, String> {
    let plain = Path::new(path).components().all(|part| matches!(part, Component::Normal(_)));
    if plain { Ok(root.join(path)) } else { Err(outside(path)) }
}

pub fn inside(root: &Path, path: &str, real: &Path) -> Result<(), String> {
    if real.starts_with(root) { Ok(()) } else { Err(outside(path)) }
}

fn outside(path: &str) -> String {
    format!("“{path}” is outside the project folder.")
}

pub(super) fn version(details: &fs::Metadata) -> String {
    let changed = details.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    format!("{}-{}", changed.map_or(0, |time| time.as_nanos()), details.len())
}

pub fn describe(action: &str, path: &str, error: &io::Error) -> String {
    let reason = match error.kind() {
        io::ErrorKind::NotFound => "it does not exist".to_owned(),
        io::ErrorKind::AlreadyExists => "this name is already taken".to_owned(),
        io::ErrorKind::PermissionDenied => "you do not have permission".to_owned(),
        _ => error.to_string(),
    };
    format!("Could not {action} “{path}”: {reason}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kraken-{name}-{}", std::process::id()));
            fs::create_dir_all(path.join("root/src")).unwrap();
            fs::write(path.join("secret.txt"), "secret").unwrap();
            fs::write(path.join("root/b.txt"), "b").unwrap();
            fs::write(path.join("root/src/a.rs"), "a").unwrap();
            Self(path.canonicalize().unwrap())
        }

        fn root(&self) -> PathBuf {
            self.0.join("root")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn lists_folders_first() {
        let folder = Folder::new("list");
        let names: Vec<String> =
            entries(&folder.root(), "").unwrap().into_iter().map(|entry| entry.path).collect();
        assert_eq!(names, ["src", "b.txt"]);
        assert_eq!(entries(&folder.root(), "src").unwrap()[0].path, "src/a.rs");
    }

    #[test]
    fn finds_files_that_git_does_not_ignore() {
        let folder = Folder::new("all");
        fs::write(folder.root().join(".gitignore"), "b.txt").unwrap();
        let mut files = all(&folder.root());
        files.sort();
        assert_eq!(files, [".gitignore", "src/a.rs"]);
    }

    #[test]
    fn never_leaves_the_project() {
        let folder = Folder::new("leave");
        let root = folder.root();
        let secret = folder.0.join("secret.txt");
        for path in ["../secret.txt", "src/../../secret.txt", secret.to_str().unwrap()] {
            assert!(read(&root, path).is_err(), "{path}");
            assert!(write(&root, path, "x", None).is_err(), "{path}");
            assert!(create(&root, path, false).is_err(), "{path}");
            assert!(rename(&root, "b.txt", path).is_err(), "{path}");
            assert!(move_to_trash(&root, path).is_err(), "{path}");
        }
        assert!(move_to_trash(&root, "").is_err());
        assert_eq!(fs::read_to_string(secret).unwrap(), "secret");
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_links_out_of_the_project() {
        let folder = Folder::new("links");
        let root = folder.root();
        std::os::unix::fs::symlink(folder.0.join("secret.txt"), root.join("link")).unwrap();
        std::os::unix::fs::symlink(&folder.0, root.join("up")).unwrap();
        assert!(read(&root, "link").is_err());
        assert!(write(&root, "link", "x", None).is_err());
        assert!(write(&root, "up/new.txt", "x", None).is_err());
    }

    #[test]
    fn does_not_overwrite_newer_changes() {
        let folder = Folder::new("write");
        let root = folder.root();
        let before = read(&root, "b.txt").unwrap();
        fs::write(root.join("b.txt"), "changed elsewhere").unwrap();
        let written = write(&root, "b.txt", "mine", Some(&before.version)).unwrap();
        assert_eq!(written, Written::Changed);
        let current = read(&root, "b.txt").unwrap();
        assert_eq!(current.text, "changed elsewhere");
        assert!(matches!(
            write(&root, "b.txt", "mine", Some(&current.version)).unwrap(),
            Written::Saved { .. }
        ));
    }

    #[test]
    fn creates_and_renames_without_overwriting() {
        let folder = Folder::new("create");
        let root = folder.root();
        assert!(create(&root, "b.txt", false).is_err());
        create(&root, "new", true).unwrap();
        create(&root, "new/c.txt", false).unwrap();
        assert!(rename(&root, "new/c.txt", "b.txt").is_err());
        rename(&root, "new/c.txt", "c.txt").unwrap();
        assert_eq!(read(&root, "c.txt").unwrap().text, "");
    }

    #[test]
    fn duplicates_without_overwriting() {
        let folder = Folder::new("duplicate");
        let root = folder.root();
        fs::write(root.join(".env"), "x").unwrap();
        assert_eq!(duplicate(&root, "src/a.rs").unwrap(), "src/a copy.rs");
        assert_eq!(duplicate(&root, "src/a.rs").unwrap(), "src/a copy 2.rs");
        assert_eq!(duplicate(&root, ".env").unwrap(), ".env copy");
        assert_eq!(read(&root, "src/a copy 2.rs").unwrap().text, "a");
        assert!(duplicate(&root, "src").is_err());
        assert!(duplicate(&root, "../secret.txt").is_err());
    }

    #[test]
    fn refuses_files_that_are_not_text() {
        let folder = Folder::new("binary");
        fs::write(folder.root().join("x"), [1, 0, 2]).unwrap();
        fs::write(folder.root().join("y"), [0xff, 0xfe]).unwrap();
        assert!(read(&folder.root(), "x").is_err());
        assert!(read(&folder.root(), "y").is_err());
    }
}
