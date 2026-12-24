//! Sessions that an agent already has for a folder, also those that began outside
//! KrakenCode. Codex and the agents behind `acp.rs` list them themselves. Claude
//! does not, so its files are read here.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    claude,
    driver::Driver,
    history::home,
    protocol::{Event, list, text},
};

/// How a chat of KrakenCode begins that got its earlier messages as text, see `prompt.ts`.
/// It is in the list of the app already.
const OWN_CHAT: &str = "This chat began before this session.";
/// The agent still has the rest.
const MOST_MESSAGES: usize = 100;
const LONGEST_TITLE: usize = 120;
/// Enough of a file to find its first message, or its last title.
const EDGE: u64 = 256 * 1024;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastSession {
    pub id: String,
    pub title: String,
    /// Milliseconds since 1970.
    pub updated_at: i64,
}

/// What was said in one, in order.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "by", rename_all = "camelCase")]
pub enum Said {
    User { text: String },
    Agent { event: Event },
}

/// The id comes from the page, and becomes part of a path and of a command.
pub fn check_id(id: &str) -> Result<(), String> {
    let is_sound = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_' | '.');
    if id.is_empty() || id.len() > 200 || id.starts_with(['-', '.']) || !id.chars().all(is_sound) {
        return Err("This session has a name that KrakenCode does not know.".to_owned());
    }
    Ok(())
}

/// What the user wrote, without what an app or an agent added to it.
pub fn spoken(text: &str) -> &str {
    text.split("<krakencode_note>").next().unwrap_or_default().trim()
}

/// Empty for one that must not be listed.
pub fn title(text: &str) -> String {
    if text.starts_with(OWN_CHAT) {
        return String::new();
    }
    let line = spoken(text).lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    line.chars().take(LONGEST_TITLE).collect()
}

/// Only the newest messages, because a session can have thousands.
pub fn newest(mut said: Vec<Said>) -> Vec<Said> {
    let asked = said.iter().enumerate().rev().filter(|(_, said)| matches!(said, Said::User { .. }));
    if let Some((start, _)) = asked.skip(MOST_MESSAGES - 1).next().filter(|(start, _)| *start > 0) {
        said.drain(..start);
        let text = "*Earlier messages are not shown here. The agent still has them.*".to_owned();
        said.insert(0, Said::Agent { event: Event::Text { text } });
    }
    said
}

/// Claude names the folder of a project after its path.
pub fn claude_folder(driver: &Driver, root: &Path) -> Result<PathBuf, String> {
    // Claude takes the place that a link leads to. On Windows this would add a prefix.
    let place = if cfg!(windows) { root.to_owned() } else { root.canonicalize().unwrap_or_else(|_| root.to_owned()) };
    let name = place.to_string_lossy().replace(|letter: char| !letter.is_ascii_alphanumeric(), "-");
    Ok(home(driver, "CLAUDE_CONFIG_DIR", ".claude")?.join("projects").join(name))
}

pub fn of_claude(driver: &Driver, root: &Path) -> Result<Vec<PastSession>, String> {
    let folder = claude_folder(driver, root)?;
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(folder).map_err(|error| error.to_string())?;
    let files = entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|end| end == "jsonl"));
    // One that cannot be read must not hide the others.
    Ok(files.filter_map(|path| about(&path)).collect())
}

/// `None` for one without a message, and for one that another program had.
fn about(path: &Path) -> Option<PastSession> {
    let mut file = File::open(path).ok()?;
    let details = file.metadata().ok()?;
    let start = lines(file.by_ref().take(EDGE));
    if start.iter().any(|line| text(line, "/entrypoint").starts_with("sdk")) {
        return None;
    }
    file.seek(SeekFrom::Start(details.len().saturating_sub(EDGE))).ok()?;
    let end = lines(file);
    let named = |kind: &str, field: &str| {
        let line = end.iter().rev().chain(&start).find(|line| text(line, "/type") == kind)?;
        Some(title(text(line, field))).filter(|title| !title.is_empty())
    };
    let first = || start.iter().chain(&end).find_map(asked).map(|text| title(&text));
    let title = named("custom-title", "/customTitle").or_else(|| named("ai-title", "/aiTitle")).or_else(first)?;
    if title.is_empty() {
        return None;
    }
    let changed = details.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let id = path.file_stem()?.to_str()?.to_owned();
    Some(PastSession { id, title, updated_at: i64::try_from(changed.as_millis()).ok()? })
}

