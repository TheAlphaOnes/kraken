//! What the subagents of an agent do, from the files that it writes. For agents
//! that only tell over the protocol that they started one. The shapes are not
//! documented, so a line that is not known is skipped.

use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use super::{
    iso_time,
    past::{check_id, title},
    protocol::{list, text},
};

/// The agent makes the file a moment after it says that it started the subagent.
const MOST_TRIES: u32 = 20;
/// How long before the end of the launch a subagent can have begun.
const LAUNCH_TIME: i64 = 60_000;

#[derive(Clone, Copy)]
enum Format {
    /// `sessions/<year>/<month>/<day>/rollout-<time>-<id>.jsonl`
    Sarvam,
    /// `<parent>/.system_generated/subagents/<id>.json` and
    /// `<id>/.system_generated/logs/transcript.jsonl`
    Antigravity,
}

/// All that it finds is told as the updates of the protocol.
pub struct ChildFiles {
    format: Format,
    folder: PathBuf,
    children: Vec<Child>,
    launch: Option<Launch>,
}

/// One whose subagent is not known yet, because the agent does not tell its id.
struct Launch {
    parent: String,
    at: i64,
    tries: u32,
}

struct Child {
    id: String,
    title: String,
    path: Option<PathBuf>,
    /// How far the file was read.
    end: u64,
    tries: u32,
    is_running: bool,
    lines: u64,
    has_failed: bool,
    /// Tools without a result. `None` for one that is not shown.
    open: VecDeque<Option<String>>,
}

impl ChildFiles {
    pub fn sarvam(home: &Path) -> Self {
        Self::new(Format::Sarvam, home.join("sessions"))
    }

    pub fn antigravity(home: &Path) -> Self {
        Self::new(Format::Antigravity, home.join("antigravity-cli/brain"))
    }

    fn new(format: Format, folder: PathBuf) -> Self {
        Self { format, folder, children: Vec::new(), launch: None }
    }

    /// Whether this tool only starts a subagent.
    pub fn is_launch(&self, update: &Value) -> bool {
        let name = match self.format {
            Format::Sarvam => "spawn_agent",
            Format::Antigravity => "invoke_subagent",
        };
        text(update, "/name") == name
    }

    pub fn launched(&mut self, parent: &str, update: &Value) {
        match self.format {
            Format::Sarvam => {
                // First what the subagent should do, then `- <id>: starting`.
                let content = list(update, "/content");
                let [task, .., started] = content else { return };
                let ids = text(started, "/content/text").lines().filter_map(|line| line.strip_prefix("- ")?.split(':').next());
                for id in ids {
                    self.add(id, title(text(task, "/content/text")));
                }
            }
            Format::Antigravity => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as i64);
                self.launch = Some(Launch { parent: parent.to_owned(), at: now - LAUNCH_TIME, tries: MOST_TRIES });
            }
        }
    }

    /// Whether there is something to look at from time to time.
    pub fn is_open(&self) -> bool {
        self.launch.is_some() || !self.children.is_empty()
    }

    /// Follows only these from now on.
    pub fn keep(&mut self, is_wanted: impl Fn(&str) -> bool) {
        self.children.retain(|child| is_wanted(&child.id));
        self.launch = None;
    }

    /// What is new, each with the session that did it.
    pub fn news(&mut self) -> Vec<(String, Value)> {
        self.find_launched();
        let mut news = Vec::new();
        for child in &mut self.children {
            child.read(self.format, &self.folder, &mut news);
        }
        news
    }

    fn add(&mut self, id: &str, title: String) {
        if check_id(id).is_err() || self.children.iter().any(|child| child.id == id) {
            return;
        }
        self.children.push(Child {
            id: id.to_owned(),
            title,
            path: None,
            end: 0,
            tries: MOST_TRIES,
            is_running: false,
            lines: 0,
            has_failed: false,
            open: VecDeque::new(),
        });
    }

    fn find_launched(&mut self) {
        let Some(launch) = &mut self.launch else { return };
        let (parent, at) = (launch.parent.clone(), launch.at);
        launch.tries -= 1;
        if launch.tries == 0 {
            self.launch = None;
        }
        if check_id(&parent).is_err() {
            return;
        }
        let entries = fs::read_dir(self.folder.join(&parent).join(".system_generated/subagents"));
        for path in entries.into_iter().flatten().flatten().map(|entry| entry.path()) {
            let Some(id) = path.file_stem().and_then(|name| name.to_str()) else { continue };
            // One of an earlier message stays in the folder.
            let began = fs::read_to_string(transcript(&self.folder, id)).ok().and_then(|lines| {
                let first: Value = serde_json::from_str(lines.lines().next()?).ok()?;
                iso_time::millis(text(&first, "/created_at"))
            });
            let about = fs::read(&path).ok().and_then(|about| serde_json::from_slice::<Value>(&about).ok());
            if let (Some(began), Some(about)) = (began, about)
                && began >= at
            {
                self.add(id, title(text(&about, "/subagentDescriptor/role")));
            }
        }
    }
}

