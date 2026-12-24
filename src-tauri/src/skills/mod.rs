//! Skills for the agents: what a project has, what skills.sh knows, and what
//! moves from there into the project. The page only names a skill. Rust looks up
//! the files, and never runs one.

mod catalog;
mod installed;
mod lock;
mod repository;

use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::{Mutex, PoisonError},
};

use catalog::{Audit, Listed};
use installed::{Added, New, ProjectSkill};
use repository::{Address, Library};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, async_runtime::spawn_blocking};

use crate::project::{
    Projects,
    files::describe,
    kraken::{self, SKILL_FILE, field},
};

/// The endings of files that can be run.
const SCRIPTS: [&str; 17] = [
    "sh", "bash", "zsh", "fish", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "php", "lua", "ps1", "bat", "cmd", "command",
];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillFile {
    path: String,
    size: u64,
    /// An agent could run it.
    is_script: bool,
}

/// Everything to know before a skill is added.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    name: String,
    description: String,
    /// The instructions, without the fields above them.
    text: String,
    files: Vec<SkillFile>,
    hash: String,
    license: Option<String>,
    /// Where the files are from. Missing for one that is read in the project.
    commit: Option<String>,
    folder: Option<String>,
}

fn details(folder: &Path) -> Result<Details, String> {
    let whole = fs::read(folder.join(SKILL_FILE)).map_err(|error| describe("open", SKILL_FILE, &error))?;
    let whole = String::from_utf8_lossy(&whole);
    let files = lock::files_in(folder)?.into_iter().map(|file| {
        let size = fs::metadata(&file.place).map_or(0, |details| details.len());
        SkillFile { is_script: is_script(&file.path, &file.place), path: file.path, size }
    });
    let license = field(&whole, "license");
    Ok(Details {
        name: field(&whole, "name"),
        description: field(&whole, "description"),
        text: without_fields(&whole).to_owned(),
        files: files.collect(),
        hash: lock::hash_folder(folder)?,
        license: Some(license).filter(|license| !license.is_empty()),
        commit: None,
        folder: None,
    })
}

fn without_fields(text: &str) -> &str {
    let Some(start) = text.trim_start_matches('\u{feff}').strip_prefix("---") else { return text };
    let mut position = 0;
    for line in start.split_inclusive('\n') {
        position += line.len();
        if line.trim() == "---" {
            return start[position..].trim_start();
        }
    }
    text
}

fn is_script(path: &str, place: &Path) -> bool {
    let ending = Path::new(path).extension().and_then(|ending| ending.to_str()).unwrap_or_default().to_lowercase();
    #[cfg(unix)]
    let can_run = {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(place).is_ok_and(|details| details.permissions().mode() & 0o111 != 0)
    };
    #[cfg(not(unix))]
    let can_run = false;
    let begins_as_one = || {
        let mut start = [0; 2];
        let read = fs::File::open(place).and_then(|mut file| std::io::Read::read_exact(&mut file, &mut start));
        read.is_ok() && start == *b"#!"
    };
    can_run || SCRIPTS.contains(&ending.as_str()) || begins_as_one()
}

/// The folder of a skill, as the `skills` program makes it from the name.
fn folder_name(name: &str) -> Result<String, String> {
    let lower = name.to_lowercase();
    let join = |is_kept: &dyn Fn(char) -> bool| {
        let mut folder = String::new();
        for letter in lower.chars() {
            if is_kept(letter) {
                folder.push(letter);
            } else if !folder.ends_with('-') {
                folder.push('-');
            }
        }
        folder.trim_matches(['.', '-']).to_owned()
    };
    let latin = join(&|letter| letter.is_ascii_alphanumeric() || "._".contains(letter));
    let has_letter = latin.contains(|letter: char| letter.is_ascii_alphanumeric());
    let folder = if has_letter { latin } else { join(&char::is_alphanumeric) };
    if folder.is_empty() || folder.len() > 255 {
        return Err(format!("“{name}” cannot be the name of a skill."));
    }
    Ok(folder)
}

/// For the names of drafts, which must not meet those of another program.
fn unique() -> Result<String, String> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn move_to_trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|error| format!("Could not move “{}” to the Trash: {error}", path.to_string_lossy()))
}

/// Two changes at once could each undo the other.
static CHANGES: Mutex<()> = Mutex::new(());

async fn work<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

/// The files of skills that the user looked at.
async fn with_library<T: Send + 'static>(
    app: &AppHandle,
    look: impl FnOnce(Library) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let home = app.path().app_cache_dir().map_err(|error| error.to_string())?.join("skills");
    work(move || look(Library::new(home)?)).await
}

#[tauri::command]
pub async fn skills_popular() -> Result<Vec<Listed>, String> {
    work(catalog::popular).await
}

#[tauri::command]
pub async fn skills_search(query: String) -> Result<Vec<Listed>, String> {
    work(move || catalog::search(&query)).await
}

#[tauri::command]
pub async fn skills_audits(source: String, skill: String) -> Result<Vec<Audit>, String> {
    let address = Address::new(&source, &skill)?;
    work(move || catalog::audits(&address)).await
}

#[tauri::command]
pub async fn skills_in_project(projects: State<'_, Projects>, project: String) -> Result<Vec<ProjectSkill>, String> {
    let root = projects.root(&project)?;
    work(move || installed::list(&root)).await
}

