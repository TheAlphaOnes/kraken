//! The live screen of one simulator or emulator: pictures go to the page, and touches, keys and buttons come back.
//! A simulator sends JPEG pictures and takes input on a socket beside them. An emulator has one socket for H.264
//! video and input.

use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, ErrorKind},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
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

const SIMULATORS: &str = "/vendor/serve-sim";
const EMULATORS: &str = "/vendor/serve-emu";
/// The first look at a simulator that has just started takes long.
const ATTACH_TIME: Duration = Duration::from_secs(90);
const CONNECT_TIME: Duration = Duration::from_secs(10);
/// How long it waits for input before it looks for news.
const TURN_TIME: Duration = Duration::from_millis(100);
/// Between the Home button and the swipe that follows it, so that the first has begun.
const HOME_GAP: Duration = Duration::from_millis(300);
const LARGEST_PICTURE: usize = 32 * 1024 * 1024;
/// How long an emulator is listened to before input is looked for.
const VIDEO_TURN: Duration = Duration::from_millis(10);
/// An emulator that was just started needs a while before the hub can film it.
const WARM_UP_TIME: Duration = Duration::from_secs(60);
const ASK_GAP: Duration = Duration::from_secs(2);
/// Without those of the 5 seconds that the hub waits after a failure.
const MOST_FAILURES: u32 = 2;
/// A socket that closed is opened again this often in a row.
const RECONNECTS: u32 = 3;
const RECONNECT_GAP: Duration = Duration::from_secs(1);
/// More video than this waits only when the page does not keep up.
const MOST_WAITING: usize = 60;
/// The hub cuts a longer text without saying so.
const LONGEST_TEXT: usize = 300;
/// Of the header before each piece of video: "SEMU", its version and then the flags.
const HEADER: usize = 24;
const VERSION: u8 = 2;

pub enum Target {
    Ios { id: String, has_home_button: bool },
    /// `turn` tilts it, which is done with `adb` and not through the hub.
    Android { serial: String, turn: Turn },
}

pub type Turn = Box<dyn Fn(Orientation) -> Result<(), String> + Send>;

/// What the user does. The places go from 0 to 1 in the frame that the hub sends. `Key` is only for a simulator,
/// `Text`, `Keycode` and `Refresh` only for an emulator.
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
    Text { text: String },
    /// A key with the number that Android gives it, and the keys that are held with it.
    Keycode {
        down: bool,
        keycode: u16,
        #[serde(default)]
        meta: u32,
    },
    /// The page cannot go on with the video, and needs a whole picture.
    Refresh,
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
    /// Only Android has it.
    Back,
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
    /// With `video`, what follows are pieces of H.264, each after a byte that is 1 for a whole picture.
    Config { width: u32, height: u32, orientation: Orientation, video: bool },
    /// The emulator refused some input.
    Problem { message: String },
    /// The screen is over.
    Failed { message: String },
}

/// Gives the page one picture at a time: always the newest one, or every piece of a video in its order.
struct Flow {
    channel: FrameChannel,
    state: Mutex<FlowState>,
}

#[derive(Default)]
struct FlowState {
    is_drawing: bool,
    next: VecDeque<Vec<u8>>,
    /// Video was dropped, so only a whole picture can follow.
    awaits_key: bool,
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
            self.next.clear();
            self.next.push_back(picture);
            return None;
        }
        self.is_drawing = true;
        Some(picture)
    }

    /// Pieces of video build on each other, so none in between is dropped. When the page is too slow, all that wait
    /// go, and `true` asks for a new whole picture.
    fn offer_video(&mut self, piece: Vec<u8>) -> (Option<Vec<u8>>, bool) {
        if self.awaits_key && piece.first() != Some(&1) {
            return (None, false);
        }
        self.awaits_key = false;
        if !self.is_drawing {
            self.is_drawing = true;
            return (Some(piece), false);
        }
        self.next.push_back(piece);
        if self.next.len() <= MOST_WAITING {
            return (None, false);
        }
        self.next.clear();
        self.awaits_key = true;
        (None, true)
    }

    fn drawn(&mut self) -> Option<Vec<u8>> {
        let next = self.next.pop_front();
        self.is_drawing = next.is_some();
        next
    }
}

