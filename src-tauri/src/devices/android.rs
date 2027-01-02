//! The Android emulators (AVDs) of the Android SDK. `emulator` lists and starts them, and `adb` does the rest. An id
//! names the AVD and not the serial, so that it is the same whether the emulator is on or off.

use std::{
    collections::HashMap,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use super::{Device, Opening, Platform, screen::Orientation};
use crate::agents::environment;

/// The first start of an emulator can take this long.
pub const BOOT_TIME: Duration = Duration::from_secs(240);
const STOP_TIME: Duration = Duration::from_secs(30);
/// The first `adb` call also starts its server.
const LIST_TIME: Duration = Duration::from_secs(10);
const CALL_TIME: Duration = Duration::from_secs(10);
const LAUNCH_TIME: Duration = Duration::from_secs(20);
/// Also between the two looks that it takes to call an emulator gone, because `adb` can lose one for a moment.
const LOOK_GAP: Duration = Duration::from_millis(1_500);
/// Without a window, which the app shows itself. `-gpu auto` would draw in software then.
const HEADLESS: [&str; 7] = ["-no-window", "-no-audio", "-no-metrics", "-no-boot-anim", "-gpu", "host", "-avd"];
/// How much of what an emulator printed tells why it ended.
const LAST_LINES: usize = 5;

/// The emulators that this app started, which may still run.
static STARTED: Mutex<Vec<(String, Arc<Mutex<Child>>)>> = Mutex::new(Vec::new());

/// Also true when it cannot be told, so that nothing waits for it for ever.
fn has_ended(child: &Mutex<Child>) -> bool {
    child.lock().map_or(true, |mut child| !matches!(child.try_wait(), Ok(None)))
}

/// The name in the answer of `adb emu avd name`, which also says `OK`, or `KO` and why not.
fn read_name(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty() && *line != "OK")?;
    (!line.starts_with("KO")).then(|| line.to_owned())
}

/// Whether the screen is wide by itself, as of some tablets. `wm size` can print a second line that overrides.
fn is_wide_by_itself(wm_size: &str) -> bool {
    let size = wm_size.lines().filter_map(|line| line.split_once("size: ")?.1.trim().split_once('x')).last();
    let side = |side: &str| side.parse::<u32>().ok();
    size.and_then(|(width, height)| Some(side(width)? > side(height)?)).unwrap_or(false)
}

/// What the accelerometer of the emulator reads when it is held so. A screen that is wide by itself is a quarter
/// turn further along.
fn gravity(orientation: Orientation, is_wide: bool) -> &'static str {
    use Orientation::*;
    let turned = match (is_wide, orientation) {
        (false, orientation) => orientation,
        (true, Portrait) => LandscapeRight,
        (true, LandscapeLeft) => Portrait,
        (true, PortraitUpsideDown) => LandscapeLeft,
        (true, LandscapeRight) => PortraitUpsideDown,
    };
    match turned {
        Portrait => "0:9.81:0",
        LandscapeLeft => "9.81:0:0",
        PortraitUpsideDown => "0:-9.81:0",
        LandscapeRight => "-9.81:0:0",
    }
}

pub struct Sdk {
    adb: PathBuf,
    emulator: PathBuf,
    /// The folder of the SDK, when the programs say where it is.
    pub root: Option<PathBuf>,
    variables: HashMap<String, String>,
}

struct Ran {
    is_ok: bool,
    out: String,
    errors: String,
}

impl Ran {
    fn said(&self) -> String {
        format!("{}\n{}", self.out.trim(), self.errors.trim()).trim().to_owned()
    }
}

/// An `adb` alone, as Homebrew installs it, is no SDK: without `emulator` there is no Android.
pub fn sdk() -> Option<Sdk> {
    Sdk::locate(environment::variables().clone(), env::home_dir().as_deref(), environment::find)
}

/// It becomes an argument, a file name and a part of an address.
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with(['-', '.'])
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

