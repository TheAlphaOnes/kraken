//! Which worktree has its other side on which machine. The page only names the worktree.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use serde::{Deserialize, Serialize};

use crate::saving;

const FILE: &str = "machines.json";

/// A worktree here, and the folder on a machine where the agent of its chat works.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Place {
    /// The whole worktree, also when the project is a folder in it.
    pub top: PathBuf,
    pub machine: String,
    /// In the shared folder of the machine. All chats of a project share one repository there.
    pub project: String,
    pub name: String,
    /// The whole path there. `None` until something was sent.
    #[serde(default)]
    pub there: Option<String>,
    /// The chat is gone, but its folder could not be removed yet, because the machine did not answer.
    #[serde(default)]
    pub is_left: bool,
}

impl Place {
    pub fn folder(&self) -> String {
        format!("{}/{}", self.project, self.name)
    }

    /// What the machine had when both sides were the same. It is a commit in the repository here.
    pub fn mark(&self) -> String {
        format!("refs/kraken/machines/{}", self.name)
    }
}

#[derive(Default)]
struct Known {
    /// `None` until the app has read it.
    file: Option<PathBuf>,
    places: Vec<Place>,
    /// Only one at a time brings or sends files for a worktree.
    turns: Vec<(PathBuf, Arc<Mutex<()>>)>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known { file: None, places: Vec::new(), turns: Vec::new() });

fn known() -> MutexGuard<'static, Known> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Call it once, at the start.
pub fn restore(config: &Path) -> Result<(), String> {
    let file = config.join(FILE);
    let places = match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| format!("Could not read which chats work on a machine, from “{}”: {error}", file.display()))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("Could not read “{}”: {error}", file.display())),
    };
    let mut known = known();
    known.places = places;
    known.file = Some(file);
    Ok(())
}

pub fn all() -> Vec<Place> {
    known().places.clone()
}

/// Also for a folder in the worktree.
pub fn of(folder: &Path) -> Option<Place> {
    known().places.iter().find(|place| !place.is_left && folder.starts_with(&place.top)).cloned()
}

/// Adds it, or changes the one of the same worktree.
pub fn keep(place: Place) -> Result<(), String> {
    change(|places| {
        places.retain(|other| other.top != place.top || other.machine != place.machine);
        places.push(place);
    })
}

pub fn forget(place: &Place) -> Result<(), String> {
    change(|places| places.retain(|other| other.top != place.top || other.machine != place.machine))
}

fn change(work: impl FnOnce(&mut Vec<Place>)) -> Result<(), String> {
    let mut known = known();
    let Some(file) = known.file.clone() else {
        return Err("The app could not read which chats work on a machine, so it changes nothing. Restart the app.".to_owned());
    };
    let mut places = known.places.clone();
    work(&mut places);
    let text = serde_json::to_string_pretty(&places).map_err(|error| error.to_string())?;
    saving::write(&file, &text).map_err(|error| format!("Could not remember where the chat works: {error}"))?;
    known.places = places;
    Ok(())
}

/// Lock it while files go from one side to the other.
pub fn turn(top: &Path) -> Arc<Mutex<()>> {
    let mut known = known();
    if let Some((_, turn)) = known.turns.iter().find(|(other, _)| other == top) {
        return turn.clone();
    }
    let turn = Arc::<Mutex<()>>::default();
    known.turns.push((top.to_owned(), turn.clone()));
    turn
}
