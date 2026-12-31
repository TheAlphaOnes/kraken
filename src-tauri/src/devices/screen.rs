//! The live screen of one simulator: pictures go to the page, and touches, keys and buttons come back.

use std::{
    collections::HashMap,
    io::{BufRead, ErrorKind},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::ipc::InvokeResponseBody;
use tungstenite::{Error, Message, WebSocket, client::IntoClientRequest, http::HeaderValue};

use super::hub::Guest;
use crate::{
    servers::curl::{self, Call, Request, Response},
    terminal::FrameChannel,
};

const HELPER: &str = "/vendor/serve-sim";
/// The first look at a simulator that has just started takes long.
const ATTACH_TIME: Duration = Duration::from_secs(90);
const CONNECT_TIME: Duration = Duration::from_secs(10);
/// How long it waits for input before it looks for news.
const TURN_TIME: Duration = Duration::from_millis(100);
/// Between the Home button and the swipe that follows it, so that the first has begun.
const HOME_GAP: Duration = Duration::from_millis(300);
const LARGEST_PICTURE: usize = 32 * 1024 * 1024;

/// What the user does. The places go from 0 to 1 in the frame that the hub sends.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Say {
    Touch { phase: Phase, x: f64, y: f64 },
    Button { button: Button },
    /// `usage` is the number of the key in the USB standard. `key` is its character, when the hub types it with a
    /// software keyboard instead.
    Key {
        down: bool,
        usage: u16,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        shifted: bool,
    },
    Turn { orientation: Orientation },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Begin,
    Move,
    End,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Home,
    AppSwitcher,
    Lock,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Portrait,
    LandscapeLeft,
    PortraitUpsideDown,
    LandscapeRight,
}

/// What the page hears beside the pictures.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
enum Told {
    Config { width: u32, height: u32, orientation: Orientation },
    /// The screen is over.
    Failed { message: String },
}

/// Gives the page one picture at a time, and always the newest.
struct Flow {
    channel: FrameChannel,
    state: Mutex<FlowState>,
}

#[derive(Default)]
struct FlowState {
    is_drawing: bool,
    next: Option<Vec<u8>>,
    /// The hub repeats a still picture, which nobody needs to draw again.
    last: Vec<u8>,
}

impl FlowState {
    fn offer(&mut self, picture: Vec<u8>) -> Option<Vec<u8>> {
        if picture == self.last {
            return None;
        }
        self.last.clone_from(&picture);
        if self.is_drawing {
            self.next = Some(picture);
            return None;
        }
        self.is_drawing = true;
        Some(picture)
    }

    fn drawn(&mut self) -> Option<Vec<u8>> {
        let next = self.next.take();
        self.is_drawing = next.is_some();
        next
    }
}

impl Flow {
    fn pass(&self, step: impl FnOnce(&mut FlowState) -> Option<Vec<u8>>) -> Result<(), String> {
        let picture = step(&mut *self.state.lock().map_err(|error| error.to_string())?);
        let Some(picture) = picture else { return Ok(()) };
        self.channel.send(InvokeResponseBody::Raw(picture)).map_err(|error| error.to_string())
    }

    fn tell(&self, told: &Told) {
        let sent = serde_json::to_string(told)
            .map_err(|error| error.to_string())
            .and_then(|text| self.channel.send(InvokeResponseBody::Json(text)).map_err(|error| error.to_string()));
        if let Err(error) = sent {
            eprintln!("could not tell the page about a simulator: {error}");
        }
    }
}

struct Screen {
    says: Sender<Say>,
    flow: Arc<Flow>,
    pictures: Call,
}

static SCREENS: Mutex<Option<HashMap<u32, Screen>>> = Mutex::new(None);
static LAST: AtomicU32 = AtomicU32::new(0);

fn screens() -> Result<MutexGuard<'static, Option<HashMap<u32, Screen>>>, String> {
    SCREENS.lock().map_err(|_| "The simulators cannot be shown any more. Restart KrakenCode.".to_owned())
}

pub fn open(hub: Guest, id: &str, has_home_button: bool, channel: FrameChannel) -> Result<u32, String> {
    attach(&hub, id)?;
    let line = connect(&hub, id)?;
    let pictures = pictures(&hub, id)?;

    let flow = Arc::new(Flow { channel, state: Mutex::default() });
    let (says, heard) = mpsc::channel();
    let screen = LAST.fetch_add(1, Ordering::Relaxed);
    screens()?.get_or_insert_default().insert(screen, Screen { says, flow: flow.clone(), pictures: pictures.call() });

    let shown = flow.clone();
    thread::spawn(move || {
        let _hub = hub; // It stays as long as the pictures come.
        let reason = show(pictures, &shown);
        end(screen, reason, &shown);
    });
    thread::spawn(move || {
        if let Err(reason) = pass_on(line, has_home_button, &heard, &flow) {
            end(screen, reason, &flow);
        }
    });
    Ok(screen)
}

