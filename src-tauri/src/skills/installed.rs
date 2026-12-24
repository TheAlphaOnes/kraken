//! The skills in the folder of a project. One that is added goes to two places
//! as real files, because Claude looks in one and every other agent in the
//! other. The two are one skill for the user.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::Serialize;

use super::{
    lock::{self, Entry, Lock, files_in},
    repository::{Address, slug},
};
use crate::project::{
    files::{describe, inside},
    kraken::{SKILL_FILE, field},
};

/// The first one is where the lock file compares.
const PLACES: [&str; 2] = [".agents/skills", ".claude/skills"];
const OWN_PLACE: &str = ".kraken/skills";

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSkill {
    pub name: String,
    pub description: String,
    /// Its folders, from the folder of the project.
    pub places: Vec<String>,
    /// The repository that it came from, such as `owner/name`.
    pub source: Option<String>,
    pub skill_id: String,
    /// Its files are not as they were added.
    pub is_edited: bool,
    /// Its name and description are in front of an agent in every chat.
    pub is_always_read: bool,
}

/// What happened when a skill was added.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Added {
    Added,
    /// Something is there that would be lost. Nothing was changed.
    #[serde(rename_all = "camelCase")]
    Taken { is_edited: bool, source: Option<String> },
}

/// Moves something away for good or into the Trash.
pub type Discard<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

/// A new skill and what the lock file says about it.
pub struct New<'a> {
    pub address: &'a Address,
    pub commit: &'a str,
    /// In the repository.
    pub folder: &'a str,
    pub files: &'a Path,
}

pub fn list(root: &Path) -> Result<Vec<ProjectSkill>, String> {
    let lock = Lock::read(root)?;
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for place in PLACES {
        for name in names_in(root, place)? {
            found.entry(name.clone()).or_default().push(format!("{place}/{name}"));
        }
    }
    let shared = found.into_iter().map(|(name, places)| {
        let entry = lock.of(&name);
        let is_edited = entry.as_ref().is_some_and(|entry| !places.iter().all(|place| entry.matches(&root.join(place))));
        let entry = entry.filter(|entry| entry.is_on_github);
        let skill = read(root, &name, places);
        let skill_id = entry.as_ref().map_or_else(|| skill.skill_id.clone(), |entry| slug(&entry.name));
        ProjectSkill { source: entry.map(|entry| entry.source), skill_id, is_edited, is_always_read: true, ..skill }
    });
    let own = names_in(root, OWN_PLACE)?;
    let own = own.into_iter().map(|name| read(root, &name, vec![format!("{OWN_PLACE}/{name}")]));
    let mut skills: Vec<ProjectSkill> = shared.chain(own).collect();
    skills.sort_by_cached_key(|skill| skill.name.to_lowercase());
    Ok(skills)
}

fn read(root: &Path, folder: &str, places: Vec<String>) -> ProjectSkill {
    // The list also shows one that cannot be read, so that the user can remove it.
    let text = fs::read(root.join(&places[0]).join(SKILL_FILE)).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let name = Some(field(&text, "name")).filter(|name| !name.is_empty()).unwrap_or_else(|| folder.to_owned());
    ProjectSkill {
        skill_id: slug(&name),
        name,
        description: field(&text, "description"),
        places,
        source: None,
        is_edited: false,
        is_always_read: false,
    }
}

/// The folders with a skill in one place. Those that a link brings from outside the project are left out.
fn names_in(root: &Path, place: &str) -> Result<Vec<String>, String> {
    let Ok(folder) = root.join(place).canonicalize() else { return Ok(Vec::new()) };
    if !folder.starts_with(root) || !folder.is_dir() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(&folder).map_err(|error| describe("open", place, &error))?;
    let is_skill = |path: &Path| {
        path.join(SKILL_FILE).canonicalize().is_ok_and(|file| file.starts_with(root) && file.is_file())
    };
    let skills = entries.filter_map(Result::ok).filter(|entry| is_skill(&entry.path()));
    Ok(skills.filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| !name.starts_with('.')).collect())
}

