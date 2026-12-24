//! The servers that the agents have in their own settings. These files are only read:
//! all of it when the user imports, and only the names when an agent starts.

use std::{
    collections::BTreeMap,
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use super::Runs;
use crate::agents::{Driver, environment, protocol::{list, text}};

/// A company can decide the servers of Claude Code, which then takes no others:
/// <https://code.claude.com/docs/en/mcp#managed-mcp-configuration>
const MANAGED: &str = if cfg!(target_os = "macos") {
    "/Library/Application Support/ClaudeCode/managed-mcp.json"
} else if cfg!(windows) {
    r"C:\Program Files\ClaudeCode\managed-mcp.json"
} else {
    "/etc/claude-code/managed-mcp.json"
};

#[derive(Clone, Copy)]
enum Shape {
    /// `{ "mcpServers": { … } }`
    Usual,
    /// The part of Claude's settings for one project.
    ClaudeProject,
    /// `[mcp_servers.name]`
    Toml,
    OpenCode,
}

struct Source {
    /// The id of the agent that reads it.
    agent: &'static str,
    name: &'static str,
    file: PathBuf,
    shape: Shape,
}

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    /// Or why it cannot work here.
    pub runs: Result<Runs, String>,
    pub values: Vec<(String, String)>,
}

pub struct Found {
    pub source: &'static str,
    /// It comes from the project, so it is not for the others.
    pub is_of_project: bool,
    pub entry: Entry,
}

fn sources(root: &Path, home: &Path, variable: &dyn Fn(&str) -> Option<String>) -> Vec<Source> {
    let folder = |name: &str, usual: &str| variable(name).filter(|path| !path.is_empty()).map_or_else(|| home.join(usual), PathBuf::from);
    let (claude, codex) = (folder("CLAUDE_CONFIG_DIR", ""), folder("CODEX_HOME", ".codex"));
    let opencode = folder("XDG_CONFIG_HOME", ".config").join("opencode");
    let desktop = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else if cfg!(windows) {
        folder("APPDATA", "AppData/Roaming")
    } else {
        home.join(".config")
    };
    let source = |agent, name, file, shape| Source { agent, name, file, shape };
    vec![
        source("claude", "Claude", claude.join(".claude.json"), Shape::Usual),
        source("claude", "Claude", claude.join(".claude.json"), Shape::ClaudeProject),
        source("claude", ".mcp.json", root.join(".mcp.json"), Shape::Usual),
        source("codex", "Codex", codex.join("config.toml"), Shape::Toml),
        source("codex", ".codex/config.toml", root.join(".codex/config.toml"), Shape::Toml),
        source("cursor", "Cursor", home.join(".cursor/mcp.json"), Shape::Usual),
        source("cursor", ".cursor/mcp.json", root.join(".cursor/mcp.json"), Shape::Usual),
        source("", "Claude Desktop", desktop.join("Claude/claude_desktop_config.json"), Shape::Usual),
        source("opencode", "OpenCode", opencode.join("opencode.json"), Shape::OpenCode),
        source("opencode", "OpenCode", opencode.join("opencode.jsonc"), Shape::OpenCode),
        source("opencode", "opencode.json", root.join("opencode.json"), Shape::OpenCode),
        source("antigravity", "Antigravity", home.join(".gemini/config/mcp_config.json"), Shape::Usual),
        source("grok", "Grok Build", home.join(".grok/config.toml"), Shape::Toml),
        source("sarvam", "Sarvam Code", home.join(".sarvam/config.toml"), Shape::Toml),
    ]
}

/// The servers of all agents, and the files that could not be read.
pub fn all(root: &Path) -> (Vec<Found>, Vec<String>) {
    let home = env::home_dir().unwrap_or_default();
    read_all(root, sources(root, &home, &|name| environment::variables().get(name).cloned()))
}

fn read_all(root: &Path, sources: Vec<Source>) -> (Vec<Found>, Vec<String>) {
    let (mut found, mut problems) = (Vec::new(), Vec::new());
    for source in sources {
        let is_of_project = source.file.starts_with(root) || matches!(source.shape, Shape::ClaudeProject);
        match read(&source, root) {
            Ok(entries) => found.extend(entries.into_iter().map(|entry| Found { source: source.name, is_of_project, entry })),
            // One file can have two sources.
            Err(problem) if problems.contains(&problem) => {}
            Err(problem) => problems.push(problem),
        }
    }
    (found, problems)
}

/// The names that an agent already has. An agent that the user added does not tell.
pub fn names_of(driver: &Driver, root: &Path) -> Vec<String> {
    let home = env::home_dir().unwrap_or_default();
    let own = |name: &str| driver.environment.iter().find(|(known, _)| known == name).map(|(_, value)| value.clone());
    let agent = family(driver);
    let sources = sources(root, &home, &|name| own(name).or_else(|| environment::variables().get(name).cloned()));
    let sources = sources.into_iter().filter(|source| source.agent == agent).collect();
    // The agent itself tells the user about a file that it cannot read.
    read_all(root, sources).0.into_iter().map(|found| found.entry.name).collect()
}

