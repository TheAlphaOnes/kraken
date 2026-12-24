//! Tells the user that something waits for them, only while they are in another app.

use tauri::{AppHandle, Runtime, UserAttentionType, Window, command};
use tauri_plugin_notification::NotificationExt;

#[command]
pub async fn notify<R: Runtime>(app: AppHandle<R>, window: Window<R>, title: String, body: String) -> Result<(), String> {
    if window.is_focused().map_err(|error| error.to_string())? {
        return Ok(());
    }
    // Moves the icon in the Dock once, or marks the one in the taskbar.
    window.request_user_attention(Some(UserAttentionType::Informational)).map_err(|error| error.to_string())?;
    app.notification().builder().title(title).body(body).show().map_err(|error| error.to_string())
}
