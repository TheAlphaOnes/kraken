//! Reports for improvements: basic usage, breaking reports and performance.
//! Only what the user leaves on is sent, and never code, chats or projects.

mod private;

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::{
    hello::ACCOUNT_PLACE,
    performance,
    saving,
    servers::{sign_in, vault},
};

/// The website, set while the app is built. Without it, nothing is sent.
const SITE: Option<&str> = option_env!("KRAKEN_SITE_URL");
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Reports kept while the website cannot be reached. The oldest go first.
const MOST_ITEMS: usize = 200;
/// Reports sent in one go, so that one flush does not last forever.
const MOST_PER_FLUSH: usize = 40;
/// Sent ones that the user can still read.
const MOST_SENT: usize = 500;
const EVERY: Duration = Duration::from_secs(60);
const PERFORMANCE_EVERY: Duration = Duration::from_secs(10 * 60);

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
static QUEUE: Mutex<()> = Mutex::new(());
static FLUSHING: AtomicBool = AtomicBool::new(false);
static CRASH_ON: AtomicBool = AtomicBool::new(true);

/// What the user allows, and the name this computer goes by in the reports.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Config {
    device_id: String,
    usage: bool,
    crash: bool,
    performance: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self { device_id: String::new(), usage: true, crash: true, performance: true }
    }
}

/// One report that waits to be sent.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct Item {
    kind: String,
    body: Value,
}

fn place(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|error| error.to_string())
}

fn config_file(folder: &Path) -> PathBuf {
    folder.join("reports.json")
}

fn pending_file(folder: &Path) -> PathBuf {
    // A development build has another website, which must not get the reports of the app.
    folder.join(if cfg!(debug_assertions) { "reports-dev" } else { "reports" }).join("pending.jsonl")
}

fn new_device_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn load_config(folder: &Path) -> Result<Config, String> {
    let path = config_file(folder);
    let mut config: Config = match fs::read_to_string(&path) {
        // A damaged one could have said no, so nothing goes out until the page tells what the user allows.
        Ok(text) => serde_json::from_str(&text).unwrap_or(Config { usage: false, crash: false, performance: false, ..Config::default() }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(error) => return Err(format!("Could not read the report settings: {error}")),
    };
    if config.device_id.is_empty() || config.device_id.len() > 64 {
        config.device_id = new_device_id()?;
        save_config(folder, &config)?;
    }
    Ok(config)
}

fn save_config(folder: &Path, config: &Config) -> Result<(), String> {
    let text = serde_json::to_string_pretty(config).map_err(|error| error.to_string())?;
    fs::create_dir_all(folder).and_then(|()| saving::write(&config_file(folder), &text)).map_err(|error| format!("Could not keep the report settings: {error}"))
}

fn current(folder: &Path) -> Result<Config, String> {
    let mut held = CONFIG.lock().map_err(|_| "The report settings cannot be read.".to_owned())?;
    if let Some(config) = held.as_ref() {
        return Ok(config.clone());
    }
    let config = load_config(folder)?;
    *held = Some(config.clone());
    Ok(config)
}

fn set_config(folder: &Path, config: &Config) -> Result<(), String> {
    save_config(folder, config)?;
    let mut held = CONFIG.lock().map_err(|_| "The report settings cannot be read.".to_owned())?;
    *held = Some(config.clone());
    Ok(())
}

fn read_queue(folder: &Path) -> Vec<Item> {
    let text = fs::read_to_string(pending_file(folder)).unwrap_or_default();
    text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn write_queue(folder: &Path, items: &[Item]) -> Result<(), String> {
    let path = pending_file(folder);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Could not keep the reports: {error}"))?;
    }
    let text: String = items.iter().filter_map(|item| serde_json::to_string(item).ok()).map(|line| format!("{line}\n")).collect();
    saving::write(&path, &text).map_err(|error| format!("Could not keep the reports: {error}"))
}

fn enqueue(folder: &Path, item: Item) -> Result<(), String> {
    let _guard = QUEUE.lock().map_err(|_| "The queue of reports cannot be read.".to_owned())?;
    let mut items = read_queue(folder);
    items.push(item);
    if items.len() > MOST_ITEMS {
        let excess = items.len() - MOST_ITEMS;
        items.drain(..excess);
    }
    write_queue(folder, &items)
}

/// For the panic hook, which cannot wait for a lock or read more than it writes.
fn append_line(path: &Path, item: &Item) {
    let Ok(line) = serde_json::to_string(item) else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn platform() -> &'static str {
    static KNOWN: OnceLock<String> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let os = [sysinfo::System::name(), sysinfo::System::os_version()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let arch = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        if os.is_empty() {
            arch
        } else {
            format!("{os} ({arch})")
        }
    })
}

