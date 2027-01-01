//! The user signs in to their KrakenCode account with Google, on the website.
//! The app asks the website for a device code, the user approves it in the browser,
//! and the app keeps the session that the website gives back, in the keychain.

use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State, async_runtime::spawn_blocking};
use tauri_plugin_opener::OpenerExt;

use crate::{
    agents::protocol::text,
    saving,
    servers::{
        sign_in,
        vault::{self, Values},
    },
};

/// The website, set while the app is built. Without it, nobody is asked.
const SITE: Option<&str> = option_env!("KRAKEN_SITE_URL");
/// How the website knows this app when it asks for a code.
const CLIENT_ID: &str = "krakencode-desktop";
const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// In the keychain of the system, next to the values of the tool servers.
pub(crate) const ACCOUNT_PLACE: &str = "krakencode account";
/// How long the user may take in the browser, when the website does not say.
const SIGN_IN_TIME: Duration = Duration::from_secs(30 * 60);
/// The page shows the code while the browser asks the user to approve it.
pub const CODE_EVENT: &str = "hello-code";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Person {
    name: String,
    email: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    can_sign_in: bool,
    person: Option<Person>,
}

/// Counts the sign-ins, so that a new one or a cancel ends the one before.
#[derive(Default)]
pub struct SignIns(Arc<AtomicU32>);

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|error| error.to_string())?.join("person.json"))
}

fn place(site: &str) -> &str {
    site.trim_end_matches('/')
}

/// A device code and the page where the user says yes to it.
#[derive(Clone, Debug, PartialEq)]
struct Ask {
    device_code: String,
    user_code: String,
    page: String,
    every: Duration,
    until: Instant,
}

/// What one poll of the website said.
#[derive(Debug, PartialEq)]
enum Poll {
    Waiting,
    Slower,
    Token(String),
    Denied,
    Expired,
    Failed(String),
}

fn ask_for_code(site: &str) -> Result<Ask, String> {
    let (status, answer) = post(&format!("{}/api/auth/device/code", place(site)), json!({ "client_id": CLIENT_ID, "scope": "openid profile email" }))?;
    if !(200..300).contains(&status) {
        return Err(refusal(&answer, status, "The website did not give a sign-in code."));
    }
    read_ask(&answer, site, Instant::now())
}

fn read_ask(answer: &Value, site: &str, now: Instant) -> Result<Ask, String> {
    let device_code = text(answer, "/device_code").to_owned();
    let user_code = text(answer, "/user_code").to_owned();
    if device_code.is_empty() || user_code.is_empty() {
        return Err("The website did not give a sign-in code.".to_owned());
    }
    let mut page = text(answer, "/verification_uri_complete").to_owned();
    if page.is_empty() {
        page = site_url(site, text(answer, "/verification_uri"))?;
        page.push_str(if page.contains('?') { "&user_code=" } else { "?user_code=" });
        page.push_str(&user_code);
    }
    let every = Duration::from_secs(answer["interval"].as_u64().unwrap_or(5).max(1));
    let expires = answer["expires_in"].as_u64().unwrap_or(SIGN_IN_TIME.as_secs());
    Ok(Ask { device_code, user_code, page, every, until: now + Duration::from_secs(expires) })
}

/// An address of the website from the path that it gave.
fn site_url(site: &str, path: &str) -> Result<String, String> {
    if path.starts_with("http://") || path.starts_with("https://") {
        return Ok(path.to_owned());
    }
    let site = format!("{}/", place(site));
    tauri::Url::parse(&site).and_then(|base| base.join(path)).map(|url| url.to_string()).map_err(|_| "The address of the website is not sound.".to_owned())
}

fn poll(site: &str, ask: &Ask) -> Result<Poll, String> {
    let (status, answer) = post(
        &format!("{}/api/auth/device/token", place(site)),
        json!({ "grant_type": GRANT, "device_code": ask.device_code, "client_id": CLIENT_ID }),
    )?;
    Ok(read_poll(status, &answer))
}

