//! Makes chat files smaller: files that older versions kept inside a line move beside the chat, and from a chat
//! without activity for long goes what its steps printed and what its agent thought. A file is read line by line,
//! because it can be large, and only a whole and checked new one takes the place of the old one.

use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Seek, Write},
    path::Path,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Map, Value};

use super::{
    files::{describe, version},
    kraken::{self, Shelf},
};

/// A longer command is cut.
const LONGEST_COMMAND: usize = 2048;
const CUT: &str = "… (shortened)";

/// How much the chats of a project take, with their attached files.
pub fn usage(root: &Path) -> Result<u64, String> {
    let Some(folder) = kraken::folder(root, "chats")? else { return Ok(0) };
    size_of(&folder).map_err(|error| describe("open", "chats", &error))
}

/// Links are not followed.
fn size_of(folder: &Path) -> io::Result<u64> {
    let mut size = 0;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let details = entry.metadata()?;
        if details.is_dir() {
            size += size_of(&entry.path())?;
        } else if details.is_file() {
            size += details.len();
        }
    }
    Ok(size)
}

/// Whether messages wait in a chat for their turn. They come last.
pub fn waits(root: &Path, name: &str) -> Result<bool, String> {
    let path = kraken::existing(root, Shelf::Chats, name)?;
    let mut last = Vec::new();
    open(&path)
        .and_then(|mut file| {
            each_line(&mut file, |line| {
                if !is_blank(line) {
                    last = line.to_vec();
                }
                Ok(())
            })
        })
        .map_err(|error| describe("open", name, &error))?;
    let last: Value = serde_json::from_slice(&last).map_err(|_| damaged(name))?;
    Ok(last["isWaiting"] == true)
}

/// Returns how many bytes it freed, or would free with `is_dry`. `before` is in milliseconds: what steps printed and
/// what the agent thought goes only from a chat without activity since then. Without it, only the files move.
pub fn tidy(root: &Path, name: &str, before: Option<u64>, is_dry: bool) -> Result<u64, String> {
    let path = kraken::existing(root, Shelf::Chats, name)?;
    let details = fs::metadata(&path).map_err(|error| describe("open", name, &error))?;
    let Some(chat) = scan(&path, name)? else { return Ok(0) };
    let thins = chat.is_finished && before.is_some_and(|before| chat.active_at < before);

    let planned = open(&path)
        .and_then(|mut old| rewrite(&mut old, &mut io::sink(), thins, root, name, false))
        .map_err(|error| describe("open", name, &error))?;
    if is_dry || planned == 0 {
        return Ok(planned);
    }

    let modified = details.modified().map_err(|error| describe("open", name, &error))?;
    let mut freed = 0;
    let is_replaced = kraken::replace(&path, name, |draft| {
        let mut new = BufWriter::new(&mut *draft);
        freed = rewrite(&mut open(&path)?, &mut new, thins, root, name, true)?;
        new.flush()?;
        drop(new);
        draft.rewind()?;
        if count(&mut BufReader::new(&*draft))? != (chat.lines, chat.messages) {
            return Err(io::Error::other("the new file has other messages than the old one"));
        }
        // Somebody wrote it meanwhile, so it stays theirs.
        if version(&fs::metadata(&path)?) != version(&details) {
            return Ok(false);
        }
        // It was not used now.
        draft.set_modified(modified)?;
        Ok(true)
    })?;
    Ok(if is_replaced { freed } else { 0 })
}

struct Chat {
    /// Not blank ones.
    lines: usize,
    messages: usize,
    active_at: u64,
    /// Nothing in it waits or is planned, and its last reply ended well.
    is_finished: bool,
}

/// Reads the whole file, and refuses one that the page could not read. Nothing for one of a newer version.
fn scan(path: &Path, name: &str) -> Result<Option<Chat>, String> {
    let mut header = None;
    let (mut lines, mut messages) = (0, 0);
    let (mut is_waiting, mut is_done) = (false, false);
    let mut is_damaged = false;
    open(path)
        .and_then(|mut file| {
            each_line(&mut file, |line| {
                if is_blank(line) {
                    return Ok(());
                }
                lines += 1;
                let Ok(value) = serde_json::from_slice::<Value>(line) else {
                    is_damaged = true;
                    return Ok(());
                };
                if header.is_none() {
                    header = Some(value);
                    return Ok(());
                }
                let is_whole = match value["role"].as_str() {
                    Some("user") => value["content"].is_array() && value["attachments"].is_array(),
                    Some("agent") => value["parts"].is_array(),
                    _ => false,
                };
                is_damaged |= !is_whole;
                messages += 1;
                if value["isWaiting"] == true {
                    is_waiting = true;
                } else {
                    is_done = value["role"] == "agent" && matches!(value["status"].as_str(), Some("done" | "stopped"));
                }
                Ok(())
            })
        })
        .map_err(|error| describe("open", name, &error))?;
    let header = header.unwrap_or_default();
    // What a newer version writes cannot be judged here, so it is left alone and not called damaged.
    if header.get("version").is_some_and(|version| version.as_u64() != Some(1)) {
        return Ok(None);
    }
    let is_header = header["title"].is_string() && header["createdAt"].is_number() && header["updatedAt"].is_number();
    if is_damaged || !is_header {
        return Err(damaged(name));
    }
    let time = |field: &str| header[field].as_f64().unwrap_or_default() as u64;
    let is_planned = !header["goesOnAt"].is_null() || !header["idleRule"].is_null();
    Ok(Some(Chat {
        lines,
        messages,
        active_at: time("updatedAt").max(time("restoredAt")),
        is_finished: is_done && !is_waiting && !is_planned,
    }))
}

