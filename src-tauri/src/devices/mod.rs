//! The iOS simulators of Xcode, shown in the right sidebar. `simctl` lists, starts and stops them. Their live
//! picture and their input come from `expo-device-hub`, which the user installs (`hub.rs`).

mod hub;
mod screen;

use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, async_runtime::spawn_blocking};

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

fn simctl(arguments: &[&str], input: Option<&str>) -> Result<String, String> {
    let developer = developer().ok_or("Xcode was not found.")?;
    let failed = |error: std::io::Error| format!("The simulators could not be reached. {error}");
    let mut child = Command::new(simctl_in(&developer))
        .args(arguments)
        .env("DEVELOPER_DIR", &developer)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(text.as_bytes()).map_err(failed)?;
    }
    let output = child.wait_with_output().map_err(failed)?;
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
        Ok(Found::Devices { devices: read_list(&simctl(&["list", "devices", "available", "-j"], None)?)? })
    })
    .await
}

#[tauri::command]
pub async fn device_start(id: String) -> Result<(), String> {
    check(&id)?;
    blocking(move || match simctl(&["boot", &id], None) {
        // Somebody else was faster.
        Err(reason) if reason.contains("current state: Booted") => Ok(()),
        result => result.map(|_| ()),
    })
    .await
}

#[tauri::command]
pub async fn device_stop(id: String) -> Result<(), String> {
    check(&id)?;
    blocking(move || match simctl(&["shutdown", &id], None) {
        Err(reason) if reason.contains("current state: Shutdown") => Ok(()),
        result => result.map(|_| ()),
    })
    .await
}

/// Puts text on the clipboard of the simulator. The page then presses the keys that paste it.
#[tauri::command]
pub async fn device_copy_in(id: String, text: String) -> Result<(), String> {
    check(&id)?;
    blocking(move || simctl(&["pbcopy", &id], Some(&text)).map(|_| ())).await
}

/// Sends the live picture until `device_close`. Returns the number of the screen.
#[tauri::command]
pub async fn device_open(app: AppHandle, id: String, events: FrameChannel) -> Result<u32, String> {
    check(&id)?;
    let folder = hub_folder(&app)?;
    blocking(move || {
        let developer = developer().ok_or("Xcode was not found.")?;
        screen::open(hub::enter(&folder, &developer)?, &id, events)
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
    fn takes_only_the_id_of_a_simulator() {
        assert!(check("62F83BA5-3519-4066-94A5-3FC764279EC7").is_ok());
        assert!(check("booted").is_err() && check("all").is_err());
        assert!(check("62F83BA5-3519-4066-94A5-3FC764279E/7").is_err());
        assert!(check("").is_err());
    }
}