fn read_poll(status: u16, answer: &Value) -> Poll {
    if (200..300).contains(&status) {
        let token = text(answer, "/access_token");
        if !token.is_empty() {
            return Poll::Token(token.to_owned());
        }
    }
    match text(answer, "/error") {
        "authorization_pending" => Poll::Waiting,
        "slow_down" => Poll::Slower,
        "access_denied" => Poll::Denied,
        "expired_token" => Poll::Expired,
        _ => Poll::Failed(refusal(answer, status, "The website refused the sign-in.")),
    }
}

/// Waits until the user approves the code in the browser, and gives the session of the website.
fn wait_for_token(site: &str, ask: &Ask, is_wanted: impl Fn() -> bool) -> Result<String, String> {
    let mut every = ask.every;
    let mut next = Instant::now();
    loop {
        if !is_wanted() {
            return Err("The sign-in was stopped.".to_owned());
        }
        let now = Instant::now();
        if now >= ask.until {
            return Err("The sign-in code has expired. Try again.".to_owned());
        }
        if now < next {
            let pause = (next - now).min(Duration::from_millis(250));
            thread::sleep(pause);
            continue;
        }
        match poll(site, ask)? {
            Poll::Waiting => next = Instant::now() + every + Duration::from_millis(150),
            Poll::Slower => {
                every += Duration::from_secs(5);
                next = Instant::now() + every + Duration::from_millis(150);
            }
            Poll::Token(token) => return Ok(token),
            Poll::Denied => return Err("The sign-in was denied in the browser.".to_owned()),
            Poll::Expired => return Err("The sign-in code has expired. Try again.".to_owned()),
            Poll::Failed(reason) => return Err(reason),
        }
    }
}

/// Who the session belongs to, as the website tells it.
fn person_of_session(site: &str, token: &str) -> Result<Person, String> {
    let headers = vec![("Authorization".to_owned(), format!("Bearer {token}"))];
    let (status, answer) = sign_in::fetch("GET", &format!("{}/api/auth/get-session", place(site)), headers, None)?;
    if !(200..300).contains(&status) || answer["user"].is_null() {
        return Err("The sign-in has ended. Sign in again.".to_owned());
    }
    let email = text(&answer, "/user/email").to_owned();
    let name = text(&answer, "/user/name");
    let name = if name.is_empty() { &email } else { name }.to_owned();
    (!email.is_empty()).then_some(Person { name, email }).ok_or_else(|| "The website did not say who you are. Try again.".to_owned())
}

/// The whole sign-in, from asking for a code to the session that it gives.
fn sign_in_at(site: &str, show_code: impl Fn(&str), open: impl Fn(&str) -> Result<(), String>, is_wanted: impl Fn() -> bool) -> Result<(Person, String), String> {
    let ask = ask_for_code(site)?;
    show_code(&ask.user_code);
    open(&ask.page)?;
    let token = wait_for_token(site, &ask, is_wanted)?;
    let person = person_of_session(site, &token)?;
    Ok((person, token))
}

fn post(url: &str, what: Value) -> Result<(u16, Value), String> {
    let headers = vec![("Content-Type".to_owned(), "application/json".to_owned())];
    sign_in::fetch("POST", url, headers, Some(what.to_string()))
}

fn refusal(answer: &Value, status: u16, fallback: &str) -> String {
    let why: String = text(answer, "/error_description").chars().take(160).collect();
    if why.is_empty() {
        format!("{fallback} (status {status})")
    } else {
        format!("{fallback} ({why})")
    }
}

// The keychain can wait for the user, so it must not hold the window.
#[tauri::command(async)]
pub fn hello_read(app: AppHandle) -> Result<Hello, String> {
    let person = match fs::read_to_string(file(&app)?) {
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Could not read who you are: {error}")),
        // A damaged one only means that the user can sign in again.
        Ok(text) => serde_json::from_str(&text).ok(),
    };
    // Without a session in the keychain, an old name and email mean nothing.
    let person = match person {
        Some(_) if !vault::read(ACCOUNT_PLACE)?.get("token").is_some_and(|token| !token.is_empty()) => None,
        other => other,
    };
    Ok(Hello { can_sign_in: SITE.is_some(), person })
}

