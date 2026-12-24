//! The public list of agents that speak ACP. Nothing in it is trusted: it is
//! checked once here, and an agent only runs after the user agreed to its command.
//! <https://agentclientprotocol.com/get-started/registry>

use std::{
    collections::HashMap,
    process::{Command, Stdio},
    sync::Mutex,
};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, async_runtime::spawn_blocking};

use super::{
    added::{self, Added},
    environment,
    protocol::{list, text},
};

const FOLDER: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest";
const LONGEST_FILE: usize = 1024 * 1024;
const LONGEST_ICON: usize = 64 * 1024;
/// Curl writes it after each logo, so that one request can bring them all.
const ICON_END: &str = "--kraken-icon-end--";
const LONGEST_TEXT: usize = 300;
/// KrakenCode has these itself.
const BUILT_IN: [&str; 7] =
    ["claude-acp", "codex-acp", "opencode", "opencode-v2", "antigravity-acp", "cursor", "grok-build"];

/// Where its program comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    /// `npx` or `uvx` downloads it at the first start.
    Package,
    /// The user installs it.
    Installed,
}

#[derive(Debug)]
struct Entry {
    agent: Added,
    description: String,
    source: Source,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryAgent {
    id: String,
    name: String,
    description: String,
    website: Option<String>,
    /// The user has to install it first.
    needs_install: bool,
    is_added: bool,
    /// Added before, with a command that has changed since.
    has_update: bool,
}

/// Uses `curl`, which comes with the system, so that the app needs no library for it.
fn curl() -> Command {
    let mut command = Command::new("curl");
    command
        // First, so that the settings of the user cannot change the rest.
        .arg("--disable")
        .args(["--silent", "--show-error", "--fail", "--location", "--max-redirs", "3", "--max-time", "20"])
        .args(["--proto", "=https", "--max-filesize", &LONGEST_FILE.to_string()])
        // Has the proxy of the user.
        .envs(environment::variables())
        .stdin(Stdio::null());
    command
}

fn download() -> Result<Value, String> {
    let output = curl()
        .arg(format!("{FOLDER}/registry.json"))
        .output()
        .map_err(|error| format!("Could not load the list of agents: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Could not load the list of agents. {}", reason.trim()));
    }
    if output.stdout.len() > LONGEST_FILE {
        return Err("The list of agents is too large.".to_owned());
    }
    serde_json::from_slice(&output.stdout).map_err(|error| format!("The list of agents is damaged: {error}"))
}

/// The logos by the id of the agent. One that is missing is no problem.
fn download_icons(ids: &[String]) -> Result<HashMap<String, String>, String> {
    let output = curl()
        .args(["--write-out", ICON_END])
        .args(ids.iter().map(|id| format!("{FOLDER}/{id}.svg")))
        .output()
        .map_err(|error| format!("Could not load the logos of the agents: {error}"))?;
    let icons = String::from_utf8_lossy(&output.stdout);
    // Some begin with a comment or the version of XML.
    let read = |icon: &str| Some(icon[icon.find("<svg")?..].trim().to_owned()).filter(|icon| icon.len() <= LONGEST_ICON);
    Ok(ids.iter().zip(icons.split(ICON_END)).filter_map(|(id, icon)| Some((id.clone(), read(icon)?))).collect())
}

/// Leaves out what this computer cannot run and what is not sound.
fn read(registry: &Value) -> Vec<Entry> {
    let platform = platform();
    let entries = list(registry, "/agents").iter().filter_map(|entry| read_one(entry, &platform));
    entries.filter(|entry| !BUILT_IN.contains(&entry.agent.id.as_str()) && entry.agent.check().is_ok()).collect()
}

fn read_one(entry: &Value, platform: &str) -> Option<Entry> {
    let id = text(entry, "/id");
    let is_id = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || "._-".contains(letter);
    if id.is_empty() || id.len() > 128 || !id.chars().all(is_id) {
        return None;
    }
    let distribution = &entry["distribution"];
    let (program, first, launch, source) = if let Some(npx) = distribution.get("npx") {
        ("npx".to_owned(), vec!["--yes".to_owned(), package(npx, '@')?], npx, Source::Package)
    } else if let Some(uvx) = distribution.get("uvx") {
        ("uvx".to_owned(), vec![package(uvx, '=')?], uvx, Source::Package)
    } else {
        let binary = distribution.get("binary")?.get(platform)?;
        // Only the name of the program, which the user installs.
        let program = text(binary, "/cmd").rsplit(['/', '\\']).next().filter(|program| !program.is_empty())?;
        (program.to_owned(), Vec::new(), binary, Source::Installed)
    };
    let args = list(launch, "/args").iter().map(|arg| arg.as_str().map(str::to_owned));
    let args: Vec<String> = first.into_iter().map(Some).chain(args).collect::<Option<_>>()?;
    let variables = launch.get("env").and_then(Value::as_object).into_iter().flatten();
    let environment =
        variables.map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned()))).collect::<Option<_>>()?;
    let website = [text(entry, "/website"), text(entry, "/repository")].into_iter().find(|link| is_link(link));
    let (name, website) = (text(entry, "/name").to_owned(), website.map(str::to_owned));
    let agent = Added { id: id.to_owned(), name, program, args, environment, website, icon: None };
    let description = text(entry, "/description").chars().take(LONGEST_TEXT).collect();
    Some(Entry { agent, description, source })
}

