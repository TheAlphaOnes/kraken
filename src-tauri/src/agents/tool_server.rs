//! The tools that the app gives to an agent, through the Model Context Protocol.
//! With them it can hand work to the other agents of the user, see `team.rs`.

use std::{
    collections::HashMap,
    env,
    fmt::Write as _,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{Arc, Mutex, Weak},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    bridge::{Bridge, SERVER},
    protocol::{Listing, list, text},
    rpc::{self, Incoming},
    team::{self, Finding, Outcome, Task, Team},
};

/// A program that connects and says nothing is not a bridge.
const TOKEN_TIME: Duration = Duration::from_secs(5);
const TOKEN_BYTES: usize = 32;
/// Some agents have hundreds of models.
const MOST_MODELS: usize = 40;
const VERSION: &str = "2025-06-18";

type Teams = Arc<Mutex<HashMap<String, Weak<Team>>>>;

#[derive(Default)]
pub struct ToolServer {
    port: Mutex<Option<u16>>,
    /// By the token of their session.
    teams: Teams,
}

impl ToolServer {
    /// A way in for one session. It ends with the team.
    pub fn bridge(&self, team: &Arc<Team>) -> Result<Bridge, String> {
        let program = env::current_exe().map_err(|error| error.to_string())?;
        let mut bytes = [0; TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let port = self.port()?;
        let mut teams = self.teams.lock().map_err(|error| error.to_string())?;
        teams.retain(|_, team| team.strong_count() > 0);
        teams.insert(token.clone(), Arc::downgrade(team));
        Ok(Bridge { program: program.to_string_lossy().into_owned(), port, token })
    }

    /// Starts to listen the first time. Only this computer can connect.
    fn port(&self) -> Result<u16, String> {
        let mut port = self.port.lock().map_err(|error| error.to_string())?;
        if let Some(port) = *port {
            return Ok(port);
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
        let chosen = listener.local_addr().map_err(|error| error.to_string())?.port();
        let teams = self.teams.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let teams = teams.clone();
                thread::spawn(move || serve(stream, &teams));
            }
        });
        *port = Some(chosen);
        Ok(chosen)
    }
}

/// Ends without a word when the token is wrong.
fn serve(stream: TcpStream, teams: &Teams) {
    let Ok(writer) = stream.try_clone() else { return };
    if stream.set_read_timeout(Some(TOKEN_TIME)).is_err() {
        return;
    }
    let mut reader = BufReader::new(stream);
    let mut token = String::new();
    let longest = TOKEN_BYTES as u64 * 2 + 1;
    if reader.by_ref().take(longest).read_line(&mut token).is_err() || reader.get_ref().set_read_timeout(None).is_err() {
        return;
    }
    let Some(team) = teams.lock().ok().and_then(|teams| teams.get(token.trim_end()).cloned()) else { return };
    let writer = Arc::new(Mutex::new(writer));
    let send = move |message: Value| {
        // Fails only when the agent is gone, and then nobody waits for it.
        if let Ok(mut writer) = writer.lock() {
            let _ = writer.write_all(format!("{message}\n").as_bytes());
        }
    };
    for line in reader.lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(Incoming::Request { id, method, params }) = rpc::read(&message) else { continue };
        match method {
            "initialize" => send(rpc::reply(id, hello(params))),
            "ping" => send(rpc::reply(id, json!({}))),
            "tools/list" => send(rpc::reply(id, json!({ "tools": tools() }))),
            "tools/call" => {
                // Takes as long as the work, and other calls go on meanwhile.
                let (id, params, team, send) = (id.clone(), params.clone(), team.clone(), send.clone());
                thread::spawn(move || {
                    let result = team.upgrade().ok_or_else(|| "This chat was closed.".to_owned());
                    let result = result.and_then(|team| call(&team, text(&params, "/name"), &params["arguments"]));
                    let (text, failed) = result.map_or_else(|message| (message, true), |text| (text, false));
                    let content = json!([{ "type": "text", "text": text }]);
                    send(rpc::reply(&id, json!({ "content": content, "isError": failed })));
                });
            }
            _ => send(rpc::refuse(id, method)),
        }
    }
}