fn transcript(folder: &Path, id: &str) -> PathBuf {
    folder.join(id).join(".system_generated/logs/transcript.jsonl")
}

/// The file of a session in the newest folders of days, since it was just made.
fn rollout(folder: &Path, id: &str) -> Option<PathBuf> {
    let newest = |folder: &Path| {
        let mut paths: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        paths.sort();
        paths.into_iter().rev()
    };
    let days = newest(folder).flat_map(|year| newest(&year)).flat_map(|month| newest(&month)).take(2);
    let end = format!("-{id}.jsonl");
    days.flat_map(|day| newest(&day)).find(|path| path.to_string_lossy().ends_with(&end))
}

impl Child {
    fn read(&mut self, format: Format, folder: &Path, news: &mut Vec<(String, Value)>) {
        if self.path.is_none() {
            if self.tries == MOST_TRIES {
                self.set_state(true, news);
            }
            self.path = match format {
                Format::Sarvam => rollout(folder, &self.id),
                Format::Antigravity => Some(transcript(folder, &self.id)).filter(|path| path.exists()),
            };
            if self.path.is_none() {
                self.tries = self.tries.saturating_sub(1);
                if self.tries == 0 {
                    // Nobody would tell when it ends.
                    self.set_state(false, news);
                }
                return;
            }
        }
        for line in self.new_lines() {
            self.lines += 1;
            match format {
                Format::Sarvam => self.sarvam(&line, news),
                Format::Antigravity => self.antigravity(&line, news),
            }
        }
    }