/// The ids of the skills that have a newer version in their repository.
#[tauri::command]
pub async fn skills_with_update(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
) -> Result<Vec<String>, String> {
    let root = projects.root(&project)?;
    with_library(&app, move |library| {
        let mut heads = HashMap::new();
        let mut found = Vec::new();
        for entry in installed::followed(&root)? {
            let id = repository::slug(&entry.name);
            // An older version of the other program did not write the commit.
            let (Some(before), Some(folder), Ok(address)) =
                (&entry.commit, &entry.folder, Address::new(&entry.source, &id))
            else {
                continue;
            };
            let source = address.repository;
            if !heads.contains_key(&source) {
                heads.insert(source.clone(), repository::head(&source)?);
            }
            let now = &heads[&source];
            if now != before && library.is_different(&source, folder, before, now)? {
                found.push(id);
            }
        }
        Ok(found)
    })
    .await
}

/// A skill of a repository, as it is now. Its files come to this computer, but not into a project.
#[tauri::command]
pub async fn skill_look(app: AppHandle, source: String, skill: String) -> Result<Details, String> {
    let address = Address::new(&source, &skill)?;
    with_library(&app, move |library| {
        let commit = repository::head(&address.repository)?;
        let snapshot = library.snapshot(&address, &commit)?;
        let known = details(&snapshot.files)?;
        Ok(Details { license: snapshot.license, commit: Some(commit), folder: Some(snapshot.folder), ..known })
    })
    .await
}

/// A skill of the project, by one of its folders.
#[tauri::command]
pub async fn skill_open(projects: State<'_, Projects>, project: String, path: String) -> Result<Details, String> {
    let root = projects.root(&project)?;
    work(move || details(&installed::folder(&root, &path)?)).await
}

/// Adds a skill as it is in the commit that the user saw.
#[tauri::command]
pub async fn skill_add(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    source: String,
    skill: String,
    commit: String,
    may_replace: bool,
) -> Result<Added, String> {
    let root = projects.root(&project)?;
    let address = Address::new(&source, &skill)?;
    if !repository::is_commit(&commit) {
        return Err("This version of the skill does not exist.".to_owned());
    }
    with_library(&app, move |library| {
        let snapshot = library.snapshot(&address, &commit)?;
        let new = New { address: &address, commit: &commit, folder: &snapshot.folder, files: &snapshot.files };
        let _turn = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        installed::add(&root, &new, may_replace, &move_to_trash)
    })
    .await
}

/// Moves a skill of the project to the Trash, with its copy in the other place.
#[tauri::command]
pub async fn skill_remove(projects: State<'_, Projects>, project: String, path: String) -> Result<(), String> {
    let root = projects.root(&project)?;
    work(move || {
        let _turn = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        installed::remove(&root, &path, &move_to_trash)
    })
    .await
}

/// Writes a skill of the user, and returns its folder.
#[tauri::command]
pub async fn skill_make(
    projects: State<'_, Projects>,
    project: String,
    name: String,
    description: String,
    text: String,
) -> Result<String, String> {
    let root = projects.root(&project)?;
    work(move || {
        let words = description.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() || text.trim().is_empty() {
            return Err("A skill needs to say what it is for and what to do.".to_owned());
        }
        kraken::make_skill(&root, &folder_name(&name)?, &words, &text)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kraken-skills-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }

        pub fn write(&self, path: &str, text: &str) {
            let place = self.0.join(path);
            fs::create_dir_all(place.parent().unwrap()).unwrap();
            fs::write(place, text).unwrap();
        }

        pub fn read(&self, path: &str) -> String {
            fs::read_to_string(self.0.join(path)).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn names_folders_as_the_other_program_does() {
        for (name, folder) in [
            ("PDF Merge & Split", "pdf-merge-split"), ("react:components", "react-components"), ("a_b.c", "a_b.c"),
            ("../../etc", "etc"), ("..", ""), ("代码 审查", "代码-审查"), ("---", ""), ("a/b", "a-b"),
        ] {
            assert_eq!(folder_name(name).unwrap_or_default(), folder, "{name}");
        }
    }

    #[test]
    #[ignore = "needs the network"]
    fn adds_a_real_skill() {
        let (home, root) = (Folder::new("real-home"), Folder::new("real"));
        let library = Library::new(home.0.clone()).unwrap();
        let address = Address::new("anthropics/skills", "pdf").unwrap();
        let commit = repository::head(&address.repository).unwrap();
        let snapshot = library.snapshot(&address, &commit).unwrap();
        let new = New { address: &address, commit: &commit, folder: &snapshot.folder, files: &snapshot.files };
        assert_eq!(installed::add(&root.0, &new, false, &|_| Err("nothing to discard".into())).unwrap(), Added::Added);
        let found = &installed::list(&root.0).unwrap()[0];
        println!("{found:?}\n{}", root.read("skills-lock.json"));
        assert!(!found.is_edited && found.places.len() == 2);
        assert_eq!(details(&root.0.join(&found.places[1])).unwrap().hash, details(&snapshot.files).unwrap().hash);
    }

    #[test]
    fn tells_what_is_in_a_skill() {
        let folder = Folder::new("details");
        folder.write("SKILL.md", "---\nname: x\ndescription: Does x\nlicense: MIT\n---\n\n# X\n---\n");
        folder.write("tools/run", "#!/bin/sh\n");
        folder.write("tools/a.PY", "print()");
        folder.write("notes.md", "---");
        let found = details(&folder.0).unwrap();
        assert_eq!((&*found.name, &*found.text, found.license.as_deref()), ("x", "# X\n---\n", Some("MIT")));
        let scripts: Vec<&str> = found.files.iter().filter(|file| file.is_script).map(|file| &*file.path).collect();
        assert_eq!(scripts, ["tools/a.PY", "tools/run"]);
        assert_eq!(without_fields("No fields"), "No fields");
        assert_eq!(without_fields("---\nnever ends"), "---\nnever ends");
    }
}
