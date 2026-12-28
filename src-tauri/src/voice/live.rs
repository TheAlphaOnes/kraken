//! A line to Sarvam that stays open while the user speaks: sound goes up, and each word comes
//! back at once. When a sentence ends, its clean text follows.

use std::{
    collections::{HashMap, VecDeque},
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::ipc::Channel;
use tungstenite::{Error, Message, WebSocket, client::IntoClientRequest, http::HeaderValue, stream::MaybeTlsStream};

use super::{Wishes, key};

const HOST: &str = "api.sarvam.ai";
const CONNECT_TIME: Duration = Duration::from_secs(8);
/// How long the line listens before it looks for new sound.
const TURN_TIME: Duration = Duration::from_millis(20);
/// Sarvam closes a line that is quiet for a minute.
const PING_TIME: Duration = Duration::from_secs(20);
/// The page is gone, or the user forgot that it records.
const LONGEST_QUIET: Duration = Duration::from_secs(5 * 60);
/// A sentence that is not written by then is asked for in another way.
const LONGEST_WRITING: Duration = Duration::from_secs(15);
/// 0.5 seconds of sound, in Base64. Sarvam takes no more at once.
const LARGEST_SOUND: usize = 21_500;

/// What the page says. A turn is about one sentence.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Say {
    Begin,
    /// 16 bits, 16 kHz, one channel, in Base64.
    Sound { sound: String },
    End,
    /// Nothing more comes. What was said is still written.
    Finish,
}

/// What the page hears. The turns count from 0.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Told {
    /// All words of the turn so far.
    Words { turn: usize, text: String },
    /// The clean text. `None` when Sarvam failed at this turn.
    Written { turn: usize, text: Option<String> },
    /// The line is over, and turns that are not written yet never will be.
    Failed { message: String },
}

type Line = WebSocket<MaybeTlsStream<TcpStream>>;

static LINES: Mutex<Option<HashMap<u32, Sender<Say>>>> = Mutex::new(None);
static LAST: AtomicU32 = AtomicU32::new(0);

fn lines() -> Result<MutexGuard<'static, Option<HashMap<u32, Sender<Say>>>>, String> {
    LINES.lock().map_err(|_| "The microphone cannot be used any more. Restart KrakenCode.".to_owned())
}

fn told(error: Error) -> String {
    match error {
        Error::Http(answer) => format!("Sarvam refused the live line, with status {}.", answer.status().as_u16()),
        error => format!("The live line to Sarvam broke. {error}"),
    }
}

fn connect(key: &str, wishes: &Wishes) -> Result<Line, String> {
    let url = format!(
        "wss://{HOST}/v2/dictate/ws?language_code={}&mode={}&stream_type=fast&endpointing=manual&encoding=linear16&sample_rate=16000",
        wishes.language()?,
        wishes.mode()
    );
    let mut request = url.into_client_request().map_err(told)?;
    let mut value = HeaderValue::from_str(key).map_err(|_| "This is not a key.".to_owned())?;
    value.set_sensitive(true);
    request.headers_mut().insert("api-subscription-key", value);

    let addresses = (HOST, 443).to_socket_addrs().map_err(|error| format!("Sarvam could not be reached. {error}"))?;
    let mut reason = "Sarvam has no address.".to_owned();
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIME) {
            Ok(stream) => {
                let limits = [
                    stream.set_nodelay(true),
                    stream.set_read_timeout(Some(CONNECT_TIME)),
                    stream.set_write_timeout(Some(CONNECT_TIME)),
                ];
                limits.into_iter().collect::<Result<(), _>>().map_err(|error| error.to_string())?;
                let (mut line, _) = tungstenite::client_tls(request, stream).map_err(|error| match error {
                    tungstenite::HandshakeError::Failure(error) => told(error),
                    tungstenite::HandshakeError::Interrupted(_) => "Sarvam did not answer in time.".to_owned(),
                })?;
                let socket = match line.get_mut() {
                    MaybeTlsStream::Rustls(stream) => &stream.sock,
                    _ => return Err("The line to Sarvam is not private.".to_owned()),
                };
                socket.set_read_timeout(Some(TURN_TIME)).map_err(|error| error.to_string())?;
                return Ok(line);
            }
            Err(error) => reason = format!("Sarvam could not be reached. {error}"),
        }
    }
    Err(reason)
}

