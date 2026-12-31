//! Runs `expo-device-hub`, which reads the screen of a simulator or an emulator and gives it touches and keys. It runs only while a
//! screen is open, listens only on this computer, and only Rust knows its token.

use std::{
    env, fs,
    io::{BufRead, BufReader, Read},
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard, mpsc},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use tauri::Url;

use crate::agents::environment;

const PACKAGE: &str = "expo-device-hub";
/// Its addresses and messages are its own, so another version can have others.
const VERSION: &str = "0.30.0";
const START_TIME: Duration = Duration::from_secs(30);
const STOP_TIME: Duration = Duration::from_secs(2);
/// So that going to another space and back does not start it again.
const IDLE_TIME: Duration = Duration::from_secs(60);
/// Its input ends with this app, however that happened, and then it must end too.
const END_WITH_APP: &str =
    "data:text/javascript,process.stdin.on('end',()=>process.kill(process.pid,'SIGTERM')).resume()";

struct Hub {
    child: Child,
    port: u16,
    token: String,
}

struct Place {
    hub: Option<Hub>,
    guests: usize,
    /// Goes up with each guest, so that an old wait does not end a hub that was used again.
    visits: u64,
}

static PLACE: Mutex<Place> = Mutex::new(Place { hub: None, guests: 0, visits: 0 });

fn place() -> Result<MutexGuard<'static, Place>, String> {
    PLACE.lock().map_err(|_| "The simulators cannot be shown any more. Restart KrakenCode.".to_owned())
}

/// Keeps the hub there, and knows the way to it.
pub struct Guest {
    pub port: u16,
    pub token: String,
}

impl Drop for Guest {
    fn drop(&mut self) {
        let Ok(mut place) = place() else { return };
        place.guests -= 1;
        if place.guests > 0 {
            return;
        }
        let visits = place.visits;
        thread::spawn(move || {
            thread::sleep(IDLE_TIME);
            let Ok(mut place) = self::place() else { return };
            if place.guests == 0 && place.visits == visits {
                let hub = place.hub.take();
                drop(place);
                hub.map(stop);
            }
        });
    }
}

/// npm writes this list last, so an installation that still runs does not count.
pub fn is_installed(folder: &Path) -> bool {
    let Ok(text) = fs::read_to_string(folder.join("node_modules/.package-lock.json")) else { return false };
    serde_json::from_str::<Value>(&text)
        .is_ok_and(|list| list["packages"][format!("node_modules/{PACKAGE}")]["version"] == VERSION)
}

/// For a shell of macOS. It needs none of the scripts of its packages.
pub fn install_command(folder: &Path) -> Result<String, String> {
    let folder = folder.to_str().ok_or("The data folder of the app has a name that is not text.")?;
    let folder = folder.replace('\'', r"'\''");
    Ok(format!("npm install --prefix '{folder}' --ignore-scripts --no-fund --no-audit {PACKAGE}@{VERSION}"))
}

/// Starts the hub when it does not run yet.
pub fn enter(folder: &Path, developer: Option<&Path>, sdk: Option<&Path>) -> Result<Guest, String> {
    let mut place = place()?;
    let is_over = |hub: &mut Hub| !matches!(hub.child.try_wait(), Ok(None));
    if place.hub.as_mut().is_none_or(is_over) {
        place.hub = Some(start(folder, developer, sdk)?);
    }
    let hub = place.hub.as_ref().ok_or("The simulators could not be reached.")?;
    let guest = Guest { port: hub.port, token: hub.token.clone() };
    place.guests += 1;
    place.visits += 1;
    Ok(guest)
}