/// A part of a file can begin and end in the middle of a line, which is then left out.
fn lines(part: impl Read) -> Vec<Value> {
    let lines = BufReader::new(part).split(b'\n').map_while(Result::ok);
    lines.filter_map(|line| serde_json::from_slice(&line).ok()).collect()
}

/// The words of the user, when this line of a file has some.
fn asked(line: &Value) -> Option<String> {
    let is_own = |name: &str| line[name].as_bool().unwrap_or(false);
    if text(line, "/type") != "user" || is_own("isMeta") || is_own("isSidechain") || is_own("isCompactSummary") {
        return None;
    }
    let texts = match line["message"]["content"].as_str() {
        Some(text) => text.to_owned(),
        None => {
            let blocks = list(line, "/message/content").iter().filter(|block| text(block, "/type") == "text");
            blocks.map(|block| text(block, "/text")).collect::<Vec<_>>().join("\n\n")
        }
    };
    let between = |tag: &str| {
        let (_, rest) = texts.split_once(&format!("<{tag}>"))?;
        rest.split_once(&format!("</{tag}>")).map(|(inside, _)| inside.trim())
    };
    if let Some(command) = between("command-name") {
        return Some(format!("{command} {}", between("command-args").unwrap_or_default()).trim_end().to_owned());
    }
    // Claude writes these in the name of the user.
    let is_added = ["<local-command", "<system-reminder>", "<task-notification>", "<bash-", "[Request interrupted"]
        .iter()
        .any(|start| texts.trim_start().starts_with(start));
    let text = spoken(&texts);
    (!is_added && !text.is_empty()).then(|| text.to_owned())
}

/// Where a line of the file belongs. The rest of it can be very long.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Place {
    uuid: Option<String>,
    parent_uuid: Option<String>,
    /// Goes on before a summary.
    logical_parent_uuid: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
}

pub fn recall_claude(driver: &Driver, root: &Path, id: &str) -> Result<Vec<Said>, String> {
    check_id(id)?;
    let file = File::open(claude_folder(driver, root)?.join(format!("{id}.jsonl"))).map_err(|error| error.to_string())?;
    read_claude(root, file)
}