fn message(say: Say) -> Result<Value, String> {
    Ok(match say {
        Say::Begin => json!({ "event": "speech_start" }),
        Say::Sound { sound } if sound.len() > LARGEST_SOUND => return Err("This is too much sound at once.".to_owned()),
        Say::Sound { sound } => json!({ "event": "audio_input", "audio": sound }),
        Say::End => json!({ "event": "speech_end" }),
        Say::Finish => json!({ "event": "end" }),
    })
}

/// `Ok(None)` for what the page does not need. An error ends the line.
fn read(text: &str) -> Result<Option<Told>, String> {
    let event: Value = serde_json::from_str(text).map_err(|_| "Sarvam said something that is not JSON.".to_owned())?;
    let turn = event["utterance_idx"].as_u64().and_then(|turn| usize::try_from(turn).ok());
    let text = || event["text"].as_str().unwrap_or_default().trim().to_owned();
    Ok(match (event["event"].as_str().unwrap_or_default(), turn) {
        ("transcript.partial" | "transcript.final", Some(turn)) => Some(Told::Words { turn, text: text() }),
        ("dictation.final", Some(turn)) => {
            // Any other reason still brings the words, only without the clean-up.
            let is_lost = event["degraded"].as_str().is_some_and(|reason| reason.starts_with("asr"));
            Some(Told::Written { turn, text: (!is_lost).then(text) })
        }
        // One of a turn also ends in its `dictation.final`. After another, some words or settings are missing.
        ("error", None) => return Err(format!("Sarvam stopped the live line. {}", event["message"].as_str().unwrap_or_default())),
        _ => None,
    })
}