/// Tells the page once, and not at all when the page closed it.
fn end(screen: u32, reason: String, flow: &Flow) {
    let Some(gone) = screens().ok().and_then(|mut screens| screens.get_or_insert_default().remove(&screen)) else { return };
    gone.pictures.end();
    flow.tell(&Told::Failed { message: reason });
}

pub fn say(screen: u32, say: Say) -> Result<(), String> {
    // An error, or an agent would think that it arrived.
    let gone = || "The screen of the simulator is closed, so nothing was sent.".to_owned();
    screens()?.get_or_insert_default().get(&screen).ok_or_else(gone)?.says.send(say).map_err(|_| gone())
}

pub fn drawn(screen: u32) -> Result<(), String> {
    let flow = screens()?.get_or_insert_default().get(&screen).map(|screen| screen.flow.clone());
    flow.map_or(Ok(()), |flow| flow.pass(FlowState::drawn))
}

pub fn close(screen: u32) -> Result<(), String> {
    let gone = screens()?.get_or_insert_default().remove(&screen);
    if let Some(screen) = gone {
        screen.pictures.end();
    }
    Ok(())
}

/// The page was loaded again, so nobody looks at them.
pub fn close_all() {
    let gone = screens().ok().and_then(|mut screens| screens.take());
    for screen in gone.into_iter().flatten() {
        screen.1.pictures.end();
    }
}

fn request(hub: &Guest, method: &str, path: &str, body: Option<String>, limit: Option<Duration>) -> Result<Response, String> {
    let mut headers = vec![("Authorization".to_owned(), format!("Bearer {}", hub.token))];
    if body.is_some() {
        headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
    }
    let url = format!("http://127.0.0.1:{}{HELPER}{path}", hub.port);
    curl::send(&Request { method, url: &url, headers, body, limit }, |_| {})
        .map_err(|error| format!("The simulator did not answer. {error}"))
}

/// The hub begins to read the screen. Nothing changes when it already does.
fn attach(hub: &Guest, id: &str) -> Result<(), String> {
    let mut answer = request(hub, "POST", "/grid/api/start", Some(json!({ "udid": id }).to_string()), Some(ATTACH_TIME))?;
    let text = answer.text()?;
    let told: Value = serde_json::from_str(&text).unwrap_or_default();
    if answer.status == 200 && told["ok"] != false {
        return Ok(());
    }
    let reason = told["error"].as_str().map_or_else(|| format!("Status {}.", answer.status), str::to_owned);
    Err(format!("The screen of the simulator could not be read. {reason}"))
}

fn pictures(hub: &Guest, id: &str) -> Result<Response, String> {
    let answer = request(hub, "GET", &format!("/helper/{id}/stream.mjpeg"), None, None)?;
    if answer.status != 200 {
        return Err(format!("The simulator sent no picture. Status {}.", answer.status));
    }
    Ok(answer)
}

/// Until there are no more. Returns why.
fn show(mut pictures: Response, flow: &Flow) -> String {
    loop {
        let passed = match next_picture(&mut pictures.body) {
            Ok(Some(picture)) => flow.pass(|state| state.offer(picture)),
            Ok(None) => return "The simulator sends no more pictures.".to_owned(),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = passed {
            return format!("The picture of the simulator stopped. {error}");
        }
    }
}

/// One part of the answer: some headers, an empty line, and the picture.
fn next_picture(body: &mut impl BufRead) -> std::io::Result<Option<Vec<u8>>> {
    let mut length = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        if body.read_until(b'\n', &mut line)? == 0 {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&line);
        if let Some((name, value)) = text.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        } else if text.trim().is_empty()
            && let Some(length) = length
        {
            if length > LARGEST_PICTURE {
                return Err(ErrorKind::InvalidData.into());
            }
            let mut picture = vec![0; length];
            body.read_exact(&mut picture)?;
            return Ok(Some(picture));
        }
    }
}

type Line = WebSocket<TcpStream>;

fn broke(error: impl std::fmt::Display) -> String {
    format!("The simulator takes no input any more. {error}")
}

