//! Signs in to a server with an address, in the browser of the user:
//! <https://modelcontextprotocol.io/specification/2025-06-18/basic/authorization>
//! The keys that it gives are only in the keychain, next to the values.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::Url;

use super::{
    curl::{self, Request},
    vault::{self, Values},
};
use crate::agents::protocol::{list, text};

const PATIENCE: Duration = Duration::from_secs(20);
/// How long the user may take in the browser.
const SIGN_IN_TIME: Duration = Duration::from_secs(5 * 60);
/// A key that ends this soon is changed before it is used.
const MARGIN: u64 = 60;
const LONGEST_REQUEST: u64 = 16 * 1024;
const DONE: &str = "You are signed in. You can close this page and go back to KrakenCode.";
const NOT_DONE: &str = "The sign-in did not work. Go back to KrakenCode to see why.";

/// Held while a key is changed, because the old one then works no more.
static CHANGING: Mutex<()> = Mutex::new(());

/// Next to the values of the server, which have its id alone.
fn place(id: &str) -> String {
    format!("{id} sign-in")
}

pub fn forget(id: &str) -> Result<(), String> {
    vault::remove(&place(id))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// `None` when the user must sign in again.
pub fn key(id: &str) -> Result<Option<String>, String> {
    let _changing = CHANGING.lock().map_err(|error| error.to_string())?;
    let login = vault::read(&place(id))?;
    let ends = login.get("ends").and_then(|ends| ends.parse::<u64>().ok());
    let login = if ends.is_some_and(|ends| ends < now() + MARGIN) { change(id, login)? } else { login };
    Ok(login.get("key").cloned())
}

/// The server did not take the key, although its time is not over.
pub fn renew(id: &str) -> Result<(), String> {
    let _changing = CHANGING.lock().map_err(|error| error.to_string())?;
    change(id, vault::read(&place(id))?).map(drop)
}

fn change(id: &str, login: Values) -> Result<Values, String> {
    let known = |name: &str| login.get(name).map_or("", String::as_str);
    if known("refresh").is_empty() {
        return Ok(login);
    }
    let fields = [("grant_type", "refresh_token"), ("refresh_token", known("refresh")), ("resource", known("resource"))];
    let next = match ask_for_key(&login, &fields)? {
        Ok(next) => next,
        // Only a new sign-in helps.
        Err(reason) if reason == "invalid_grant" => Values::new(),
        Err(reason) => return Err(refused(&reason)),
    };
    vault::write(&place(id), &next)?;
    Ok(next)
}

fn refused(reason: &str) -> String {
    format!("The sign-in was refused ({reason}). Sign in again.")
}

/// The inner error is the word that the server has for it.
fn ask_for_key(login: &Values, fields: &[(&str, &str)]) -> Result<Result<Values, String>, String> {
    let known = |name: &str| login.get(name).map_or("", String::as_str);
    let mut fields = fields.to_vec();
    fields.push(("client_id", known("client")));
    let mut headers = vec![("Content-Type".to_owned(), "application/x-www-form-urlencoded".to_owned())];
    if known("basic") == "true" {
        let pair = STANDARD.encode(format!("{}:{}", encoded(known("client")), encoded(known("secret"))));
        headers.push(("Authorization".to_owned(), format!("Basic {pair}")));
    } else if !known("secret").is_empty() {
        fields.push(("client_secret", known("secret")));
    }
    let (status, answer) = fetch("POST", known("token_url"), headers, Some(form(&fields)))?;
    let key = text(&answer, "/access_token");
    if !(200..300).contains(&status) || key.is_empty() {
        // Only the word, because a longer text can repeat what was sent.
        let word: String = text(&answer, "/error").chars().filter(|letter| letter.is_ascii_lowercase() || *letter == '_').take(40).collect();
        return Ok(Err(if word.is_empty() { format!("status {status}") } else { word }));
    }
    let mut next = login.clone();
    next.insert("key".to_owned(), key.to_owned());
    next.remove("ends");
    if let Some(seconds) = answer["expires_in"].as_u64() {
        next.insert("ends".to_owned(), now().saturating_add(seconds).to_string());
    }
    // Without a new one, the old one stays.
    if let Some(refresh) = answer["refresh_token"].as_str() {
        next.insert("refresh".to_owned(), refresh.to_owned());
    }
    Ok(Ok(next))
}

/// Keys go only to such an address, and a description can name any.
fn checked(url: &str) -> Result<&str, String> {
    let is_sound = curl::is_private(url);
    is_sound.then_some(url).ok_or_else(|| "The server names an address for its sign-in that is not safe.".to_owned())
}

/// Something that is not JSON counts as empty.
fn fetch(method: &str, url: &str, headers: Vec<(String, String)>, body: Option<String>) -> Result<(u16, Value), String> {
    let mut headers = headers;
    headers.push(("Accept".to_owned(), "application/json".to_owned()));
    let mut response = curl::send(&Request { method, url: checked(url)?, headers, body, limit: Some(PATIENCE) }, |_| ())?;
    let text = response.text()?;
    Ok((response.status, serde_json::from_str(&text).unwrap_or_default()))
}

fn describe(url: &str) -> Option<Value> {
    fetch("GET", url, Vec::new(), None).ok().filter(|(status, answer)| *status == 200 && answer.is_object()).map(|(_, answer)| answer)
}

/// Such as `https://a.example/.well-known/name/path`.
fn well_known(url: &Url, name: &str) -> String {
    format!("{}/.well-known/{name}{}", url.origin().ascii_serialization(), url.path().trim_end_matches('/'))
}

struct Place {
    authorize_url: String,
    token_url: String,
    register_url: String,
    issuer: String,
    scopes: String,
    resource: String,
    only_basic: bool,
}

/// Where the user signs in.
fn find(url: &str) -> Result<Place, String> {
    let address = Url::parse(url).map_err(|_| "The address is not right.".to_owned())?;
    let (named, wanted_scopes) = challenge(url)?;
    let about = named
        .filter(|named| Url::parse(named).is_ok_and(|named| named.origin() == address.origin()))
        .and_then(|named| describe(&named))
        .or_else(|| describe(&well_known(&address, "oauth-protected-resource")))
        .or_else(|| describe(&format!("{}/.well-known/oauth-protected-resource", address.origin().ascii_serialization())))
        .unwrap_or_default();
    let resource = Some(text(&about, "/resource")).filter(|resource| !resource.is_empty()).unwrap_or(url).to_owned();
    // The key would otherwise be one for another server.
    if !Url::parse(&resource).is_ok_and(|resource| resource.origin() == address.origin()) {
        return Err("The server names another one for its sign-in.".to_owned());
    }
    let own = address.origin().ascii_serialization();
    let issuer = list(&about, "/authorization_servers").first().and_then(Value::as_str).unwrap_or(&own);
    let place = Url::parse(checked(issuer)?).map_err(|_| "The address of the sign-in is not right.".to_owned())?;
    let maker = describe(&well_known(&place, "oauth-authorization-server"))
        .or_else(|| describe(&well_known(&place, "openid-configuration")))
        .or_else(|| describe(&format!("{}/.well-known/openid-configuration", issuer.trim_end_matches('/'))))
        .ok_or("This server has no sign-in in the browser. Add a header with a key, as its instructions say.")?;
    if text(&maker, "/issuer").trim_end_matches('/') != issuer.trim_end_matches('/') {
        return Err("The sign-in of this server names another one.".to_owned());
    }
    let named = |place| list(&about, place).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
    let methods = list(&maker, "/token_endpoint_auth_methods_supported");
    let takes = |method: &str| methods.iter().any(|known| known == method);
    Ok(Place {
        authorize_url: checked(text(&maker, "/authorization_endpoint"))?.to_owned(),
        token_url: checked(text(&maker, "/token_endpoint"))?.to_owned(),
        register_url: text(&maker, "/registration_endpoint").to_owned(),
        issuer: text(&maker, "/issuer").to_owned(),
        scopes: wanted_scopes.unwrap_or_else(|| named("/scopes_supported")),
        resource,
        only_basic: methods.is_empty() || takes("client_secret_basic") && !takes("client_secret_post"),
    })
}

/// What the server says when it refuses: where to read about the sign-in, and the scopes.
fn challenge(url: &str) -> Result<(Option<String>, Option<String>), String> {
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }).to_string();
    let headers = [("Content-Type", "application/json"), ("Accept", "application/json, text/event-stream")];
    let headers = headers.map(|(name, value)| (name.to_owned(), value.to_owned())).to_vec();
    let request = Request { method: "POST", url: checked(url)?, headers, body: Some(hello), limit: Some(PATIENCE) };
    let response = curl::send(&request, |_| ())?;
    let told = response.header("www-authenticate");
    let part = |name: &str| {
        let after = told.split_once(&format!("{name}=\""))?.1;
        Some(after.split_once('"')?.0.to_owned())
    };
    Ok((part("resource_metadata"), part("scope")))
}

