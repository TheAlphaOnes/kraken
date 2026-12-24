//! Tells the user that something waits for them, only while they are in another app.
//! A click opens the chat, so far on macOS. A development build sends in the name of the
//! terminal: a click on one of KrakenCode could start another copy that is installed.

use tauri::{AppHandle, Runtime, UserAttentionType, Window, command};

/// `chat` opens with a click. Without one it is a test, which also shows while the app is in front.
#[command]
pub async fn notify<R: Runtime>(
    app: AppHandle<R>,
    window: Window<R>,
    title: String,
    body: String,
    has_sound: bool,
    chat: Option<String>,
) -> Result<(), String> {
    if chat.is_some() && window.is_focused().map_err(|error| error.to_string())? {
        return Ok(());
    }
    // Moves the icon in the Dock once, or marks the one in the taskbar.
    window.request_user_attention(Some(UserAttentionType::Informational)).map_err(|error| error.to_string())?;
    show(app, window, title, body, has_sound, chat)
}

/// How many chats wait, on the icon of the app. A Focus of the system does not hide it.
#[command]
pub async fn notify_count<R: Runtime>(window: Window<R>, count: i64) -> Result<(), String> {
    // Windows has no number there.
    if cfg!(windows) {
        return Ok(());
    }
    window.set_badge_count((count > 0).then_some(count)).map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
fn show<R: Runtime>(
    app: AppHandle<R>,
    window: Window<R>,
    title: String,
    body: String,
    has_sound: bool,
    chat: Option<String>,
) -> Result<(), String> {
    use mac_notification_sys::{Notification, NotificationResponse, set_application};
    use tauri::Emitter;

    let name = if tauri::is_dev() { "com.apple.Terminal" } else { &app.config().identifier };
    // Only the first call sets it, and the others tell that it is set.
    let _ = set_application(name);
    // This waits until the user clicks it or it goes away.
    std::thread::spawn(move || {
        let mut notification = Notification::new();
        notification.title(&title).message(&body).wait_for_click(true);
        if has_sound {
            notification.sound("Glass");
        }
        match notification.send() {
            Ok(NotificationResponse::Click | NotificationResponse::ActionButton(_)) => {
                let shown = window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus());
                if let Err(error) = shown.and_then(|()| app.emit("notification-opened", chat)) {
                    eprintln!("could not open what a notification is about: {error}");
                }
            }
            Ok(_) => {}
            Err(error) => eprintln!("could not notify: {error}"),
        }
    });
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn show<R: Runtime>(
    app: AppHandle<R>,
    _: Window<R>,
    title: String,
    body: String,
    has_sound: bool,
    _: Option<String>,
) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;

    let mut notification = app.notification().builder().title(title).body(body);
    if has_sound {
        notification = notification.sound(if cfg!(windows) { "Default" } else { "message-new-instant" });
    }
    notification.show().map_err(|error| error.to_string())
}