fn connect(hub: &Guest, id: &str) -> Result<Line, String> {
    let url = format!("ws://127.0.0.1:{}{HELPER}/helper/ws?device={id}", hub.port);
    let mut request = url.into_client_request().map_err(broke)?;
    let mut value = HeaderValue::from_str(&format!("Bearer {}", hub.token)).map_err(broke)?;
    value.set_sensitive(true);
    request.headers_mut().insert("Authorization", value);
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, hub.port));
    let stream = TcpStream::connect_timeout(&address, CONNECT_TIME).map_err(broke)?;
    stream.set_nodelay(true).map_err(broke)?;
    stream.set_read_timeout(Some(CONNECT_TIME)).map_err(broke)?;
    stream.set_write_timeout(Some(CONNECT_TIME)).map_err(broke)?;
    let (line, _) = tungstenite::client(request, stream).map_err(|error| broke(error.to_string()))?;
    Ok(line)
}

/// One byte says what it is, and JSON says the rest.
fn message(say: &Say) -> Vec<u8> {
    let (tag, body) = match say {
        Say::Touch { phase, x, y } => (3, json!({ "type": phase, "x": x.clamp(0., 1.), "y": y.clamp(0., 1.) })),
        Say::Button { button } => (4, json!({ "button": button })),
        Say::Key { down, usage, key, shifted } => {
            let mut body = json!({ "type": if *down { "down" } else { "up" }, "usage": usage });
            if let Some(key) = key {
                body["key"] = json!(key);
            }
            if *shifted {
                body["shifted"] = json!(true);
            }
            (6, body)
        }
        Say::Turn { orientation } => (7, json!({ "orientation": orientation })),
    };
    let mut message = vec![tag];
    message.extend(body.to_string().bytes());
    message
}

