//! The tools that the app gives to an agent, through the Model Context Protocol.
//! With them it can use the app itself, see `app_tools.rs`, have the app run a command, see `app_tasks.rs`, and hand
//! work to the other agents of the user, see `team.rs`.

use std::{
    collections::HashMap,
    env,
    fmt::Write as _,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    app_tasks, app_tools,
    bridge::{Bridge, SERVER},
    protocol::{AppReply, Listing, list, text},
    rpc::{self, Incoming},
    team::{self, Finding, Outcome, Task, Team},
};
use crate::servers::Relay;

/// A program that connects and says nothing is not a bridge.
const TOKEN_TIME: Duration = Duration::from_secs(5);
const TOKEN_BYTES: usize = 32;
/// Some agents have hundreds of models.
const MOST_MODELS: usize = 40;
const VERSION: &str = "2025-06-18";

/// Where a token leads: to the tools of the app, or to one server of the user.
type Door = (Weak<Team>, Option<Arc<Relay>>);
type Doors = Arc<Mutex<HashMap<String, Door>>>;

#[derive(Default)]
pub struct ToolServer {
    port: Mutex<Option<u16>>,
    /// By the token, which is only for one session and one server.
    doors: Doors,
    last_number: AtomicUsize,
}

impl ToolServer {
    /// A way in for one session. It ends with the team.
    pub fn bridge(&self, team: &Arc<Team>) -> Result<Bridge, String> {
        self.open(team, SERVER.to_owned(), None)
    }

    /// The same for a server of the user.
    pub fn bridge_to(&self, team: &Arc<Team>, name: String, relay: Relay) -> Result<Bridge, String> {
        self.open(team, name, Some(Arc::new(relay)))
    }

    fn open(&self, team: &Arc<Team>, name: String, relay: Option<Arc<Relay>>) -> Result<Bridge, String> {
        let program = env::current_exe().map_err(|error| error.to_string())?;
        let mut bytes = [0; TOKEN_BYTES];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let port = self.port()?;
        let number = self.last_number.fetch_add(1, Ordering::Relaxed);
        let mut doors = self.doors.lock().map_err(|error| error.to_string())?;
        doors.retain(|_, (team, _)| team.strong_count() > 0);
        doors.insert(token.clone(), (Arc::downgrade(team), relay));
        Ok(Bridge { name, number, program: program.to_string_lossy().into_owned(), port, token })
    }

    /// Starts to listen the first time. Only this computer can connect.
    fn port(&self) -> Result<u16, String> {
        let mut port = self.port.lock().map_err(|error| error.to_string())?;
        if let Some(port) = *port {
            return Ok(port);
        }
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| error.to_string())?;
        let chosen = listener.local_addr().map_err(|error| error.to_string())?.port();
        let doors = self.doors.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let doors = doors.clone();
                thread::spawn(move || serve(stream, &doors));
            }
        });
        *port = Some(chosen);
        Ok(chosen)
    }
}

/// Ends without a word when the token is wrong.
fn serve(stream: TcpStream, doors: &Doors) {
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
    let door = doors.lock().ok().and_then(|doors| doors.get(token.trim_end()).cloned());
    // The team of a closed chat is gone, and its tools say so. A server of the user must not even start.
    let Some((team, relay)) = door.filter(|(team, relay)| relay.is_none() || team.strong_count() > 0) else { return };
    let Ok(connection) = writer.try_clone() else { return };
    let writer = Arc::new(Mutex::new(writer));
    let send = move |message: Value| {
        // Fails only when the agent is gone, and then nobody waits for it.
        if let Ok(mut writer) = writer.lock() {
            let _ = writer.write_all(format!("{message}\n").as_bytes());
        }
    };
    let messages = reader.lines().map_while(Result::ok).filter_map(|line| serde_json::from_str::<Value>(&line).ok());
    if let Some(relay) = relay {
        // Fails only when the connection has already ended.
        relay.serve(messages, send, move || drop(connection.shutdown(Shutdown::Both)));
        return;
    }
    for message in messages {
        let Some(Incoming::Request { id, method, params }) = rpc::read(&message) else { continue };
        match method {
            "initialize" => send(rpc::reply(id, hello(params, has_others(&team)))),
            "ping" => send(rpc::reply(id, json!({}))),
            "tools/list" => send(rpc::reply(id, json!({ "tools": tools(has_others(&team)) }))),
            "tools/call" => {
                // Takes as long as the work, and other calls go on meanwhile.
                let (id, params, team, send) = (id.clone(), params.clone(), team.clone(), send.clone());
                thread::spawn(move || {
                    let result = team.upgrade().ok_or_else(|| "This chat was closed.".to_owned());
                    let result = result.and_then(|team| call(&team, text(&params, "/name"), &params["arguments"]));
                    let (reply, failed) = result.map_or_else(|message| (AppReply::text(message), true), |reply| (reply, false));
                    let mut content = vec![json!({ "type": "text", "text": reply.text })];
                    content.extend(reply.pictures.into_iter().map(|picture| {
                        json!({ "type": "image", "data": picture.data, "mimeType": picture.media_type })
                    }));
                    send(rpc::reply(&id, json!({ "content": content, "isError": failed })));
                });
            }
            _ => send(rpc::refuse(id, method)),
        }
    }
}

