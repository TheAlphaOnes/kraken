//! How many tokens were used, from the history that each agent keeps on this
//! computer. It also has the work that was done outside KrakenCode. Only the
//! counts are taken, never what was said.

use std::{
    collections::{HashMap, hash_map::Entry},
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock, Mutex},
    time::UNIX_EPOCH,
};

use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{driver::Driver, environment, iso_time, protocol::{list, text}};

/// Where a bar of the chart begins, up to the next one. Only the page knows the
/// days of the user, because of the time zone.
#[derive(Deserialize)]
pub struct Day {
    /// Such as `2026-12-24`.
    date: String,
    /// Its midnight, in milliseconds since 1970.
    start: i64,
    /// How many days before today.
    ago: usize,
}

/// The kinds cost very different amounts, so they are never mixed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    /// Read for the first time.
    input: u64,
    /// Read again, for a small part of the price.
    cached: u64,
    output: u64,
}

impl Tokens {
    fn each(self, other: Self, combine: fn(u64, u64) -> u64) -> Self {
        Self {
            input: combine(self.input, other.input),
            cached: combine(self.cached, other.cached),
            output: combine(self.output, other.output),
        }
    }

    fn is_none(self) -> bool {
        self == Self::default()
    }
}

/// What one model used on one day.
#[derive(Debug, PartialEq, Serialize)]
pub struct Spent {
    /// The position in what was asked for.
    day: usize,
    model: String,
    #[serde(flatten)]
    tokens: Tokens,
}

fn sorted(totals: HashMap<(usize, Arc<str>), Tokens>) -> Vec<Spent> {
    let mut spent: Vec<Spent> = totals
        .into_iter()
        .filter(|(_, tokens)| !tokens.is_none())
        .map(|((day, model), tokens)| Spent { day, model: model.to_string(), tokens })
        .collect();
    spent.sort_by(|a, b| (a.day, &a.model).cmp(&(b.day, &b.model)));
    spent
}

pub fn claude(driver: &Driver, _: &Path, days: &[Day]) -> Result<Vec<Spent>, String> {
    CLAUDE.spent(&home(driver, "CLAUDE_CONFIG_DIR", ".claude")?.join("projects"), days)
}

pub fn codex(driver: &Driver, _: &Path, days: &[Day]) -> Result<Vec<Spent>, String> {
    let home = home(driver, "CODEX_HOME", ".codex")?;
    let mut spent = CODEX.spent(&home.join("sessions"), days)?;
    spent.extend(CODEX.spent(&home.join("archived_sessions"), days)?);
    Ok(spent)
}

pub fn sarvam(driver: &Driver, _: &Path, days: &[Day]) -> Result<Vec<Spent>, String> {
    SARVAM.spent(&home(driver, "SARVAM_HOME", ".sarvam")?.join("usage"), days)
}

/// Where an agent keeps its files, unless the user moved them or it is another account.
pub fn home(driver: &Driver, variable: &str, usual: &str) -> Result<PathBuf, String> {
    let own = driver.environment.iter().find(|(name, _)| name == variable).map(|(_, value)| value);
    match own.or_else(|| environment::variables().get(variable)) {
        Some(path) if !path.is_empty() => Ok(PathBuf::from(path)),
        _ => Ok(std::env::home_dir().ok_or("The home folder was not found.")?.join(usual)),
    }
}

// Logs: Claude and Codex keep one file for each chat, with one message per line.

/// One answer of a model.
struct Answer {
    /// The same answer can be in several files, when a chat was copied.
    id: u64,
    at: i64,
    model: Arc<str>,
    tokens: Tokens,
}

/// What was read of one file. Files only grow, and some have hundreds of
/// megabytes, so the next time only reads what is new.
#[derive(Default)]
struct Log {
    end: u64,
    answers: Vec<Answer>,
    model: Arc<str>,
    total: u64,
}

struct Logs {
    known: Mutex<HashMap<PathBuf, Log>>,
    /// Only a line with one of these is read as JSON.
    marks: Vec<Finder<'static>>,
    read: fn(&mut Log, &Value),
}