fn start(folder: &Path, developer: Option<&Path>, sdk: Option<&Path>) -> Result<Hub, String> {
    let node = environment::find("node").ok_or("Node.js was not found.")?;
    let failed = |error: std::io::Error| format!("{PACKAGE} could not be started. {error}");
    // Free now. When another program takes it first, the start fails and can be tried again.
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|listener| listener.local_addr()).map_err(failed)?.port();
    let mut command = Command::new(node);
    command
        .args(["--import", END_WITH_APP])
        .arg(program(folder))
        .args(["--host", "127.0.0.1", "--port", &port.to_string(), "--require-token"])
        .args(["--hide-sidebar", "--hide-boot-device", "--max-dimension", "1400", "--mjpeg-quality", "0.8"])
        // Its other source of Android pictures needs an ffmpeg with libx264.
        .args(["--stream-source", "scrcpy"])
        .current_dir(folder)
        .env_clear()
        .envs(environment::variables())
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(developer) = developer {
        command.env("DEVELOPER_DIR", developer);
    }
    if let Some(sdk) = sdk {
        // It calls `adb` and `emulator` by their names.
        let path = environment::variables().get("PATH").cloned().unwrap_or_default();
        let folders = [sdk.join("platform-tools"), sdk.join("emulator")].into_iter().chain(env::split_paths(&path));
        match env::join_paths(folders) {
            Ok(path) => {
                command.env("PATH", path);
            }
            Err(error) => eprintln!("could not put the Android SDK on the path of the hub: {error}"),
        }
        command.env("ANDROID_HOME", sdk);
    }
    let mut child = command.spawn().map_err(failed)?;

    // Both are read to their end, because a full pipe would stop it.
    let (tell, heard) = mpsc::channel();
    if let Some(output) = child.stdout.take() {
        let tell = tell.clone();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(way) = read_way(&line) {
                    let _ = tell.send(Ok(way)); // Nobody listens after the first one.
                }
            }
        });
    }
    if let Some(mut errors) = child.stderr.take() {
        thread::spawn(move || {
            let mut said = Vec::new();
            let _ = errors.by_ref().take(4096).read_to_end(&mut said);
            let _ = std::io::copy(&mut errors, &mut std::io::sink());
            let _ = tell.send(Err(String::from_utf8_lossy(&said).trim().to_owned()));
        });
    }
    match heard.recv_timeout(START_TIME) {
        Ok(Ok((port, token))) => Ok(Hub { child, port, token }),
        result => {
            stop(Hub { child, port, token: String::new() });
            let reason = match result {
                Ok(Err(reason)) if !reason.is_empty() => reason,
                _ => "It did not answer.".to_owned(),
            };
            Err(format!("{PACKAGE} could not be started. {reason}"))
        }
    }
}

fn program(folder: &Path) -> PathBuf {
    folder.join("node_modules").join(PACKAGE).join("dist/server/cli.mjs")
}

/// The port and the token, from the line with its address.
fn read_way(line: &str) -> Option<(u16, String)> {
    let address = &line[line.find("http://")?..];
    let url = Url::parse(address.split_whitespace().next()?).ok()?;
    let token = url.query_pairs().find(|(name, _)| name == "token")?.1.into_owned();
    Some((url.port()?, token))
}

fn stop(mut hub: Hub) {
    drop(hub.child.stdin.take());
    let since = Instant::now();
    while since.elapsed() < STOP_TIME {
        if !matches!(hub.child.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    // Both fail when it has already ended.
    let _ = hub.child.kill();
    let _ = hub.child.wait();
}

pub fn quit() {
    // One that is just starting loses its input with the app.
    if let Some(hub) = PLACE.try_lock().ok().and_then(|mut place| place.hub.take()) {
        stop(hub);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_way_in_what_it_prints() {
        let line = "  Local:   http://localhost:34177/?token=a-b_c";
        assert_eq!(read_way(line), Some((34177, "a-b_c".to_owned())));
        assert_eq!(read_way("http://localhost:34177/"), None);
        assert_eq!(read_way("Starting"), None);
    }

    #[test]
    fn a_folder_cannot_end_the_quotes_of_the_command() {
        let command = install_command(Path::new("/Users/o'neil/Application Support/hub")).unwrap();
        assert!(command.contains(r"--prefix '/Users/o'\''neil/Application Support/hub' "));
    }

    #[test]
    fn only_a_whole_installation_of_this_version_counts() {
        let folder = std::env::temp_dir().join(format!("kraken-hub-{}", std::process::id()));
        fs::create_dir_all(folder.join("node_modules")).unwrap();
        assert!(!is_installed(&folder));
        let write = |version: &str| {
            let list = format!(r#"{{"packages":{{"node_modules/{PACKAGE}":{{"version":"{version}"}}}}}}"#);
            fs::write(folder.join("node_modules/.package-lock.json"), list).unwrap();
        };
        write("0.1.0");
        assert!(!is_installed(&folder));
        write(VERSION);
        assert!(is_installed(&folder));
        fs::remove_dir_all(folder).unwrap();
    }
}
