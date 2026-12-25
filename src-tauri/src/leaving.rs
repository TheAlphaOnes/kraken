//! The end of the app. The page saves what it holds first, because once the
//! app ends nothing reaches the disk any more.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

use tauri::{AppHandle, Emitter, Manager, State, Window, WindowEvent, command};

/// A page that hangs must not keep the app open.
const PATIENCE: Duration = Duration::from_secs(2);

/// Counts each wish to leave and each answer of the page, so that an old wish ends nothing.
#[derive(Default)]
pub struct Leaving(AtomicU64);

/// The page has saved everything.
#[command]
pub fn leave_now(app: AppHandle) {
    app.exit(0);
}

/// The page is there, and asks the user first because something still runs.
#[command]
pub fn leave_later(leaving: State<'_, Leaving>) {
    leaving.0.fetch_add(1, Ordering::Relaxed);
}

/// Starts the app again, as if the user opened it anew.
#[command]
pub fn restart_app(app: AppHandle) {
    app.restart();
}

fn leave(app: &AppHandle) {
    let wish = app.state::<Leaving>().0.fetch_add(1, Ordering::Relaxed) + 1;
    if let Err(error) = app.emit("leaving", ()) {
        eprintln!("could not tell the page that the app ends: {error}");
        app.exit(0);
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(PATIENCE);
        if app.state::<Leaving>().0.load(Ordering::Relaxed) == wish {
            app.exit(0);
        }
    });
}

/// The app has one window and ends with it.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        leave(window.app_handle());
    }
}

/// The Quit of macOS ends the program without a word, so this one takes its place.
#[cfg(target_os = "macos")]
pub fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem, MenuItemKind, WINDOW_SUBMENU_ID};

    let menu = Menu::default(app)?;
    for item in menu.items()? {
        let MenuItemKind::Submenu(part) = item else { continue };
        // Both have an item that closes the window with Cmd+W, before a page of the web sees the key.
        if part.id() == WINDOW_SUBMENU_ID {
            if let Some(last) = part.items()?.len().checked_sub(1) {
                part.remove_at(last)?;
            }
        } else if part.text()? == "File" {
            while part.remove_at(0)?.is_some() {}
            part.append(&MenuItem::with_id(app, CLOSE, "Close", true, Some("Cmd+W"))?)?;
        }
    }
    if let Some(MenuItemKind::Submenu(own)) = menu.items()?.first() {
        if let Some(last) = own.items()?.len().checked_sub(1) {
            own.remove_at(last)?;
        }
        let title = format!("Quit {}", app.package_info().name);
        own.append(&MenuItem::with_id(app, QUIT, title, true, Some("Cmd+Q"))?)?;
    }
    Ok(menu)
}

#[cfg(target_os = "macos")]
pub fn on_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    if event.id() == QUIT || (event.id() == CLOSE && !crate::web_pages::take_key(app, "KeyW")) {
        leave(app);
    }
}

#[cfg(target_os = "macos")]
const QUIT: &str = "quit-after-saving";
#[cfg(target_os = "macos")]
const CLOSE: &str = "close-page-or-window";
