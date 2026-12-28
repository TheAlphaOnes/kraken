//! Turns what the user says into text with Sarvam, with the user's own key. The key is only in
//! the keychain, and the page can set it but never read it. `live.rs` writes while the user
//! speaks. The requests here write what that missed.

pub mod live;

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::async_runtime::spawn_blocking;

use crate::{
    agents::environment,
    servers::{curl::quoted, new_id, vault},
};

/// Without a slash at the end, because that one leads to an address without HTTPS.
const ADDRESS: &str = "https://api.sarvam.ai/v2/dictate";
const ID: &str = "sarvam-voice";
const NAME: &str = "KEY";
const LONGEST_KEY: usize = 200;
/// Sarvam takes no more.
const LARGEST_SOUND: usize = 10_000_000;
const MOST_WORDS: usize = 1000;
const LONGEST_WORD: usize = 64;
/// The rules are read with each sentence, so they name only the newest words.
const MOST_NAMED: usize = 100;
const TIME: &str = "60";
const TO_ENGLISH: &str = "Translate everything into natural English. Keep names, code, commands and file names as they are.";
/// Their clean-up alone keeps repeated words in mixed and Latin text.
const TO_CLEAN: &str = "Leave out hesitations, repeated words and false starts, also when a comma stands between them. \
                        When the speaker corrects themself, keep only the correction.";
const AS_SPOKEN: &str = "Keep the languages and the scripts as they are.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    message: String,
    /// The user has to set another key.
    needs_key: bool,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self { message, needs_key: false }
    }
}

/// How the words are written. The names of the choices are those of the settings.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wishes {
    language: String,
    writes: Writes,
    cleans: Cleans,
    /// The user's dictionary, the newest first.
    words: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Writes {
    Spoken,
    English,
    Mixed,
    Latin,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Cleans {
    None,
    Light,
    Clean,
}

impl Wishes {
    fn language(&self) -> Result<&str, String> {
        let is_code = self.language.len() <= 8 && self.language.bytes().all(|byte| byte.is_ascii_alphabetic() || byte == b'-');
        if is_code { Ok(&self.language) } else { Err("There is no such language.".to_owned()) }
    }

    fn mode(&self) -> &'static str {
        match self.writes {
            Writes::Spoken | Writes::English => "transcribe",
            Writes::Mixed => "codemix",
            Writes::Latin => "translit",
        }
    }

    fn style(&self) -> Value {
        let preset = match self.cleans {
            // Without a clean-up, Sarvam does not translate either.
            Cleans::None if self.writes != Writes::English => "none",
            Cleans::None | Cleans::Light => "light",
            Cleans::Clean => "clean",
        };
        let mut style = json!({ "preset": preset });
        let mut rules = Vec::new();
        if self.writes == Writes::English {
            rules.push(TO_ENGLISH.to_owned());
        }
        if matches!(self.cleans, Cleans::Clean) {
            rules.push(TO_CLEAN.to_owned());
            if self.writes != Writes::English {
                rules.push(AS_SPOKEN.to_owned());
            }
        }
        let names: Vec<_> = self.dictionary().take(MOST_NAMED).collect();
        // The vocabulary alone misses a name that was heard as common words, such as “cracking code”.
        if !names.is_empty() {
            rules.push(format!(
                "Names that may be misheard as other words: {}. Write the name where the sentence needs a name there, \
                 such as a product or a project. Keep ordinary words that make sense, such as verbs.",
                names.join(", ")
            ));
        }
        if !rules.is_empty() {
            style["rules"] = json!(rules.join(" "));
        }
        style
    }

    fn dictionary(&self) -> impl Iterator<Item = String> {
        let words = self.words.iter().map(|word| word.trim().chars().take(LONGEST_WORD).collect::<String>());
        words.filter(|word| !word.is_empty()).take(MOST_WORDS)
    }

    fn vocabulary(&self) -> Vec<Value> {
        self.dictionary().map(|word| json!({ "word": word })).collect()
    }

    /// The fields of the form, beside the sound.
    fn fields(&self) -> Result<Vec<(&'static str, String)>, String> {
        let mut fields =
            vec![("language_code", self.language()?.to_owned()), ("mode", self.mode().to_owned()), ("style", self.style().to_string())];
        let words = self.vocabulary();
        if !words.is_empty() {
            fields.push(("vocabulary", Value::from(words).to_string()));
        }
        Ok(fields)
    }
}