static CLAUDE: LazyLock<Logs> = LazyLock::new(|| Logs::new(&[r#""type":"assistant""#], read_claude));
static CODEX: LazyLock<Logs> =
    LazyLock::new(|| Logs::new(&[r#""type":"token_count""#, r#""type":"turn_context""#], read_codex));

static SARVAM: LazyLock<Logs> = LazyLock::new(|| Logs::new(&[r#""type":"attempt""#], read_sarvam));

/// A message is written again for every part of it, with counts that only grow.
fn read_claude(log: &mut Log, line: &Value) {
    let usage = &line["message"]["usage"];
    let (id, at) = (text(line, "/message/id"), iso_time::millis(text(line, "/timestamp")));
    let (Some(at), false, "assistant") = (at, id.is_empty(), text(line, "/type")) else { return };
    let count = |name: &str| usage[name].as_u64().unwrap_or(0);
    let tokens = Tokens {
        input: count("input_tokens") + count("cache_creation_input_tokens"),
        cached: count("cache_read_input_tokens"),
        output: count("output_tokens"),
    };
    log.add(hash(id), at, text(line, "/message/model"), tokens);
}

/// Codex counts again without a new answer, so only a new total is one.
fn read_codex(log: &mut Log, line: &Value) {
    if text(line, "/type") == "turn_context" {
        log.model = text(line, "/payload/model").into();
        return;
    }
    let info = &line["payload"]["info"];
    let total = info["total_token_usage"]["total_tokens"].as_u64().unwrap_or(0);
    let Some(at) = iso_time::millis(text(line, "/timestamp")) else { return };
    if text(line, "/payload/type") != "token_count" || total == 0 || total == log.total {
        return;
    }
    log.total = total;
    let count = |name: &str| info["last_token_usage"][name].as_u64().unwrap_or(0);
    let cached = count("cached_input_tokens");
    let tokens =
        Tokens { input: count("input_tokens").saturating_sub(cached), cached, output: count("output_tokens") };
    let model = log.model.clone();
    log.add(hash((at, total)), at, &model, tokens);
}

/// One line for each request. An attempt that failed was also paid for, but
/// when Sarvam only guessed its tokens, they are left out.
fn read_sarvam(log: &mut Log, line: &Value) {
    if text(line, "/type") != "attempt" || line["estimated"] == true {
        return;
    }
    let lineage = text(line, "/lineage");
    // Older versions kept no time. Then it is the start of that part of the chat.
    let Some(at) = iso_time::millis(text(line, "/request/at")).or_else(|| time_of_id(lineage)) else { return };
    let count = |name: &str| line["usage"][name].as_u64().unwrap_or(0);
    let cached = count("cached_input_tokens");
    let tokens =
        Tokens { input: count("input_tokens").saturating_sub(cached), cached, output: count("output_tokens") };
    let id = hash((text(line, "/thread"), lineage, line["idx"].as_u64(), line["attempt"].as_u64(), at, count("total_tokens")));
    log.add(id, at, text(line, "/model"), tokens);
}

/// An id of version 7 begins with its time, in milliseconds.
fn time_of_id(id: &str) -> Option<i64> {
    let (first, rest) = id.split_once('-')?;
    let (second, rest) = rest.split_once('-')?;
    if first.len() != 8 || second.len() != 4 || !rest.starts_with('7') {
        return None;
    }
    i64::from_str_radix(&format!("{first}{second}"), 16).ok()
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

impl Log {
    fn add(&mut self, id: u64, at: i64, model: &str, tokens: Tokens) {
        match self.answers.last_mut() {
            Some(last) if last.id == id => last.tokens = last.tokens.each(tokens, u64::max),
            last => {
                let model = match last {
                    Some(last) if &*last.model == model => last.model.clone(),
                    _ => model.into(),
                };
                self.answers.push(Answer { id, at, model, tokens });
            }
        }
    }
}

/// Reading is mostly waiting for the disk, but a few files at once are faster.
const READERS: usize = 4;

impl Logs {
    fn new(marks: &[&'static str], read: fn(&mut Log, &Value)) -> Self {
        Self { known: Mutex::default(), marks: marks.iter().map(|mark| Finder::new(mark.as_bytes())).collect(), read }
    }

    fn spent(&self, folder: &Path, days: &[Day]) -> Result<Vec<Spent>, String> {
        let Some(first) = days.first() else { return Ok(Vec::new()) };
        let mut paths = Vec::new();
        find_logs(folder, first.start, &mut paths)
            .map_err(|error| format!("Could not read the folder {}: {error}", folder.display()))?;

        let mut known = self.known.lock().map_err(|error| error.to_string())?;
        let logs: Vec<(PathBuf, Log)> =
            paths.into_iter().map(|path| (path.clone(), known.remove(&path).unwrap_or_default())).collect();
        let waiting = Mutex::new(logs);
        let done = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..READERS {
                scope.spawn(|| {
                    loop {
                        let next = waiting.lock().ok().and_then(|mut logs| logs.pop());
                        let Some((path, mut log)) = next else { break };
                        // One file that cannot be read, such as one that was just
                        // deleted, must not hide the others.
                        if let Err(error) = self.read_new(&path, &mut log) {
                            eprintln!("could not read {}: {error}", path.display());
                        }
                        if let Ok(mut done) = done.lock() {
                            done.push((path, log));
                        }
                    }
                });
            }
        });
        let logs = done.into_inner().map_err(|error| error.to_string())?;

        let mut answers: HashMap<u64, (usize, Arc<str>, Tokens)> = HashMap::new();
        for answer in logs.iter().flat_map(|(_, log)| &log.answers) {
            let Some(day) = days.partition_point(|day| day.start <= answer.at).checked_sub(1) else { continue };
            match answers.entry(answer.id) {
                Entry::Occupied(mut same) => same.get_mut().2 = same.get().2.each(answer.tokens, u64::max),
                Entry::Vacant(new) => {
                    new.insert((day, answer.model.clone(), answer.tokens));
                }
            }
        }
        known.extend(logs);

        let mut totals = HashMap::new();
        for (day, model, tokens) in answers.into_values() {
            let total: &mut Tokens = totals.entry((day, model)).or_default();
            *total = total.each(tokens, u64::saturating_add);
        }
        Ok(sorted(totals))
    }

    fn read_new(&self, path: &Path, log: &mut Log) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        if size == log.end {
            return Ok(());
        }
        if size < log.end {
            *log = Log::default(); // Another file took its place.
        }
        file.seek(SeekFrom::Start(log.end))?;
        let mut reader = BufReader::with_capacity(1 << 18, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let length = reader.read_until(b'\n', &mut line)?;
            // The agent is still writing a line without an end.
            if !line.ends_with(b"\n") {
                return Ok(());
            }
            log.end += length as u64;
            if self.marks.iter().any(|mark| mark.find(&line).is_some())
                && let Ok(line) = serde_json::from_slice(&line)
            {
                (self.read)(log, &line);
            }
        }
    }
}

/// The logs that changed since `since`. No folder is no history.
fn find_logs(folder: &Path, since: i64, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            find_logs(&path, since, found)?;
        } else if path.extension().is_some_and(|extension| extension == "jsonl") {
            let changed = entry.metadata()?.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default();
            if changed.as_millis() as i64 >= since {
                found.push(path);
            }
        }
    }
    Ok(())
}

// OpenCode keeps a database, whose tables change between versions. Its own
// statistics are the way in that stays.

/// Tells the tokens since a day, so one day is the difference to the next one.
pub fn opencode(driver: &Driver, root: &Path, days: &[Day]) -> Result<Vec<Spent>, String> {
    let Some(first) = days.first() else { return Ok(Vec::new()) };
    let whole = stats(driver, root, first.ago + 1)?;
    let mut active: Vec<usize> = list(&whole, "/activity")
        .iter()
        .filter_map(|activity| days.partition_point(|day| *day.date <= *text(activity, "/date")).checked_sub(1))
        .collect();
    active.sort_unstable();
    active.dedup();
    let next = Mutex::new(active.iter().copied());
    let since = Mutex::new(HashMap::new());
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..READERS)
            .map(|_| {
                scope.spawn(|| -> Result<(), String> {
                    loop {
                        let day = next.lock().map_err(|error| error.to_string())?.next();
                        let Some(day) = day else { return Ok(()) };
                        let stats = stats(driver, root, days[day].ago + 1)?;
                        if stats["range"]["from"] != days[day].start {
                            return Err("OpenCode counts the days in another time zone.".to_owned());
                        }
                        since.lock().map_err(|error| error.to_string())?.insert(day, by_model(&stats));
                    }
                })
            })
            .collect();
        readers.into_iter().try_for_each(|reader| reader.join().map_err(|_| "Reading the statistics failed.")?)
    })?;
    Ok(sorted(differences(&active, &since.into_inner().map_err(|error| error.to_string())?)))
}

type ByModel = HashMap<Arc<str>, Tokens>;

fn differences(active: &[usize], since: &HashMap<usize, ByModel>) -> HashMap<(usize, Arc<str>), Tokens> {
    let none = ByModel::new();
    let mut totals = HashMap::new();
    for (i, day) in active.iter().enumerate() {
        let later = active.get(i + 1).and_then(|next| since.get(next)).unwrap_or(&none);
        for (model, tokens) in since.get(day).unwrap_or(&none) {
            let after = later.get(model).copied().unwrap_or_default();
            totals.insert((*day, model.clone()), tokens.each(after, u64::saturating_sub));
        }
    }
    totals
}

/// One model can be listed several times, once for each effort.
fn by_model(stats: &Value) -> ByModel {
    let mut models = ByModel::new();
    for entry in list(stats, "/models") {
        let count = |pointer: &str| entry.pointer(pointer).and_then(Value::as_u64).unwrap_or(0);
        let tokens = Tokens {
            input: count("/tokens/input") + count("/tokens/cache/write"),
            cached: count("/tokens/cache/read"),
            output: count("/tokens/output") + count("/tokens/reasoning"),
        };
        let total = models.entry(text(entry, "/model/id").into()).or_default();
        *total = total.each(tokens, u64::saturating_add);
    }
    models
}

/// The statistics of the last days. One is only today.
fn stats(driver: &Driver, root: &Path, days: usize) -> Result<Value, String> {
    let output = driver
        .program(root)?
        .args(["stats", "--json", "--models", "--limit", "1000", "--days", &days.to_string()])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not start {}: {error}", driver.name))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    serde_json::from_slice(&output.stdout).map_err(|_| "Its statistics have an unknown format. Update OpenCode.".to_owned())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn days(starts: &[i64]) -> Vec<Day> {
        starts.iter().map(|&start| Day { date: String::new(), start, ago: 0 }).collect()
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("kraken-history-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("inner")).unwrap();
        folder
    }

    fn claude_line(id: &str, time: &str, output: u64) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"{time}","message":{{"id":"{id}","model":"opus","usage":{{"input_tokens":2,"cache_creation_input_tokens":3,"cache_read_input_tokens":10,"output_tokens":{output}}}}}}}"#
        ) + "\n"
    }

    #[test]
    fn counts_an_answer_of_claude_once() {
        let folder = folder("claude");
        let logs = Logs::new(&[r#""type":"assistant""#], read_claude);
        let (first, second) = ("1970-01-01T00:00:01Z", "1970-01-02T00:00:01Z");
        let chat = folder.join("chat.jsonl");
        // Two parts of one answer, then the start of a line.
        fs::write(&chat, claude_line("a", first, 1) + &claude_line("a", first, 7) + r#"{"type":"assis"#).unwrap();
        // A copied chat has the same answer.
        fs::write(folder.join("inner/copy.jsonl"), claude_line("a", first, 7)).unwrap();
        let days = days(&[0, 86_400_000]);
        let spent = |day, output| Spent {
            day,
            model: "opus".to_owned(),
            tokens: Tokens { input: 5, cached: 10, output },
        };
        assert_eq!(logs.spent(&folder, &days).unwrap(), [spent(0, 7)]);

        // Only what is new is read.
        let rest = claude_line("b", second, 4);
        let mut file = File::options().append(true).open(&chat).unwrap();
        file.write_all(rest.strip_prefix(r#"{"type":"assis"#).unwrap().as_bytes()).unwrap();
        assert_eq!(logs.spent(&folder, &days).unwrap(), [spent(0, 7), spent(1, 4)]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn counts_the_requests_of_sarvam() {
        let mut log = Log::default();
        let mut line = serde_json::json!({ "type": "attempt", "thread": "t", "idx": 0, "attempt": 1, "model": "glm",
            "lineage": "01a21498-7760-77b0-8364-8f67ac2eeed9", "outcome": "accepted",
            "usage": { "input_tokens": 100, "cached_input_tokens": 60, "output_tokens": 7, "total_tokens": 107 } });
        read_sarvam(&mut log, &line);
        line["request"] = serde_json::json!({ "at": "1970-01-01T00:00:02Z" });
        read_sarvam(&mut log, &line);
        line["estimated"] = true.into();
        read_sarvam(&mut log, &line);
        let times: Vec<i64> = log.answers.iter().map(|answer| answer.at).collect();
        assert_eq!(times, [0x01a2_1498_7760, 2000]);
        assert_eq!(log.answers[0].tokens, Tokens { input: 40, cached: 60, output: 7 });
    }

    #[test]
    fn counts_a_total_of_codex_once() {
        let mut log = Log::default();
        let count = |total: u64| {
            serde_json::json!({ "type": "event_msg", "timestamp": "2026-12-24T12:00:00Z", "payload": {
                "type": "token_count", "info": { "total_token_usage": { "total_tokens": total },
                "last_token_usage": { "input_tokens": 100, "cached_input_tokens": 60, "output_tokens": 5 } } } })
        };
        read_codex(&mut log, &serde_json::json!({ "type": "turn_context", "payload": { "model": "gpt" } }));
        for total in [105, 105, 210] {
            read_codex(&mut log, &count(total));
        }
        assert_eq!(log.answers.len(), 2);
        assert_eq!(&*log.answers[0].model, "gpt");
        assert_eq!(log.answers[0].tokens, Tokens { input: 40, cached: 60, output: 5 });
    }

    #[test]
    fn a_day_of_opencode_is_the_difference_to_the_next() {
        let stats = |input: u64| {
            by_model(&serde_json::json!({ "models": [
                { "model": { "id": "m", "variant": "high" }, "tokens": { "input": input, "output": 1, "reasoning": 2, "cache": { "read": 3, "write": 4 } } },
                { "model": { "id": "m", "variant": "low" }, "tokens": { "input": 1, "output": 0, "reasoning": 0, "cache": { "read": 0, "write": 0 } } },
            ] }))
        };
        let since = HashMap::from([(1, stats(100)), (5, stats(30))]);
        let spent = sorted(differences(&[1, 5], &since));
        assert_eq!(spent[0].tokens, Tokens { input: 70, cached: 0, output: 0 });
        assert_eq!(spent[1].tokens, Tokens { input: 35, cached: 3, output: 3 });
        assert_eq!((spent[0].day, spent[1].day), (1, 5));
    }

    #[test]
    fn no_history_is_not_a_problem() {
        let logs = Logs::new(&["x"], read_claude);
        assert_eq!(logs.spent(Path::new("/nowhere/at/all"), &days(&[0])).unwrap(), []);
    }

    /// Reads the history on this computer.
    #[test]
    #[ignore = "needs the agents on this machine"]
    fn reads_the_history_of_the_installed_agents() {
        let now = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
        let month = days(&[now - 30 * 86_400_000]);
        for (name, logs, folder) in [("claude", &*CLAUDE, ".claude/projects"), ("codex", &*CODEX, ".codex/sessions")] {
            for _ in 0..2 {
                let start = std::time::Instant::now();
                let spent = logs.spent(&std::env::home_dir().unwrap().join(folder), &month).unwrap();
                println!("{name}: {:?} in {:?}", spent, start.elapsed());
            }
        }
    }
}