fn damaged(name: &str) -> String {
    format!("“{name}” is damaged, so its file stays as it is.")
}

/// Writes every line, the unchanged ones byte for byte, and returns how much smaller the whole got. Only with
/// `stores` are the attached files really written beside the chat.
fn rewrite(
    from: &mut impl BufRead,
    into: &mut impl Write,
    thins: bool,
    root: &Path,
    name: &str,
    stores: bool,
) -> io::Result<u64> {
    let (mut before, mut after) = (0u64, 0u64);
    let mut is_header = true;
    each_line(from, |line| {
        before += line.len() as u64;
        let mut changed = None;
        if !is_blank(line) && !std::mem::replace(&mut is_header, false) {
            let mut message: Value = serde_json::from_slice(line)?;
            let (moved, stored) = move_files(&mut message, root, name, stores)?;
            // What was moved still takes room.
            after += stored;
            let thinned = thins && message.get_mut("parts").is_some_and(thin);
            if moved || thinned {
                changed = Some(serde_json::to_vec(&message)?);
            }
        }
        match changed {
            Some(mut new) => {
                if line.ends_with(b"\n") {
                    new.push(b'\n');
                }
                after += new.len() as u64;
                into.write_all(&new)
            }
            None => {
                after += line.len() as u64;
                into.write_all(line)
            }
        }
    })?;
    Ok(before.saturating_sub(after))
}

/// Moves what a message carries inside it to the folder of the chat, as `attachments.ts` stores new files. Returns
/// whether it did, and how many bytes that are there. What cannot be read stays in the line.
fn move_files(message: &mut Value, root: &Path, chat: &str, stores: bool) -> io::Result<(bool, u64)> {
    let (mut moved, mut size) = (false, 0);
    let Some(attachments) = message.get_mut("attachments").and_then(Value::as_array_mut) else {
        return Ok((moved, size));
    };
    for attachment in attachments.iter_mut().filter_map(Value::as_object_mut) {
        let field = |key: &str| attachment.get(key).and_then(Value::as_str);
        let (None, Some(id), Some(data)) = (field("stored"), field("id"), field("data")) else { continue };
        let ending = match field("type") {
            Some("image/png") => "png",
            Some("image/jpeg") => "jpg",
            Some("image/gif") => "gif",
            Some("image/webp") => "webp",
            _ => "bin",
        };
        let file = format!("{id}.{ending}");
        let Ok(bytes) = STANDARD.decode(data) else { continue };
        if kraken::check(&file).is_err() {
            continue;
        }
        if stores {
            match kraken::read_file(root, chat, &file) {
                // Another content has its name, so this one stays where it is.
                Ok(there) if there != bytes => continue,
                Ok(_) => {}
                Err(_) => kraken::write_file(root, chat, &file, &bytes).map_err(io::Error::other)?,
            }
        }
        size += bytes.len() as u64;
        moved = true;
        attachment.remove("data");
        attachment.insert("stored".to_owned(), file.into());
    }
    Ok((moved, size))
}

/// Takes out what steps printed and what was thought. Edits with their diffs and questions stay.
fn thin(parts: &mut Value) -> bool {
    let mut changed = false;
    for part in parts.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        match part.get("type").and_then(Value::as_str) {
            Some("thinking") => {
                if part.get("text").and_then(Value::as_str).is_some_and(|text| !text.is_empty()) {
                    part.insert("text".to_owned(), "".into());
                    changed = true;
                }
            }
            Some("tool") => changed |= thin_step(part),
            Some("subagents") => {
                for agent in part.get_mut("agents").and_then(Value::as_array_mut).into_iter().flatten() {
                    // One that still works, as far as the file knows.
                    if agent["status"] != "running" {
                        changed |= agent.get_mut("parts").is_some_and(thin);
                    }
                }
            }
            _ => {}
        }
    }
    changed
}