/// `adb shell` joins its arguments, and the shell of the device reads them again.
fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// The serials of the emulators and their states. Real phones are left out.
fn read_serials(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (serial, state) = (words.next()?, words.next()?);
            let port = serial.strip_prefix("emulator-")?;
            let is_port = !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());
            is_port.then(|| (serial.to_owned(), state.to_owned()))
        })
        .collect()
}

/// `emulator -list-avds` also prints notes, which have spaces.
fn read_avds(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|line| is_name(line)).map(str::to_owned).collect()
}

fn release_of(level: u32) -> Option<&'static str> {
    Some(match level {
        24 => "7",
        25 => "7.1",
        26 => "8",
        27 => "8.1",
        28 => "9",
        29 => "10",
        30 => "11",
        31 | 32 => "12",
        33 => "13",
        34 => "14",
        35 => "15",
        36 => "16",
        _ => return None,
    })
}

/// The number after `android-`, as in `target=android-36` or `system-images/android-36/…`.
fn level_in(text: &str, key: &str) -> Option<u32> {
    let value = text.lines().find_map(|line| line.trim().strip_prefix(key)?.trim_start().strip_prefix('='))?;
    let (_, after) = value.split_once("android-")?;
    after.split(|char: char| !char.is_ascii_digit()).next()?.parse().ok()
}

fn last_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    if lines.is_empty() {
        return "It said nothing.".to_owned();
    }
    lines[lines.len().saturating_sub(LAST_LINES)..].join("\n")
}

