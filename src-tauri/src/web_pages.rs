//! Pages of the web that the user opens, in the engine of the system. Each one is a view of its own on top of the
//! window, made with `wry` and not with Tauri, so it has no way to the commands of the app.

use std::{
    cell::RefCell,
    collections::HashMap,
    net::{TcpStream, ToSocketAddrs},
    path::PathBuf,
    sync::mpsc,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Url, Webview, async_runtime::spawn_blocking, command};
use wry::{
    NewWindowResponse, PageLoadEvent, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

use crate::downloads::free_path;

const WINDOW: &str = "main";
const EVENT: &str = "web-page";
const PATIENCE: Duration = Duration::from_secs(6);
/// Keeps the logins of the pages apart from what the app itself stores.
#[cfg(target_os = "macos")]
const STORE: [u8; 16] = *b"kraken-web-pages";

/// While a page has the focus, the app gets no keys. These are the ones that a browser keeps for itself too.
const KEYS: [&str; 13] = [
    "Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Comma", "KeyL", "KeyR", "KeyT", "KeyW", "BracketLeft",
    "BracketRight",
];

struct Page {
    view: WebView,
    is_shown: bool,
}

thread_local! {
    /// Only the main thread may touch them.
    static PAGES: RefCell<HashMap<String, Page>> = RefCell::default();
    static CONTEXT: RefCell<Option<WebContext>> = const { RefCell::new(None) };
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Told {
    Loading { url: String },
    Loaded { url: String },
    Title { title: String },
    /// A link that wants a window of its own.
    Wanted { url: String },
    Key { code: String },
    Problem { message: String },
}

#[derive(Clone, Serialize)]
struct Event {
    id: String,
    #[serde(flatten)]
    told: Told,
}

/// In the pixels of the page of the app.
#[derive(Clone, Copy, Deserialize)]
pub struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl From<Place> for Rect {
    fn from(place: Place) -> Self {
        Self {
            position: LogicalPosition::new(place.x, place.y).into(),
            size: LogicalSize::new(place.width.max(1.0), place.height.max(1.0)).into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// Also of a page that changes its address without loading. `None` after a load that failed.
    url: Option<String>,
    can_go_back: bool,
    can_go_forward: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Back,
    Forward,
    Reload,
}

/// Runs `work` where the pages are, and waits for its answer elsewhere.
async fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (sender, answer) = mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || drop(sender.send(work(&handle)))).map_err(|error| error.to_string())?;
    spawn_blocking(move || answer.recv())
        .await
        .map_err(|error| error.to_string())?
        .map_err(|_| "The page did not answer.".to_owned())?
}

fn with_pages<T>(work: impl FnOnce(&mut HashMap<String, Page>) -> Result<T, String>) -> Result<T, String> {
    PAGES.with(|pages| work(&mut *pages.try_borrow_mut().map_err(|_| "Another page is still opening.")?))
}

fn with_page<T>(id: &str, work: impl FnOnce(&WebView) -> wry::Result<T>) -> Result<T, String> {
    with_pages(|pages| {
        let page = pages.get(id).ok_or("This page is not open.")?;
        work(&page.view).map_err(|error| error.to_string())
    })
}

/// Only what is on the web. Not files, and not the schemes that open other apps.
fn web_address(text: &str) -> Result<Url, String> {
    let url = Url::parse(text).map_err(|_| "This is not an address of a page.")?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err("Only http and https pages can be opened.".to_owned());
    }
    Ok(url)
}

/// Where a page may go by itself. `about`, `blob` and `data` are its own frames.
fn may_go(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https" | "about" | "blob" | "data"))
}

/// Makes the page, hidden. Tells `false` when it was there already, as after a reload of the app's own page.
#[command]
pub async fn web_open(app: AppHandle, id: String, url: String) -> Result<bool, String> {
    let url = web_address(&url)?;
    on_main(&app, move |app| {
        if with_pages(|pages| Ok(pages.contains_key(&id)))? {
            return Ok(false);
        }
        // Not inside `with_pages`: on Windows, other work can run on this thread meanwhile.
        let view = build(app, &id, &url)?;
        with_pages(|pages| Ok(drop(pages.insert(id, Page { view, is_shown: false }))))?;
        Ok(true)
    })
    .await
}

fn tell(app: &AppHandle, id: &str, told: Told) {
    if let Err(error) = app.emit_to(WINDOW, EVENT, Event { id: id.to_owned(), told }) {
        eprintln!("could not tell about a page: {error}");
    }
}

fn build(app: &AppHandle, id: &str, url: &Url) -> Result<WebView, String> {
    let window = app.get_webview_window(WINDOW).ok_or("The window is gone.")?;
    let folder = app.path().app_local_data_dir().map_err(|error| error.to_string())?.join("web-pages");
    let tell = {
        let (app, id) = (app.clone(), id.to_owned());
        move |told| tell(&app, &id, told)
    };
    CONTEXT.with(|context| {
        let mut context = context.try_borrow_mut().map_err(|_| "Another page is still opening.")?;
        let context = context.get_or_insert_with(|| WebContext::new(Some(folder)));
        let builder = WebViewBuilder::new_with_web_context(context)
            .with_url(url.as_str())
            .with_visible(false)
            .with_focused(false)
            .with_devtools(true)
            .with_back_forward_navigation_gestures(true)
            .with_bounds(Rect::from(Place { x: 0.0, y: 0.0, width: 800.0, height: 600.0 }))
            .with_navigation_handler(|url| may_go(&url))
            // Without a handler, macOS gives the camera and the microphone to every page.
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_initialization_script_for_main_only(key_script(), true)
            .with_ipc_handler({
                let tell = tell.clone();
                // Any page can send this, so it is never more than one of the known keys.
                move |request| {
                    if let Some(code) = known_key(request.body()) {
                        tell(Told::Key { code: code.to_owned() });
                    }
                }
            })
            .with_document_title_changed_handler({
                let tell = tell.clone();
                move |title| tell(Told::Title { title })
            })
            .with_on_page_load_handler({
                let tell = tell.clone();
                move |event, url| {
                    tell(match event {
                        PageLoadEvent::Started => Told::Loading { url },
                        PageLoadEvent::Finished => Told::Loaded { url },
                    });
                }
            })
            .with_new_window_req_handler({
                let tell = tell.clone();
                move |url, _| {
                    if web_address(&url).is_ok() {
                        tell(Told::Wanted { url });
                    }
                    NewWindowResponse::Deny
                }
            })
            .with_download_started_handler({
                let (app, tell) = (app.clone(), tell.clone());
                move |_, destination| match app.path().download_dir() {
                    Ok(folder) => {
                        let name = destination.file_name().map_or_else(|| PathBuf::from("download"), PathBuf::from);
                        *destination = free_path(&folder, &name, |path| path.exists());
                        // Nothing else comes: the page before it stays.
                        tell(Told::Loaded { url: String::new() });
                        true
                    }
                    Err(error) => {
                        tell(Told::Problem { message: format!("There is no Downloads folder: {error}") });
                        false
                    }
                }
            })
            .with_download_completed_handler(move |url, _, is_done| {
                if !is_done {
                    tell(Told::Problem { message: format!("The download failed: {url}") });
                }
            });
        #[cfg(target_os = "macos")]
        let builder = wry::WebViewBuilderExtDarwin::with_data_store_identifier(builder, STORE);
        attach(builder, &window).map_err(|error| format!("The page could not be opened: {error}"))
    })
}

#[cfg(not(target_os = "macos"))]
fn attach(builder: WebViewBuilder, window: &tauri::WebviewWindow) -> Result<WebView, String> {
    builder.build_as_child(window).map_err(|error| error.to_string())
}

/// The view that Tauri names is not in the window any more: `wry` put its own in the place of it.
#[cfg(target_os = "macos")]
fn attach(builder: WebViewBuilder, window: &tauri::WebviewWindow) -> Result<WebView, String> {
    use std::ptr::NonNull;

    use objc2_app_kit::{NSView, NSWindow};
    use wry::raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};

    struct Content(NonNull<NSView>);
    impl HasWindowHandle for Content {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let handle = RawWindowHandle::AppKit(AppKitWindowHandle::new(self.0.cast()));
            // SAFETY: `attach` keeps the view alive for as long as this is used.
            Ok(unsafe { WindowHandle::borrow_raw(handle) })
        }
    }

    let pointer = window.ns_window().map_err(|error| error.to_string())?.cast::<NSWindow>();
    // SAFETY: Tauri returns the live NSWindow of `window`, and this runs on the main thread.
    let content = unsafe { &*pointer }.contentView().ok_or("The window is empty.")?;
    builder.build_as_child(&Content(NonNull::from(&*content))).map_err(|error| error.to_string())
}

