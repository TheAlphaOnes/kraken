//! Starts a new project: an empty folder in a place that the user chose.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, State, async_runtime::spawn_blocking};
use tauri_plugin_dialog::DialogExt;

use super::{Contents, ProjectInfo, Projects, publish};

const PATIENCE: Duration = Duration::from_secs(10);
/// What most disks take.
const LONGEST_NAME: usize = 255;
/// Windows takes none of these, and a project can move to another computer.
const NOT_IN_NAMES: &str = "/\\:*?\"<>|";

/// Where a new project can go.
#[derive(Serialize)]
pub struct Place {
    path: String,
    name: String,
    /// The path as the user knows it, such as `~/Code`.
    shown: String,
}

#[derive(Serialize)]
pub struct Begun {
    project: ProjectInfo,
    /// Why it has no Git, although the user wanted it.
    problem: Option<String>,
}

/// The place of the last new project, the one of the open project, and those of the others. The
/// webview can only name one of these, so it cannot make a folder anywhere else.
fn places(state: &Contents) -> Vec<PathBuf> {
    let open = state.open.iter().map(|open| &open.root);
    let beside = open.chain(state.known.iter().rev()).filter(|root| **root != state.home).filter_map(|root| root.parent());
    let mut places: Vec<PathBuf> = Vec::new();
    for place in state.place.as_deref().into_iter().chain(beside) {
        if !places.iter().any(|known| known == place) && place.is_dir() {
            places.push(place.to_owned());
        }
    }
    places
}

fn describe(place: &Path, home: Option<&Path>) -> Place {
    let path = place.to_string_lossy().into_owned();
    let shown = match home.and_then(|home| place.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => Path::new("~").join(rest).to_string_lossy().into_owned(),
        None => path.clone(),
    };
    let name = place.file_name().map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
    Place { path, name, shown }
}

fn checked(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the project a name.".to_owned());
    }
    if name.starts_with('.') || name.ends_with('.') {
        return Err("The name cannot start or end with a dot.".to_owned());
    }
    if let Some(letter) = name.chars().find(|letter| letter.is_control() || NOT_IN_NAMES.contains(*letter)) {
        return Err(format!("The name of a folder cannot have “{}” in it.", letter.escape_debug()));
    }
    if name.len() > LONGEST_NAME {
        return Err("This name is too long for a folder.".to_owned());
    }
    Ok(name)
}

/// Never takes a folder that is already there.
fn make(place: &Path, name: &str) -> Result<PathBuf, String> {
    let name = checked(name)?;
    let folder = place.join(name);
    fs::create_dir(&folder).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => format!("“{name}” is already there. Take another name, or open that folder."),
        io::ErrorKind::NotFound => "This place is not there any more. Choose another one.".to_owned(),
        io::ErrorKind::PermissionDenied => "You may not make folders in this place. Choose another one.".to_owned(),
        _ => format!("Could not make the folder: {error}"),
    })?;
    Ok(folder)
}

/// A repository of its own, also when the place is in another one.
fn begin_git(folder: &Path) -> Result<(), String> {
    publish::run(folder, Some(PATIENCE), &["init"], b"").map(drop)
}

#[tauri::command]
pub async fn project_places(projects: State<'_, Projects>) -> Result<Vec<Place>, String> {
    let home = std::env::home_dir();
    Ok(places(&*projects.lock()?).iter().map(|place| describe(place, home.as_deref())).collect())
}

/// Asks for another place, which is the first one from then on. Nothing after a cancel.
#[tauri::command]
pub async fn project_choose_place(app: AppHandle, projects: State<'_, Projects>) -> Result<Option<Place>, String> {
    let dialog = app.dialog().file().set_title("Choose where the new project goes").set_can_create_directories(true);
    let choice = spawn_blocking(move || dialog.blocking_pick_folder()).await.map_err(|error| error.to_string())?;
    let Some(choice) = choice else { return Ok(None) };
    let place = choice.into_path().map_err(|error| error.to_string())?;
    let place = place.canonicalize().map_err(|error| format!("Could not open this folder: {error}"))?;
    projects.lock()?.place = Some(place.clone());
    projects.save(&app)?;
    Ok(Some(describe(&place, std::env::home_dir().as_deref())))
}