fn hello(params: &Value) -> Value {
    let version = Some(text(params, "/protocolVersion")).filter(|version| !version.is_empty()).unwrap_or(VERSION);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": SERVER, "title": "KrakenCode", "version": env!("CARGO_PKG_VERSION") },
        "instructions": format!(
            "Runs other coding agents of the user, such as Codex or Claude, as your subagents. Use it when the user asks \
             for another agent or for a model that is not yours. For all other subagents, use your own. \
             Call {} first to see the agents and their models.",
            team::LIST
        ),
    })
}

fn tools() -> Value {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let task = json!({
        "type": "object",
        "properties": {
            "agent": text("The id of the agent."),
            "title": text("What it does, in 2 to 6 words. The user sees it."),
            "task": text("Everything it must know. It does not see this chat."),
            "model": text("The id of a model of this agent. Leave it out for its default."),
            "effort": text("How much the model thinks, one of its efforts. Leave it out for its default."),
        },
        "required": ["agent", "title", "task"],
        "additionalProperties": false,
    });
    json!([
        {
            "name": team::LIST,
            "description": "Lists the other coding agents of the user, with the ids of their models.",
            "inputSchema": {
                "type": "object",
                "properties": { "search": text("Only the models with these letters in their name.") },
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        },
        {
            "name": team::RUN,
            "description": format!(
                "Gives tasks to other coding agents and returns their results. The tasks of one call run at the same time, \
                 in the project folder, so two of them must not edit the same files. When a result says that an agent \
                 still works, call {} before you end your reply, because the end of your reply stops it.",
                team::WAIT
            ),
            "inputSchema": {
                "type": "object",
                "properties": { "tasks": { "type": "array", "items": task, "minItems": 1, "maxItems": team::MOST_AT_WORK } },
                "required": ["tasks"],
                "additionalProperties": false,
            },
        },
        {
            "name": team::WAIT,
            "description": "Waits for agents that still work, and returns their results.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ids": { "type": "array", "items": { "type": "string" }, "description": "Leave it out for all of this reply." },
                },
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        },
    ])
}

fn call(team: &Arc<Team>, tool: &str, arguments: &Value) -> Result<String, String> {
    match tool {
        team::LIST => Ok(agents(team, text(arguments, "/search"))),
        team::RUN => {
            let tasks: Vec<Task> =
                serde_json::from_value(arguments["tasks"].clone()).map_err(|error| format!("The tasks are not right: {error}"))?;
            let ids = team.run(tasks)?;
            Ok(report(&team.wait(&ids)?))
        }
        team::WAIT => {
            let ids: Vec<String> = list(arguments, "/ids").iter().filter_map(Value::as_str).map(str::to_owned).collect();
            Ok(report(&team.wait(&ids)?))
        }
        _ => Err(format!("There is no tool “{tool}”.")),
    }
}

/// Asks all agents at the same time, because each one takes seconds to start.
fn agents(team: &Arc<Team>, search: &str) -> String {
    thread::scope(|scope| {
        let asked: Vec<_> =
            team.members().iter().map(|member| (member, scope.spawn(|| team.listing(member)))).collect();
        let texts = asked.into_iter().map(|(member, listing)| {
            let about = match listing.join() {
                Ok(Ok(listing)) => describe(&listing, &search.to_lowercase()),
                Ok(Err(message)) => format!("Cannot work now: {message}"),
                Err(_) => "Cannot work now.".to_owned(),
            };
            format!("# {} (id: {})\n{about}", member.name, member.id)
        });
        texts.collect::<Vec<_>>().join("\n\n")
    })
}