/// Without them, the tools for other agents would only take room.
fn has_others(team: &Weak<Team>) -> bool {
    team.upgrade().is_some_and(|team| !team.members().is_empty())
}

fn hello(params: &Value, has_others: bool) -> Value {
    let version = Some(text(params, "/protocolVersion")).filter(|version| !version.is_empty()).unwrap_or(VERSION);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": SERVER, "title": "KrakenCode", "version": env!("CARGO_PKG_VERSION") },
        "instructions": if has_others { format!("{APP}\n\n{}", about_others()) } else { APP.to_owned() },
    })
}

const APP: &str = "Uses KrakenCode, the app that you work in: its drawings, the sidebar beside this chat, its terminals and its iOS simulators. \
    Use it to draw a diagram, to show something to the user, to open and control an iOS simulator that the user watches, \
    to run a server or another long command where the user sees it, and to prepare a command that only the user can run.";

fn about_others() -> String {
    format!(
        "Runs other coding agents of the user, such as Codex or Claude, as your subagents. Use {run} when the user asks \
         for another agent or for a model that is not yours. For all other subagents, use your own. \
         Call {list} first to see the agents and their models.\n\n\
         Keep one agent for each area of work. Follow-ups, review comments, fixes and failures go to the same one, with \
         {message}, or with “continue” in {run} for several at once: it still knows what it read and did, and uses no \
         memory while it is idle. Start a new one only for work that needs nothing of what an earlier one read, or that \
         has to run at the same time. {list} with “own” lists yours.\n\n\
         You manage them yourself. {message} also reaches one that works or was stopped. Long work is normal. \
         The user can write to them and stop them too, and a result tells you what the user wrote.",
        run = team::RUN,
        list = team::LIST,
        message = team::MESSAGE,
    )
}

fn tools(has_others: bool) -> Vec<Value> {
    let mut tools = app_tools::list();
    tools.extend(app_tasks::list());
    if has_others {
        tools.extend(team_tools());
    }
    tools
}