/// Sends the keys of the app to it, before the page can use them.
fn key_script() -> String {
    let main = if cfg!(target_os = "macos") { "event.metaKey && !event.ctrlKey" } else { "event.ctrlKey && !event.metaKey" };
    let keys = serde_json::json!(KEYS);
    format!(
        "(() => {{ const send = window.ipc.postMessage.bind(window.ipc); const keys = {keys};
        window.addEventListener('keydown', (event) => {{
            if (!event.isTrusted || !({main}) || event.altKey || event.shiftKey || !keys.includes(event.code)) return;
            event.preventDefault(); event.stopImmediatePropagation();
            if (!event.repeat) send(event.code);
        }}, true); }})();"
    )
}

fn known_key(code: &str) -> Option<&'static str> {
    KEYS.into_iter().find(|key| *key == code)
}

/// Shows one page at a place and hides the others, or hides all.
#[command]
pub async fn web_show(app: AppHandle, id: Option<String>, place: Option<Place>) -> Result<(), String> {
    on_main(&app, move |app| {
        let has_left = with_pages(|pages| {
            let mut has_left = false;
            for (name, page) in pages.iter_mut() {
                let is_wanted = place.filter(|_| Some(name) == id.as_ref());
                if let Some(place) = is_wanted {
                    page.view.set_bounds(place.into()).map_err(|error| error.to_string())?;
                }
                if page.is_shown != is_wanted.is_some() {
                    page.view.set_visible(is_wanted.is_some()).map_err(|error| error.to_string())?;
                    page.is_shown = is_wanted.is_some();
                    has_left |= !page.is_shown;
                }
            }
            Ok(has_left)
        })?;
        // A hidden page would keep the keys.
        if has_left { focus_app(app) } else { Ok(()) }
    })
    .await
}