/// Makes the folder and adds it to the list. Agents may start in it, because nothing is in it
/// that the user did not ask for.
#[tauri::command]
pub async fn project_begin(
    app: AppHandle,
    projects: State<'_, Projects>,
    place: String,
    name: String,
    with_git: bool,
) -> Result<Begun, String> {
    let place = places(&*projects.lock()?).into_iter().find(|known| known == Path::new(&place));
    let place = place.ok_or("This place is not there any more. Choose another one.")?;
    projects.lock()?.place = Some(place.clone());
    let (folder, problem) = spawn_blocking(move || {
        let folder = make(&place, &name)?;
        let problem = if with_git { begin_git(&folder).err() } else { None };
        Ok::<_, String>((folder, problem))
    })
    .await
    .map_err(|error| error.to_string())??;
    let project = projects.add(&app, &folder)?;
    projects.trust(&app, PathBuf::from(&project.path))?;
    Ok(Begun { project, problem })
}

#[cfg(test)]
mod tests {
    use super::{super::Open, *};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kraken-begin-{name}-{}", std::process::id()));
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
    fn makes_a_folder_and_never_takes_one_that_is_there() {
        let place = Folder::new("make");
        let made = make(&place.0, "  My app ").unwrap();
        assert_eq!(made, place.0.join("My app"));
        fs::write(made.join("a.txt"), "a").unwrap();
        assert!(make(&place.0, "My app").unwrap_err().contains("already there"));
        assert!(made.join("a.txt").is_file());
        assert!(make(&place.0.join("gone"), "app").unwrap_err().contains("not there any more"));
    }

    #[test]
    fn a_name_cannot_lead_out_of_the_place() {
        let place = Folder::new("names");
        for name in ["", "  ", ".", "..", "../out", "/tmp/out", "a/b", "a\\b", ".hidden", "a\nb", "C:", &"a".repeat(300)] {
            assert!(make(&place.0, name).is_err(), "{name:?}");
        }
        assert_eq!(fs::read_dir(&place.0).unwrap().count(), 0);
        assert!(make(&place.0, "krakén-2.0 (neu)").is_ok());
    }

    #[test]
    fn has_a_repository_of_its_own_inside_another_one() {
        let outer = Folder::new("git");
        begin_git(&outer.0).unwrap();
        let made = make(&outer.0, "inner").unwrap();
        begin_git(&made).unwrap();
        assert!(made.join(".git").is_dir());
    }

    #[test]
    fn offers_the_last_place_and_those_beside_the_projects() {
        let root = Folder::new("places");
        let [work, play, home] = ["work", "play", "data/No project"].map(|name| root.0.join(name));
        for folder in [&work.join("a"), &work.join("b"), &play.join("c"), &home] {
            fs::create_dir_all(folder).unwrap();
        }
        let known = vec![work.join("a"), play.join("c"), work.join("b"), root.0.join("gone/d"), home.clone()];
        let mut state = Contents { known, home, ..Contents::default() };
        assert_eq!(places(&state), [work.clone(), play.clone()]);
        state.open = Some(Open { root: play.join("c"), _watcher: None });
        assert_eq!(places(&state), [play.clone(), work.clone()]);
        state.place = Some(work.clone());
        assert_eq!(places(&state), [work, play]);
    }

    #[test]
    fn shows_a_place_as_the_user_knows_it() {
        let shown = |path: &str| describe(Path::new(path), Some(Path::new("/Users/me"))).shown;
        assert_eq!(["/Users/me", "/Users/me/Code", "/Volumes/Disk"].map(shown), ["~", "~/Code", "/Volumes/Disk"]);
    }
}