/// The sound in a file that only the user can read, for as long as the request takes.
struct Sound(PathBuf);

impl Sound {
    fn keep(bytes: &[u8]) -> Result<Self, String> {
        let sound = Self(std::env::temp_dir().join(format!("kraken-voice-{}.wav", new_id()?)));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&sound.0)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(|error| format!("What you said could not be kept for the request: {error}"))?;
        Ok(sound)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) {
            eprintln!("could not remove what the user said: {error}");
        }
    }
}

/// The settings of `curl`. They go to its input, because others can see its arguments.
fn settings(key: &str, sound: Option<&Path>, fields: &[(&str, String)]) -> Result<String, String> {
    let mut text = format!("url = {}\nheader = {}\n", quoted(ADDRESS)?, quoted(&format!("api-subscription-key: {key}"))?);
    if let Some(path) = sound {
        text.push_str(&format!("form = {}\n", quoted(&format!("file=@\"{}\";type=audio/wav", path.display()))?));
    }
    for (name, value) in fields {
        // Not `form`, where an “@” or a “<” at the beginning would read a file.
        text.push_str(&format!("form-string = {}\n", quoted(&format!("{name}={value}"))?));
    }
    Ok(text)
}

/// The status and what came with it.
fn ask(settings: &str) -> Result<(u16, Value), String> {
    let mut command = Command::new("curl");
    command
        // First, so that the settings of the user cannot change the rest.
        .arg("--disable")
        // A redirect is never followed, because it could take the key elsewhere.
        .args(["--silent", "--show-error", "--proto", "=https", "--connect-timeout", "15", "--max-time", TIME])
        .args(["--write-out", "\n%{http_code}", "--config", "-"])
        .env_clear()
        .envs(environment::variables())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    environment::hide_window(&mut command);
    let mut child = command.spawn().map_err(|error| format!("Could not start curl: {error}"))?;
    if let Some(mut input) = child.stdin.take() {
        // Fails only when it has ended, and then it has said why.
        let _ = input.write_all(settings.as_bytes());
    }
    let output = child.wait_with_output().map_err(|error| error.to_string())?;
    if !output.status.success() {
        let words = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Sarvam could not be reached. {}", words.trim().trim_start_matches("curl: ")));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (body, status) = text.rsplit_once('\n').unwrap_or_default();
    let status = status.trim().parse().map_err(|_| "Sarvam did not answer.".to_owned())?;
    Ok((status, serde_json::from_str(body).unwrap_or_default()))
}

fn refused(status: u16, answer: &Value) -> Failure {
    let words = answer["error"]["message"].as_str().unwrap_or_default();
    let message = match status {
        401 | 403 => return Failure { message: "Sarvam does not accept this key. Set another one.".to_owned(), needs_key: true },
        402 => "Your Sarvam account has no credits left. Add some there, then try again.".to_owned(),
        429 => "Sarvam gets too many requests from this key. Wait a moment, then try again.".to_owned(),
        500.. => "Sarvam has a problem right now. Try again in a moment.".to_owned(),
        _ if words.is_empty() => format!("Sarvam refused it, with status {status}."),
        _ => format!("Sarvam refused it. {words}"),
    };
    message.into()
}

fn hear(sound: &[u8], wishes: &Wishes) -> Result<String, Failure> {
    if sound.len() > LARGEST_SOUND || !sound.starts_with(b"RIFF") {
        return Err("This is not a sound that can be written.".to_owned().into());
    }
    let key = key()?.ok_or_else(|| Failure { message: "Set your Sarvam key first.".to_owned(), needs_key: true })?;
    let kept = Sound::keep(sound)?;
    let (status, answer) = ask(&settings(&key, Some(&kept.0), &wishes.fields()?)?)?;
    if status != 200 {
        return Err(refused(status, &answer));
    }
    let text = answer["text"].as_str().or(answer["transcript"].as_str());
    text.map(|text| text.trim().to_owned()).ok_or_else(|| "Sarvam answered without a text.".to_owned().into())
}

fn key() -> Result<Option<String>, String> {
    Ok(vault::read(ID)?.remove(NAME))
}

fn set_key(key: Option<&str>) -> Result<(), String> {
    let Some(key) = key.map(str::trim) else { return vault::remove(ID) };
    if key.is_empty() || key.len() > LONGEST_KEY || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err("This is not a key. Copy it again from the page of Sarvam.".to_owned());
    }
    // Without a sound it costs nothing, and a wrong key is refused all the same.
    let (status, answer) = ask(&settings(key, None, &[("language_code", "auto".to_owned())])?)?;
    if matches!(status, 401 | 403) {
        return Err(refused(status, &answer).message);
    }
    vault::write(ID, &vault::Values::from([(NAME.to_owned(), key.to_owned())]))
}