/// The full path of one of the folders in the list.
pub fn folder(root: &Path, path: &str) -> Result<PathBuf, String> {
    let (place, name) = split(path)?;
    if !names_in(root, place)?.iter().any(|known| known == name) {
        return Err(format!("There is no skill in “{path}” any more."));
    }
    Ok(root.join(path))
}

fn split(path: &str) -> Result<(&str, &str), String> {
    let parts = path.rsplit_once('/').filter(|(place, _)| PLACES.contains(place) || *place == OWN_PLACE);
    parts.ok_or_else(|| format!("“{path}” is not the folder of a skill."))
}

/// Those that follow a repository, with what the lock file knows about them.
pub fn followed(root: &Path) -> Result<Vec<Entry>, String> {
    let is_there = |entry: &Entry| {
        super::folder_name(&entry.name).is_ok_and(|name| root.join(PLACES[0]).join(name).join(SKILL_FILE).is_file())
    };
    let entries = Lock::read(root)?.entries().into_iter();
    Ok(entries.filter(|entry| entry.is_on_github && entry.is_followed && is_there(entry)).collect())
}

/// Copies a skill into the project, or a newer version of it. Either both
/// places have it at the end or everything is as before.
pub fn add(root: &Path, new: &New, may_replace: bool, trash: Discard) -> Result<Added, String> {
    let text = fs::read_to_string(new.files.join(SKILL_FILE)).map_err(|error| describe("open", SKILL_FILE, &error))?;
    let title = field(&text, "name");
    let name = super::folder_name(&title)?;
    let hash = lock::hash_folder(new.files)?;
    let homes = homes(root)?;

    let entry = Lock::read(root)?.of(&name);
    let there: Vec<PathBuf> =
        homes.iter().map(|home| home.join(&name)).filter(|place| place.symlink_metadata().is_ok()).collect();
    let is_ours = |place: &PathBuf| entry.as_ref().is_some_and(|entry| entry.matches(place));
    let is_same_source =
        entry.as_ref().is_none_or(|entry| entry.is_on_github && entry.source == new.address.repository);
    let would_lose = !there.iter().all(is_ours) || !there.is_empty() && !is_same_source;
    if would_lose && !may_replace {
        let source = entry.as_ref().filter(|entry| entry.is_on_github).map(|entry| entry.source.clone());
        return Ok(Added::Taken { is_edited: entry.is_some() && is_same_source, source });
    }

    let mut moves = Vec::new();
    let done = homes
        .iter()
        .try_for_each(|home| {
            let one = Move::new(home, &name)?;
            let place = one.new_folder();
            moves.push(one);
            copy(new.files, &place)
        })
        .and_then(|()| moves.iter_mut().try_for_each(Move::swap))
        .and_then(|()| {
            lock::change(root, |lock| {
                // The same skill can have been there under a name with other capitals.
                if let Some(entry) = &entry {
                    lock.remove(&entry.name);
                }
                lock.set(&title, &new.address.repository, new.commit, new.folder, &hash);
            })
        });
    if let Err(error) = done {
        let undone: Vec<String> = moves.into_iter().rev().filter_map(|one| one.undo().err()).collect();
        return Err([vec![error], undone].concat().join(" "));
    }
    // What nobody changed can be loaded again, so only the rest goes to the Trash.
    let discard = if would_lose { trash } else { &delete };
    moves.into_iter().try_for_each(|one| one.finish(discard))?;
    Ok(Added::Added)
}