/// An account has the settings of its agent, in another folder.
fn family(driver: &Driver) -> &str {
    driver.id.split('@').next().unwrap_or_default()
}

/// Claude ends when it gets servers from anybody else.
pub fn is_managed(driver: &Driver) -> bool {
    family(driver) == "claude" && Path::new(MANAGED).exists()
}

fn read(source: &Source, root: &Path) -> Result<Vec<Entry>, String> {
    let text = match fs::read_to_string(&source.file) {
        Ok(text) => text,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not read the settings of {}: {error}", source.name)),
    };
    // Without the reason, which can quote a line with a key.
    parse(&text, source.shape, root).ok_or_else(|| format!("The settings of {} are damaged, or have an unknown form.", source.name))
}

fn parse(text: &str, shape: Shape, root: &Path) -> Option<Vec<Entry>> {
    let settings: Value = match shape {
        Shape::Toml => serde_json::to_value(toml::from_str::<toml::Table>(text).ok()?).ok()?,
        _ if text.trim().is_empty() => json!({}),
        _ => serde_json::from_str(&plain_json(text)).ok()?,
    };
    let servers = |value: Option<&Value>| value.and_then(Value::as_object).cloned().unwrap_or_default();
    let all: Map<String, Value> = match shape {
        Shape::Usual => servers(settings.get("mcpServers")),
        Shape::ClaudeProject => {
            let project = settings.get("projects").and_then(|projects| projects.get(&*root.to_string_lossy()));
            servers(project.and_then(|project| project.get("mcpServers")))
        }
        Shape::Toml => servers(settings.get("mcp_servers")),
        Shape::OpenCode => servers(settings.get("mcp")),
    };
    Some(all.into_iter().filter(|(_, server)| server.is_object()).map(|(name, server)| entry(name, &server)).collect())
}

fn entry(name: String, server: &Value) -> Entry {
    let mut values = BTreeMap::new();
    let url = ["/url", "/serverUrl", "/httpUrl"].into_iter().map(|place| text(server, place)).find(|url| !url.is_empty());
    let places = if url.is_some() { ["/headers", "/http_headers"] } else { ["/env", "/environment"] };
    for (name, value) in places.iter().filter_map(|place| server.pointer(place)?.as_object()).flatten() {
        let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        values.insert(name.clone(), with_usual_variables(&value));
    }
    // Codex can name a variable of the user in place of a value.
    for (name, variable) in server.get("env_http_headers").and_then(Value::as_object).into_iter().flatten() {
        values.insert(name.clone(), format!("${{{}}}", variable.as_str().unwrap_or_default()));
    }
    let bearer = text(server, "/bearer_token_env_var");
    if !bearer.is_empty() {
        values.insert("Authorization".to_owned(), format!("Bearer ${{{bearer}}}"));
    }
    let words = |place| list(server, place).iter().filter_map(Value::as_str).map(with_usual_variables).collect::<Vec<_>>();
    let mut args = words("/args");
    let mut program = with_usual_variables(text(server, "/command"));
    // OpenCode has the program and its arguments in one list.
    let line = words("/command");
    if let Some((first, rest)) = line.split_first() {
        (program, args) = (first.clone(), rest.to_vec());
    }
    let runs = match url {
        _ if text(server, "/type") == "sse" => Err("It is one of the old kind (SSE), which is not supported.".to_owned()),
        Some(url) => Ok(Runs::Address { url: with_usual_variables(url) }),
        None if program.is_empty() => Err("It has no command and no address.".to_owned()),
        None if !text(server, "/cwd").is_empty() => Err("It needs a folder of its own, which is not supported.".to_owned()),
        None => Ok(Runs::Command { program, args }),
    };
    Entry { name, runs, values: values.into_iter().collect() }
}

/// Cursor writes `${env:NAME}` and OpenCode `{env:NAME}` for the `${NAME}` of the others.
fn with_usual_variables(text: &str) -> String {
    text.replace("${env:", "${").replace("{env:", "${")
}