impl Sdk {
    fn locate(
        mut variables: HashMap<String, String>,
        home: Option<&Path>,
        find: impl Fn(&str) -> Option<PathBuf>,
    ) -> Option<Self> {
        let named = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].iter().filter_map(|name| variables.get(*name));
        let roots: Vec<PathBuf> = named
            .filter(|root| !root.is_empty())
            .map(PathBuf::from)
            .chain(home.map(|home| home.join("Library/Android/sdk")))
            .collect();
        // A stale folder can hold only a part, while a whole SDK is elsewhere.
        let whole = roots.iter().find(|root| {
            root.join("platform-tools/adb").is_file() && root.join("emulator/emulator").is_file()
        });
        let tool = |folder: &str, name: &str| {
            let mut places = whole.into_iter().chain(&roots).map(|root| root.join(folder).join(name));
            places.find(|path| path.is_file()).or_else(|| find(name))
        };
        let adb = tool("platform-tools", "adb")?;
        let emulator = tool("emulator", "emulator")?;
        let real = fs::canonicalize(&emulator).unwrap_or_else(|_| emulator.clone());
        let folder = real.parent().filter(|folder| folder.ends_with("emulator"));
        let root = folder.and_then(Path::parent).map(Path::to_owned);
        // So that the emulator and the hub use the SDK that was found.
        if let Some(root) = root.as_ref().and_then(|root| root.to_str()) {
            variables.insert("ANDROID_HOME".to_owned(), root.to_owned());
            variables.insert("ANDROID_SDK_ROOT".to_owned(), root.to_owned());
        }
        Some(Self { adb, emulator, root, variables })
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command.env_clear().envs(&self.variables).stdin(Stdio::null());
        environment::hide_window(&mut command);
        command
    }

    /// Ends the program when it takes longer than `limit`, so that a hung `adb` does not hang the list.
    fn run(&self, program: &Path, arguments: &[&str], limit: Duration) -> Result<Ran, String> {
        let name = program.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let failed = |error: std::io::Error| format!("{name} could not be run. {error}");
        let mut command = self.command(program);
        let mut child = command.args(arguments).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(failed)?;
        let out = child.stdout.take().map(collect);
        let errors = child.stderr.take().map(collect);
        let since = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(failed)? {
                break status;
            }
            if since.elapsed() >= limit {
                // Both fail when it has just ended.
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{name} did not answer in {} seconds.", limit.as_secs()));
            }
            thread::sleep(Duration::from_millis(10));
        };
        let read = |output: Option<Output>| output.map(Output::finish).unwrap_or_default();
        Ok(Ran { is_ok: status.success(), out: read(out), errors: read(errors) })
    }

    fn adb(&self, arguments: &[&str], limit: Duration) -> Result<Ran, String> {
        self.run(&self.adb, arguments, limit)
    }

    fn serials(&self) -> Result<Vec<(String, String)>, String> {
        let ran = self.adb(&["devices"], LIST_TIME)?;
        if !ran.is_ok {
            return Err(format!("adb could not list the emulators. {}", ran.said()));
        }
        Ok(read_serials(&ran.out))
    }

    /// The serial, the state and the AVD of each emulator that runs.
    fn running(&self) -> Result<Vec<(String, String, String)>, String> {
        let mut running = Vec::new();
        for (serial, state) in self.serials()? {
            // One that does not answer, such as one that is just ending, must not hide the others.
            match self.adb(&["-s", &serial, "emu", "avd", "name"], CALL_TIME) {
                Ok(ran) if ran.is_ok => {
                    if let Some(name) = read_name(&ran.out) {
                        running.push((serial, state, name));
                    }
                }
                Ok(ran) => eprintln!("could not ask {serial} for its name: {}", ran.said()),
                Err(error) => eprintln!("could not ask {serial} for its name: {error}"),
            }
        }
        Ok(running)
    }

    pub fn serial_of(&self, name: &str) -> Result<Option<String>, String> {
        Ok(self.running()?.into_iter().find(|(_, _, avd)| avd == name).map(|(serial, ..)| serial))
    }

    /// Whether it is not there twice in a row. False while `adb` does not tell.
    pub fn is_gone(&self, name: &str) -> bool {
        let is_missing = || matches!(self.serial_of(name), Ok(None));
        is_missing() && {
            thread::sleep(LOOK_GAP);
            is_missing()
        }
    }

    fn property(&self, serial: &str, property: &str) -> Option<String> {
        let ran = self.adb(&["-s", serial, "shell", "getprop", property], CALL_TIME).ok()?;
        let value = ran.out.trim();
        (ran.is_ok && !value.is_empty()).then(|| value.to_owned())
    }

    fn is_booted(&self, serial: &str) -> bool {
        self.property(serial, "sys.boot_completed").is_some_and(|value| value == "1")
    }

    /// The API level from the files of the AVD, for one that is off.
    fn level_of(&self, name: &str) -> Option<u32> {
        let folder = match self.variables.get("ANDROID_AVD_HOME").filter(|folder| !folder.is_empty()) {
            Some(folder) => PathBuf::from(folder),
            None => env::home_dir()?.join(".android/avd"),
        };
        let ini = fs::read_to_string(folder.join(format!("{name}.ini"))).unwrap_or_default();
        level_in(&ini, "target").or_else(|| {
            let path = ini.lines().find_map(|line| line.strip_prefix("path="));
            let avd = path.map_or_else(|| folder.join(format!("{name}.avd")), |path| PathBuf::from(path.trim()));
            level_in(&fs::read_to_string(avd.join("config.ini")).ok()?, "image.sysdir.1")
        })
    }

    /// Those that run come first, then by name.
    pub fn list(&self) -> Result<Vec<Device>, String> {
        let listed = self.run(&self.emulator, &["-list-avds"], LIST_TIME)?;
        if !listed.is_ok {
            return Err(listed.said());
        }
        let running = self.running()?;
        let mut devices: Vec<Device> = read_avds(&listed.out)
            .into_iter()
            .map(|name| {
                let on = running.iter().find(|(serial, state, avd)| *avd == name && state == "device" && self.is_booted(serial));
                let release = match on {
                    Some((serial, ..)) => self.property(serial, "ro.build.version.release"),
                    None => self.level_of(&name).and_then(release_of).map(str::to_owned),
                };
                let system = release.map_or_else(|| "Android".to_owned(), |release| format!("Android {release}"));
                Device { id: format!("avd:{name}"), name, model: None, system, platform: Platform::Android, is_on: on.is_some() }
            })
            .collect();
        devices.sort_by(|a, b| (b.is_on, &a.name).cmp(&(a.is_on, &b.name)));
        Ok(devices)
    }

    /// Starts an emulator, unless it already starts or runs, and waits until it has booted. It gets a process group
    /// of its own and writes into a file, so that it lives on after the app, as a simulator does.
    pub fn start(&self, name: &str, logs: &Path, boot_time: Duration) -> Result<(), String> {
        let log = logs.join(format!("kraken-emulator-{name}.log"));
        let child = {
            let mut started = STARTED.lock().map_err(|error| error.to_string())?;
            started.retain(|(_, child)| !has_ended(child));
            match started.iter().find(|(other, _)| other == name) {
                Some((_, child)) => Some(child.clone()),
                None if self.serial_of(name)?.is_some() => None,
                None => {
                    let child = self.launch_emulator(name, &log)?;
                    started.push((name.to_owned(), child.clone()));
                    Some(child)
                }
            }
        };
        let since = Instant::now();
        let (mut problem, mut misses, mut was_listed) = (None, 0, false);
        loop {
            let is_over = child.as_deref().is_some_and(has_ended);
            match self.serial_of(name) {
                Ok(Some(serial)) if self.is_booted(&serial) => return Ok(()),
                Ok(Some(_)) => (misses, was_listed) = (0, true),
                // One that somebody else started is over when `adb` loses it, ours when its process ends.
                Ok(None) if child.is_none() || is_over => misses += 1,
                Ok(None) => misses = 0,
                Err(error) => problem = Some(error),
            }
            if misses >= 2 {
                if child.is_none() {
                    return Err("The emulator stopped while it was starting.".to_owned());
                }
                let said = fs::read(&log).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
                return Err(format!("The emulator ended while starting. {}", last_lines(&said.unwrap_or_default())));
            }
            if since.elapsed() >= boot_time {
                break;
            }
            thread::sleep(LOOK_GAP);
        }
        let problem = problem.map_or_else(String::new, |problem| format!(" {problem}"));
        // One that `adb` never saw would stay without anybody who can stop it, as it has no window.
        if let Some(child) = child.filter(|_| !was_listed) {
            if let Ok(mut child) = child.lock() {
                // Both fail when it has just ended.
                let _ = child.kill();
                let _ = child.wait();
            }
            return Err(format!("The emulator did not reach adb in time, so it was stopped.{problem}"));
        }
        Err(format!("The emulator did not finish starting. It may still do so.{problem}"))
    }

    fn launch_emulator(&self, name: &str, log: &Path) -> Result<Arc<Mutex<Child>>, String> {
        let failed = |error: std::io::Error| format!("The emulator could not be started. {error}");
        let output = fs::File::create(log).map_err(failed)?;
        let mut command = self.command(&self.emulator);
        command.args(HEADLESS).arg(name).stdout(output.try_clone().map_err(failed)?).stderr(output);
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        Ok(Arc::new(Mutex::new(command.spawn().map_err(failed)?)))
    }

    pub fn stop(&self, name: &str) -> Result<(), String> {
        let Some(serial) = self.serial_of(name)? else { return Ok(()) };
        let is_listed = || Ok::<_, String>(self.serials()?.iter().any(|(other, _)| *other == serial));
        let ran = self.adb(&["-s", &serial, "emu", "kill"], CALL_TIME)?;
        if (!ran.is_ok || ran.out.contains("KO")) && is_listed()? {
            return Err(format!("The emulator could not be stopped. {}", ran.said()));
        }
        let since = Instant::now();
        while is_listed()? {
            if since.elapsed() >= STOP_TIME {
                return Err("The emulator did not stop in 30 seconds.".to_owned());
            }
            thread::sleep(LOOK_GAP);
        }
        Ok(())
    }

    /// Tilts the emulator, as `user-rotation lock` of recent images turns only the content of windows and not the
    /// display that is filmed.
    pub fn turn(&self, serial: &str, orientation: Orientation) -> Result<(), String> {
        let call = |arguments: &[&str]| {
            let mut all = vec!["-s", serial];
            all.extend(arguments);
            let ran = self.adb(&all, CALL_TIME)?;
            if ran.is_ok && !ran.out.starts_with("KO") {
                return Ok(ran.out);
            }
            Err(format!("The emulator could not be turned. {}", ran.said()))
        };
        // Without the answer it counts as upright, as phones are.
        let size = call(&["shell", "wm", "size"]).unwrap_or_default();
        call(&["shell", "settings", "put", "system", "accelerometer_rotation", "1"])?;
        call(&["shell", "cmd", "window", "user-rotation", "free"])?;
        call(&["emu", "sensor", "set", "acceleration", gravity(orientation, is_wide_by_itself(&size))])?;
        Ok(())
    }

    /// Opens a URL, or starts an app. Both programs can print an error and end with 0.
    pub fn open(&self, name: &str, opening: &Opening) -> Result<(), String> {
        let serial = self.serial_of(name)?.ok_or("The emulator is not on.")?;
        let words = match opening {
            Opening::Url(url) => vec!["am", "start", "-a", "android.intent.action.VIEW", "-d", url],
            Opening::App(package) => vec!["monkey", "-p", package, "-c", "android.intent.category.LAUNCHER", "1"],
        };
        let words: Vec<String> = words.into_iter().map(quote).collect();
        let mut arguments = vec!["-s", serial.as_str(), "shell"];
        arguments.extend(words.iter().map(String::as_str));
        let ran = self.adb(&arguments, LAUNCH_TIME)?;
        let said = ran.said();
        let has_failed = match opening {
            Opening::Url(_) => said.lines().any(|line| line.starts_with("Error") || line.contains("Exception")),
            Opening::App(_) => !said.contains("Events injected: 1"),
        };
        if ran.is_ok && !has_failed {
            return Ok(());
        }
        Err(format!("The emulator did not open it. Check that an app for it is installed. {}", last_lines(&said)))
    }
}