/// Takes a skill out of every place where it is, and out of the lock file.
pub fn remove(root: &Path, path: &str, trash: Discard) -> Result<(), String> {
    folder(root, path)?;
    let (place, name) = split(path)?;
    let places = if place == OWN_PLACE { &[OWN_PLACE][..] } else { &PLACES };
    let mut folders = Vec::new();
    for place in places {
        let Ok(home) = root.join(place).canonicalize() else { continue };
        // One that leads out of the project is not ours, and was not in the list either.
        let folder = home.join(name);
        if home.starts_with(root) && folder.symlink_metadata().is_ok() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders.iter().try_for_each(|folder| if folder.is_symlink() { delete(folder) } else { trash(folder) })?;
    let entry = if place == OWN_PLACE { None } else { Lock::read(root)?.of(name) };
    entry.map_or(Ok(()), |entry| lock::change(root, |lock| lock.remove(&entry.name)))
}

/// The two folders that hold skills, made when they are missing. One can be a
/// link to the other, but none may lead out of the project.
fn homes(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut homes: Vec<PathBuf> = Vec::new();
    for place in PLACES {
        let mut folder = root.to_owned();
        for part in place.split('/') {
            folder.push(part);
            match fs::create_dir(&folder) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                    return Err(describe("create", place, &error));
                }
                _ => {}
            }
            folder = folder.canonicalize().map_err(|error| describe("open", place, &error))?;
            inside(root, place, &folder)?;
        }
        if !homes.contains(&folder) {
            homes.push(folder);
        }
    }
    Ok(homes)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    for file in files_in(from)? {
        let place = to.join(&file.path);
        let folder = place.parent().unwrap_or(to);
        let copied = fs::create_dir_all(folder).and_then(|()| fs::copy(&file.place, &place).map(drop));
        copied.map_err(|error| describe("save", &file.path, &error))?;
    }
    Ok(())
}

fn delete(path: &Path) -> Result<(), String> {
    let is_folder = path.is_dir() && !path.is_symlink();
    let deleted = if is_folder { fs::remove_dir_all(path) } else { fs::remove_file(path) };
    deleted.map_err(|error| describe("remove", &path.to_string_lossy(), &error))
}

/// The exchange of one folder. What is new waits beside it, on the same disk.
struct Move {
    place: PathBuf,
    /// Never used again, because after a crash it can hold the only copy.
    work: PathBuf,
    name: String,
    has_new: bool,
}

impl Move {
    fn new(home: &Path, name: &str) -> Result<Self, String> {
        let work = home.join(format!(".kraken-{}", super::unique()?));
        let one = Self { place: home.join(name), work, name: name.to_owned(), has_new: false };
        let made = fs::create_dir_all(one.new_folder()).and_then(|()| fs::create_dir(one.work.join("old")));
        if let Err(error) = made {
            let _ = fs::remove_dir_all(&one.work);
            return Err(describe("create", name, &error));
        }
        Ok(one)
    }

    fn new_folder(&self) -> PathBuf {
        self.work.join("new").join(&self.name)
    }

    /// Keeps the name, so that the user finds it in the Trash.
    fn old_folder(&self) -> PathBuf {
        self.work.join("old").join(&self.name)
    }

    fn swap(&mut self) -> Result<(), String> {
        if self.place.symlink_metadata().is_ok() {
            fs::rename(&self.place, self.old_folder()).map_err(|error| describe("replace", &self.name, &error))?;
        }
        fs::rename(self.new_folder(), &self.place).map_err(|error| describe("save", &self.name, &error))?;
        self.has_new = true;
        Ok(())
    }

    fn undo(self) -> Result<(), String> {
        let old = self.old_folder();
        let has_old = old.symlink_metadata().is_ok();
        let undone = if self.has_new { fs::remove_dir_all(&self.place) } else { Ok(()) };
        let undone = undone.and_then(|()| if has_old { fs::rename(&old, &self.place) } else { Ok(()) });
        undone.map_err(|error| format!("What was there before is in “{}”: {error}.", self.work.to_string_lossy()))?;
        delete(&self.work)
    }

    fn finish(self, discard: Discard) -> Result<(), String> {
        let old = self.old_folder();
        if old.symlink_metadata().is_ok() {
            // A link holds nothing of its own.
            let gone = if old.is_symlink() { delete(&old) } else { discard(&old) };
            gone.map_err(|error| format!("The skill is there. The one from before is still in “{}”. {error}", old.to_string_lossy()))?;
        }
        delete(&self.work)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::Folder, *};

    const COMMIT: &str = "0123456789012345678901234567890123456789";

    /// A skill in the cache, as it is after a download.
    fn skill(name: &str, text: &str) -> Folder {
        let folder = Folder::new(name);
        folder.write("SKILL.md", &format!("---\nname: My Skill\ndescription: Does it\n---\n{text}"));
        folder.write("scripts/run.sh", "echo");
        folder
    }