    /// Only whole lines, because the agent can be in the middle of one.
    fn new_lines(&mut self) -> Vec<Value> {
        let Some(Ok(mut file)) = self.path.as_ref().map(File::open) else { return Vec::new() };
        let mut bytes = Vec::new();
        if file.seek(SeekFrom::Start(self.end)).and_then(|_| file.read_to_end(&mut bytes)).is_err() {
            return Vec::new(); // The next look tries again from the same place.
        }
        let Some(last) = bytes.iter().rposition(|byte| *byte == b'\n') else { return Vec::new() };
        self.end += last as u64 + 1;
        bytes[..last].split(|byte| *byte == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect()
    }

    fn set_state(&mut self, is_running: bool, news: &mut Vec<(String, Value)>) {
        if self.is_running == is_running {
            return;
        }
        self.is_running = is_running;
        let reason = if self.has_failed { "error" } else { "end_turn" };
        let state = if is_running { json!({ "state": "running" }) } else { json!({ "state": "idle", "stopReason": reason }) };
        self.tell(json!({ "sessionUpdate": "subagent_update", "sessionId": self.id, "title": self.title, "state": state }), news);
    }

    fn tell(&self, update: Value, news: &mut Vec<(String, Value)>) {
        news.push((self.id.clone(), update));
    }

    fn tell_setup(&self, model: &str, effort: &str, news: &mut Vec<(String, Value)>) {
        let setup = json!({ "model": model, "effort": effort });
        self.tell(json!({ "sessionUpdate": "subagent_update", "sessionId": self.id, "setup": setup }), news);
    }

    fn say(&self, kind: &str, words: &str, news: &mut Vec<(String, Value)>) {
        if !words.is_empty() {
            let content = json!({ "type": "text", "text": words });
            self.tell(json!({ "sessionUpdate": kind, "messageId": self.lines.to_string(), "content": content }), news);
        }
    }

    fn start_tool(&self, id: &str, name: &str, input: Value, news: &mut Vec<(String, Value)>) {
        self.tell(
            json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": name, "kind": kind_of(name),
                "status": "in_progress", "rawInput": input }),
            news,
        );
    }

    fn end_tool(&self, id: &str, output: &str, news: &mut Vec<(String, Value)>) {
        let content = json!([{ "type": "content", "content": { "type": "text", "text": output } }]);
        self.tell(
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": id, "status": "completed", "content": content }),
            news,
        );
    }

    fn sarvam(&mut self, line: &Value, news: &mut Vec<(String, Value)>) {
        let about = &line["payload"];
        match (text(line, "/type"), text(about, "/type")) {
            ("turn_context", _) => self.tell_setup(text(about, "/model"), text(about, "/effort"), news),
            ("event_msg", "task_started") => {
                self.has_failed = false;
                self.set_state(true, news);
            }
            ("event_msg", "error") => self.has_failed = true,
            ("event_msg", "task_complete" | "turn_aborted") => self.set_state(false, news),
            ("event_msg", "agent_reasoning") => self.say("agent_thought_chunk", text(about, "/text"), news),
            ("event_msg", "agent_message") => self.say("agent_message_chunk", text(about, "/message"), news),
            ("response_item", "function_call") => {
                let mut input: Value = serde_json::from_str(text(about, "/arguments")).unwrap_or_default();
                if let Some(command) = input.get("cmd").cloned() {
                    input["command"] = command;
                }
                self.start_tool(text(about, "/call_id"), text(about, "/name"), input, news);
            }
            ("response_item", "function_call_output") => {
                let output = text(about, "/output");
                // Before it are the time and the size.
                let output = output.split_once("\nOutput:\n").filter(|_| output.starts_with("Chunk ID:")).map_or(output, |parts| parts.1);
                self.end_tool(text(about, "/call_id"), output, news);
            }
            _ => {}
        }
    }

    fn antigravity(&mut self, line: &Value, news: &mut Vec<(String, Value)>) {
        match (text(line, "/source"), text(line, "/type")) {
            ("MODEL", "PLANNER_RESPONSE") => {
                self.has_failed = false;
                // Its model has the effort in its name.
                self.tell_setup(text(line, "/model"), "", news);
                self.say("agent_message_chunk", text(line, "/content"), news);
                let calls = list(line, "/tool_calls");
                for (index, call) in calls.iter().enumerate() {
                    let (name, input) = (text(call, "/name"), arguments(&call["args"]));
                    if name == "send_message" {
                        // Its report to the main agent.
                        self.say("agent_message_chunk", text(&input, "/Message"), news);
                        self.open.push_back(None);
                        continue;
                    }
                    let id = format!("{}:{index}", self.lines);
                    self.start_tool(&id, name, input, news);
                    self.open.push_back(Some(id));
                }
                // An answer without a tool is its last one, until it gets another message.
                self.set_state(!calls.is_empty(), news);
            }
            // The results come in the order of the calls.
            ("MODEL", _) => {
                if let Some(Some(id)) = self.open.pop_front() {
                    let is_time = |line: &&str| line.starts_with("Created At: ") || line.starts_with("Completed At: ");
                    let output: Vec<&str> = text(line, "/content").lines().skip_while(is_time).collect();
                    self.end_tool(&id, &output.join("\n"), news);
                }
            }
            ("SYSTEM", "ERROR_MESSAGE") => {
                self.has_failed = true;
                self.set_state(false, news);
            }
            ("SYSTEM", "SYSTEM_MESSAGE") => self.set_state(true, news),
            _ => {}
        }
    }
}

/// Each value is JSON in a string. The names are those that the protocol uses.
fn arguments(args: &Value) -> Value {
    let mut input = json!({});
    for (name, value) in args.as_object().into_iter().flatten() {
        let value = value.as_str().and_then(|value| serde_json::from_str(value).ok()).unwrap_or_else(|| value.clone());
        let name = match name.as_str() {
            "Path" => "path",
            "Query" => "query",
            "Pattern" => "pattern",
            "Url" => "url",
            name => name,
        };
        input[name] = value;
    }
    input
}