/// Without comments and without commas before an end, which some of these files have.
fn plain_json(text: &str) -> String {
    let (mut plain, mut letters, mut is_text) = (String::with_capacity(text.len()), text.chars().peekable(), false);
    while let Some(letter) = letters.next() {
        match letter {
            '\\' if is_text => {
                plain.push(letter);
                plain.extend(letters.next());
            }
            '"' => {
                is_text = !is_text;
                plain.push(letter);
            }
            '/' if !is_text && letters.peek() == Some(&'/') => {
                letters.by_ref().find(|letter| *letter == '\n');
            }
            '/' if !is_text && letters.peek() == Some(&'*') => {
                letters.next();
                let mut last = ' ';
                letters.by_ref().find(|letter| std::mem::replace(&mut last, *letter) == '*' && *letter == '/');
            }
            ']' | '}' if !is_text => {
                let end = plain.trim_end().len();
                if plain[..end].ends_with(',') {
                    plain.truncate(end - 1);
                }
                plain.push(letter);
            }
            _ => plain.push(letter),
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str, shape: Shape) -> Entry {
        let mut entries = parse(text, shape, Path::new("/work/app")).unwrap();
        assert_eq!(entries.len(), 1);
        entries.remove(0)
    }

    fn command(program: &str, args: &[&str]) -> Result<Runs, String> {
        Ok(Runs::Command { program: program.into(), args: args.iter().map(|arg| (*arg).to_owned()).collect() })
    }

    fn address(url: &str) -> Result<Runs, String> {
        Ok(Runs::Address { url: url.into() })
    }

    fn value(name: &str, value: &str) -> Vec<(String, String)> {
        vec![(name.into(), value.into())]
    }

    #[test]
    fn reads_the_usual_form() {
        let files = one(r#"{"mcpServers":{"files":{"command":"npx","args":["-y","files","."],"env":{"KEY":"${KEY}"}}}}"#, Shape::Usual);
        assert_eq!((files.name.as_str(), files.runs, files.values), ("files", command("npx", &["-y", "files", "."]), value("KEY", "${KEY}")));
        let cursor = one(r#"{"mcpServers":{"a":{"url":"https://a.example/mcp","headers":{"X-Key":"${env:KEY}"}}}}"#, Shape::Usual);
        assert_eq!((cursor.runs, cursor.values), (address("https://a.example/mcp"), value("X-Key", "${KEY}")));
        let antigravity = one(r#"{"mcpServers":{"a":{"serverUrl":"https://a.example/mcp"}}}"#, Shape::Usual);
        assert_eq!(antigravity.runs, address("https://a.example/mcp"));
        let old = one(r#"{"mcpServers":{"a":{"type":"sse","url":"https://a.example/sse"}}}"#, Shape::Usual);
        assert!(old.runs.unwrap_err().contains("SSE"));
        assert!(parse("", Shape::Usual, Path::new("/")).unwrap().is_empty());
        assert!(parse("{", Shape::Usual, Path::new("/")).is_none());
    }

    #[test]
    fn reads_the_servers_that_claude_has_for_this_project_only() {
        let text = r#"{"mcpServers":{"one":{"command":"a"}},"projects":{
            "/work/app":{"mcpServers":{"two":{"command":"b"}}},"/work/other":{"mcpServers":{"three":{"command":"c"}}}}}"#;
        assert_eq!(one(text, Shape::ClaudeProject).name, "two");
        assert_eq!(one(text, Shape::Usual).name, "one");
    }

    #[test]
    fn reads_toml() {
        let codex = one(
            "model = \"x\"\n[mcp_servers.docs]\ncommand = \"docs\"\nargs = [\"--fast\"]\n[mcp_servers.docs.env]\nKEY = \"1\"\n",
            Shape::Toml,
        );
        assert_eq!((codex.runs, codex.values), (command("docs", &["--fast"]), value("KEY", "1")));
        let far = one(
            "[mcp_servers.far]\nurl = \"https://a.example\"\nbearer_token_env_var = \"TOKEN\"\nenv_http_headers = { X-Team = \"TEAM\" }\n",
            Shape::Toml,
        );
        assert_eq!(far.runs, address("https://a.example"));
        assert_eq!(far.values, [value("Authorization", "Bearer ${TOKEN}"), value("X-Team", "${TEAM}")].concat());
    }

    #[test]
    fn reads_opencode_with_comments() {
        let text = r#"{
            // My servers, see "https://a.example"
            "mcp": { "files": { "type": "local", "command": ["npx", "files//x"], /* a key */ "environment": { "KEY": "{env:KEY}" }, }, },
        }"#;
        let files = one(text, Shape::OpenCode);
        assert_eq!((files.runs, files.values), (command("npx", &["files//x"]), value("KEY", "${KEY}")));
        let far = one(r#"{"mcp":{"far":{"type":"remote","url":"https://a.example"}}}"#, Shape::OpenCode);
        assert_eq!(far.runs, address("https://a.example"));
    }

    #[test]
    fn looks_where_the_variables_of_the_agents_point() {
        let place = env::temp_dir().join(format!("kraken-found-{}", std::process::id()));
        let (root, codex) = (place.join("app"), place.join("other-codex"));
        for folder in [&root, &codex, &place.join(".cursor")] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(codex.join("config.toml"), "[mcp_servers.docs]\ncommand = \"docs\"\n").unwrap();
        fs::write(root.join(".mcp.json"), r#"{"mcpServers":{"files":{"command":"files"}}}"#).unwrap();
        fs::write(place.join(".cursor/mcp.json"), "a secret that is no JSON").unwrap();
        let variable = |name: &str| (name == "CODEX_HOME").then(|| codex.to_string_lossy().into_owned());
        let (found, problems) = read_all(&root, sources(&root, &place, &variable));
        let found: Vec<_> = found.iter().map(|found| (found.source, found.entry.name.as_str(), found.is_of_project)).collect();
        fs::remove_dir_all(&place).unwrap();
        assert_eq!(found, [(".mcp.json", "files", true), ("Codex", "docs", false)]);
        assert_eq!(problems, ["The settings of Cursor are damaged, or have an unknown form."]);
    }
}