/// Ends when the user has signed in. `show` opens the browser.
pub fn sign_in(id: &str, url: &str, show: impl Fn(&str) -> Result<(), String>, is_wanted: impl Fn() -> bool) -> Result<(), String> {
    let place = find(url)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    let back = format!("http://127.0.0.1:{port}/callback");
    let mut login = register(&place, &back)?;
    let (proof, state) = (secret()?, secret()?);
    let mut page = Url::parse(&place.authorize_url).map_err(|_| "The address of the sign-in is not right.".to_owned())?;
    page.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", login.get("client").map_or("", String::as_str))
        .append_pair("redirect_uri", &back)
        .append_pair("state", &state)
        .append_pair("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(&proof)))
        .append_pair("code_challenge_method", "S256")
        .append_pair("resource", &place.resource);
    if !place.scopes.is_empty() {
        page.query_pairs_mut().append_pair("scope", &place.scopes);
    }
    show(page.as_str())?;
    let (mut browser, answer) = wait(&listener, &state, is_wanted)?;
    let mut finish = || {
        let part = |name: &str| answer.query_pairs().find(|(known, _)| known == name).map(|(_, value)| value.into_owned());
        if part("iss").is_some_and(|issuer| issuer != place.issuer) {
            return Err("The answer came from another sign-in.".to_owned());
        }
        let Some(code) = part("code") else { return Err("The sign-in was not finished in the browser.".to_owned()) };
        login.insert("token_url".to_owned(), place.token_url.clone());
        login.insert("resource".to_owned(), place.resource.clone());
        let fields = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &back),
            ("code_verifier", &proof),
            ("resource", &place.resource),
        ];
        let login = ask_for_key(&login, &fields)?.map_err(|reason| refused(&reason))?;
        vault::write(&self::place(id), &login)
    };
    let result = finish();
    say_end(&mut browser, result.is_ok());
    result
}

