//! The file with the themes that people made or loaded. The webview reads and
//! writes its content, and never chooses which file that is.

use std::{fs, path::PathBuf, sync::Mutex};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, async_runtime::spawn_blocking};
use tauri_plugin_dialog::DialogExt;

use crate::saving;

const EVENT: &str = "themes-changed";
const FILE: &str = "themes.json";

/// Watches the file as long as it lives.
#[derive(Default)]
pub struct ThemeWatcher(Mutex<Option<RecommendedWatcher>>);

fn place(app: &AppHandle) -> Result<PathBuf, String> {
    let folder = app.path().app_config_dir().map_err(|error| error.to_string())?;
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    Ok(folder.join(FILE))
}

/// The content of the themes file, or nothing when there is no file yet.
#[tauri::command]
pub async fn themes_read(
    app: AppHandle,
    watcher: State<'_, ThemeWatcher>,
) -> Result<Option<String>, String> {
    let file = place(&app)?;
    let mut watcher = watcher.0.lock().map_err(|error| error.to_string())?;
    if watcher.is_none() {
        *watcher = Some(watch(app, &file).map_err(|error| error.to_string())?);
    }
    match fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Could not read the themes file: {error}")),
    }
}

#[tauri::command]
pub async fn themes_write(app: AppHandle, text: String) -> Result<(), String> {
    saving::write(&place(&app)?, &text).map_err(|error| format!("Could not save the themes: {error}"))
}

#[derive(Serialize)]
pub struct ThemeFile {
    /// Without the ending.
    name: String,
    text: String,
}

/// Asks for a theme file. Only its text goes to the webview. Nothing after a cancel.
#[tauri::command]
pub async fn themes_load(app: AppHandle) -> Result<Option<ThemeFile>, String> {
    let dialog = app.dialog().file().set_title("Load a theme").add_filter("Theme", &["json"]);
    spawn_blocking(move || {
        let Some(choice) = dialog.blocking_pick_file() else { return Ok(None) };
        let path = choice.into_path().map_err(|error| error.to_string())?;
        let text = fs::read_to_string(&path).map_err(|error| format!("Could not read this file: {error}"))?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Ok(Some(ThemeFile { name, text }))
    })
    .await
    .map_err(|error| error.to_string())?
}

// Watches the folder, because many editors replace the file when they save.
fn watch(app: AppHandle, file: &std::path::Path) -> notify::Result<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        let is_ours = event.paths.iter().any(|path| path.file_name().is_some_and(|name| name == FILE));
        if is_ours
            && !event.kind.is_access()
            && let Err(error) = app.emit(EVENT, ())
        {
            eprintln!("could not report a theme change: {error}");
        }
    })?;
    if let Some(folder) = file.parent() {
        watcher.watch(folder, RecursiveMode::NonRecursive)?;
    }
    Ok(watcher)
}