fn team_tools() -> [Value; 5] {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let ids = |description: &str| json!({ "type": "array", "items": { "type": "string" }, "description": description });
    let task = json!({
        "type": "object",
        "properties": {
            "agent": text("The id of the agent. Leave it out with “continue”."),
            "continue": text("The id of an earlier agent, for more work on its area. It still knows what it read and did."),
            "title": text("What it does, in 2 to 6 words. The user sees it."),
            "task": text("Everything it must know. It does not see this chat. One that continues only needs what is new."),
            "model": text("The id of a model of this agent. Leave it out for its default, or for that of before."),
            "effort": text("How much the model thinks, one of its efforts. Leave it out for its default."),
        },
        "required": ["title", "task"],
        "additionalProperties": false,
    });
    [
        json!({
            "name": team::LIST,
            "description": "Lists the other coding agents of the user, with the ids of their models. With “own”, it lists your subagents of this chat instead, with their ids and whether they work or can go on. Look there when you no longer know them.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "search": text("Only the models with these letters in their name."),
                    "own": { "type": "boolean" },
                },
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": team::RUN,
            "description": format!(
                "Gives tasks to other coding agents and returns their results. The tasks of one call run at the same time, \
                 in the project folder, so two of them must not edit the same files. When a result says that an agent \
                 still works, call {} for its result, because nothing else tells you when it is done. Agents go on after the end \
                 of your reply, also when the user stops it, and you can still wait for them in a later one. \
                 With “background”, it returns their ids at once, so that you can do other work or write to them meanwhile. \
                 More work on the area of an earlier agent goes to that one, with “continue” or {}.",
                team::WAIT,
                team::MESSAGE
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tasks": { "type": "array", "items": task, "minItems": 1, "maxItems": team::MOST_AT_WORK },
                    "background": { "type": "boolean" },
                },
                "required": ["tasks"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": team::WAIT,
            "description": "Waits for agents that still work, and returns their results. For one that is not done yet, it tells what it does. Long work is normal.",
            "inputSchema": {
                "type": "object",
                "properties": { "ids": ids("Leave it out for all whose result you do not have yet.") },
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": team::MESSAGE,
            "description": "Writes to one of these agents: more work, a fix, review comments or an answer. One that works reads it \
                on the way. One that is done, failed or was stopped goes on with it, and still knows its work.",
            "inputSchema": {
                "type": "object",
                "properties": { "id": text("The id of the agent."), "message": text("Only what is new.") },
                "required": ["id", "message"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": team::STOP,
            "description": "Stops agents that work. Only when the user wants it, or one goes the wrong way in a manner that a \
                message cannot fix. Never because it is slow. What they did stays, and they can go on later.",
            "inputSchema": {
                "type": "object",
                "properties": { "ids": ids("Those to stop."), "reason": text("Why, in a few words. The user sees it.") },
                "required": ["ids", "reason"],
                "additionalProperties": false,
            },
        }),
    ]
}

fn call(team: &Arc<Team>, tool: &str, arguments: &Value) -> Result<AppReply, String> {
    let ids = || list(arguments, "/ids").iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>();
    let answer = match tool {
        team::LIST if arguments["own"] == true => Ok(team.own()),
        team::LIST => Ok(agents(team, text(arguments, "/search"))),
        team::RUN => {
            let tasks: Vec<Task> =
                serde_json::from_value(arguments["tasks"].clone()).map_err(|error| format!("The tasks are not right: {error}"))?;
            // Before they start, so that it names none of them.
            let idle = team.idle_beside(&tasks);
            let ids = team.run(tasks)?;
            let answer = if arguments["background"] == true {
                let ids = ids.join(", ");
                format!("They work now. Their ids, in the order of the tasks: {ids}. Call {} for their results.", team::WAIT)
            } else {
                report(&team.wait(&ids)?)
            };
            // First, so that each result still ends with the way to go on.
            Ok(idle.map_or_else(|| answer.clone(), |idle| format!("{idle}\n\n{answer}")))
        }
        team::WAIT => Ok(report(&team.wait(&ids())?)),
        team::MESSAGE => team.message(text(arguments, "/id"), text(arguments, "/message")),
        team::STOP => team.stop_own(&ids(), text(arguments, "/reason")),
        tool if app_tools::ALL.contains(&tool) => return app_tools::call(team, tool, arguments),
        tool if app_tasks::ALL.contains(&tool) => app_tasks::call(team, tool, arguments),
        _ => Err(format!("There is no tool “{tool}”.")),
    };
    answer.map(AppReply::from)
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
    if findings.is_empty() {
        return "No agent works, and you had all results.".to_owned();
    }
    let texts = findings.iter().map(|Finding { id, title, outcome, user_words, progress, can_go_on }| {
        let go_on = if *can_go_on { team::how_to_go_on(id) } else { "It has no session, so it cannot go on.".to_owned() };
        let result = match outcome {
            Outcome::Working => format!(
                "{progress}\nWrite to it with {} and id “{id}”, or call {} again for its result.",
                team::MESSAGE,
                team::WAIT
            ),
            Outcome::Done(answer) if answer.trim().is_empty() => format!("Done, without a message.\n{go_on}"),
            Outcome::Done(answer) => format!("{}\n\n{go_on}", answer.trim()),
            Outcome::Failed(message) if *can_go_on => format!("Failed: {message}\n{} {go_on}", why(message)),
            Outcome::Failed(message) => format!("Failed: {message}\n{go_on}"),
        };
        let words: String = user_words.iter().map(|word| format!("The user wrote to it: {word}\n\n")).collect();
        format!("# {title} (id: {id})\n{words}{result}")
    });
    texts.collect::<Vec<_>>().join("\n\n")
}

/// What a failure means for the work of one that can go on. The agents say it only in words.
fn why(message: &str) -> &'static str {
    // A reason can say anything, also the words below.
    if message == team::USER_STOPPED || message.starts_with(team::AGENT_STOPPED) {
        return "Its work is kept, for when the user wants more.";
    }
    let message = message.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| message.contains(word));
    if has(&["limit", "quota", "exhausted"]) && !has(&["context"]) {
        "A usage limit ended it, not the task. Its work is kept: go on with it first, when the limit is over."
    } else if has(&["connect", "network", "timed out", "timeout", "socket", "overloaded", "unreachable"]) {
        "The connection failed, not the task. Its work is kept: go on with it first."
    } else {
        "Its work is kept: go on with it first, not with a new one."
    }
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
        assert_eq!(names, [&app_tools::ALL[..], &app_tasks::ALL[..], &team::ALL[..]].concat());
        let alone = Team::new(env::temp_dir(), false, Vec::new(), Duration::from_secs(1), Box::new(drop));
        let bridge_alone = server.bridge(&alone).unwrap();
        let answer = ask(bridge_alone.port, &bridge_alone.token, &question).unwrap();
        assert_eq!(list(&answer, "/result/tools").len(), app_tools::ALL.len() + app_tasks::ALL.len(), "nobody else can work for it");
        assert_eq!(ask(bridge.port, "wrong", &question), None);
        assert_eq!(ask(bridge.port, "", &question), None);
        drop(team);
        let closed = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": team::LIST } });
        let answer = ask(bridge.port, &bridge.token, &closed).unwrap();
        assert_eq!(answer["result"]["isError"], true);
    }

    #[test]
    fn the_tokens_of_a_session_are_for_one_server_each_and_not_in_arguments() {
        let (server, team) = (ToolServer::default(), team(Box::new(drop)));
        let home = env::temp_dir().join("kraken-no-servers");
        let relay = Relay { home: home.clone(), id: "a".into(), root: home, seen: Default::default(), running: Default::default(), browser: None };
        let bridges = [server.bridge(&team).unwrap(), server.bridge_to(&team, "files".into(), relay).unwrap()];
        assert_ne!(bridges[0].token, bridges[1].token);
        for driver in built_in() {
            let mut command = driver.command(&env::temp_dir()).unwrap_or_else(|_| std::process::Command::new("none"));
            let mut protocol = (driver.protocol)(&driver, &env::temp_dir());
            bridges.iter().for_each(|bridge| protocol.connect(bridge, &mut command));
            let arguments = format!("{:?}", command.get_args().collect::<Vec<_>>());
            assert!(bridges.iter().all(|bridge| !arguments.contains(&bridge.token)), "{arguments}");
            // Only the tools of the app need no question.
            assert!(!arguments.contains("--allowedTools=mcp__files"), "{arguments}");
        }
        // This one leads to a server that is not in the list, so not to the tools of the app.
        let question = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        assert_eq!(ask(bridges[1].port, &bridges[1].token, &question), None);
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

    #[test]
    fn every_result_says_how_to_go_on() {
        let finding = |outcome, can_go_on| Finding {
            id: "team-1".into(),
            title: "Look".into(),
            outcome,
            user_words: Vec::new(),
            progress: "Still works, for 1 min.".into(),
            can_go_on,
        };
        let way = team::how_to_go_on("team-1");
        assert!(way.contains("message_agent with id “team-1”") && way.contains("“continue” in run_agents"));
        let of = |outcome, can_go_on| report(&[finding(outcome, can_go_on)]);
        assert!(of(Outcome::Done("Found it.".into()), true).ends_with(&format!("Found it.\n\n{way}")));
        assert!(of(Outcome::Done(String::new()), true).ends_with(&way));
        let working = of(Outcome::Working, false);
        assert!(working.contains("Still works, for 1 min.\nWrite to it with message_agent and id “team-1”"), "{working}");
        for (message, said) in [
            ("You've hit your usage limit.", "A usage limit"),
            ("stream disconnected: connection reset", "The connection failed"),
            ("The context limit was exceeded.", "Its work is kept: go on"),
            (team::USER_STOPPED, "when the user wants more"),
            ("The agent of the chat stopped it: it ignores the time limit", "when the user wants more"),
        ] {
            let failed = of(Outcome::Failed(message.into()), true);
            assert!(failed.contains(said) && failed.ends_with(&way), "{failed}");
        }
        assert!(of(Outcome::Failed("Not installed.".into()), false).ends_with("cannot go on."));
    }

    #[test]
    fn a_new_agent_beside_an_idle_one_is_told_of_it_and_a_stop_needs_a_reason() {
        let team = team(Box::new(drop));
        team.remember(vec![serde_json::from_value(json!({ "id": "team-1", "agent": "codex", "session": "S", "title": "Look" })).unwrap()]);
        team.begin_reply(&Prompt::default());
        let run = json!({ "tasks": [{ "agent": "codex", "title": "Else", "task": "Look around" }], "background": true });
        let answer = call(&team, team::RUN, &run).unwrap().text;
        assert!(answer.starts_with("Idle agents of this kind that still know their work: Look (id: team-1).\n\n"), "{answer}");
        // As an agent of a running chat would call it.
        assert!(call(&team, team::STOP, &json!({ "ids": ["team-1"] })).unwrap_err().contains("reason"));
        let tools = team_tools();
        let stop = tools.iter().find(|tool| tool["name"] == team::STOP).unwrap();
        assert_eq!(stop["inputSchema"]["required"], json!(["ids", "reason"]));
        let names: Vec<_> = tools.iter().map(|tool| text(tool, "/name")).collect();
        assert_eq!(names, ["list_agents", "run_agents", "wait_for_agents", "message_agent", "stop_agents"]);
        let words = format!("{}{}", about_others(), json!(tools));
        assert!(!words.contains("clear_agents") && !words.contains("new topic"), "{words}");
    }

    fn team(report: super::super::session::Report) -> Arc<Team> {
        let codex = built_in().into_iter().filter(|driver| driver.id == "codex").collect();
        Team::new(env::temp_dir(), false, codex, Duration::from_secs(1), report)
    }
}
