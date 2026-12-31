//! The iOS simulators of Xcode, shown in the right sidebar. `simctl` lists, starts and stops them. Their live
//! picture and their input come from `expo-device-hub`, which the user installs (`hub.rs`).

mod hub;
mod screen;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, Url, async_runtime::spawn_blocking};

use crate::{agents::environment, terminal::FrameChannel};
use screen::Say;

pub use hub::quit;
pub use screen::close_all;

/// Where Xcode is, when another one is not chosen.
const USUAL_XCODE: &str = "/Applications/Xcode.app/Contents/Developer";

/// What the page can show: the simulators, or what is missing before there can be any.
#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Found {
    Devices { devices: Vec<Device> },
    NoXcode,
    NoNode,
    NoHub { command: String },
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    id: String,
    name: String,
    /// Such as "iOS 26.5".
    system: String,
    is_on: bool,
}

#[derive(Deserialize)]
struct Listed {
    devices: HashMap<String, Vec<ListedDevice>>,
}

#[derive(Deserialize)]
struct ListedDevice {
    udid: String,
    name: String,
    state: String,
}

/// The chosen Xcode, or the usual one when only the command line tools are chosen, because those have no simulators.
/// `xcrun` is never asked, because it opens a dialog of the system where nothing is installed.
fn developer() -> Option<PathBuf> {
    let chosen = Command::new("/usr/bin/xcode-select").arg("-p").output().ok();
    let chosen = chosen.and_then(|output| String::from_utf8(output.stdout).ok()).map(|path| PathBuf::from(path.trim()));
    chosen.into_iter().chain([PathBuf::from(USUAL_XCODE)]).find(|folder| simctl_in(folder).is_file())
}

fn simctl_in(developer: &Path) -> PathBuf {
    developer.join("usr/bin/simctl")
}

fn simctl(arguments: &[&str]) -> Result<String, String> {
    let developer = developer().ok_or("Xcode was not found.")?;
    let failed = |error: std::io::Error| format!("The simulators could not be reached. {error}");
    let output = Command::new(simctl_in(&developer))
        .args(arguments)
        .env("DEVELOPER_DIR", &developer)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(failed)?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
}

/// Those that run come first, then by name.
fn read_list(text: &str) -> Result<Vec<Device>, String> {
    let listed: Listed =
        serde_json::from_str(text).map_err(|error| format!("The list of the simulators could not be read. {error}"))?;
    let mut devices: Vec<Device> = listed
        .devices
        .into_iter()
        .filter_map(|(runtime, devices)| Some((system_of(&runtime)?, devices)))
        .flat_map(|(system, devices)| {
            devices.into_iter().map(move |ListedDevice { udid, name, state }| Device {
                id: udid,
                name,
                system: system.clone(),
                is_on: state == "Booted",
            })
        })
        .collect();
    devices.sort_by(|a, b| (b.is_on, &a.name, &b.system, &a.id).cmp(&(a.is_on, &b.name, &a.system, &b.id)));
    Ok(devices)
}

/// "iOS 26.5" from `com.apple.CoreSimulator.SimRuntime.iOS-26-5`. A watch or a TV has other controls, so it is left out.
fn system_of(runtime: &str) -> Option<String> {
    let version = runtime.rsplit('.').next()?.strip_prefix("iOS-")?;
    Some(format!("iOS {}", version.replace('-', ".")))
}

/// It becomes an argument and a part of an address.
fn check(id: &str) -> Result<(), String> {
    let is_known = id.len() == 36 && id.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-');
    if is_known { Ok(()) } else { Err("This is not a simulator.".to_owned()) }
}

/// Where Xcode describes the type of this simulator, from `simctl list -j`.
fn type_folder(list: &str, id: &str) -> Option<String> {
    let list: Value = serde_json::from_str(list).ok()?;
    let mut devices = list["devices"].as_object()?.values().filter_map(Value::as_array).flatten();
    let kind = &devices.find(|device| device["udid"] == id)?["deviceTypeIdentifier"];
    let mut types = list["devicetypes"].as_array()?.iter();
    types.find(|one| one["identifier"] == *kind)?["bundlePath"].as_str().map(str::to_owned)
}