impl Flow {
    /// A new socket begins with a whole picture, and nothing of the old one may follow it.
    fn restart(&self) -> Result<(), String> {
        let mut state = self.state.lock().map_err(|error| error.to_string())?;
        state.next.clear();
        state.awaits_key = true;
        Ok(())
    }

    /// True when a new whole picture is needed.
    fn pass_video(&self, piece: Vec<u8>) -> Result<bool, String> {
        let mut asks = false;
        self.pass(|state| {
            let (send, is_needed) = state.offer_video(piece);
            asks = is_needed;
            send
        })?;
        Ok(asks)
    }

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
    /// The pictures of a simulator. An emulator ends when nothing can be said to it any more.
    pictures: Option<Call>,
    is_android: bool,
}

impl Screen {
    fn end_pictures(&self) {
        if let Some(pictures) = &self.pictures {
            pictures.end();
        }
    }
}

static SCREENS: Mutex<Option<HashMap<u32, Screen>>> = Mutex::new(None);
static LAST: AtomicU32 = AtomicU32::new(0);

fn screens() -> Result<MutexGuard<'static, Option<HashMap<u32, Screen>>>, String> {
    SCREENS.lock().map_err(|_| "The simulators cannot be shown any more. Restart KrakenCode.".to_owned())
}

pub fn open(hub: Guest, target: Target, channel: FrameChannel) -> Result<u32, String> {
    let flow = Arc::new(Flow { channel, state: Mutex::default() });
    match target {
        Target::Ios { id, has_home_button } => open_simulator(hub, &id, has_home_button, flow),
        Target::Android { serial, turn } => open_emulator(hub, serial, turn, flow),
    }
}

fn keep(screen: Screen) -> Result<u32, String> {
    let number = LAST.fetch_add(1, Ordering::Relaxed);
    screens()?.get_or_insert_default().insert(number, screen);
    Ok(number)
}