    /// Has a folder in the project in place of the Trash.
    fn put(root: &Folder, files: &Folder, source: &str, may_replace: bool) -> Result<Added, String> {
        let address = Address::new(source, "my-skill").unwrap();
        let new = New { address: &address, commit: COMMIT, folder: "skills/mine", files: &files.0 };
        add(&root.0, &new, may_replace, &|path| {
            assert!(path.ends_with("my-skill"));
            let trash = root.0.join("trash");
            fs::create_dir_all(&trash).unwrap();
            let count = fs::read_dir(&trash).unwrap().count();
            fs::rename(path, trash.join(count.to_string())).map_err(|error| error.to_string())
        })
    }

    fn has_left_nothing(root: &Folder) -> bool {
        let is_work = |entry: fs::DirEntry| entry.file_name().to_string_lossy().starts_with(".kraken-");
        PLACES.iter().all(|place| !fs::read_dir(root.0.join(place)).unwrap().any(|entry| is_work(entry.unwrap())))
    }

    #[test]
    fn adds_updates_and_removes_both_places_as_one() {
        let (root, first, second) = (Folder::new("both"), skill("both-1", "one"), skill("both-2", "two"));
        assert_eq!(put(&root, &first, "a/b", false).unwrap(), Added::Added);
        for place in PLACES {
            let folder = root.0.join(place).join("my-skill");
            assert!(!folder.is_symlink() && !folder.join("SKILL.md").is_symlink());
            assert!(root.read(&format!("{place}/my-skill/SKILL.md")).ends_with("one"));
            assert_eq!(root.read(&format!("{place}/my-skill/scripts/run.sh")), "echo");
        }
        let [found] = &list(&root.0).unwrap()[..] else { panic!("one skill") };
        assert_eq!((found.name.as_str(), found.skill_id.as_str()), ("My Skill", "my-skill"));
        assert_eq!(found.places, [".agents/skills/my-skill", ".claude/skills/my-skill"]);
        assert_eq!(found.source.as_deref(), Some("a/b"));
        assert!(!found.is_edited && found.is_always_read);
        assert_eq!(followed(&root.0).unwrap()[0].commit.as_deref(), Some(COMMIT));

        assert_eq!(put(&root, &second, "a/b", false).unwrap(), Added::Added);
        assert!(root.read(".claude/skills/my-skill/SKILL.md").ends_with("two"));
        assert!(!root.0.join("trash").exists() && has_left_nothing(&root));

        remove(&root.0, ".agents/skills/my-skill", &delete).unwrap();
        assert!(list(&root.0).unwrap().is_empty());
        assert!(PLACES.iter().all(|place| !root.0.join(place).join("my-skill").exists()));
        assert!(Lock::read(&root.0).unwrap().entries().is_empty());
    }

    #[test]
    fn asks_before_it_replaces_changes() {
        let (root, first, second) = (Folder::new("edited"), skill("edited-1", "one"), skill("edited-2", "two"));
        put(&root, &first, "a/b", false).unwrap();
        root.write(".claude/skills/my-skill/SKILL.md", "mine");
        assert!(list(&root.0).unwrap()[0].is_edited);
        let taken = Added::Taken { is_edited: true, source: Some("a/b".into()) };
        assert_eq!(put(&root, &second, "a/b", false).unwrap(), taken);
        assert_eq!(root.read(".claude/skills/my-skill/SKILL.md"), "mine");
        assert_eq!(put(&root, &second, "a/b", true).unwrap(), Added::Added);
        assert_eq!(root.read("trash/1/SKILL.md"), "mine");
        assert!(!list(&root.0).unwrap()[0].is_edited && has_left_nothing(&root));
    }