fn read_claude(root: &Path, file: impl Read + Seek) -> Result<Vec<Said>, String> {
    let mut reader = BufReader::new(file);
    let (mut parents, mut places) = (HashMap::<String, Option<String>>::new(), Vec::new());
    let (mut line, mut start, mut last, mut before) = (Vec::new(), 0, None, None);
    loop {
        line.clear();
        let length = reader.read_until(b'\n', &mut line).map_err(|error| error.to_string())? as u64;
        if length == 0 {
            break;
        }
        if let Ok(Place { uuid: Some(uuid), parent_uuid, logical_parent_uuid, kind, is_sidechain: false }) =
            serde_json::from_slice(&line)
        {
            if matches!(kind.as_deref(), Some("user" | "assistant")) {
                places.push((uuid.clone(), start));
                last = Some(uuid.clone());
            }
            // A summary can name a line that was never written. It then follows the one before it.
            let parent = parent_uuid.or(logical_parent_uuid).map(|id| if parents.contains_key(&id) { Some(id) } else { before.clone() });
            parents.insert(uuid.clone(), parent.flatten());
            before = Some(uuid);
        }
        start += length;
    }
    // After the user went back to an earlier message, the file still has the other way.
    let mut way = HashSet::new();
    while let Some(id) = last {
        last = parents.get(&id).cloned().flatten();
        if !way.insert(id) {
            break;
        }
    }
    let mut said = Vec::new();
    let mut memory = claude::Memory::default();
    for (_, start) in places.iter().filter(|(id, _)| way.contains(id)) {
        line.clear();
        reader.seek(SeekFrom::Start(*start)).and_then(|_| reader.read_until(b'\n', &mut line)).map_err(|error| error.to_string())?;
        let Ok(line) = serde_json::from_slice::<Value>(&line) else { continue };
        said.extend(memory.events(root, &line).into_iter().map(|event| Said::Agent { event }));
        said.extend(asked(&line).map(|text| Said::User { text }));
    }
    Ok(newest(said))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_way_that_the_user_went_last() {
        let user = |id: &str, parent: Value, words: Value| json!({ "type": "user", "uuid": id, "parentUuid": parent, "message": { "content": words } });
        let agent = |id: &str, parent: &str, block: Value| json!({ "type": "assistant", "uuid": id, "parentUuid": parent, "message": { "content": [block] } });
        let lines = [
            json!({ "type": "ai-title", "aiTitle": "Look" }),
            user("1", Value::Null, json!("Look <krakencode_note>hidden</krakencode_note>")),
            agent("2", "1", json!({ "type": "text", "text": "No" })),
            // Asked again from the first message.
            agent("3", "1", json!({ "type": "tool_use", "id": "t", "name": "Bash", "input": { "command": "ls" } })),
            user("4", json!("3"), json!([{ "type": "tool_result", "tool_use_id": "t", "content": "a.txt" }])),
            json!({ "type": "system", "uuid": "5", "parentUuid": null, "logicalParentUuid": "never written" }),
            user("6", json!("5"), json!("<command-name>/usage</command-name><command-args></command-args>")),
        ];
        let file = lines.map(|line| line.to_string()).join("\n");
        let said = read_claude(Path::new("/app"), Cursor::new(file)).unwrap();
        let words: Vec<_> = said.iter().filter_map(|said| if let Said::User { text } = said { Some(text.as_str()) } else { None }).collect();
        assert_eq!(words, ["Look", "/usage"]);
        assert!(matches!(&said[1], Said::Agent { event: Event::ToolStart { target, .. } } if target == "ls"));
        assert!(matches!(&said[2], Said::Agent { event: Event::ToolEnd { failed: false, .. } }));
        assert_eq!(said.len(), 4);
    }

    #[test]
    fn keeps_the_newest_messages_and_says_so() {
        let said = (0..150).map(|number| Said::User { text: number.to_string() }).collect();
        let newest = newest(said);
        assert_eq!(newest.len(), MOST_MESSAGES + 1);
        assert!(matches!(&newest[0], Said::Agent { .. }));
        assert_eq!(newest[1], Said::User { text: "50".into() });
    }

    /// Costs nothing, because no agent gets a prompt. `KRAKEN_PROJECT` is the folder to look in.
    #[test]
    #[ignore = "starts the installed agents"]
    fn installed_agents_have_earlier_sessions() {
        let root = std::env::var("KRAKEN_PROJECT").map_or_else(|_| std::env::current_dir().unwrap(), PathBuf::from);
        let root = &root;
        std::thread::scope(|scope| {
            for driver in crate::agents::driver::built_in().into_iter().filter(|driver| driver.is_installed()) {
                scope.spawn(move || {
                    let sessions = (driver.past)(&driver, root).unwrap_or_else(|error| panic!("{}: {error}", driver.name));
                    println!("{}: {} sessions", driver.name, sessions.len());
                    let Some(newest) = sessions.iter().max_by_key(|session| session.updated_at) else { return };
                    let said = (driver.recall)(&driver, root, &newest.id).unwrap_or_else(|error| panic!("{}: {error}", driver.name));
                    let asked = said.iter().filter(|said| matches!(said, Said::User { .. })).count();
                    println!("{}: {} by the user, {} by the agent, at {}", driver.name, asked, said.len() - asked, newest.updated_at);
                    assert!(asked > 0, "{} tells nothing of the user", driver.name);
                    let ids = |sessions: Vec<PastSession>| sessions.into_iter().map(|session| session.id).collect::<HashSet<_>>();
                    let after = ids((driver.past)(&driver, root).unwrap());
                    assert!(ids(sessions).is_subset(&after), "{} lost a session", driver.name);
                });
            }
        });
    }

    #[test]
    fn an_id_is_only_a_name() {
        assert!(check_id("ses_2a80-e5.b").is_ok());
        assert!(["", "../x", "a/b", "--print", "a b", ".x"].iter().all(|id| check_id(id).is_err()));
    }
}