fn thin_step(step: &mut Map<String, Value>) -> bool {
    let is = |key: &str, value: &str| step.get(key).and_then(Value::as_str) == Some(value);
    if is("status", "running") || !["run", "read", "search"].iter().any(|kind| is("kind", kind)) {
        return false;
    }
    let is_run = is("kind", "run");
    let mut changed = false;
    if !is("language", "diff") && step.get("output").is_some_and(Value::is_string) {
        step.remove("output");
        step.remove("language");
        step.insert("isOutputRemoved".to_owned(), true.into());
        changed = true;
    }
    if is_run
        && let Some(Value::String(command)) = step.get_mut("target")
        && command.len() > LONGEST_COMMAND
    {
        command.truncate(command.floor_char_boundary(LONGEST_COMMAND - CUT.len()));
        command.push_str(CUT);
        changed = true;
    }
    changed
}

fn open(path: &Path) -> io::Result<BufReader<File>> {
    Ok(BufReader::with_capacity(1 << 16, File::open(path)?))
}

/// With the end of each line.
fn each_line(from: &mut impl BufRead, mut work: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if from.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        work(&line)?;
    }
}

fn is_blank(line: &[u8]) -> bool {
    line.trim_ascii().is_empty()
}

/// The lines, and those after the first that are messages.
fn count(from: &mut impl BufRead) -> io::Result<(usize, usize)> {
    let (mut lines, mut messages) = (0, 0);
    each_line(from, |line| {
        if is_blank(line) {
            return Ok(());
        }
        let value: Value = serde_json::from_slice(line)?;
        messages += usize::from(lines > 0 && value["role"].is_string());
        lines += 1;
        Ok(())
    })?;
    Ok((lines, messages))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kraken-space-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }

        fn write(&self, lines: &[Value]) -> String {
            let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
            self.put(&text);
            text
        }

        fn put(&self, text: &str) {
            kraken::write(&self.0, Shelf::Chats, "one", text, None).unwrap();
        }

        fn text(&self) -> String {
            kraken::read(&self.0, Shelf::Chats, "one").unwrap().text
        }

        fn lines(&self) -> Vec<Value> {
            self.text().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const LATER: Option<u64> = Some(1000);

    fn header() -> Value {
        json!({"version": 1, "title": "Hi", "createdAt": 1, "updatedAt": 2, "subagents": [], "new": {"a": 1}})
    }

    fn user() -> Value {
        json!({"id": "u", "role": "user", "content": ["Look"], "attachments": [
            {"id": "pic", "name": "a.png", "type": "image/png", "data": STANDARD.encode([7u8; 3000]), "later": true},
            {"id": "../x", "name": "b", "data": "aGk="},
            {"id": "bad", "name": "c", "data": "not base64!"},
        ]})
    }

    fn step(kind: &str, extra: Value) -> Value {
        let mut step = json!({"type": "tool", "id": kind, "kind": kind, "target": "t", "status": "failed",
            "output": "x".repeat(500), "startedAt": 1, "unknown": 5});
        step.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        step
    }

    fn agent(status: &str) -> Value {
        let deep = json!({"id": "c", "status": "done", "parts": [step("read", json!({}))]});
        let child = json!({"id": "b", "status": "done", "parts": [
            {"type": "subagents", "agents": [deep]},
            {"type": "thinking", "text": "deep thought", "startedAt": 1},
        ]});
        json!({"id": "a", "role": "agent", "agent": "Claude", "status": status, "approvals": [], "future": [1],
        "parts": [
            {"type": "thinking", "text": "hmm", "startedAt": 1},
            {"type": "text", "text": "Done."},
            step("run", json!({"target": "é".repeat(3000)})),
            step("search", json!({})),
            step("edit", json!({"language": "diff"})),
            step("ask", json!({})),
            {"type": "subagents", "agents": [child]},
        ]})
    }

    #[test]
    fn frees_what_old_steps_printed_and_keeps_the_rest() {
        let folder = Folder::new("thin");
        let text = folder.write(&[header(), user(), agent("done")]);
        let planned = tidy(&folder.0, "one", LATER, true).unwrap();
        assert_eq!(folder.text(), text, "a dry run writes nothing");
        assert!(kraken::read_file(&folder.0, "one", "pic.png").is_err());

        let freed = tidy(&folder.0, "one", LATER, false).unwrap();
        assert_eq!(freed, planned);
        assert_eq!(freed, (text.len() - folder.text().len() - 3000) as u64);
        assert!(folder.text().starts_with(text.split_inclusive('\n').next().unwrap()), "the header is as it was");
        assert_eq!(kraken::read_file(&folder.0, "one", "pic.png").unwrap(), [7u8; 3000]);

        let lines = folder.lines();
        let files = lines[1]["attachments"].as_array().unwrap();
        assert_eq!((files[0]["stored"].as_str(), files[0].get("data")), (Some("pic.png"), None));
        assert_eq!(files[0]["later"], true);
        assert_eq!((&files[1]["data"], &files[2]["data"]), (&json!("aGk="), &json!("not base64!")));

        let parts = lines[2]["parts"].as_array().unwrap();
        assert_eq!(lines[2]["future"], json!([1]));
        assert_eq!((&parts[0]["text"], &parts[1]["text"]), (&json!(""), &json!("Done.")));
        let command = parts[2]["target"].as_str().unwrap();
        assert!(command.len() <= LONGEST_COMMAND && command.ends_with(CUT));
        for part in &parts[2..4] {
            assert_eq!((part.get("output"), &part["isOutputRemoved"]), (None, &json!(true)));
            assert_eq!((&part["status"], &part["unknown"]), (&json!("failed"), &json!(5)));
        }
        assert_eq!((&parts[4], &parts[5]), (&step("edit", json!({"language": "diff"})), &step("ask", json!({}))));
        let child = &parts[6]["agents"][0]["parts"];
        assert_eq!(child[1]["text"], "");
        assert_eq!(child[0]["agents"][0]["parts"][0]["isOutputRemoved"], true);

        let after = folder.text();
        assert_eq!(tidy(&folder.0, "one", LATER, false).unwrap(), 0);
        assert_eq!(folder.text(), after, "a second run changes nothing");
        assert_eq!(fs::read_dir(folder.0.join(".kraken/chats")).unwrap().count(), 2);
    }

    #[test]
    fn moves_only_files_from_a_chat_that_must_stay_whole() {
        let folder = Folder::new("stay");
        let mut waiting = user();
        waiting["isWaiting"] = json!(true);
        let mut planned = header();
        planned["goesOnAt"] = json!(5);
        let mut ruled = header();
        ruled["idleRule"] = json!({"text": "x", "minutes": 1});
        let mut back = header();
        back["restoredAt"] = json!(2000);
        let cases = [
            vec![header(), agent("done"), waiting],
            vec![planned, agent("done")],
            vec![ruled, agent("done")],
            vec![back, agent("done")],
            vec![header(), agent("failed")],
            vec![header(), agent("interrupted")],
            vec![header(), agent("done"), user()],
        ];
        for lines in cases {
            folder.write(&lines);
            tidy(&folder.0, "one", LATER, false).unwrap();
            let agent_line = folder.lines().into_iter().find(|line| line["role"] == "agent").unwrap();
            assert_eq!(agent_line["parts"][0]["text"], "hmm", "{lines:?}");
        }
        // Recent enough, or no time chosen.
        for before in [Some(2), None] {
            folder.write(&[header(), user(), agent("done")]);
            assert!(tidy(&folder.0, "one", before, false).unwrap() > 0);
            assert_eq!(folder.lines()[1]["attachments"][0]["stored"], "pic.png");
            assert_eq!(folder.lines()[2], agent("done"));
        }
    }

    #[test]
    fn leaves_a_file_that_it_cannot_read_whole() {
        let folder = Folder::new("damaged");
        let good = folder.write(&[header(), user(), agent("done")]);
        for text in [format!("{good}{{\"role\":\"ag"), format!("{good}{{\"role\":\"other\"}}\n"), "x\n".to_owned()] {
            folder.put(&text);
            assert!(tidy(&folder.0, "one", LATER, false).is_err());
            assert_eq!(folder.text(), text);
        }
        let mut newer = header();
        newer["version"] = json!(2);
        let text = folder.write(&[newer, agent("done"), json!({"role": "other"})]);
        assert_eq!(tidy(&folder.0, "one", LATER, false).unwrap(), 0);
        assert_eq!(folder.text(), text);
    }

    #[test]
    fn keeps_a_file_under_the_name_of_an_attachment() {
        let folder = Folder::new("taken");
        kraken::write_file(&folder.0, "one", "pic.png", b"other").unwrap();
        folder.write(&[header(), user()]);
        tidy(&folder.0, "one", None, false).unwrap();
        assert_eq!(folder.lines()[1], user());
        assert_eq!(kraken::read_file(&folder.0, "one", "pic.png").unwrap(), b"other");
    }

    #[test]
    fn tells_the_size_and_what_waits() {
        let folder = Folder::new("size");
        assert_eq!(usage(&folder.0).unwrap(), 0);
        let text = folder.write(&[header(), user()]);
        kraken::write_file(&folder.0, "one", "a", b"123").unwrap();
        assert_eq!(usage(&folder.0).unwrap(), text.len() as u64 + 3);
        assert!(!waits(&folder.0, "one").unwrap());
        let mut waiting = user();
        waiting["isWaiting"] = json!(true);
        folder.write(&[header(), waiting]);
        assert!(waits(&folder.0, "one").unwrap());
    }
}
