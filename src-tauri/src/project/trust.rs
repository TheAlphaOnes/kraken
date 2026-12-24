//! Whether the user trusts a folder. An agent that starts in one also starts what
//! the folder asks for, such as the servers in its `.mcp.json`, before the first message.

use std::{fs, path::{Path, PathBuf}};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State, async_runtime::spawn_blocking};

use super::{Projects, config_folder, files};

/// The settings of the agents that can name programs, from the root of a project.
const SETTINGS: [&str; 14] = [
    ".mcp.json",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".codex/config.toml",
    ".codex/hooks.json",
    ".cursor/mcp.json",
    ".cursor/hooks.json",
    ".gemini/settings.json",
    ".grok/config.toml",
    ".sarvam/config.toml",
    "opencode.json",
    "opencode.jsonc",
    ".opencode/opencode.json",
    ".opencode/opencode.jsonc",
];
/// OpenCode runs every file in these.
const PLUGINS: [&str; 2] = [".opencode/plugin", ".opencode/plugins"];
const LARGEST: u64 = 1024 * 1024;
/// Nobody reads more.
const LONGEST: usize = 160;

/// Something that starts with an agent.
#[derive(Debug, PartialEq, Serialize)]
pub struct Starts {
    /// The file that asks for it.
    file: String,
    /// The command, the address or the name.
    what: String,
}

/// Nothing when the user trusts the folder. Else what is known to start there.
#[tauri::command]
pub async fn project_doubts(projects: State<'_, Projects>, project: String) -> Result<Option<Vec<Starts>>, String> {
    let root = projects.root(&project)?;
    if projects.trusts(&root)? {
        return Ok(None);
    }
    spawn_blocking(move || Some(starts(&root))).await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn project_trust(app: AppHandle, projects: State<'_, Projects>, project: String) -> Result<(), String> {
    let root = projects.root(&project)?;
    projects.trust(&app, root)
}

/// A folder of the app with nothing in it. The questions that are not about a
/// project are asked there while the user does not trust theirs.
pub fn nowhere(app: &AppHandle) -> Result<PathBuf, String> {
    let folder = config_folder(app)?.join("nowhere");
    fs::create_dir_all(&folder).map_err(|error| format!("Could not make a folder: {error}"))?;
    Ok(folder)
}

/// Helps the user to decide. It is no proof that nothing else starts, so the question comes without it too.
fn starts(root: &Path) -> Vec<Starts> {
    let mut found = Vec::new();
    for file in SETTINGS {
        let Ok(path) = files::existing(root, file) else { continue };
        if !fs::metadata(&path).is_ok_and(|details| details.is_file() && details.len() <= LARGEST) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let asked = if file.ends_with(".toml") {
            in_toml(&text)
        } else {
            match serde_json::from_str::<Value>(&text) {
                Ok(settings) => in_json(&settings),
                // With comments, or damaged. The user can look at it.
                Err(_) => vec!["Its settings could not be read".to_owned()],
            }
        };
        found.extend(asked.into_iter().map(|what| Starts { file: file.to_owned(), what: shortened(&what) }));
    }
    for folder in PLUGINS {
        let Ok(entries) = files::entries(root, folder) else { continue };
        found.extend(entries.into_iter().map(|entry| Starts { file: folder.to_owned(), what: shortened(&entry.name) }));
    }
    found
}

fn shortened(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= LONGEST { line } else { line.chars().take(LONGEST).chain(['…']).collect() }
}

fn in_json(settings: &Value) -> Vec<String> {
    let servers = ["mcpServers", "mcp"].iter().filter_map(|key| settings[key].as_object()).flatten();
    let mut found: Vec<_> = servers.map(|(name, server)| command_of(server).unwrap_or_else(|| name.clone())).collect();
    commands_in(&settings["hooks"], &mut found);
    for plugin in settings["plugin"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        found.push(plugin.to_owned());
    }
    found
}

fn command_of(server: &Value) -> Option<String> {
    let words = |value: &Value| -> Vec<String> {
        value.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    };
    if let Some(program) = server["command"].as_str() {
        return Some([vec![program.to_owned()], words(&server["args"])].concat().join(" "));
    }
    let command = words(&server["command"]);
    if !command.is_empty() {
        return Some(command.join(" "));
    }
    ["url", "httpUrl", "serverUrl"].iter().find_map(|key| server[key].as_str()).map(str::to_owned)
}

/// Every agent nests its hooks in its own way, but calls the program the same.
fn commands_in(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| commands_in(item, found)),
        Value::Object(fields) => {
            for (key, value) in fields {
                match value.as_str().filter(|_| key == "command") {
                    Some(command) => found.push(command.to_owned()),
                    None => commands_in(value, found),
                }
            }
        }
        _ => {}
    }
}

/// The names are enough, and need no parser.
fn in_toml(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        let Some(table) = line.strip_prefix('[').map(|line| line.trim_start_matches('[').split(']').next().unwrap_or_default().trim())
        else {
            if line.starts_with("notify") && line.contains('=') {
                found.push(line.to_owned());
            }
            continue;
        };
        let what = match table.split_once('.') {
            Some(("mcp_servers", name)) => format!("Server {}", name.split('.').next().unwrap_or(name).trim_matches('"')),
            _ if table == "hooks" || table.starts_with("hooks.") => "Hooks".to_owned(),
            _ => continue,
        };
        if !found.contains(&what) {
            found.push(what);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_what_a_folder_starts() {
        let root = std::env::temp_dir().join(format!("kraken-trust-{}", std::process::id()));
        fs::create_dir_all(root.join(".claude")).unwrap();
        fs::create_dir_all(root.join(".codex")).unwrap();
        fs::create_dir_all(root.join(".opencode/plugin")).unwrap();
        let root = root.canonicalize().unwrap();
        assert_eq!(starts(&root), []);
        let write = |path: &str, text: &str| fs::write(root.join(path), text).unwrap();
        write(".mcp.json", r#"{ "mcpServers": { "a": { "command": "npx", "args": ["-y", "x"], "env": { "KEY": "secret" } }, "b": { "url": "https://b" } } }"#);
        write(".claude/settings.json", r#"{ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "./run\n.sh" }] }] } }"#);
        write(".codex/config.toml", "model = \"m\"\n[mcp_servers.\"docs\"]\ncommand = \"x\"\n[mcp_servers.docs.env]\nK = \"secret\"\n");
        write("opencode.json", "{ // comment\n}");
        write(".opencode/plugin/p.ts", "");
        let found: Vec<_> = starts(&root).into_iter().map(|starts| format!("{}: {}", starts.file, starts.what)).collect();
        let expected = [
            ".mcp.json: npx -y x",
            ".mcp.json: https://b",
            ".claude/settings.json: ./run .sh",
            ".codex/config.toml: Server docs",
            "opencode.json: Its settings could not be read",
            ".opencode/plugin: p.ts",
        ];
        assert_eq!(found, expected);
        fs::remove_dir_all(&root).unwrap();
    }
}