fn merged(common: &Value, body: &Value) -> Value {
    let mut map = common.as_object().cloned().unwrap_or_default();
    if let Some(extra) = body.as_object() {
        for (key, value) in extra {
            map.insert(key.clone(), value.clone());
        }
    }
    Value::Object(map)
}

/// Whether the website is done with a report, also when it will never take it. An error when it
/// cannot be reached.
fn send_one(site: &str, path: &str, token: Option<&str>, body: &Value) -> Result<bool, String> {
    let mut headers = vec![("Content-Type".to_owned(), "application/json".to_owned())];
    if let Some(token) = token {
        headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
    }
    let (status, _) = sign_in::fetch("POST", &format!("{site}/api/app/{path}"), headers, Some(body.to_string()))?;
    Ok((200..300).contains(&status) || ((400..500).contains(&status) && status != 408 && status != 429))
}

fn is_allowed(config: &Config, item: &Item) -> bool {
    match item.kind.as_str() {
        "usage" => config.usage,
        "crash" => config.crash,
        "performance" => config.performance,
        _ => false,
    }
}

/// What goes out, to the letter. The user can read it in the settings.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// When it went out, in milliseconds since 1970. Missing while it waits.
    at: Option<u64>,
    kind: String,
    body: Value,
    /// It went out with the session of the account, so the website knows whose it is.
    with_account: bool,
}

fn common(config: &Config) -> Value {
    json!({ "deviceId": config.device_id, "appVersion": APP_VERSION, "platform": platform() })
}

/// The requests for what the user allows, each with the items that it brings.
fn requests(items: &[Item], config: &Config, with_account: bool) -> Vec<(Report, Vec<Item>)> {
    let common = common(config);
    let report = |kind: &str, body: Value| Report { at: None, kind: kind.to_owned(), body, with_account };
    let (usage, others): (Vec<Item>, Vec<Item>) = items.iter().filter(|item| is_allowed(config, item)).cloned().partition(|item| item.kind == "usage");
    let mut requests = Vec::new();
    if !usage.is_empty() {
        let mut body = common.clone();
        body["events"] = usage.iter().map(|item| item.body.clone()).collect();
        requests.push((report("usage", body), usage));
    }
    for item in others {
        let mut body = merged(&common, &item.body);
        if item.kind == "crash" {
            for key in ["message", "stack"] {
                if let Some(text) = body[key].as_str().map(private::scrub) {
                    body[key] = Value::String(text);
                }
            }
        }
        requests.push((report(&item.kind, body), vec![item]));
    }
    requests
}

/// Sends a batch, and gives back what the website is done with, and what went out.
fn send(items: &[Item], config: &Config, site: &str, token: Option<&str>) -> (Vec<Item>, Vec<Report>) {
    // What the user turned off is dropped.
    let mut done: Vec<Item> = items.iter().filter(|item| !is_allowed(config, item)).cloned().collect();
    let mut sent = Vec::new();
    for (mut report, items) in requests(items, config, token.is_some()) {
        match send_one(site, &report.kind, token, &report.body) {
            Ok(true) => {
                report.at = SystemTime::now().duration_since(UNIX_EPOCH).ok().and_then(|time| u64::try_from(time.as_millis()).ok());
                done.extend(items);
                sent.push(report);
            }
            Ok(false) => {}
            // The others would wait for the same nothing.
            Err(_) => break,
        }
    }
    (done, sent)
}

fn sent_file(folder: &Path) -> PathBuf {
    pending_file(folder).with_file_name("sent.jsonl")
}

fn read_sent(folder: &Path) -> Result<Vec<Report>, String> {
    match fs::read_to_string(sent_file(folder)) {
        Ok(text) => Ok(text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("Could not read the reports that were sent: {error}")),
    }
}

