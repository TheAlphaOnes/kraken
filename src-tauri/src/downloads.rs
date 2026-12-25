//! Saves files the interface exports, such as drawings, to the Downloads folder.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

use tauri::{Manager, Runtime, Url, Webview, webview::DownloadEvent};

/// Builds the download handler. It returns whether a download may start.
pub fn handler<R: Runtime>() -> impl Fn(Webview<R>, DownloadEvent<'_>) -> bool + Send + Sync {
    // macOS does not report the saved path at the end, so it is kept from the start.
    let started: Mutex<HashMap<Url, PathBuf>> = Mutex::default();

    move |webview, event| {
        let mut started = started.lock().unwrap_or_else(|error| error.into_inner());
        match event {
            DownloadEvent::Requested { url, destination } => {
                // Only files the app made itself. Nothing is fetched from the network.
                if !matches!(url.scheme(), "blob" | "data") {
                    return false;
                }
                let Ok(folder) = webview.path().download_dir() else {
                    eprintln!("export failed: no Downloads folder");
                    return false;
                };
                let name = destination
                    .file_name()
                    .map_or_else(|| PathBuf::from("export"), PathBuf::from);
                *destination = free_path(&folder, &name, |path| path.exists());
                started.insert(url, destination.clone());
            }
            DownloadEvent::Finished { url, success, .. } => match started.remove(&url) {
                // Showing the file tells the user where it went.
                Some(path) if success => {
                    if let Err(error) = tauri_plugin_opener::reveal_item_in_dir(&path) {
                        eprintln!("could not show {}: {error}", path.display());
                    }
                }
                _ => eprintln!("export failed"),
            },
            _ => {}
        }
        true
    }
}

/// `drawing.png`, then `drawing (1).png` and so on, so no file is overwritten.
pub fn free_path(folder: &Path, name: &Path, is_taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = folder.join(name);
    if !is_taken(&first) {
        return first;
    }
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let extension = name
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    (1..)
        .map(|number| folder.join(format!("{stem} ({number}){extension}")))
        .find(|path| !is_taken(path))
        .expect("an unbounded range always reaches a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_free_name() {
        let path = free_path(Path::new("/d"), Path::new("a.png"), |_| false);
        assert_eq!(path, Path::new("/d/a.png"));
    }

    #[test]
    fn numbers_a_taken_name() {
        let taken = [PathBuf::from("/d/a.png"), PathBuf::from("/d/a (1).png")];
        let path = free_path(Path::new("/d"), Path::new("a.png"), |path| {
            taken.iter().any(|other| other == path)
        });
        assert_eq!(path, Path::new("/d/a (2).png"));
    }
}
