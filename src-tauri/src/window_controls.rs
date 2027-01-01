use std::{thread, time::Duration};

use tauri::{Manager, WebviewWindow, window::Color};

use crate::performance;

/// A page that fails must not leave the user without a window.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// The page calls this when it has its theme. A page that loads again changes nothing for a window in the back.
#[tauri::command]
pub fn show_window(window: WebviewWindow, background: Color) -> Result<(), String> {
    window.set_background_color(Some(background)).map_err(|error| error.to_string())?;
    show(&window).map_err(|error| error.to_string())
}

fn show(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible()? {
        return Ok(());
    }
    window.show()?;
    performance::started(window.app_handle());
    window.set_focus()
}

pub fn show_at_last(window: WebviewWindow) {
    thread::spawn(move || {
        thread::sleep(LONGEST_WAIT);
        if let Err(error) = show(&window) {
            eprintln!("could not show the window: {error}");
        }
    });
}

/// Shows or hides the macOS window buttons. Other systems keep their own frame.
#[tauri::command]
pub fn set_window_controls_visible(window: WebviewWindow, visible: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let target = window.clone();
        window
            .run_on_main_thread(move || {
                if let Err(error) = set_buttons_hidden(&target, !visible) {
                    eprintln!("could not update the window buttons: {error}");
                }
            })
            .map_err(|error| error.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, visible);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn set_buttons_hidden(window: &WebviewWindow, hidden: bool) -> tauri::Result<()> {
    use objc2_app_kit::{NSWindow, NSWindowButton};

    let pointer = window.ns_window()?.cast::<NSWindow>();
    // SAFETY: Tauri returns the live NSWindow of `window`, which outlives this
    // call, and the caller runs it on the main thread, as AppKit requires.
    let ns_window = unsafe { &*pointer };

    // Hide the title bar around the buttons, not the buttons. AppKit moves
    // buttons that are shown again back to its own default position.
    let title_bar = ns_window
        .standardWindowButton(NSWindowButton::CloseButton)
        // SAFETY: Reads the view tree on the main thread.
        .and_then(|button| unsafe { button.superview() })
        .and_then(|view| unsafe { view.superview() });
    if let Some(title_bar) = title_bar {
        title_bar.setHidden(hidden);
    }
    Ok(())
}