/// What a program prints, read while it runs, because a full pipe would stop it.
struct Output {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: mpsc::Receiver<()>,
}

impl Output {
    /// The server of `adb` can keep the pipe of the program that started it open, so the end is not waited for long.
    fn finish(self) -> String {
        let _ = self.done.recv_timeout(Duration::from_millis(500));
        self.bytes.lock().map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
    }
}

fn collect(mut from: impl Read + Send + 'static) -> Output {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let (tell, done) = mpsc::channel();
    let into = bytes.clone();
    thread::spawn(move || {
        let mut chunk = [0; 4096];
        while let Ok(count @ 1..) = from.read(&mut chunk) {
            let Ok(mut into) = into.lock() else { break };
            into.extend_from_slice(&chunk[..count]);
        }
        let _ = tell.send(()); // Nobody waits after a time limit.
    });
    Output { bytes, done }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_names_that_are_safe() {
        for name in ["Pixel_8", "a.b-c", "Medium_Phone_API_36.1"] {
            assert!(is_name(name), "{name}");
        }
        for name in ["", "-wipe-data", ".hidden", "a b", "a;b", "a/b", "$(x)", "ü", &"a".repeat(101)] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn reads_the_lists() {
        let text = "INFO    | Storing crashdata in: /tmp/x\nPixel_8\nWARNING | old\n\n  Tablet \n";
        assert_eq!(read_avds(text), ["Pixel_8", "Tablet"]);
        let text = "* daemon started successfully\nList of devices attached\nemulator-5554\tdevice\nR58M123\tdevice\nemulator-5556\toffline\nemulator-x\tdevice\n";
        let expected = [("emulator-5554", "device"), ("emulator-5556", "offline")];
        assert_eq!(read_serials(text), expected.map(|(serial, state)| (serial.to_owned(), state.to_owned())));
    }

    #[test]
    fn reads_the_version_from_the_files() {
        assert_eq!(level_in("path=/x\ntarget=android-36\n", "target"), Some(36));
        assert_eq!(level_in("image.sysdir.1=system-images/android-34/google_apis/arm64-v8a/", "image.sysdir.1"), Some(34));
        assert_eq!(level_in("image.sysdir.1 = system-images/android-36.1/x/", "image.sysdir.1"), Some(36));
        assert_eq!(level_in("target=none", "target"), None);
        assert_eq!((release_of(36), release_of(32), release_of(99)), (Some("16"), Some("12"), None));
    }

    #[test]
    fn turns_by_what_the_screen_is_by_itself() {
        assert!(!is_wide_by_itself("Physical size: 1080x2400"));
        assert!(is_wide_by_itself("Physical size: 2560x1600"));
        assert!(!is_wide_by_itself("Physical size: 2560x1600\nOverride size: 1600x2560"));
        assert!(!is_wide_by_itself(""));
        assert_eq!(gravity(Orientation::LandscapeLeft, false), "9.81:0:0");
        assert_eq!(gravity(Orientation::Portrait, true), "-9.81:0:0");
        assert_eq!(read_name("Pixel\r\nOK\r\n").as_deref(), Some("Pixel"));
        assert_eq!(read_name("KO: unknown command\n"), None);
    }

    #[test]
    fn a_word_cannot_leave_its_quotes() {
        assert_eq!(quote("a"), "'a'");
        assert_eq!(quote("x';reboot;'"), r"'x'\'';reboot;'\'''");
        // What the shell of a device makes of it, with the shell of this computer in its place.
        for word in ["https://a.com/?a=1;b=2&c=$(id)", "it's", "`id`", "a|b>c", "\\'", "*"] {
            let output = Command::new("/bin/sh").args(["-c", &format!("printf %s {}", quote(word))]).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&output.stdout), word);
        }
    }

    /// A folder with a fake SDK. Its `adb` and `emulator` keep their state in files beside it.
    #[cfg(unix)]
    struct Fake(PathBuf);

    #[cfg(unix)]
    impl Fake {
        fn new(test: &str) -> Self {
            use std::os::unix::fs::PermissionsExt;
            let folder = env::temp_dir().join(format!("kraken-sdk-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            let adb = r#"#!/bin/sh
cd "$(dirname "$0")/.." || exit 1
case "$*" in
  devices) echo "List of devices attached"; [ -f running ] && printf 'emulator-5554\tdevice\n'; printf 'R58M\tdevice\n' ;;
  "-s emulator-5554 emu avd name") cat running; echo OK ;;
  *"wm size") echo "Physical size: 2560x1600" ;;
  *"accelerometer_rotation 1"|*"user-rotation free") echo "$*" >> turned ;;
  *"emu sensor set"*) echo "$*" >> turned; echo OK ;;
  *"getprop sys.boot_completed") [ -f booted ] && echo 1 ;;
  *"getprop ro.build.version.release") echo 16 ;;
  *"emu kill") [ -f stubborn ] || rm -f running booted; echo "OK: killing emulator, bye bye" ;;
  *"shell 'am'"*) echo "$*" > asked; [ -f no-app ] && echo "Error: Activity not started" >&2; echo Starting ;;
  *"shell 'monkey'"*) echo "$*" > asked; [ -f no-app ] && echo "** No activities found" || echo "Events injected: 1" ;;