/// What the page in the browser says at the end.
fn say_end(browser: &mut TcpStream, is_done: bool) {
    let words = if is_done { DONE } else { NOT_DONE };
    // The user can have closed the page already.
    let _ = write!(
        browser,
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{words}",
        words.len()
    );
}

/// KrakenCode itself, as a company knows it.
pub struct App<'a> {
    pub authorize_url: &'a str,
    pub token_url: &'a str,
    pub client: &'a str,
    pub secret: &'a str,
    pub scopes: &'a str,
}

/// Signs in to a company that knows the app. `then` gets its answer, and no key of it is kept.
pub fn with_app<T>(
    app: &App,
    show: impl Fn(&str) -> Result<(), String>,
    is_wanted: impl Fn() -> bool,
    then: impl FnOnce(&Value) -> Result<T, String>,
) -> Result<T, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    let back = format!("http://127.0.0.1:{port}/callback");
    let (proof, state) = (secret()?, secret()?);
    let question = form(&[
        ("response_type", "code"),
        ("client_id", app.client),
        ("redirect_uri", &back),
        ("scope", app.scopes),
        ("state", &state),
        ("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(&proof))),
        ("code_challenge_method", "S256"),
    ]);
    show(&format!("{}?{question}", app.authorize_url))?;
    let (mut browser, answer) = wait(&listener, &state, is_wanted)?;
    let finish = || {
        let code = answer.query_pairs().find(|(name, _)| name == "code").map(|(_, code)| code.into_owned());
        let code = code.ok_or("The sign-in was not finished in the browser.")?;
        let fields = form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &back),
            ("code_verifier", &proof),
            ("client_id", app.client),
            ("client_secret", app.secret),
        ]);
        let headers = vec![("Content-Type".to_owned(), "application/x-www-form-urlencoded".to_owned())];
        let (status, answer) = fetch("POST", app.token_url, headers, Some(fields))?;
        if status != 200 {
            return Err(refused(&format!("status {status}")));
        }
        then(&answer)
    };
    let result = finish();
    say_end(&mut browser, result.is_ok());
    result
}