/// `None` removes it.
#[tauri::command]
pub async fn voice_set_key(key: Option<String>) -> Result<(), String> {
    spawn_blocking(move || set_key(key.as_deref())).await.map_err(|error| error.to_string())?
}

/// `sound` is a WAV file, in Base64.
#[tauri::command]
pub async fn voice_hear(sound: String, wishes: Wishes) -> Result<String, Failure> {
    spawn_blocking(move || {
        let sound = STANDARD.decode(sound).map_err(|error| format!("The sound did not arrive: {error}"))?;
        hear(&sound, &wishes)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wishes(value: Value) -> Wishes {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn the_wishes_become_fields() {
        let all = wishes(json!({ "language": "hi-IN", "writes": "english", "cleans": "clean", "words": ["Tauri", " ", "क्रैकन "] }));
        let fields = all.fields().unwrap();
        assert_eq!(fields[..2], [("language_code", "hi-IN".to_owned()), ("mode", "transcribe".to_owned())]);
        let read = |at: usize| serde_json::from_str::<Value>(&fields[at].1).unwrap();
        assert_eq!(read(2)["preset"], "clean");
        let rules = read(2)["rules"].as_str().unwrap().to_owned();
        assert!(rules.starts_with(TO_ENGLISH) && rules.contains(TO_CLEAN) && !rules.contains(AS_SPOKEN) && rules.contains(": Tauri, क्रैकन. "), "{rules}");
        assert_eq!(read(3), json!([{ "word": "Tauri" }, { "word": "क्रैकन" }]));
        let plain = wishes(json!({ "language": "auto", "writes": "latin", "cleans": "none", "words": [] })).fields().unwrap();
        assert_eq!(plain.len(), 3);
        assert_eq!(plain[2].1, r#"{"preset":"none"}"#);
        assert!(wishes(json!({ "language": "a;b", "writes": "mixed", "cleans": "light", "words": [] })).fields().is_err());
    }

    #[test]
    fn a_word_cannot_read_a_file_or_add_a_setting() {
        let text = settings("k", None, &[("vocabulary", "@/etc/passwd \"x\"".to_owned())]).unwrap();
        assert!(text.ends_with("form-string = \"vocabulary=@/etc/passwd \\\"x\\\"\"\n"), "{text}");
        assert!(settings("k\nurl = x", None, &[]).is_err());
    }

    #[test]
    fn a_sound_is_private_and_goes_again() {
        let sound = Sound::keep(b"RIFF").unwrap();
        let path = sound.0.clone();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
        drop(sound);
        assert!(!path.exists());
    }

    #[test]
    fn tells_what_the_user_can_do() {
        let of = |status| refused(status, &json!({ "error": { "message": "why" } }));
        assert!(of(403).needs_key && !of(402).needs_key);
        assert!(of(402).message.contains("credits") && of(400).message.ends_with("why"));
    }

    #[test]
    #[ignore = "asks Sarvam, with a key that is wrong"]
    fn a_wrong_key_is_refused() {
        assert!(set_key(Some("not-a-key")).unwrap_err().contains("does not accept"));
        assert!(vault::read(ID).unwrap().is_empty());
    }

    /// `SARVAM_API_KEY=… KRAKEN_SOUND=/path/to.wav cargo test hears_the_user -- --ignored --nocapture`
    #[test]
    #[ignore = "asks Sarvam"]
    fn hears_the_user() {
        let Ok(key) = std::env::var("SARVAM_API_KEY") else { return println!("SARVAM_API_KEY has no key") };
        set_key(Some(&key)).unwrap();
        let sound = fs::read(std::env::var("KRAKEN_SOUND").unwrap()).unwrap();
        for (writes, cleans) in [("spoken", "clean"), ("spoken", "none"), ("english", "clean"), ("mixed", "clean"), ("latin", "clean")] {
            let words = json!(["KrakenCode", "Tauri"]);
            let wishes = wishes(json!({ "language": "auto", "writes": writes, "cleans": cleans, "words": words }));
            println!("{writes}, {cleans}: {:?}", hear(&sound, &wishes));
        }
    }
}