/// The messages for one thing that the user does. Without a button, `home` does nothing over some screens of the
/// system, such as Spotlight, so the swipe from the bottom edge follows. On a device with a button, that swipe
/// would open something else.
fn messages(say: &Say, has_home_button: bool) -> Vec<Vec<u8>> {
    let mut messages = vec![message(say)];
    if !has_home_button && matches!(say, Say::Button { button: Button::Home }) {
        messages.push([&[4][..], br#"{"button":"swipe_home"}"#].concat());
    }
    messages
}

fn read(message: &[u8]) -> Option<Told> {
    let (0x82, body) = message.split_first()? else { return None };
    let shape: Value = serde_json::from_slice(body).ok()?;
    Some(Told::Config {
        width: u32::try_from(shape["width"].as_u64()?).ok()?,
        height: u32::try_from(shape["height"].as_u64()?).ok()?,
        orientation: serde_json::from_value(shape["orientation"].clone()).ok()?,
    })
}

/// Until the page closes the screen.
fn pass_on(mut line: Line, has_home_button: bool, says: &Receiver<Say>, flow: &Flow) -> Result<(), String> {
    loop {
        match says.recv_timeout(TURN_TIME) {
            Ok(say) => {
                line.get_ref().set_nonblocking(false).map_err(broke)?;
                for (index, message) in messages(&say, has_home_button).into_iter().enumerate() {
                    if index > 0 {
                        thread::sleep(HOME_GAP);
                    }
                    line.send(Message::binary(message)).map_err(broke)?;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                // Nobody needs to know how it ends.
                let _ = line.close(None);
                return Ok(());
            }
        }
        line.get_ref().set_nonblocking(true).map_err(broke)?;
        loop {
            match line.read() {
                Ok(Message::Binary(news)) => {
                    if let Some(told) = read(&news) {
                        flow.tell(&told);
                    }
                }
                Ok(_) => {}
                Err(Error::Io(error)) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => return Err(broke(error)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::BufReader;

    use super::*;

    #[test]
    fn reads_the_pictures_one_by_one() {
        let sent = b"--frame\r\nContent-Type: image/jpeg\r\nContent-Length: 4\r\n\r\n\r\n:a\r\n--frame\r\nContent-Length: 2\r\n\r\nhi\r\n";
        let mut body = BufReader::with_capacity(3, &sent[..]);
        assert_eq!(next_picture(&mut body).unwrap().unwrap(), b"\r\n:a");
        assert_eq!(next_picture(&mut body).unwrap().unwrap(), b"hi");
        assert_eq!(next_picture(&mut body).unwrap(), None);
        let mut large = &b"Content-Length: 99999999999\r\n\r\n"[..];
        assert!(next_picture(&mut large).is_err());
    }

    #[test]
    fn a_slow_page_gets_only_the_newest_picture() {
        let mut state = FlowState::default();
        assert_eq!(state.offer(vec![1]), Some(vec![1]));
        assert_eq!(state.offer(vec![2]), None);
        assert_eq!(state.offer(vec![3]), None);
        assert_eq!(state.drawn(), Some(vec![3]));
        assert_eq!(state.offer(vec![3]), None);
        assert_eq!(state.drawn(), None);
        assert_eq!(state.offer(vec![3]), None, "it is the one that the page shows");
        assert_eq!(state.offer(vec![4]), Some(vec![4]));
    }

    #[test]
    fn home_also_swipes_where_no_button_is() {
        let home = Say::Button { button: Button::Home };
        assert_eq!(messages(&home, true), [b"\x04{\"button\":\"home\"}".to_vec()]);
        assert_eq!(messages(&home, false)[1], b"\x04{\"button\":\"swipe_home\"}");
        assert_eq!(messages(&Say::Button { button: Button::Lock }, false).len(), 1);
    }

    #[test]
    fn a_screen_that_is_gone_takes_nothing() {
        assert!(say(u32::MAX, Say::Button { button: Button::Home }).is_err());
    }

    #[test]
    fn speaks_as_the_hub_does() {
        let say = |value: Value| message(&serde_json::from_value(value).unwrap());
        assert_eq!(say(json!({ "kind": "touch", "phase": "begin", "x": 0.5, "y": 2 })), b"\x03{\"type\":\"begin\",\"x\":0.5,\"y\":1.0}");
        assert_eq!(say(json!({ "kind": "button", "button": "app_switcher" })), b"\x04{\"button\":\"app_switcher\"}");
        assert_eq!(say(json!({ "kind": "key", "down": false, "usage": 40 })), b"\x06{\"type\":\"up\",\"usage\":40}");
        let shifted = say(json!({ "kind": "key", "down": true, "usage": 4, "key": "A", "shifted": true }));
        assert_eq!(shifted[0], 6);
        assert_eq!(
            serde_json::from_slice::<Value>(&shifted[1..]).unwrap(),
            json!({ "type": "down", "usage": 4, "key": "A", "shifted": true })
        );
        let told = read(b"\x82{\"width\":1206,\"height\":2622,\"orientation\":\"landscape_left\"}");
        assert_eq!(
            told,
            Some(Told::Config { width: 1206, height: 2622, orientation: Orientation::LandscapeLeft })
        );
        assert_eq!(read(b"\x83{}"), None);
    }

    /// `KRAKEN_DEVICE=<udid> KRAKEN_HUB=<folder> cargo test shows_a_simulator -- --ignored --nocapture`
    /// Shows a simulator that runs, and turns it once.
    #[test]
    #[ignore = "needs a simulator that runs"]
    fn shows_a_simulator() {
        use std::{env, path::PathBuf, time::Instant};
        let (Ok(id), Ok(folder)) = (env::var("KRAKEN_DEVICE"), env::var("KRAKEN_HUB")) else {
            return println!("KRAKEN_DEVICE and KRAKEN_HUB are not set");
        };
        let start = Instant::now();
        let hub = super::super::hub::enter(&PathBuf::from(folder), &super::super::developer().unwrap()).unwrap();
        println!("{:5.2} the hub runs", start.elapsed().as_secs_f32());
        let (tell, heard) = mpsc::channel();
        let channel = FrameChannel::new(move |body| {
            let _ = tell.send(body);
            Ok(())
        });
        let screen = open(hub, &id, false, channel).unwrap();
        println!("{:5.2} the screen is open", start.elapsed().as_secs_f32());
        let listen = |time: u64| {
            let (since, mut pictures, mut told) = (Instant::now(), 0, String::new());
            while let Ok(body) = heard.recv_timeout(Duration::from_secs(time).saturating_sub(since.elapsed())) {
                match body {
                    InvokeResponseBody::Raw(picture) => {
                        assert!(picture.starts_with(&[0xff, 0xd8]));
                        pictures += 1;
                        drawn(screen).unwrap();
                    }
                    InvokeResponseBody::Json(text) => told.push_str(&text),
                }
            }
            println!("{:5.2} {pictures} pictures, {told}", start.elapsed().as_secs_f32());
            (pictures, told)
        };
        assert!(listen(3).0 > 0);
        say(screen, Say::Turn { orientation: Orientation::LandscapeLeft }).unwrap();
        assert!(listen(3).1.contains("landscape_left"));
        say(screen, Say::Turn { orientation: Orientation::Portrait }).unwrap();
        assert!(listen(3).1.contains("portrait"));
        close(screen).unwrap();
        assert!(!listen(1).1.contains("failed"));
        let stopping = Instant::now();
        super::super::hub::quit();
        println!("the hub ended after {:.2}", stopping.elapsed().as_secs_f32());
    }
}