fn kind_of(tool: &str) -> &'static str {
    let is_one = |names: &[&str]| names.iter().any(|name| tool.contains(name));
    match tool {
        "write_stdin" => "execute",
        _ if is_one(&["search", "grep", "find", "glob"]) => "search",
        _ if is_one(&["write", "edit", "patch", "replace"]) => "edit",
        _ if is_one(&["read", "view", "list", "fetch"]) => "read",
        _ => "execute",
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const ID: &str = "01a2a9b1-a187-7b32-a40a-a5a879b33726";

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("kraken-children-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn add(path: &Path, words: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::options().create(true).append(true).open(path).unwrap().write_all(words.as_bytes()).unwrap();
    }

    fn kinds(news: &[(String, Value)]) -> Vec<String> {
        let of = |update: &Value| match text(update, "/state/state") {
            "" => text(update, "/sessionUpdate").to_owned(),
            state => format!("{state} {}", text(update, "/state/stopReason")).trim().to_owned(),
        };
        news.iter().map(|(_, update)| of(update)).collect()
    }

    #[test]
    fn follows_a_subagent_of_sarvam() {
        let home = folder("sarvam");
        let mut files = ChildFiles::sarvam(&home);
        let said = |words: &str| json!({ "type": "content", "content": { "type": "text", "text": words } });
        files.launched("P", &json!({ "content": [said("Read a.txt\nand say it"), said(&format!("- {ID}: starting"))] }));
        let news = files.news();
        assert_eq!(kinds(&news), ["running"], "it shows before its file is there");
        assert_eq!(text(&news[0].1, "/title"), "Read a.txt");

        let path = home.join(format!("sessions/2026/12/25/rollout-2026-12-25T01-45-20-{ID}.jsonl"));
        add(&path, concat!(
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#, "\n",
            r#"{"type":"turn_context","payload":{"model":"dsv4.1-flash","effort":"none"}}"#, "\n",
            r#"{"type":"response_item","payload":{"type":"function_call","name":"exec_command","arguments":"{\"cmd\":\"ls\"}","call_id":"c"}}"#, "\n",
            r#"{"type":"response_item","payload":{"type":"function_call_output","call_id":"c","output":"Chunk ID: 1\nOutput:\nbanana"}}"#, "\n",
            r#"{"type":"event_msg","payload":{"type":"agent_mess"#));
        let news = files.news();
        assert_eq!(kinds(&news), ["subagent_update", "tool_call", "tool_call_update"]);
        assert_eq!(news[0].1["setup"], json!({ "model": "dsv4.1-flash", "effort": "none" }));
        assert_eq!(text(&news[1].1, "/rawInput/command"), "ls");
        assert_eq!(text(&news[2].1, "/content/0/content/text"), "banana");

        add(&path, concat!(r#"age","message":"It says banana."}}"#, "\n", r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#, "\n"));
        let news = files.news();
        assert_eq!(kinds(&news), ["agent_message_chunk", "idle end_turn"]);
        assert_eq!(text(&news[0].1, "/content/text"), "It says banana.");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_subagent_without_a_file_ends() {
        let home = folder("missing");
        let mut files = ChildFiles::sarvam(&home);
        let said = |words: &str| json!({ "content": { "text": words } });
        files.launched("P", &json!({ "content": [said("Look"), said("- ../../etc: starting"), ] }));
        assert!(!files.is_open(), "not an id");
        files.launched("P", &json!({ "content": [said("Look"), said(&format!("- {ID}: starting"))] }));
        let news: Vec<_> = (0..MOST_TRIES + 5).flat_map(|_| files.news()).collect();
        assert_eq!(kinds(&news), ["running", "idle end_turn"]);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn follows_a_subagent_of_antigravity() {
        let home = folder("antigravity");
        let brain = home.join("antigravity-cli/brain");
        let about = r#"{"subagentDescriptor":{"typeName":"research","role":"File Reader"},"state":"SUBAGENT_STATE_ALIVE"}"#;
        let start = |time: &str| format!(r#"{{"source":"SYSTEM","type":"SYSTEM_MESSAGE","created_at":"{time}","content":"x"}}"#) + "\n";
        for (id, time) in [("old", "2026-12-01T00:00:00Z"), ("new", "2999-01-01T00:00:00Z")] {
            add(&brain.join(format!("P/.system_generated/subagents/{id}.json")), about);
            add(&transcript(&brain, id), &start(time));
        }
        add(&transcript(&brain, "new"), concat!(
            r#"{"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-helium-low","tool_calls":[{"name":"read_file","args":{"Path":"\"/a.txt\""}}]}"#, "\n",
            r#"{"source":"MODEL","type":"GENERIC","content":"Created At: 1\nCompleted At: 2\nbanana"}"#, "\n",
            r#"{"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-helium-low","tool_calls":[{"name":"send_message","args":{"Message":"\"It is a banana\""}}]}"#, "\n",
            r#"{"source":"MODEL","type":"GENERIC","content":"Message sent"}"#, "\n",
            r#"{"source":"MODEL","type":"PLANNER_RESPONSE","model":"gemini-helium-low","content":"Done."}"#, "\n"));
        let mut files = ChildFiles::antigravity(&home);
        files.launched("P", &json!({}));
        let news = files.news();
        assert!(news.iter().all(|(id, _)| id == "new"), "the old one is not of this launch");
        let setup = "subagent_update";
        assert_eq!(kinds(&news), ["running", setup, "tool_call", "tool_call_update", setup, "agent_message_chunk", setup, "agent_message_chunk", "idle end_turn"]);
        assert_eq!(text(&news[0].1, "/title"), "File Reader");
        assert_eq!(text(&news[2].1, "/rawInput/path"), "/a.txt");
        assert_eq!(text(&news[3].1, "/content/0/content/text"), "banana");
        assert_eq!(text(&news[5].1, "/content/text"), "It is a banana");
        assert!(files.news().is_empty());
        fs::remove_dir_all(home).unwrap();
    }
}