fn focus_app(app: &AppHandle) -> Result<(), String> {
    let window = app.get_webview_window(WINDOW).ok_or("The window is gone.")?;
    AsRef::<Webview>::as_ref(&window).set_focus().map_err(|error| error.to_string())
}

/// Gives the keys to a page, or back to the app.
#[command]
pub async fn web_focus(app: AppHandle, id: Option<String>) -> Result<(), String> {
    on_main(&app, move |app| match id {
        Some(id) => with_page(&id, WebView::focus),
        None => focus_app(app),
    })
    .await
}

#[command]
pub async fn web_go(app: AppHandle, id: String, url: String) -> Result<(), String> {
    let url = web_address(&url)?;
    on_main(&app, move |_| with_page(&id, |view| view.load_url(url.as_str()))).await
}

#[command]
pub async fn web_step(app: AppHandle, id: String, step: Step) -> Result<(), String> {
    on_main(&app, move |_| {
        with_page(&id, |view| match step {
            Step::Back => view.go_back(),
            Step::Forward => view.go_forward(),
            Step::Reload => view.reload(),
        })
    })
    .await
}

#[command]
pub async fn web_look(app: AppHandle, id: String) -> Result<Look, String> {
    on_main(&app, move |_| {
        with_page(&id, |view| {
            Ok(Look {
                url: view.url().ok().filter(|url| web_address(url).is_ok()),
                can_go_back: view.can_go_back()?,
                can_go_forward: view.can_go_forward()?,
            })
        })
    })
    .await
}