    #[test]
    fn asks_before_it_replaces_what_others_made() {
        let (root, files) = (Folder::new("taken"), skill("taken-1", "one"));
        root.write(".claude/skills/my-skill/SKILL.md", "by hand");
        assert_eq!(put(&root, &files, "a/b", false).unwrap(), Added::Taken { is_edited: false, source: None });
        assert!(!root.0.join(".agents/skills/my-skill").exists());
        put(&root, &files, "a/b", true).unwrap();
        let from_other = Added::Taken { is_edited: false, source: Some("a/b".into()) };
        assert_eq!(put(&root, &files, "c/d", false).unwrap(), from_other);
    }

    #[test]
    fn a_failure_changes_nothing() {
        let (root, first, second) = (Folder::new("fail"), skill("fail-1", "one"), skill("fail-2", "two"));
        put(&root, &first, "a/b", false).unwrap();
        // The lock file is written last, so this fails after both folders moved.
        root.write("skills-lock.json.lock/x", "x");
        let before = root.read("skills-lock.json");
        assert!(put(&root, &second, "a/b", false).is_err());
        for place in PLACES {
            assert!(root.read(&format!("{place}/my-skill/SKILL.md")).ends_with("one"));
        }
        assert_eq!(root.read("skills-lock.json"), before);
        assert!(has_left_nothing(&root));
    }

    #[test]
    fn lists_what_is_not_from_the_site() {
        let root = Folder::new("own");
        assert!(list(&root.0).unwrap().is_empty());
        root.write(".kraken/skills/mine/SKILL.md", "---\nname: mine\ndescription: x\n---");
        root.write(".claude/skills/hand/SKILL.md", "No header");
        root.write(".claude/skills/empty/readme.md", "x");
        let found = list(&root.0).unwrap();
        let found: Vec<_> = found.iter().map(|skill| (&*skill.name, &*skill.places[0], skill.is_always_read)).collect();
        assert_eq!(found, [("hand", ".claude/skills/hand", true), ("mine", ".kraken/skills/mine", false)]);
        for path in ["src", ".claude/skills/../../src", ".claude/skills/empty", ".claude/skills/", "/etc/x"] {
            assert!(remove(&root.0, path, &delete).is_err(), "{path}");
        }
        remove(&root.0, ".kraken/skills/mine", &delete).unwrap();
        assert_eq!(list(&root.0).unwrap().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn never_writes_through_a_link_that_leads_out() {
        use std::os::unix::fs::symlink;
        let (root, other, files) = (Folder::new("out"), Folder::new("out-other"), skill("out-1", "one"));
        for link in [".agents", ".claude"] {
            symlink(&other.0, root.0.join(link)).unwrap();
            assert!(put(&root, &files, "a/b", true).is_err());
            assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0, "{link}");
            fs::remove_file(root.0.join(link)).unwrap();
        }
        other.write("hidden/SKILL.md", "x");
        fs::create_dir_all(root.0.join(".claude")).unwrap();
        symlink(&other.0, root.0.join(".claude/skills")).unwrap();
        assert!(put(&root, &files, "a/b", true).is_err());
        assert!(list(&root.0).unwrap().is_empty());
        assert!(!root.0.join("skills-lock.json").exists());
    }

    #[cfg(unix)]
    #[test]
    fn makes_real_files_of_the_links_of_others() {
        use std::os::unix::fs::symlink;
        let (root, files) = (Folder::new("links"), skill("links-1", "one"));
        put(&root, &files, "a/b", false).unwrap();
        let place = root.0.join(".claude/skills/my-skill");
        fs::remove_dir_all(&place).unwrap();
        symlink("../../.agents/skills/my-skill", &place).unwrap();
        assert_eq!(list(&root.0).unwrap().len(), 1);
        put(&root, &files, "a/b", false).unwrap();
        assert!(!place.is_symlink() && place.join("SKILL.md").is_file());
        // The whole folder as a link to the other one is one place.
        fs::remove_dir_all(root.0.join(".claude/skills")).unwrap();
        symlink("../.agents/skills", root.0.join(".claude/skills")).unwrap();
        put(&root, &files, "a/b", false).unwrap();
        assert!(has_left_nothing(&root));
        remove(&root.0, ".claude/skills/my-skill", &delete).unwrap();
        assert!(list(&root.0).unwrap().is_empty());
    }
}