/// A package with an exact version, so that what runs is what the user agreed to.
/// Anything else, such as an option or an address, is refused.
fn package(launch: &Value, mark: char) -> Option<String> {
    let package = text(launch, "/package");
    let (name, version) = package.rsplit_once(mark)?;
    let is_allowed = |letter: char| letter.is_ascii_alphanumeric() || "@/._-=+".contains(letter);
    let is_sound = !name.is_empty()
        && !package.starts_with(['-', '.', '/'])
        && version.starts_with(|letter: char| letter.is_ascii_digit())
        && package.chars().all(is_allowed);
    is_sound.then(|| package.to_owned())
}

fn is_link(link: &str) -> bool {
    link.starts_with("https://") && link.len() <= 500 && !link.contains(['@', ' ', '"', '<'])
}

/// In the words of the registry, such as `darwin-aarch64`.
fn platform() -> String {
    let system = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
    format!("{system}-{}", std::env::consts::ARCH)
}

async fn load() -> Result<Vec<Entry>, String> {
    spawn_blocking(|| download().map(|registry| read(&registry))).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn agent_registry(app: AppHandle) -> Result<Vec<RegistryAgent>, String> {
    let added = added::list(&app)?;
    let entries = load().await?;
    Ok(entries
        .into_iter()
        .map(|Entry { agent, description, source }| {
            let known = added.iter().find(|known| known.id == agent.id);
            RegistryAgent {
                is_added: known.is_some(),
                has_update: known.is_some_and(|known| known.command() != agent.command()),
                needs_install: source == Source::Installed && environment::find(&agent.program).is_none(),
                id: agent.id,
                name: agent.name,
                description,
                website: agent.website,
            }
        })
        .collect())
}

/// The logos of the whole list. They come after it, because they take longer.
#[tauri::command]
pub async fn agent_registry_icons() -> Result<HashMap<String, String>, String> {
    static ICONS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if let Some(icons) = ICONS.lock().map_err(|error| error.to_string())?.clone() {
        return Ok(icons);
    }
    let ids: Vec<String> = load().await?.into_iter().map(|entry| entry.agent.id).collect();
    let icons = spawn_blocking(move || download_icons(&ids)).await.map_err(|error| error.to_string())??;
    *ICONS.lock().map_err(|error| error.to_string())? = Some(icons.clone());
    Ok(icons)
}

/// Adds or updates one of the list. The page only names it, and Rust looks up
/// what it runs. False when the user changed their mind.
#[tauri::command]
pub async fn agent_add_listed(app: AppHandle, agent: String) -> Result<bool, String> {
    let entry = load().await?.into_iter().find(|entry| entry.agent.id == agent);
    let Entry { mut agent, source, .. } = entry.ok_or("The list does not have this agent any more.")?;
    let ids = [agent.id.clone()];
    let icons = spawn_blocking(move || download_icons(&ids)).await.map_err(|error| error.to_string())??;
    agent.icon = icons.into_values().next();
    let note = match source {
        Source::Package => "The first start downloads it. ",
        Source::Installed => "KrakenCode does not install it for you. ",
    };
    added::add(app, agent, note).await
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn one(distribution: Value) -> Option<Entry> {
        let entry = json!({ "id": "a", "name": "A", "description": "It helps",
            "website": "https://a.example", "distribution": distribution });
        read(&json!({ "agents": [entry] })).pop()
    }

    #[test]
    #[ignore = "needs the network"]
    fn reads_the_real_list() {
        let entries = read(&download().unwrap());
        for entry in &entries {
            println!("{}: {}", entry.agent.name, entry.agent.command());
        }
        assert!(entries.len() > 20);
        assert!(entries.iter().any(|entry| entry.source == Source::Package));
        let ids: Vec<String> = entries.into_iter().map(|entry| entry.agent.id).chain(["not-there".to_owned()]).collect();
        let icons = download_icons(&ids).unwrap();
        println!("{} of {} logos", icons.len(), ids.len());
        assert!(icons.len() > 20 && !icons.contains_key("not-there"));
    }

    #[test]
    fn runs_a_package_at_its_exact_version() {
        let entry = one(json!({ "npx": { "package": "@a/b@1.2.3", "args": ["--acp"], "env": { "X": "1" } } })).unwrap();
        assert_eq!(entry.agent.command(), "npx --yes @a/b@1.2.3 --acp");
        assert_eq!(entry.agent.environment, [("X".to_owned(), "1".to_owned())]);
        let entry = one(json!({ "uvx": { "package": "a==0.1" } })).unwrap();
        assert_eq!(entry.agent.command(), "uvx a==0.1");
    }

    #[test]
    fn a_program_is_only_named() {
        let binary = json!({ "archive": "https://a.example/a.tar.gz", "cmd": "./bin/a", "args": ["acp"] });
        let entry = one(json!({ "binary": { platform(): binary } })).unwrap();
        assert_eq!((entry.agent.command().as_str(), entry.source), ("a acp", Source::Installed));
        assert!(one(json!({ "binary": { "other-system": { "cmd": "./a" } } })).is_none());
    }

    #[test]
    fn refuses_what_is_not_a_package() {
        for package in ["a", "a@latest", "--call@1", "https://a.example/a@1", "../a@1", "a b@1", "@1.0"] {
            assert!(one(json!({ "npx": { "package": package } })).is_none(), "{package}");
        }
        assert!(one(json!({ "npx": { "package": "a@1.0.0", "args": ["a\u{202e}b"] } })).is_none());
        assert!(one(json!({ "npx": { "package": "a@1.0.0", "args": [1] } })).is_none());
    }
}