esac
exit 0
"#;
            let emulator = r#"#!/bin/sh
cd "$(dirname "$0")/.." || exit 1
if [ "$1" = -list-avds ]; then
  echo "INFO    | a note"; [ -f hang ] && exec sleep 5; cat avds; exit 0
fi
for name; do :; done
echo "$*" >> starts
case "$name" in
  Broken*) echo "PANIC: Missing system image"; exit 1 ;;
  Slow*) exec sleep 3 ;;
esac
echo "$name" > running; touch booted
exec sleep 3
"#;
            for (path, script) in [("platform-tools/adb", adb), ("emulator/emulator", emulator)] {
                let path = folder.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, script).unwrap();
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            }
            Self(folder)
        }

        fn sdk(&self) -> Sdk {
            let mut variables = HashMap::new();
            variables.insert("PATH".to_owned(), "/usr/bin:/bin".to_owned());
            variables.insert("ANDROID_HOME".to_owned(), self.0.to_str().unwrap().to_owned());
            variables.insert("ANDROID_AVD_HOME".to_owned(), self.0.join("avd").to_str().unwrap().to_owned());
            Sdk::locate(variables, None, |_| None).unwrap()
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap_or_default()
        }
    }

    #[cfg(unix)]
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_adb_alone_is_no_sdk() {
        let fake = Fake::new("alone");
        let adb = fake.0.join("platform-tools/adb");
        assert!(Sdk::locate(HashMap::new(), None, |name| (name == "adb").then(|| adb.clone())).is_none());
        let both = Sdk::locate(HashMap::new(), None, |name| {
            Some(fake.0.join(if name == "adb" { "platform-tools/adb" } else { "emulator/emulator" }))
        });
        assert_eq!(both.unwrap().root, Some(fs::canonicalize(&fake.0).unwrap()));
    }

    #[cfg(unix)]
    #[test]
    fn lists_starts_and_stops_an_emulator() {
        let fake = Fake::new("life");
        let sdk = fake.sdk();
        fake.write("avds", "Pixel\nOld\n");
        fake.write("avd/Old.ini", "path=/nowhere\ntarget=android-34\n");
        let listed = sdk.list().unwrap();
        let found: Vec<_> = listed.iter().map(|one| (one.id.as_str(), one.system.as_str(), one.is_on)).collect();
        assert_eq!(found, [("avd:Old", "Android 14", false), ("avd:Pixel", "Android", false)]);

        sdk.start("Pixel", &fake.0, Duration::from_secs(10)).unwrap();
        sdk.start("Pixel", &fake.0, Duration::from_secs(10)).unwrap();
        let started = "-no-window -no-audio -no-metrics -no-boot-anim -gpu host -avd Pixel\n";
        assert_eq!(fake.read("starts"), started, "never the same one twice");
        sdk.turn("emulator-5554", Orientation::LandscapeLeft).unwrap();
        assert!(fake.read("turned").ends_with("emu sensor set acceleration 0:9.81:0\n"), "a tablet that is wide");
        let listed = sdk.list().unwrap();
        assert_eq!((listed[0].name.as_str(), listed[0].system.as_str(), listed[0].is_on), ("Pixel", "Android 16", true));
        assert_eq!(sdk.serial_of("Pixel").unwrap().as_deref(), Some("emulator-5554"));
        assert_eq!(sdk.serial_of("Old").unwrap(), None);

        sdk.open("Pixel", &Opening::Url("myapp://a?b=1;c=$(x)&d='")).unwrap();
        assert!(fake.read("asked").contains(r"'-d' 'myapp://a?b=1;c=$(x)&d='\'''"), "{}", fake.read("asked"));
        sdk.open("Pixel", &Opening::App("com.example.my_app")).unwrap();
        fake.write("no-app", "");
        assert!(sdk.open("Pixel", &Opening::Url("a://b")).unwrap_err().contains("Activity not started"));
        assert!(sdk.open("Pixel", &Opening::App("a.b")).unwrap_err().contains("No activities"));

        sdk.stop("Pixel").unwrap();
        assert_eq!(sdk.serial_of("Pixel").unwrap(), None);
        sdk.stop("Pixel").unwrap();
        assert!(sdk.open("Pixel", &Opening::App("a.b")).unwrap_err().contains("not on"));
    }

    #[cfg(unix)]
    #[test]
    fn an_emulator_that_ends_or_hangs_is_told() {
        let fake = Fake::new("early");
        let sdk = fake.sdk();
        let error = sdk.start("Broken_one", &fake.0, Duration::from_secs(10)).unwrap_err();
        assert!(error.contains("ended while starting") && error.contains("Missing system image"), "{error}");
        let error = sdk.start("Slow_one", &fake.0, Duration::from_secs(1)).unwrap_err();
        assert!(error.contains("did not reach adb in time, so it was stopped"), "{error}");

        fake.write("hang", "");
        let since = Instant::now();
        let error = sdk.run(&sdk.emulator, &["-list-avds"], Duration::from_millis(300)).err().unwrap();
        assert!(error.contains("did not answer") && since.elapsed() < Duration::from_secs(3), "{error}");
    }
}