#[tauri::command]
pub async fn hello_sign_in(app: AppHandle, turns: State<'_, SignIns>) -> Result<Person, String> {
    let Some(site) = SITE else {
        return Err("This build of KrakenCode has no sign-in.".to_owned());
    };
    let turns = turns.0.clone();
    let turn = turns.fetch_add(1, Ordering::Relaxed) + 1;
    let work = move || {
        let show = |page: &str| app.opener().open_url(page, None::<&str>).map_err(|error| format!("Could not open the browser: {error}"));
        let is_wanted = || turns.load(Ordering::Relaxed) == turn;
        let (person, token) = sign_in_at(
            site,
            |code| {
                let _ = app.emit(CODE_EVENT, code);
            },
            show,
            is_wanted,
        )?;
        vault::write(ACCOUNT_PLACE, &Values::from([("token".to_owned(), token)]))?;
        let text = serde_json::to_string(&person).map_err(|error| error.to_string())?;
        let path = file(&app)?;
        fs::create_dir_all(path.parent().unwrap_or(&path)).and_then(|()| saving::write(&path, &text)).map_err(|error| format!("Could not keep who you are: {error}"))?;
        Ok(person)
    };
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn hello_cancel(turns: State<'_, SignIns>) {
    turns.0.fetch_add(1, Ordering::Relaxed);
}

/// Ends the session on the website and forgets it on this computer.
#[tauri::command(async)]
pub fn hello_sign_out(app: AppHandle) -> Result<(), String> {
    let token = vault::read(ACCOUNT_PLACE)?.get("token").cloned().unwrap_or_default();
    if !token.is_empty() {
        if let Some(site) = SITE {
            let headers = vec![
                ("Content-Type".to_owned(), "application/json".to_owned()),
                ("Authorization".to_owned(), format!("Bearer {token}")),
            ];
            let (status, _) = sign_in::fetch("POST", &format!("{}/api/auth/sign-out", place(site)), headers, Some("{}".to_owned()))?;
            // One that the website no longer knows is over too.
            if !((200..300).contains(&status) || status == 401) {
                return Err(format!("The website did not sign you out (status {status}). Try again."));
            }
        }
    }
    vault::remove(ACCOUNT_PLACE)?;
    match fs::remove_file(file(&app)?) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(format!("Could not sign out: {error}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::atomic::{AtomicUsize, Ordering},
    };

    fn answer(status: u16, body: &Value) -> String {
        let body = body.to_string();
        format!("HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[test]
    fn reads_a_sign_in_ask() {
        let now = Instant::now();
        let ask = read_ask(
            &json!({
                "device_code": "d1",
                "user_code": "ABCD2345",
                "verification_uri": "/device",
                "verification_uri_complete": "https://kraken.example/device?user_code=ABCD2345",
                "interval": 7,
                "expires_in": 60
            }),
            "https://kraken.example/",
            now,
        )
        .unwrap();
        assert_eq!(ask.device_code, "d1");
        assert_eq!(ask.user_code, "ABCD2345");
        assert_eq!(ask.page, "https://kraken.example/device?user_code=ABCD2345");
        assert_eq!(ask.every, Duration::from_secs(7));
        assert_eq!(ask.until, now + Duration::from_secs(60));
    }

    #[test]
    fn builds_the_page_when_the_site_gives_only_a_path() {
        let ask = read_ask(&json!({ "device_code": "d1", "user_code": "ABCD2345", "verification_uri": "/device" }), "http://localhost:3000", Instant::now()).unwrap();
        assert_eq!(ask.page, "http://localhost:3000/device?user_code=ABCD2345");
        assert_eq!(ask.every, Duration::from_secs(5));
        assert!(read_ask(&json!({ "user_code": "ABCD2345" }), "http://localhost:3000", Instant::now()).is_err());
    }

    #[test]
    fn reads_what_a_poll_said() {
        assert_eq!(read_poll(400, &json!({ "error": "authorization_pending" })), Poll::Waiting);
        assert_eq!(read_poll(400, &json!({ "error": "slow_down" })), Poll::Slower);
        assert_eq!(read_poll(400, &json!({ "error": "access_denied" })), Poll::Denied);
        assert_eq!(read_poll(400, &json!({ "error": "expired_token" })), Poll::Expired);
        assert_eq!(read_poll(200, &json!({ "access_token": "s1", "token_type": "Bearer" })), Poll::Token("s1".to_owned()));
        assert!(matches!(read_poll(400, &json!({ "error": "invalid_client", "error_description": "Invalid client ID" })), Poll::Failed(why) if why.contains("Invalid client ID")));
    }

    #[test]
    fn signs_in_with_the_device_flow() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let polls = Arc::new(AtomicUsize::new(0));
        let count = polls.clone();
        let server = thread::spawn(move || {
            for stream in listener.incoming().take(4) {
                let mut stream = stream.unwrap();
                let mut seen = Vec::new();
                let mut buffer = [0u8; 1024];
                loop {
                    let read = stream.read(&mut buffer).unwrap();
                    if read == 0 {
                        break;
                    }
                    seen.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&seen).to_string();
                    if let Some(at) = text.find("\r\n\r\n") {
                        let head = text[..at].to_string();
                        let length: usize = head.lines().find_map(|line| line.strip_prefix("content-length: ").or_else(|| line.strip_prefix("Content-Length: "))).and_then(|value| value.trim().parse().ok()).unwrap_or(0);
                        if seen.len() >= at + 4 + length {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&seen).to_string();
                let line = text.lines().next().unwrap_or_default().to_string();
                let path = line.split_whitespace().nth(1).unwrap_or_default();
                let reply = match path {
                    "/api/auth/device/code" => answer(200, &json!({ "device_code": "d1", "user_code": "ABCD2345", "verification_uri": "/device", "interval": 1, "expires_in": 30 })),
                    "/api/auth/device/token" => {
                        if count.fetch_add(1, Ordering::Relaxed) == 0 {
                            answer(400, &json!({ "error": "authorization_pending" }))
                        } else {
                            answer(200, &json!({ "access_token": "session-1", "token_type": "Bearer" }))
                        }
                    }
                    "/api/auth/get-session" => {
                        assert!(text.to_ascii_lowercase().contains("authorization: bearer session-1"));
                        answer(200, &json!({ "user": { "name": "Ana", "email": "ana@example.com" } }))
                    }
                    _ => answer(404, &json!({})),
                };
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        let shown = std::cell::RefCell::new(String::new());
        let opened = std::cell::RefCell::new(String::new());
        let (person, token) = sign_in_at(
            &site,
            |code| *shown.borrow_mut() = code.to_owned(),
            |page| {
                *opened.borrow_mut() = page.to_owned();
                Ok(())
            },
            || true,
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(person, Person { name: "Ana".to_owned(), email: "ana@example.com".to_owned() });
        assert_eq!(token, "session-1");
        assert_eq!(*shown.borrow(), "ABCD2345");
        assert_eq!(*opened.borrow(), format!("{site}/device?user_code=ABCD2345"));
        assert_eq!(polls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn stops_when_the_user_cancels() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 2048];
            let _ = stream.read(&mut buffer);
            let reply = answer(200, &json!({ "device_code": "d1", "user_code": "ABCD2345", "verification_uri": "/device", "interval": 1 }));
            stream.write_all(reply.as_bytes()).unwrap();
        });
        let stopped = sign_in_at(&site, |_| {}, |_| Ok(()), || false);
        server.join().unwrap();
        assert_eq!(stopped, Err("The sign-in was stopped.".to_owned()));
    }
}