/// Until all is written, the page closes the line, or something fails.
fn run(key: &str, wishes: &Wishes, says: &Receiver<Say>, tell: impl Fn(Told)) -> Result<(), String> {
    let mut line = connect(key, wishes)?;
    let send = |line: &mut Line, value: Value| line.send(Message::text(value.to_string())).map_err(told);
    let mut update = json!({ "event": "config.update", "style": wishes.style() });
    let words = wishes.vocabulary();
    if !words.is_empty() {
        update["vocabulary"] = words.into();
    }
    send(&mut line, update)?;

    let (mut last_sent, mut last_said) = (Instant::now(), Instant::now());
    // When each turn ended that is not written yet.
    let mut waiting: VecDeque<Instant> = VecDeque::new();
    let mut is_finished = false;
    loop {
        loop {
            match says.try_recv() {
                Ok(say) => {
                    match say {
                        Say::End => waiting.push_back(Instant::now()),
                        Say::Finish => is_finished = true,
                        _ => {}
                    }
                    send(&mut line, message(say)?)?;
                    last_sent = Instant::now();
                    last_said = last_sent;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // The user threw it away, so nobody needs to know how the line ends.
                    let _ = line.close(None);
                    let _ = line.flush();
                    return Ok(());
                }
            }
        }
        if waiting.front().is_some_and(|since| since.elapsed() > LONGEST_WRITING) {
            return Err("Sarvam did not write in time.".to_owned());
        }
        if last_said.elapsed() > LONGEST_QUIET {
            return Err("Nobody spoke for five minutes, so the live line was closed.".to_owned());
        }
        if last_sent.elapsed() > PING_TIME {
            send(&mut line, json!({ "event": "ping" }))?;
            last_sent = Instant::now();
        }
        match line.read() {
            Ok(Message::Text(text)) => {
                if let Some(event) = read(&text)? {
                    if matches!(event, Told::Written { .. }) {
                        waiting.pop_front();
                    }
                    tell(event);
                }
            }
            Ok(Message::Close(_)) | Err(Error::ConnectionClosed | Error::AlreadyClosed) => {
                return if is_finished && waiting.is_empty() { Ok(()) } else { Err("Sarvam closed the live line.".to_owned()) };
            }
            Ok(_) => {}
            Err(Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(told(error)),
        }
        if is_finished && waiting.is_empty() {
            let _ = line.close(None);
            let _ = line.flush();
            return Ok(());
        }
    }
}

/// Returns at once, so that the page can already send while the line opens.
#[tauri::command]
pub fn voice_open(wishes: Wishes, events: Channel<Told>) -> Result<u32, String> {
    let (sender, says) = mpsc::channel();
    let id = LAST.fetch_add(1, Ordering::Relaxed);
    lines()?.get_or_insert_default().insert(id, sender);
    thread::spawn(move || {
        let tell = |event| {
            if let Err(error) = events.send(event) {
                eprintln!("could not tell the page what the user said: {error}");
            }
        };
        let result = key().and_then(|key| run(&key.ok_or("Set your Sarvam key first.")?, &wishes, &says, tell));
        if let Ok(mut lines) = lines() {
            lines.get_or_insert_default().remove(&id);
        }
        if let Err(message) = result {
            tell(Told::Failed { message });
        }
    });
    Ok(id)
}

/// Not async, so that the sound keeps its order.
#[tauri::command]
pub fn voice_say(line: u32, say: Say) -> Result<(), String> {
    // One that is over has already told so.
    if let Some(sender) = lines()?.get_or_insert_default().get(&line) {
        let _ = sender.send(say);
    }
    Ok(())
}

/// Throws away what is not written yet.
#[tauri::command]
pub fn voice_close(line: u32) -> Result<(), String> {
    lines()?.get_or_insert_default().remove(&line);
    Ok(())
}

#[cfg(test)]
mod tests {
    use base64::{Engine, engine::general_purpose::STANDARD};

    use super::*;

    #[test]
    fn reads_what_sarvam_says() {
        let words = read(r#"{"event":"transcript.partial","utterance_idx":2,"text":" open the "}"#).unwrap();
        assert_eq!(words, Some(Told::Words { turn: 2, text: "open the".to_owned() }));
        let written = |degraded: &str| read(&format!(r#"{{"event":"dictation.final","utterance_idx":0,"text":"Hi.","degraded":{degraded}}}"#)).unwrap();
        assert_eq!(written("null"), Some(Told::Written { turn: 0, text: Some("Hi.".to_owned()) }));
        assert_eq!(written(r#""llm_timeout""#), written("null"));
        assert_eq!(written(r#""asr_error""#), Some(Told::Written { turn: 0, text: None }));
        assert_eq!(read(r#"{"event":"error","utterance_idx":1,"message":"x"}"#), Ok(None));
        assert!(read(r#"{"event":"error","message":"overloaded"}"#).unwrap_err().ends_with("overloaded"));
        assert_eq!(read(r#"{"event":"pong"}"#), Ok(None));
    }

    #[test]
    fn a_say_cannot_become_another_event() {
        let say: Say = serde_json::from_value(json!({ "kind": "sound", "sound": "\",\"event\":\"end" })).unwrap();
        assert_eq!(message(say).unwrap()["event"], "audio_input");
        assert!(message(Say::Sound { sound: "a".repeat(LARGEST_SOUND + 1) }).is_err());
    }

    #[test]
    #[ignore = "asks Sarvam, with a key that is wrong"]
    fn a_wrong_key_opens_no_line() {
        let wishes = serde_json::from_value(json!({ "language": "auto", "writes": "spoken", "cleans": "clean", "words": [] })).unwrap();
        let (_sender, says) = mpsc::channel();
        println!("{}", run("not-a-key", &wishes, &says, |_| {}).unwrap_err());
    }

    /// `SARVAM_API_KEY=… KRAKEN_SOUND=/path/to.wav cargo test hears_live -- --ignored --nocapture`
    #[test]
    #[ignore = "asks Sarvam"]
    fn hears_live() {
        let Ok(key) = std::env::var("SARVAM_API_KEY") else { return println!("SARVAM_API_KEY has no key") };
        let sound = std::fs::read(std::env::var("KRAKEN_SOUND").unwrap()).unwrap();
        let wishes: Wishes = serde_json::from_value(json!({
            "language": "auto", "writes": std::env::var("KRAKEN_WRITES").unwrap_or("spoken".to_owned()), "cleans": "clean",
            "words": ["KrakenCode", "Tauri"],
        }))
        .unwrap();
        let (sender, says) = mpsc::channel();
        thread::spawn(move || {
            for part in 0..2 {
                sender.send(Say::Begin).unwrap();
                for block in sound[44..].chunks(3200) {
                    sender.send(Say::Sound { sound: STANDARD.encode(block) }).unwrap();
                    thread::sleep(Duration::from_millis(100));
                }
                sender.send(Say::End).unwrap();
                println!("— the user ended turn {part}");
            }
            sender.send(Say::Finish).unwrap();
            thread::sleep(LONGEST_WRITING);
        });
        let start = Instant::now();
        let written = Mutex::new(0);
        run(&key, &wishes, &says, |event| {
            println!("{:5.2} {event:?}", start.elapsed().as_secs_f32());
            if matches!(event, Told::Written { text: Some(_), .. }) {
                *written.lock().unwrap() += 1;
            }
        })
        .unwrap();
        assert_eq!(*written.lock().unwrap(), 2);
    }
}
