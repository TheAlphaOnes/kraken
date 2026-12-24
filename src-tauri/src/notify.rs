//! Tells the user that something waits for them, only while they are in another app.
//! A development build sends in the name of the terminal, because the system does not know it.

use tauri::{AppHandle, Runtime, UserAttentionType, Window, command};
use tauri_plugin_notification::NotificationExt;

#[cfg(target_os = "macos")]
const SOUND: &str = "Glass";
#[cfg(windows)]
const SOUND: &str = "Default";
#[cfg(not(any(windows, target_os = "macos")))]
const SOUND: &str = "message-new-instant";

/// `is_test` shows it also while the app is in front.
#[command]
pub async fn notify<R: Runtime>(
    app: AppHandle<R>,
    window: Window<R>,
    title: String,
    body: String,
    has_sound: bool,
    is_test: bool,
) -> Result<(), String> {
    if !is_test && window.is_focused().map_err(|error| error.to_string())? {
        return Ok(());
    }
    // Moves the icon in the Dock once, or marks the one in the taskbar.
    window.request_user_attention(Some(UserAttentionType::Informational)).map_err(|error| error.to_string())?;
    let mut notification = app.notification().builder().title(title).body(body);
    if has_sound {
        notification = notification.sound(SOUND);
    }
    notification.show().map_err(|error| error.to_string())
}