/// Sends JSON to our own team.
pub fn tell(url: &str, what: &Value) -> Result<(), String> {
    let headers = vec![("Content-Type".to_owned(), "application/json".to_owned())];
    let (status, _) = fetch("POST", url, headers, Some(what.to_string()))?;
    (200..300).contains(&status).then_some(()).ok_or_else(|| format!("KrakenCode could not say hello to us (status {status}). Try again later."))
}

/// Tells the server about this app, which it does not know yet.
fn register(place: &Place, back: &str) -> Result<Values, String> {
    if place.register_url.is_empty() {
        return Err("This server only lets apps sign in that it knows. Add a header with a key, as its instructions say.".to_owned());
    }
    let about = json!({
        "client_name": "KrakenCode",
        "redirect_uris": [back],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    let headers = vec![("Content-Type".to_owned(), "application/json".to_owned())];
    let (status, answer) = fetch("POST", &place.register_url, headers, Some(about.to_string()))?;
    let client = text(&answer, "/client_id");
    if client.is_empty() {
        return Err(format!("The server did not take KrakenCode for a sign-in (status {status}). Add a header with a key instead."));
    }
    let mut login = Values::from([("client".to_owned(), client.to_owned())]);
    let secret = text(&answer, "/client_secret");
    if !secret.is_empty() {
        login.insert("secret".to_owned(), secret.to_owned());
        login.insert("basic".to_owned(), place.only_basic.to_string());
    }
    Ok(login)
}

/// The browser comes back with the answer. Everything else that calls is sent away.
fn wait(listener: &TcpListener, state: &str, is_wanted: impl Fn() -> bool) -> Result<(TcpStream, Url), String> {
    listener.set_nonblocking(true).map_err(|error| error.to_string())?;
    let deadline = Instant::now() + SIGN_IN_TIME;
    while Instant::now() < deadline {
        if !is_wanted() {
            return Err("The sign-in was stopped.".to_owned());
        }
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        let read = || {
            stream.set_nonblocking(false).ok()?;
            stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
            let mut line = String::new();
            BufReader::new((&stream).take(LONGEST_REQUEST)).read_line(&mut line).ok()?;
            let target = line.strip_prefix("GET ")?.split(' ').next()?;
            let answer = Url::parse("http://127.0.0.1").ok()?.join(target).ok()?;
            let is_ours = answer.path() == "/callback" && answer.query_pairs().any(|(name, value)| name == "state" && value == state);
            is_ours.then_some(answer)
        };
        match read() {
            Some(answer) => return Ok((stream, answer)),
            None => drop((&stream).write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")),
        }
    }
    Err("The sign-in took too long. Start it again.".to_owned())
}

fn secret() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn form(fields: &[(&str, &str)]) -> String {
    let mut url = Url::parse("http://localhost").expect("a sound address");
    url.query_pairs_mut().extend_pairs(fields.iter().filter(|(_, value)| !value.is_empty()));
    url.query().unwrap_or_default().to_owned()
}

fn encoded(text: &str) -> String {
    form(&[("a", text)]).split_off(2)
}