/// Keeps what went out on this computer, for the user to read.
fn keep_sent(folder: &Path, new: Vec<Report>) -> Result<(), String> {
    if new.is_empty() {
        return Ok(());
    }
    let mut all = read_sent(folder)?;
    all.extend(new);
    let text: String = all[all.len().saturating_sub(MOST_SENT)..].iter().filter_map(|report| serde_json::to_string(report).ok()).map(|line| format!("{line}\n")).collect();
    saving::write(&sent_file(folder), &text).map_err(|error| format!("Could not note what was sent: {error}"))
}

/// The queue is free while the website answers, because that can take long and the app goes on
/// to report.
fn send_queued(folder: &Path, config: &Config, site: &str, token: impl FnOnce() -> Option<String>) -> Result<(), String> {
    let mut items = {
        let _guard = QUEUE.lock().map_err(|_| "The queue of reports cannot be read.".to_owned())?;
        read_queue(folder)
    };
    if items.is_empty() {
        return Ok(());
    }
    items.truncate(MOST_PER_FLUSH);
    let (done, sent) = send(&items, config, site, token().as_deref());
    let _guard = QUEUE.lock().map_err(|_| "The queue of reports cannot be read.".to_owned())?;
    let mut left = read_queue(folder);
    for item in &done {
        if let Some(index) = left.iter().position(|other| other == item) {
            left.remove(index);
        }
    }
    write_queue(folder, &left)?;
    keep_sent(folder, sent)
}

fn flush(folder: &Path, site: &str) {
    if FLUSHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let token = || vault::read(ACCOUNT_PLACE).ok()?.get("token").filter(|token| !token.is_empty()).cloned();
    let result = current(folder).and_then(|config| send_queued(folder, &config, site, token));
    FLUSHING.store(false, Ordering::SeqCst);
    if let Err(error) = result {
        eprintln!("could not send the reports: {error}");
    }
}

fn start_flush(app: &AppHandle) {
    let Some(site) = SITE else { return };
    let app = app.clone();
    thread::spawn(move || {
        if let Ok(folder) = place(&app) {
            flush(&folder, site.trim_end_matches('/'));
        }
    });
}

fn collect_performance(app: &AppHandle, folder: &Path, site: &str) {
    let Ok(config) = current(folder) else { return };
    if !config.performance {
        return;
    }
    let Some(summary) = performance::take_summary(app) else { return };
    let Ok(body) = serde_json::to_value(&summary) else { return };
    if enqueue(folder, Item { kind: "performance".to_owned(), body }).is_ok() {
        flush(folder, site);
    }
}

fn watch(app: AppHandle) {
    let Some(site) = SITE else { return };
    thread::spawn(move || {
        let Ok(folder) = place(&app) else { return };
        let site = site.trim_end_matches('/');
        flush(&folder, site);
        let mut waited = Duration::ZERO;
        loop {
            thread::sleep(EVERY);
            flush(&folder, site);
            waited += EVERY;
            if waited >= PERFORMANCE_EVERY {
                waited = Duration::ZERO;
                collect_performance(&app, &folder, site);
            }
        }
    });
}

fn panic_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    if let Some(text) = info.payload().downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = info.payload().downcast_ref::<String>() {
        text.clone()
    } else {
        "The app panicked.".to_owned()
    }
}

/// Sets up the report settings, the panic hook and the background thread. Called once, when the app starts.
pub fn install(app: &AppHandle) {
    let Ok(folder) = place(app) else { return };
    if let Ok(config) = current(&folder) {
        CRASH_ON.store(config.crash, Ordering::SeqCst);
    }
    let _ = FOLDER.set(folder);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if SITE.is_some() && CRASH_ON.load(Ordering::SeqCst) {
            if let Some(folder) = FOLDER.get() {
                let message: String = panic_message(info).chars().take(1000).collect();
                let mut body = json!({ "source": "rust", "message": message });
                if let Some(location) = info.location() {
                    body["stack"] = Value::String(format!("{}:{}:{}", private::source_file(location.file()), location.line(), location.column()));
                }
                append_line(&pending_file(folder), &Item { kind: "crash".to_owned(), body });
            }
        }
        previous(info);
    }));
    watch(app.clone());
}