fn has_home_button(id: &str) -> Result<bool, String> {
    let folder = type_folder(&simctl(&["list", "-j"])?, id).ok_or("Xcode does not describe this simulator.")?;
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", "capabilities.HomeButtonType", "raw", "-o", "-"])
        .arg(Path::new(&folder).join("Contents/Resources/capabilities.plist"))
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    // 2 is none. 0 and 1 are kinds of buttons.
    Ok(String::from_utf8_lossy(&output.stdout).trim() != "2")
}

const LONGEST_URL: usize = 2_000;
/// Kinds of addresses that are no page and no app.
const REFUSED_SCHEMES: [&str; 5] = ["file", "javascript", "data", "blob", "about"];

/// The arguments of `simctl` that open a URL, or start an app. Both come from an agent.
fn opening<'a>(id: &'a str, url: Option<&'a str>, bundle_id: Option<&'a str>) -> Result<[&'a str; 3], String> {
    match (url, bundle_id) {
        (Some(url), None) => {
            if url.len() > LONGEST_URL || url.chars().any(|char| char.is_control() || char.is_whitespace()) {
                return Err("The URL must be up to 2,000 characters, without spaces and line breaks.".to_owned());
            }
            let parsed = Url::parse(url).map_err(|error| format!("“{url}” is not a URL. {error}"))?;
            if REFUSED_SCHEMES.contains(&parsed.scheme()) {
                return Err("Only http, https and the schemes of apps can be opened.".to_owned());
            }
            Ok(["openurl", id, url])
        }
        (None, Some(bundle_id)) => {
            // It must not start with a dash, or `simctl` would read an option.
            let is_known = bundle_id.len() <= 155
                && bundle_id.starts_with(|char: char| char.is_ascii_alphanumeric())
                && bundle_id.contains('.')
                && bundle_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-');
            if !is_known {
                return Err(format!("“{bundle_id}” is not a bundle id, such as com.apple.Preferences."));
            }
            Ok(["launch", id, bundle_id])
        }
        _ => Err("Give either url or bundleId.".to_owned()),
    }
}

