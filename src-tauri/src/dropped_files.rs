//! What the user attaches to a message from outside the project: pictures dropped on the window, and folders. The page gets their paths, but it
//! may not read files outside the project, so only these can be read here.

use std::{collections::HashSet, fs, path::{Path, PathBuf}, sync::Mutex};

use tauri::{
    AppHandle, DragDropEvent, Manager, State, Window, WindowEvent, async_runtime::spawn_blocking, ipc::Response,
};
use tauri_plugin_dialog::DialogExt;

const LARGEST: u64 = 20 * 1024 * 1024;

#[derive(Default)]
pub struct DroppedFiles(Mutex<HashSet<PathBuf>>);

pub fn remember(window: &Window, event: &WindowEvent) {
    if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event
        && let Ok(mut known) = window.state::<DroppedFiles>().0.lock()
    {
        known.extend(paths.iter().cloned());
    }
}

impl DroppedFiles {
    /// Whether the user gave this path to the app.
    pub fn has(&self, path: &Path) -> bool {
        self.0.lock().is_ok_and(|known| known.contains(path))
    }
}

/// The bytes of a dropped file.
#[tauri::command]
pub async fn dropped_file_read(dropped: State<'_, DroppedFiles>, path: PathBuf) -> Result<Response, String> {
    if !dropped.0.lock().map_err(|error| error.to_string())?.contains(&path) {
        return Err("This file was not dropped on the window.".to_owned());
    }
    spawn_blocking(move || {
        let size = fs::metadata(&path).map_err(|error| error.to_string())?.len();
        if size > LARGEST {
            return Err("The file is larger than 20 MB.".to_owned());
        }
        fs::read(&path).map(Response::new).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Those of the dropped paths that are folders.
#[tauri::command]
pub async fn dropped_folders(dropped: State<'_, DroppedFiles>, paths: Vec<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let known = dropped.0.lock().map_err(|error| error.to_string())?.clone();
    spawn_blocking(move || paths.into_iter().filter(|path| known.contains(path) && path.is_dir()).collect())
        .await
        .map_err(|error| error.to_string())
}

/// Asks for a folder that a message names. The page only gets its path. Nothing after a cancel.
#[tauri::command]
pub async fn folder_choose(app: AppHandle, dropped: State<'_, DroppedFiles>) -> Result<Option<PathBuf>, String> {
    let dialog = app.dialog().file().set_title("Attach a folder");
    let choice = spawn_blocking(move || dialog.blocking_pick_folder()).await.map_err(|error| error.to_string())?;
    let choice = choice.map(|choice| choice.into_path().map_err(|error| error.to_string())).transpose()?;
    dropped.0.lock().map_err(|error| error.to_string())?.extend(choice.clone());
    Ok(choice)
}