// Away from the main thread, because they write to the disk.
#[tauri::command(async)]
pub fn reports_set(app: AppHandle, usage: bool, crash: bool, performance: bool) -> Result<(), String> {
    let folder = place(&app)?;
    let before = current(&folder)?;
    let next = Config { usage, crash, performance, ..before };
    set_config(&folder, &next)?;
    CRASH_ON.store(crash, Ordering::SeqCst);
    let _guard = QUEUE.lock().map_err(|_| "The queue of reports cannot be read.".to_owned())?;
    let kept: Vec<Item> = read_queue(&folder).into_iter().filter(|item| is_allowed(&next, item)).collect();
    write_queue(&folder, &kept)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reports {
    /// As they would go out now.
    waiting: Vec<Report>,
    /// The newest first.
    sent: Vec<Report>,
    /// False in a build that has no website to send to.
    can_send: bool,
}

/// Everything that went out and that waits, for the user to read.
#[tauri::command(async)]
pub fn reports_read(app: AppHandle) -> Result<Reports, String> {
    let folder = place(&app)?;
    let config = current(&folder)?;
    let has_account = vault::read(ACCOUNT_PLACE).is_ok_and(|values| values.get("token").is_some_and(|token| !token.is_empty()));
    let _guard = QUEUE.lock().map_err(|_| "The queue of reports cannot be read.".to_owned())?;
    let waiting = requests(&read_queue(&folder), &config, has_account).into_iter().map(|(report, _)| report).collect();
    let mut sent = read_sent(&folder)?;
    sent.reverse();
    Ok(Reports { waiting, sent, can_send: SITE.is_some() })
}

#[tauri::command(async)]
pub fn reports_event(app: AppHandle, name: String, props: Option<Value>) -> Result<(), String> {
    let folder = place(&app)?;
    let config = current(&folder)?;
    if !config.usage || SITE.is_none() {
        return Ok(());
    }
    let name: String = name.trim().chars().take(64).collect();
    if name.is_empty() {
        return Ok(());
    }
    let mut body = json!({ "name": name });
    if let Some(props) = props {
        if props.as_object().is_some_and(|map| map.len() <= 16) && props.to_string().len() <= 2000 {
            body["props"] = props;
        }
    }
    enqueue(&folder, Item { kind: "usage".to_owned(), body })?;
    start_flush(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn reports_crash(app: AppHandle, message: String, stack: Option<String>) -> Result<(), String> {
    let folder = place(&app)?;
    let config = current(&folder)?;
    if !config.crash || SITE.is_none() {
        return Ok(());
    }
    let message: String = message.trim().chars().take(1000).collect();
    if message.is_empty() {
        return Ok(());
    }
    let mut body = json!({ "source": "frontend", "message": message });
    if let Some(stack) = stack.map(|text| text.trim().chars().take(8000).collect::<String>()).filter(|text| !text.is_empty()) {
        body["stack"] = Value::String(stack);
    }
    enqueue(&folder, Item { kind: "crash".to_owned(), body })?;
    start_flush(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::Arc,
    };

    fn temp(name: &str) -> PathBuf {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).unwrap();
        let suffix: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let folder = std::env::temp_dir().join(format!("kraken-reports-{name}-{suffix}"));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn makes_a_device_id_once() {
        let folder = temp("config");
        let first = load_config(&folder).unwrap();
        assert!(first.usage && first.crash && first.performance);
        assert_eq!(first.device_id.len(), 32);
        let second = load_config(&folder).unwrap();
        assert_eq!(first.device_id, second.device_id);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_damaged_file_allows_nothing() {
        let folder = temp("damaged");
        fs::write(config_file(&folder), "{\"usage\": fal").unwrap();
        let config = load_config(&folder).unwrap();
        assert!(!config.usage && !config.crash && !config.performance);
        assert_eq!(load_config(&folder).unwrap(), config);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_report_can_come_while_the_website_answers() {
        let folder = temp("meanwhile");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let place = folder.clone();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 4096]);
            // It would wait for ever if the queue were held. The panic hook writes without it.
            enqueue(&place, Item { kind: "usage".to_owned(), body: json!({ "name": "later" }) }).unwrap();
            append_line(&pending_file(&place), &Item { kind: "crash".to_owned(), body: json!({ "message": "panic" }) });
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").unwrap();
        });
        let config = Config { device_id: "dev1".to_owned(), ..Config::default() };
        enqueue(&folder, Item { kind: "usage".to_owned(), body: json!({ "name": "first" }) }).unwrap();
        send_queued(&folder, &config, &site, || None).unwrap();
        server.join().unwrap();
        let left = read_queue(&folder);
        assert_eq!(left.iter().map(|item| item.kind.as_str()).collect::<Vec<_>>(), ["usage", "crash"]);
        assert_eq!(left[0].body["name"], "later");
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn queue_keeps_the_newest() {
        let folder = temp("queue");
        for index in 0..(MOST_ITEMS + 5) {
            enqueue(&folder, Item { kind: "usage".to_owned(), body: json!({ "name": format!("e{index}") }) }).unwrap();
        }
        let items = read_queue(&folder);
        assert_eq!(items.len(), MOST_ITEMS);
        assert_eq!(items[0].body["name"], "e5");
        assert_eq!(items[MOST_ITEMS - 1].body["name"], format!("e{}", MOST_ITEMS + 4));
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn sends_queued_reports_with_the_bearer_token() {
        let folder = temp("send");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let captured = seen.clone();
        let server = thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                let mut stream = stream.unwrap();
                let mut bytes = Vec::new();
                let mut buffer = [0u8; 1024];
                loop {
                    let read = stream.read(&mut buffer).unwrap();
                    if read == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buffer[..read]);
                    let text = String::from_utf8_lossy(&bytes).to_string();
                    if let Some(at) = text.find("\r\n\r\n") {
                        let head = text[..at].to_string();
                        let length: usize = head.lines().find_map(|line| line.strip_prefix("content-length: ").or_else(|| line.strip_prefix("Content-Length: "))).and_then(|value| value.trim().parse().ok()).unwrap_or(0);
                        if bytes.len() >= at + 4 + length {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&bytes).to_string();
                let path = text.lines().next().unwrap_or_default().split_whitespace().nth(1).unwrap_or_default().to_owned();
                captured.lock().unwrap().push((text.clone(), path));
                let body = "{ \"ok\": true }";
                let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        let config = Config { device_id: "dev1".to_owned(), usage: true, crash: true, performance: false };
        enqueue(&folder, Item { kind: "usage".to_owned(), body: json!({ "name": "view_open", "props": { "view": "agent" } }) }).unwrap();
        enqueue(&folder, Item { kind: "crash".to_owned(), body: json!({ "source": "frontend", "message": "Boom" }) }).unwrap();
        enqueue(&folder, Item { kind: "performance".to_owned(), body: json!({ "memoryMb": 12.5 }) }).unwrap();
        send_queued(&folder, &config, &site, || Some("s1".to_owned())).unwrap();
        server.join().unwrap();
        // The performance report was turned off, so it was dropped and only two went out.
        assert!(read_queue(&folder).is_empty());
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].1, "/api/app/usage");
        assert!(seen[0].0.contains("authorization: Bearer s1") || seen[0].0.contains("Authorization: Bearer s1"));
        assert!(seen[0].0.contains("\"deviceId\":\"dev1\"") && seen[0].0.contains("\"view\":\"agent\""));
        assert_eq!(seen[1].1, "/api/app/crash");
        assert!(seen[1].0.contains("\"message\":\"Boom\"") && seen[1].0.contains(APP_VERSION));
        // The user can read the same words.
        let kept = read_sent(&folder).unwrap();
        assert_eq!(kept.iter().map(|report| report.kind.as_str()).collect::<Vec<_>>(), ["usage", "crash"]);
        assert!(kept.iter().zip(seen.iter()).all(|(report, (request, _))| request.ends_with(&report.body.to_string()) && report.with_account));
        assert!(kept[0].at.is_some());
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn keeps_a_report_when_the_website_fails() {
        let folder = temp("keep");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 2048];
            let _ = stream.read(&mut buffer);
            let body = "{ \"error\": true }";
            let reply = format!("HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            stream.write_all(reply.as_bytes()).unwrap();
        });
        let config = Config { device_id: "dev1".to_owned(), usage: true, crash: true, performance: true };
        enqueue(&folder, Item { kind: "crash".to_owned(), body: json!({ "source": "rust", "message": "Boom" }) }).unwrap();
        send_queued(&folder, &config, &site, || None).unwrap();
        server.join().unwrap();
        assert_eq!(read_queue(&folder).len(), 1);
        let _ = fs::remove_dir_all(folder);
    }
}