fn hub_folder(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().app_data_dir().map_err(|error| error.to_string())?;
    Ok(data.join("device-hub"))
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn device_look(app: AppHandle) -> Result<Found, String> {
    let folder = hub_folder(&app)?;
    blocking(move || {
        if developer().is_none() {
            return Ok(Found::NoXcode);
        }
        if environment::find("node").is_none() || environment::find("npm").is_none() {
            return Ok(Found::NoNode);
        }
        if !hub::is_installed(&folder) {
            return Ok(Found::NoHub { command: hub::install_command(&folder)? });
        }
        Ok(Found::Devices { devices: read_list(&simctl(&["list", "devices", "available", "-j"])?)? })
    })
    .await
}

#[tauri::command]
pub async fn device_start(id: String) -> Result<(), String> {
    check(&id)?;
    blocking(move || match simctl(&["boot", &id]) {
        // Somebody else was faster.
        Err(reason) if reason.contains("current state: Booted") => Ok(()),
        result => result.map(|_| ()),
    })
    .await
}

#[tauri::command]
pub async fn device_stop(id: String) -> Result<(), String> {
    check(&id)?;
    blocking(move || match simctl(&["shutdown", &id]) {
        Err(reason) if reason.contains("current state: Shutdown") => Ok(()),
        result => result.map(|_| ()),
    })
    .await
}

/// Opens a URL, or starts an app, in a simulator that runs.
#[tauri::command]
pub async fn device_launch(id: String, url: Option<String>, bundle_id: Option<String>) -> Result<(), String> {
    check(&id)?;
    blocking(move || {
        let arguments = opening(&id, url.as_deref(), bundle_id.as_deref())?;
        simctl(&arguments).map(|_| ()).map_err(|reason| {
            format!("The simulator did not open it. Check that an app for it is installed. {reason}")
        })
    })
    .await
}

/// Sends the live picture until `device_close`. Returns the number of the screen.
#[tauri::command]
pub async fn device_open(app: AppHandle, id: String, events: FrameChannel) -> Result<u32, String> {
    check(&id)?;
    let folder = hub_folder(&app)?;
    blocking(move || {
        let developer = developer().ok_or("Xcode was not found.")?;
        // Without the answer, Home is only the button, which still leaves apps.
        let has_home_button = has_home_button(&id).unwrap_or_else(|error| {
            eprintln!("could not tell whether a simulator has a Home button: {error}");
            true
        });
        screen::open(hub::enter(&folder, &developer)?, &id, has_home_button, events)
    })
    .await
}

/// Not async, so that a touch keeps its order.
#[tauri::command]
pub fn device_say(screen: u32, say: Say) -> Result<(), String> {
    screen::say(screen, say)
}

/// The page has drawn the last picture and can take another.
#[tauri::command]
pub fn device_drawn(screen: u32) -> Result<(), String> {
    screen::drawn(screen)
}

#[tauri::command]
pub async fn device_close(screen: u32) -> Result<(), String> {
    blocking(move || screen::close(screen)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_ios_and_those_that_run_first() {
        let device = |id: &str, name: &str, state: &str| format!(r#"{{"udid":"{id}","name":"{name}","state":"{state}","isAvailable":true}}"#);
        let list = format!(
            r#"{{"devices":{{"com.apple.CoreSimulator.SimRuntime.iOS-26-5":[{},{}],"com.apple.CoreSimulator.SimRuntime.watchOS-26-0":[{}]}}}}"#,
            device("a", "iPad", "Shutdown"),
            device("b", "iPhone 17", "Booted"),
            device("c", "Watch", "Booted")
        );
        let found = read_list(&list).unwrap();
        assert_eq!(found.iter().map(|device| device.name.as_str()).collect::<Vec<_>>(), ["iPhone 17", "iPad"]);
        assert_eq!((found[0].system.as_str(), found[0].is_on, found[1].is_on), ("iOS 26.5", true, false));
        assert!(read_list("no json").is_err());
    }

    #[test]
    fn finds_the_type_of_a_simulator() {
        let list = r#"{"devicetypes":[{"identifier":"t.iPad","bundlePath":"/x/iPad"},{"identifier":"t.SE","bundlePath":"/x/SE"}],
            "devices":{"iOS-26-5":[{"udid":"a","deviceTypeIdentifier":"t.SE"}]}}"#;
        assert_eq!(type_folder(list, "a").as_deref(), Some("/x/SE"));
        assert_eq!(type_folder(list, "b"), None);
        assert_eq!(type_folder("no json", "a"), None);
    }

    #[test]
    fn opens_only_pages_and_apps() {
        for url in ["http://localhost:3000/a?b=c", "https://example.com", "myapp://open/1", "prefs:root=General"] {
            assert_eq!(opening("a", Some(url), None).unwrap(), ["openurl", "a", url]);
        }
        let long = format!("https://example.com/{}", "a".repeat(LONGEST_URL));
        for url in ["file:///etc/passwd", "FILE:///x", "javascript:alert(1)", "data:text/html,x", "about:blank", "no url",
            "-h", "https://a.com/ b", "https://a.com/\n", "", &long]
        {
            assert!(opening("a", Some(url), None).is_err(), "{url}");
        }
        assert_eq!(opening("a", None, Some("com.apple.Preferences")).unwrap(), ["launch", "a", "com.apple.Preferences"]);
        for bundle_id in ["-w.a", "--console", ".a.b", "Preferences", "com.a b", "com.a;rm", "com/a.b", ""] {
            assert!(opening("a", None, Some(bundle_id)).is_err(), "{bundle_id}");
        }
        assert!(opening("a", None, None).is_err());
        assert!(opening("a", Some("https://a.com"), Some("a.b")).is_err());
    }

    #[test]
    fn takes_only_the_id_of_a_simulator() {
        assert!(check("62F83BA5-3519-4066-94A5-3FC764279EC7").is_ok());
        assert!(check("booted").is_err() && check("all").is_err());
        assert!(check("62F83BA5-3519-4066-94A5-3FC764279E/7").is_err());
        assert!(check("").is_err());
    }
}
