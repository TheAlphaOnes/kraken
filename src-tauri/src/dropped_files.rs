//! Pictures that the user drops on the window. The page gets their paths, but it
//! may not read files outside the project, so only these can be read here.

use std::{collections::HashSet, fs, path::PathBuf, sync::Mutex};

use tauri::{
    DragDropEvent, Manager, State, Window, WindowEvent, async_runtime::spawn_blocking, ipc::Response,
};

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