fn open_simulator(hub: Guest, id: &str, has_home_button: bool, flow: Arc<Flow>) -> Result<u32, String> {
    attach(&hub, id)?;
    let line = connect(&hub, &format!("{SIMULATORS}/helper/ws?device={id}"))?;
    let pictures = pictures(&hub, id)?;

    let (says, heard) = mpsc::channel();
    let screen =
        keep(Screen { says, flow: flow.clone(), pictures: Some(pictures.call()), is_android: false })?;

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

fn film(hub: &Guest, serial: &str) -> Result<(Line, Shape), String> {
    let (width, height) = watch(hub, serial)?;
    let line = connect(hub, &format!("{EMULATORS}/ws?device={serial}&frame-meta=1"))?;
    line.get_ref().set_read_timeout(Some(VIDEO_TURN)).map_err(broke)?;
    Ok((line, Shape { width, height, asked: None }))
}

fn open_emulator(hub: Guest, serial: String, turn: Turn, flow: Arc<Flow>) -> Result<u32, String> {
    let (mut line, mut shape) = film(&hub, &serial)?;
    // Before the first piece of video, so that the page knows what comes.
    flow.tell(&shape.config());

    let (says, heard) = mpsc::channel();
    let screen = keep(Screen { says, flow: flow.clone(), pictures: None, is_android: true })?;
    thread::spawn(move || {
        let mut lost = 0;
        while let Err(reason) = stream(&mut line, &turn, &mut shape, &heard, &flow, &mut lost) {
            let is_open = screens().is_ok_and(|mut screens| screens.get_or_insert_default().contains_key(&screen));
            if !is_open || lost >= RECONNECTS {
                return end(screen, reason, &flow);
            }
            lost += 1;
            thread::sleep(RECONNECT_GAP);
            match film(&hub, &serial).and_then(|film| flow.restart().map(|()| film)) {
                Ok((again, seen)) => {
                    line = again;
                    shape = Shape { asked: shape.asked, ..seen };
                    flow.tell(&shape.config());
                }
                Err(again) => return end(screen, format!("{reason} {again}"), &flow),
            }
        }
    });
    Ok(screen)
}

/// Tells the page once, and not at all when the page closed it.
fn end(screen: u32, reason: String, flow: &Flow) {
    let Some(gone) = screens().ok().and_then(|mut screens| screens.get_or_insert_default().remove(&screen)) else { return };
    gone.end_pictures();
    flow.tell(&Told::Failed { message: reason });
}

pub fn say(screen: u32, say: Say) -> Result<(), String> {
    // An error, or an agent would think that it arrived.
    let gone = || "The screen of the simulator is closed, so nothing was sent.".to_owned();
    let mut screens = screens()?;
    let screen = screens.get_or_insert_default().get(&screen).ok_or_else(gone)?;
    let fits = match say {
        Say::Text { .. } | Say::Keycode { .. } | Say::Refresh | Say::Button { button: Button::Back } => screen.is_android,
        Say::Key { .. } => !screen.is_android,
        Say::Touch { .. } | Say::Button { .. } | Say::Turn { .. } => true,
    };
    if !fits {
        return Err("This simulator cannot do that, so nothing was sent.".to_owned());
    }
    screen.says.send(say).map_err(|_| gone())
}

pub fn drawn(screen: u32) -> Result<(), String> {
    let flow = screens()?.get_or_insert_default().get(&screen).map(|screen| screen.flow.clone());
    flow.map_or(Ok(()), |flow| flow.pass(FlowState::drawn))
}

pub fn close(screen: u32) -> Result<(), String> {
    let gone = screens()?.get_or_insert_default().remove(&screen);
    if let Some(screen) = gone {
        screen.end_pictures();
    }
    Ok(())
}

/// The page was loaded again, so nobody looks at them.
pub fn close_all() {
    let gone = screens().ok().and_then(|mut screens| screens.take());
    for screen in gone.into_iter().flatten() {
        screen.1.end_pictures();
    }
}

fn request(hub: &Guest, method: &str, path: &str, body: Option<String>, limit: Option<Duration>) -> Result<Response, String> {
    let mut headers = vec![("Authorization".to_owned(), format!("Bearer {}", hub.token))];
    if body.is_some() {
        headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
    }
    let url = format!("http://127.0.0.1:{}{path}", hub.port);
    curl::send(&Request { method, url: &url, headers, body, limit }, |_| {})
        .map_err(|error| format!("The simulator did not answer. {error}"))
}

/// The hub begins to read the screen. Nothing changes when it already does.
fn attach(hub: &Guest, id: &str) -> Result<(), String> {
    let mut answer = request(hub, "POST", &format!("{SIMULATORS}/grid/api/start"), Some(json!({ "udid": id }).to_string()), Some(ATTACH_TIME))?;
    let text = answer.text()?;
    let told: Value = serde_json::from_str(&text).unwrap_or_default();
    if answer.status == 200 && told["ok"] != false {
        return Ok(());
    }
    let reason = told["error"].as_str().map_or_else(|| format!("Status {}.", answer.status), str::to_owned);
    Err(format!("The screen of the simulator could not be read. {reason}"))
}

fn pictures(hub: &Guest, id: &str) -> Result<Response, String> {
    let answer = request(hub, "GET", &format!("{SIMULATORS}/helper/{id}/stream.mjpeg"), None, None)?;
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

fn connect(hub: &Guest, path: &str) -> Result<Line, String> {
    let url = format!("ws://127.0.0.1:{}{path}", hub.port);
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

/// One byte says what it is, and JSON says the rest. None for what only an emulator takes.
fn message(say: &Say) -> Option<Vec<u8>> {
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
        Say::Text { .. } | Say::Keycode { .. } | Say::Refresh => return None,
    };
    let mut message = vec![tag];
    message.extend(body.to_string().bytes());
    Some(message)
}

/// The messages for one thing that the user does. Without a button, `home` does nothing over some screens of the
/// system, such as Spotlight, so the swipe from the bottom edge follows. On a device with a button, that swipe
/// would open something else.
fn messages(say: &Say, has_home_button: bool) -> Vec<Vec<u8>> {
    let mut messages: Vec<Vec<u8>> = message(say).into_iter().collect();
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
        video: false,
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

/// The hub begins to read the screen of an emulator when it is first asked about it. Returns its size.
fn watch(hub: &Guest, serial: &str) -> Result<(u32, u32), String> {
    let path = format!("{EMULATORS}/health?device={serial}");
    let (since, mut failures, mut reason) = (Instant::now(), 0, "It did not answer in time.".to_owned());
    loop {
        let mut answer = request(hub, "GET", &path, None, Some(ATTACH_TIME))?;
        let told: Value = serde_json::from_str(&answer.text()?).unwrap_or_default();
        let size = |side: &str| told["size"][side].as_u64().and_then(|side| u32::try_from(side).ok()).filter(|side| *side > 0);
        if answer.status == 200
            && told["ok"] == true
            && let (Some(width), Some(height)) = (size("width"), size("height"))
        {
            return Ok((width, height));
        }
        let said = told["error"].as_str().or_else(|| told["lastError"].as_str());
        if let Some(said) = said.filter(|said| !said.contains("cooling down")) {
            reason = said.to_owned();
            failures += 1;
        }
        if failures >= MOST_FAILURES || since.elapsed() >= WARM_UP_TIME {
            return Err(format!(
                "The screen of the emulator could not be read. {reason}\nThe first time, the device hub downloads a \
                 small helper from GitHub, so check the connection."
            ));
        }
        thread::sleep(ASK_GAP);
    }
}

/// What the page is told about the video of an emulator.
struct Shape {
    width: u32,
    height: u32,
    /// What the user turned it to last.
    asked: Option<Orientation>,
}

impl Shape {
    /// The picture is upright as it comes. An app can refuse to turn, so what was asked for counts only when the
    /// shape agrees with it.
    fn config(&self) -> Told {
        let is_wide = self.width > self.height;
        let is_sideways = |orientation: &Orientation| {
            matches!(orientation, Orientation::LandscapeLeft | Orientation::LandscapeRight)
        };
        let plain = if is_wide { Orientation::LandscapeLeft } else { Orientation::Portrait };
        let orientation = self.asked.filter(|asked| is_sideways(asked) == is_wide).unwrap_or(plain);
        Told::Config { width: self.width, height: self.height, orientation, video: true }
    }

    /// What a text message of the hub says.
    fn hear(&mut self, text: &str) -> Option<Told> {
        let told: Value = serde_json::from_str(text).ok()?;
        if told["type"] == "video-session" {
            self.width = u32::try_from(told["size"]["width"].as_u64()?).ok()?;
            self.height = u32::try_from(told["size"]["height"].as_u64()?).ok()?;
            return Some(self.config());
        }
        let error = told["error"].as_str().filter(|_| told["ok"] == false)?;
        Some(Told::Problem { message: format!("The emulator did not take the input. {error}") })
    }
}

/// The piece of video in a message of the hub, after a byte that is 1 for a whole picture.
fn piece(message: &[u8]) -> Option<Vec<u8>> {
    let header = message.get(..HEADER)?;
    if header[..4] != *b"SEMU" || header[4] != VERSION {
        return None;
    }
    let mut piece = vec![header[5] & 1];
    piece.extend_from_slice(&message[HEADER..]);
    Some(piece)
}

/// Splits a text into parts that the hub does not cut, between characters.
fn parts(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(LONGEST_TEXT);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, after) = rest.split_at(end);
        parts.push(part);
        rest = after;
    }
    parts
}

/// The messages for an emulator. `ack` keeps the hub from answering each, errors still come.
fn emulator_messages(say: &Say) -> Vec<Value> {
    let action = |down: bool| if down { "down" } else { "up" };
    let one = match say {
        Say::Touch { phase, x, y } => {
            let phase = match phase {
                Phase::Begin => "down",
                Phase::Move => "move",
                Phase::End => "up",
            };
            json!({ "type": "touch", "action": phase, "x": x.clamp(0., 1.), "y": y.clamp(0., 1.) })
        }
        Say::Button { button } => json!({ "type": match button {
            Button::Home => "home",
            Button::AppSwitcher => "recents",
            Button::Lock => "power",
            Button::Back => "back",
        } }),
        Say::Keycode { down, keycode, meta } => {
            json!({ "type": "key", "keycode": keycode, "action": action(*down), "metaState": meta })
        }
        Say::Text { text } => {
            return parts(text).into_iter().map(|part| json!({ "type": "text", "text": part, "ack": false })).collect();
        }
        Say::Refresh => json!({ "type": "reset-video" }),
        // The orientation goes by a request of its own, and a key of USB is only for a simulator.
        Say::Turn { .. } | Say::Key { .. } => return Vec::new(),
    };
    let mut one = one;
    one["ack"] = json!(false);
    vec![one]
}

/// Video and input of an emulator, until the page closes the screen.
fn stream(
    line: &mut Line,
    turn: &Turn,
    shape: &mut Shape,
    says: &Receiver<Say>,
    flow: &Flow,
    lost: &mut u32,
) -> Result<(), String> {
    let send = |line: &mut Line, say: &Say| {
        emulator_messages(say).iter().try_for_each(|message| line.send(Message::text(message.to_string())).map_err(broke))
    };
    loop {
        loop {
            match says.try_recv() {
                Ok(Say::Turn { orientation }) => match turn(orientation) {
                    Ok(()) => {
                        shape.asked = Some(orientation);
                        flow.tell(&shape.config());
                    }
                    Err(message) => flow.tell(&Told::Problem { message }),
                },
                Ok(say) => send(line, &say)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // Nobody needs to know how it ends.
                    let _ = line.close(None);
                    return Ok(());
                }
            }
        }
        match line.read() {
            Ok(Message::Binary(news)) => {
                if let Some(piece) = piece(&news) {
                    *lost = 0;
                    let is_behind =
                        flow.pass_video(piece).map_err(|error| format!("The picture of the emulator stopped. {error}"))?;
                    if is_behind {
                        send(line, &Say::Refresh)?;
                    }
                }
            }
            Ok(Message::Text(text)) => {
                if let Some(told) = shape.hear(&text) {
                    flow.tell(&told);
                }
            }
            Ok(Message::Close(close)) => {
                // Sends the answer to the close. It fails when the hub is already away.
                let _ = line.flush();
                let reason = close.map(|close| close.reason.to_string()).unwrap_or_default();
                return Err(format!("The emulator sends no more pictures. {reason}"));
            }
            Ok(_) => {}
            Err(Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(format!("The emulator sends no more pictures. {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{io::BufReader, net::TcpListener};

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
        let say = |value: Value| message(&serde_json::from_value(value).unwrap()).unwrap();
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
            Some(Told::Config { width: 1206, height: 2622, orientation: Orientation::LandscapeLeft, video: false })
        );
        assert_eq!(read(b"\x83{}"), None);
    }

    #[test]
    fn a_slow_page_gets_every_piece_or_a_new_start() {
        let mut state = FlowState::default();
        assert_eq!(state.offer_video(vec![1, 0]), (Some(vec![1, 0]), false));
        assert_eq!(state.offer_video(vec![0, 1]), (None, false));
        assert_eq!(state.offer_video(vec![0, 1]), (None, false), "the same bytes are not dropped");
        assert_eq!(state.drawn(), Some(vec![0, 1]));
        assert_eq!(state.drawn(), Some(vec![0, 1]));
        assert_eq!(state.drawn(), None);

        assert!(state.offer_video(vec![0]).0.is_some());
        for _ in 0..MOST_WAITING {
            assert_eq!(state.offer_video(vec![0]), (None, false));
        }
        assert_eq!(state.offer_video(vec![0]), (None, true));
        assert_eq!(state.offer_video(vec![0]), (None, false), "until a whole picture comes");
        assert_eq!(state.drawn(), None);
        assert_eq!(state.offer_video(vec![0]), (None, false));
        assert_eq!(state.offer_video(vec![1, 9]), (Some(vec![1, 9]), false));
    }

    fn header(version: u8, flags: u8) -> Vec<u8> {
        let mut header = b"SEMU".to_vec();
        header.extend([version, flags, 0, 0]);
        header.resize(HEADER, 7);
        header
    }

    #[test]
    fn reads_a_piece_of_video() {
        let message = [header(VERSION, 1), vec![0, 0, 0, 1, 0x67]].concat();
        assert_eq!(piece(&message), Some(vec![1, 0, 0, 0, 1, 0x67]));
        assert_eq!(piece(&[header(VERSION, 0), vec![5]].concat()), Some(vec![0, 5]));
        assert_eq!(piece(&[header(1, 1), vec![5]].concat()), None);
        assert_eq!(piece(b"SEMU"), None);
        assert_eq!(piece(&[0; 40]), None);
    }

    #[test]
    fn speaks_to_an_emulator() {
        let say = |value: Value| emulator_messages(&serde_json::from_value(value).unwrap());
        assert_eq!(
            say(json!({ "kind": "touch", "phase": "begin", "x": 0.5, "y": 2 })),
            [json!({ "type": "touch", "action": "down", "x": 0.5, "y": 1.0, "ack": false })]
        );
        for (button, kind) in [("home", "home"), ("app_switcher", "recents"), ("lock", "power"), ("back", "back")] {
            assert_eq!(say(json!({ "kind": "button", "button": button })), [json!({ "type": kind, "ack": false })]);
        }
        assert_eq!(
            say(json!({ "kind": "keycode", "down": true, "keycode": 29, "meta": 65 })),
            [json!({ "type": "key", "keycode": 29, "action": "down", "metaState": 65, "ack": false })]
        );
        let long = format!("{}é{}", "a".repeat(LONGEST_TEXT - 1), "b".repeat(LONGEST_TEXT));
        let sent: Vec<String> =
            say(json!({ "kind": "text", "text": long })).iter().map(|one| one["text"].as_str().unwrap().to_owned()).collect();
        assert_eq!(sent.concat(), long);
        assert!(sent.len() == 3 && sent.iter().all(|part| part.len() <= LONGEST_TEXT));
        assert!(say(json!({ "kind": "text", "text": "" })).is_empty());
    }

    #[test]
    fn hears_an_emulator() {
        let mut shape = Shape { width: 100, height: 200, asked: None };
        let told = |width, height, orientation| Some(Told::Config { width, height, orientation, video: true });
        assert_eq!(Some(shape.config()), told(100, 200, Orientation::Portrait));
        shape.asked = Some(Orientation::LandscapeRight);
        assert_eq!(Some(shape.config()), told(100, 200, Orientation::Portrait), "the app did not turn");
        let session = r#"{"type":"video-session","size":{"width":200,"height":100}}"#;
        assert_eq!(shape.hear(session), told(200, 100, Orientation::LandscapeRight));
        assert!(matches!(shape.hear(r#"{"ok":false,"error":"no"}"#), Some(Told::Problem { .. })));
        assert_eq!(shape.hear(r#"{"ok":true}"#), None);
        assert_eq!(shape.hear("no json"), None);
    }

    /// A stand-in for the hub: it answers the health check, and speaks the socket of an emulator.
    #[test]
    fn shows_the_video_of_an_emulator_and_passes_input() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (said, hears) = mpsc::channel::<String>();
        let server = thread::spawn(move || {
            use std::io::{Read, Write};
            let ready = r#"{"ok":true,"status":"streaming","size":{"width":100,"height":200}}"#;
            let answer_health = |answer: &str| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 2048];
                let count = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..count]);
                assert!(request.starts_with("GET /vendor/serve-emu/health?device=emulator-5554 "), "{request}");
                assert!(request.contains("Bearer secret"));
                let status = if answer.contains("\"ok\":true") { "200 OK" } else { "503 Service Unavailable" };
                let length = answer.len();
                write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{answer}").unwrap();
            };
            answer_health(r#"{"ok":false,"error":"serve-emu start for emulator-5554 is cooling down after a failure"}"#);
            answer_health(ready);
            let accept = || {
                let (stream, _) = listener.accept().unwrap();
                let check = |request: &tungstenite::handshake::server::Request, response| {
                    assert_eq!(request.uri().to_string(), "/vendor/serve-emu/ws?device=emulator-5554&frame-meta=1");
                    assert_eq!(request.headers()["Authorization"], "Bearer secret");
                    Ok(response)
                };
                tungstenite::accept_hdr(stream, check).unwrap()
            };
            let mut socket = accept();
            socket.close(None).unwrap();
            while socket.read().is_ok() {}
            // The socket is opened again.
            answer_health(ready);
            let mut socket = accept();
            socket.send(Message::binary([header(VERSION, 1), vec![10]].concat())).unwrap();
            socket.send(Message::binary([header(VERSION, 0), vec![11]].concat())).unwrap();
            socket.send(Message::text(r#"{"type":"video-session","size":{"width":200,"height":100}}"#)).unwrap();
            while let Ok(message) = socket.read() {
                if let Message::Text(text) = message {
                    said.send(text.to_string()).unwrap();
                    socket.send(Message::text(r#"{"ok":false,"error":"no such key"}"#)).unwrap();
                }
            }
        });
        let (tell, heard) = mpsc::channel();
        let channel = FrameChannel::new(move |body| {
            let _ = tell.send(body);
            Ok(())
        });
        let hub = Guest { port, token: "secret".to_owned() };
        let (turned, turns) = mpsc::channel();
        let turn: Turn = Box::new(move |orientation| {
            turned.send(orientation).map_err(|error| error.to_string())
        });
        let screen = open(hub, Target::Android { serial: "emulator-5554".to_owned(), turn }, channel).unwrap();
        let next = || match heard.recv_timeout(Duration::from_secs(5)).unwrap() {
            InvokeResponseBody::Raw(piece) => format!("{piece:?}"),
            InvokeResponseBody::Json(text) => text,
        };
        let config = next();
        assert!(config.contains(r#""kind":"config","width":100,"height":200"#) && config.contains(r#""video":true"#), "{config}");
        assert_eq!(next(), config, "after the socket was opened again");
        assert_eq!(next(), "[1, 10]");
        // The second piece waits until the page has taken the first.
        assert!(next().contains(r#""width":200,"height":100,"orientation":"landscape_left""#));
        drawn(screen).unwrap();
        assert_eq!(next(), "[0, 11]");
        assert!(say(screen, Say::Key { down: true, usage: 4, key: None, shifted: false }).is_err());
        say(screen, Say::Button { button: Button::Back }).unwrap();
        assert_eq!(hears.recv_timeout(Duration::from_secs(5)).unwrap(), r#"{"ack":false,"type":"back"}"#);
        assert!(next().contains("no such key"));
        say(screen, Say::Turn { orientation: Orientation::PortraitUpsideDown }).unwrap();
        assert!(next().contains(r#""orientation":"landscape_left""#));
        assert_eq!(turns.recv_timeout(Duration::from_secs(5)).unwrap(), Orientation::PortraitUpsideDown);
        close(screen).unwrap();
        server.join().unwrap();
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
        let developer = super::super::developer().unwrap();
        let hub = super::super::hub::enter(&PathBuf::from(folder), Some(&developer), None).unwrap();
        println!("{:5.2} the hub runs", start.elapsed().as_secs_f32());
        let (tell, heard) = mpsc::channel();
        let channel = FrameChannel::new(move |body| {
            let _ = tell.send(body);
            Ok(())
        });
        let screen = open(hub, Target::Ios { id, has_home_button: false }, channel).unwrap();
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