#[command]
pub async fn web_close(app: AppHandle, id: String) -> Result<(), String> {
    on_main(&app, move |app| {
        let closed = with_pages(|pages| Ok(pages.remove(&id)))?;
        if closed.is_some_and(|page| page.is_shown) { focus_app(app) } else { Ok(()) }
    })
    .await
}

/// Removes the cookies, the logins and the cache of all pages. They share one store, so any page can do it.
#[command]
pub async fn web_clear(app: AppHandle) -> Result<(), String> {
    on_main(&app, |app| {
        let clear = |view: &WebView| view.clear_all_browsing_data().map_err(|error| error.to_string());
        if let Some(done) = with_pages(|pages| Ok(pages.values().next().map(|page| clear(&page.view))))? {
            return done;
        }
        // Since the start of the app, no page was looked at.
        let empty = Url::parse("about:blank").map_err(|error| error.to_string())?;
        clear(&build(app, "clear", &empty)?)
    })
    .await
}

/// Why a page does not come. The engine does not tell, and leaves an empty page.
#[command]
pub async fn web_probe(url: String) -> Result<(), String> {
    let url = web_address(&url)?;
    spawn_blocking(move || {
        let name = url.host_str().unwrap_or_default().to_owned();
        let port = url.port_or_known_default().unwrap_or(80);
        let host = name.trim_start_matches('[').trim_end_matches(']');
        let places = (host, port).to_socket_addrs().map_err(|_| format!("There is no server with the name {name}."))?;
        // A name can stand for several places, such as `localhost` for IPv4 and IPv6.
        places.into_iter().any(|place| TcpStream::connect_timeout(&place, PATIENCE).is_ok()).then_some(()).ok_or_else(|| {
            if is_here(&name) {
                format!("Nothing runs at {name}:{port}. Start the server, then load the page again.")
            } else {
                format!("{name} does not answer. Check the address and your connection.")
            }
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

fn is_here(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost") || host.starts_with("127.") || host == "[::1]" || host == "0.0.0.0"
}

/// A key that the menu of macOS got. Only when a page shows, and then it is for that page.
#[cfg(target_os = "macos")]
pub fn take_key(app: &AppHandle, code: &'static str) -> bool {
    let shown = with_pages(|pages| Ok(pages.iter().find(|(_, page)| page.is_shown).map(|(id, _)| id.clone())));
    let Ok(Some(id)) = shown else { return false };
    tell(app, &id, Told::Key { code: code.to_owned() });
    true
}

/// Before the window goes. Runs on the main thread.
pub fn quit() {
    PAGES.with(|pages| {
        if let Ok(mut pages) = pages.try_borrow_mut() {
            pages.clear();
        }
    });
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use tauri::async_runtime::block_on;

    use super::*;

    #[test]
    fn only_the_web_can_be_opened() {
        for good in ["https://example.com", "http://localhost:3000/a?b#c", "http://[::1]:80/"] {
            assert!(web_address(good).is_ok() && may_go(good), "{good}");
        }
        for bad in ["file:///etc/passwd", "tauri://localhost/", "kraken-media://localhost/a", "javascript:alert(1)", "mailto:a@b.c", "a b"] {
            assert!(web_address(bad).is_err() && !may_go(bad), "{bad}");
        }
    }

    #[test]
    fn a_page_can_only_send_the_known_keys() {
        assert_eq!((known_key("KeyL"), known_key("KeyQ"), known_key("")), (Some("KeyL"), None, None));
        assert!(key_script().contains("\"BracketRight\""));
    }

    #[test]
    fn a_missing_server_is_explained() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://localhost:{}/", listener.local_addr().unwrap().port());
        assert_eq!(block_on(web_probe(url.clone())), Ok(()));
        drop(listener);
        assert!(block_on(web_probe(url)).unwrap_err().starts_with("Nothing runs at localhost:"));
    }
}