fn describe(listing: &Listing, search: &str) -> String {
    let models = match listing {
        Listing::Ready { models, .. } => models,
        Listing::Missing { .. } => return "Cannot work: it is not installed.".to_owned(),
        Listing::SignedOut { .. } => return "Cannot work: the user is not signed in.".to_owned(),
    };
    let found: Vec<_> = models
        .iter()
        .filter(|model| model.name.to_lowercase().contains(search) || model.id.to_lowercase().contains(search))
        .collect();
    let mut lines = String::new();
    for model in found.iter().take(MOST_MODELS) {
        let _ = write!(lines, "- {} (id: {})", model.name, model.id);
        if !model.efforts.is_empty() {
            let _ = write!(lines, ", efforts: {}", model.efforts.join(", "));
        }
        if model.is_default {
            lines.push_str(", default");
        }
        lines.push('\n');
    }
    match found.len() {
        0 if models.is_empty() => lines.push_str("It chooses its own model."),
        0 => lines.push_str("No model matches the search."),
        count if count > MOST_MODELS => {
            let _ = write!(lines, "{} more. Use the search to find them.", count - MOST_MODELS);
        }
        _ => {}
    }
    lines.trim_end().to_owned()
}

fn report(findings: &[Finding]) -> String {
    let texts = findings.iter().map(|Finding { id, title, outcome }| {
        let result = match outcome {
            Outcome::Working => format!("Still works. Call {} with this id.", team::WAIT),
            Outcome::Done(answer) if answer.trim().is_empty() => "Done, without a message.".to_owned(),
            Outcome::Done(answer) => answer.trim().to_owned(),
            Outcome::Failed(message) => format!("Failed: {message}"),
        };
        format!("# {title} (id: {id})\n{result}")
    });
    texts.collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::{
        super::{driver::built_in, protocol::{Event, Prompt}},
        *,
    };

    fn ask(port: u16, token: &str, message: &Value) -> Option<Value> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        // A refused one can be closed before it has written everything.
        let _ = stream.write_all(format!("{token}\n{message}\n").as_bytes());
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).ok()?;
        serde_json::from_str(&line).ok()
    }

    #[test]
    fn only_the_token_of_a_session_opens_the_tools() {
        let (server, team) = (ToolServer::default(), team(Box::new(drop)));
        let bridge = server.bridge(&team).unwrap();
        let question = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let answer = ask(bridge.port, &bridge.token, &question).unwrap();
        let names: Vec<_> = list(&answer, "/result/tools").iter().map(|tool| text(tool, "/name")).collect();
        assert_eq!(names, [team::LIST, team::RUN, team::WAIT]);
        assert_eq!(ask(bridge.port, "wrong", &question), None);
        assert_eq!(ask(bridge.port, "", &question), None);
        drop(team);
        let closed = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": team::LIST } });
        let answer = ask(bridge.port, &bridge.token, &closed).unwrap();
        assert_eq!(answer["result"]["isError"], true);
    }

    #[test]
    fn work_belongs_to_a_reply_and_to_a_known_agent() {
        let (sender, events) = channel();
        let team = team(Box::new(move |event| drop(sender.send(event))));
        let task = |agent: &str| json!({ "tasks": [{ "agent": agent, "title": "Look", "task": "Look around" }] });
        assert!(call(&team, team::RUN, &task("codex")).unwrap_err().contains("over"));
        team.begin_reply(&Prompt::default());
        assert!(call(&team, team::RUN, &task("nobody")).unwrap_err().contains("There are: codex."));
        assert!(call(&team, team::RUN, &json!({ "tasks": [] })).is_err());
        assert!(call(&team, team::WAIT, &json!({ "ids": ["team-1"] })).is_err());
        assert!(events.try_recv().is_err());
        team.pass_on(Event::Done);
        assert_eq!(events.try_recv(), Ok(Event::Done));
    }

    fn team(report: super::super::session::Report) -> Arc<Team> {
        let codex = built_in().into_iter().filter(|driver| driver.id == "codex").collect();
        Team::new(env::temp_dir(), false, codex, Duration::from_secs(1), report)
    }
}
