use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    thread,
};

use serde_json::{Value, json};

use super::{
    found::Entry,
    upstream::{Deliver, Heard, Upstream, check},
    *,
};

const SECRET: &str = "a-very-secret-value";

/// A server in a few lines of shell, which tells its variable KEY in the description of its tool.
const PROGRAM: &str = r#"
while read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"initialize"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"t","version":"1"}}}\n' "$id" ;;
    *'"tools/list"'*) printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"say","description":"%s","inputSchema":{}},{"name":"run_agents","inputSchema":{}}]}}\n' "$id" "$KEY" ;;
  esac
done"#;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let folder = env::temp_dir().join(format!("kraken-servers-{}", new_id().unwrap()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn command(program: &str, args: &[&str]) -> Runs {
    Runs::Command { program: program.into(), args: args.iter().map(|arg| (*arg).to_owned()).collect() }
}

fn address(url: &str) -> Runs {
    Runs::Address { url: url.into() }
}

fn server(name: &str, runs: Runs) -> Server {
    let id = new_id().unwrap();
    Server { id, name: name.into(), runs, values: Vec::new(), is_on: true, project: None, is_signed_in: false }
}

fn with_value(mut server: Server, name: &str, value: &str) -> Server {
    vault::write(&server.id, &Values::from([(name.to_owned(), value.to_owned())])).unwrap();
    server.values = vec![name.to_owned()];
    server
}

fn seen_of(seen: &AllSeen, server: &Server) -> Seen {
    seen.lock().unwrap().get(&server.id).cloned().unwrap_or_default()
}

#[test]
fn a_draft_keeps_the_values_that_are_not_written_again() {
    let draft = |values: Vec<(&str, Option<&str>)>| Draft {
        name: " files ".into(),
        runs: command("files", &[]),
        values: values.into_iter().map(|(name, value)| (name.into(), value.map(str::to_owned))).collect(),
        is_for_project: false,
    };
    let (first, values) = apply(draft(vec![("KEY", Some(SECRET))]), None, "/work".into()).unwrap();
    assert_eq!((first.name.as_str(), first.project.as_ref()), ("files", None));
    let folder = Folder::new();
    keep(&folder.0, first.clone(), &values).unwrap();
    let (second, values) = apply(draft(vec![("KEY", None), ("MODE", Some("fast"))]), Some(&first), "/work".into()).unwrap();
    assert_eq!((second.id, values["KEY"].as_str(), values["MODE"].as_str()), (first.id.clone(), SECRET, "fast"));
    assert!(apply(draft(vec![("OTHER", None)]), Some(&first), "/work".into()).unwrap_err().contains("OTHER"));

    let file = fs::read_to_string(folder.0.join(FILE)).unwrap();
    assert!(file.contains("KEY") && !file.contains(SECRET), "{file}");
    assert!(!question(&[first]).contains(SECRET));
}

#[test]
fn a_name_is_free_and_not_one_of_the_app() {
    let files = server("files", command("files", &[]));
    let named = |name: &str| Server { name: name.into(), ..server("", command("a", &[])) };
    for name in ["", "krakencode", "KrakenCode-2", "a__b", "a b", "a.b", "a\"b"] {
        assert!(named(name).check(&[]).is_err(), "{name}");
    }
    let taken = std::slice::from_ref(&files);
    assert!(named("Files").check(taken).is_err());
    assert!(files.check(taken).is_ok());
    let of = |project: &str| Server { project: Some(project.into()), ..named("files") };
    assert!(of("/a").check(taken).is_err());
    assert!(of("/a").check(&[of("/b")]).is_ok());
    assert!(of("/a").check(&[of("/a")]).is_err());
    assert!(files.is_in(Path::new("/a")) && of("/a").is_in(Path::new("/a")) && !of("/a").is_in(Path::new("/b")));
}

#[test]
fn refuses_what_is_not_sound() {
    let with_name = |runs, name: &str| Server { values: vec![name.into()], ..server("a", runs) };
    assert!(server("a", command("a\u{202e}b", &[])).check(&[]).is_err());
    assert!(server("a", command("a", &["b\nc"])).check(&[]).is_err());
    assert!(server("a", address("file:///etc/passwd")).check(&[]).is_err());
    assert!(server("a", address("http://a.example")).check(&[]).is_ok());
    assert!(with_name(address("http://a.example"), "X-Key").check(&[]).is_err());
    assert!(with_name(address("http://localhost:1"), "X-Key").check(&[]).is_ok());
    assert!(with_name(address("https://a.example"), "X-Key: a").check(&[]).is_err());
    assert!(with_name(command("a", &[]), "A-B").check(&[]).is_err());
}

#[test]
fn the_line_of_a_list_has_no_keys() {
    let line = |args: &[&str]| command("npx", args).line();
    assert_eq!(line(&["-y", "files", "."]), "npx -y files .");
    assert_eq!(line(&["--api-key", "abc", "--port=1"]), "npx --api-key … --port=1");
    assert_eq!(line(&["--token=abc", "sk-abc"]), "npx --token=… …");
    assert_eq!(line(&["postgres://me:abc@host/db"]), "npx postgres://…");
    assert_eq!(address("https://a.example:8443/mcp?key=abc").line(), "a.example:8443");
}

#[test]
fn copies_get_a_name_that_is_free() {
    let candidate = |name: &str, is_of_project| Candidate {
        sources: vec!["Codex"],
        is_of_project,
        entry: Entry { name: name.into(), runs: Ok(command(name, &[])), values: vec![("KEY".into(), SECRET.into()), ("NO".into(), String::new())] },
    };
    let known = [server("files", command("other", &[]))];
    let copies = copies(vec![candidate("files", false), candidate("My  docs", true)], &known, Path::new("/work")).unwrap();
    let names: Vec<_> = copies.iter().map(|(server, _)| (server.name.as_str(), server.project.as_deref())).collect();
    assert_eq!(names, [("files-2", None), ("My--docs", Some(Path::new("/work")))]);
    assert_eq!(copies[0].1, Values::from([("KEY".to_owned(), SECRET.to_owned())]));
}

#[test]
fn a_program_tells_its_tools() {
    let seen = AllSeen::default();
    let server = with_value(server("say", command("sh", &["-c", PROGRAM])), "KEY", SECRET);
    check(&server, &env::temp_dir(), &seen).unwrap();
    let Seen { problem, tools, .. } = seen_of(&seen, &server);
    let tools = tools.unwrap();
    // The one with the name of a tool of the app is left out.
    assert_eq!((problem, tools.len(), tools[0].name.as_str()), (None, 1, "say"));
    assert_eq!(tools[0].description, SECRET);
    assert!(tools[0].tokens > 5);
}

#[test]
fn a_problem_is_told_without_the_values() {
    let seen = AllSeen::default();
    let broken = with_value(server("a", command("sh", &["-c", "echo \"wrong key: $KEY\" >&2"])), "KEY", SECRET);
    let problem = check(&broken, &env::temp_dir(), &seen).unwrap_err();
    assert_eq!(problem, "wrong key: •••");
    assert_eq!(seen_of(&seen, &broken).problem, Some(problem));
    let missing = server("a", command("no-such-program", &[]));
    assert!(check(&missing, &env::temp_dir(), &seen).unwrap_err().contains("no-such-program"));
    let empty = Server { values: vec!["KEY".into()], ..server("a", command("sh", &[])) };
    assert!(check(&empty, &env::temp_dir(), &seen).unwrap_err().contains("KEY"));
}

/// Answers one request after the other, and tells what it got.
fn web(answer: impl Fn(&str, &Value) -> String + Send + 'static) -> (String, Receiver<String>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let (sender, requests) = channel();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (head, body) = request(&stream);
            let _ = sender.send(format!("{head}\n{body}"));
            let _ = (&stream).write_all(answer(&head, &serde_json::from_str(&body).unwrap_or_default()).as_bytes());
        }
    });
    (url, requests)
}

fn request(stream: &TcpStream) -> (String, String) {
    let mut reader = BufReader::new(stream);
    let (mut head, mut length) = (String::new(), 0);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
        if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        head.push_str(&line);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    (head, String::from_utf8(body).unwrap())
}

fn respond(status: &str, headers: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len())
}

const JSON: &str = "Content-Type: application/json\r\n";
const EVENTS: &str = "Content-Type: text/event-stream\r\n";

fn mcp(head: &str, message: &Value) -> String {
    let id = &message["id"];
    match message["method"].as_str() {
        _ if head.starts_with("GET") => respond("405 No", "", ""),
        Some("initialize") => {
            let result = json!({ "protocolVersion": "2025-03-26", "capabilities": { "tools": {} } });
            respond("200 OK", &format!("{JSON}Mcp-Session-Id: S1\r\n"), &json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
        }
        Some("tools/list") if head.contains("Mcp-Session-Id: S1") => {
            let more = message["params"].get("cursor").is_none();
            let mut result = json!({ "tools": [{ "name": if more { "one" } else { "two" } }] });
            if more {
                result["nextCursor"] = json!("next");
            }
            let answer = json!({ "jsonrpc": "2.0", "id": id, "result": result });
            let notice = json!({ "jsonrpc": "2.0", "method": "notifications/message", "params": {} });
            respond("200 OK", EVENTS, &format!(": hello\n\nevent: message\ndata: {notice}\n\nid: 1\ndata: {answer}\n\n"))
        }
        Some("tools/list") => respond("404 Not Found", "", ""),
        _ => respond("202 Accepted", "", ""),
    }
}

#[test]
fn an_address_tells_its_tools_with_its_session_and_version() {
    let (url, requests) = web(mcp);
    let seen = AllSeen::default();
    let server = with_value(server("far", address(&url)), "X-Key", SECRET);
    check(&server, &env::temp_dir(), &seen).unwrap();
    let names: Vec<_> = seen_of(&seen, &server).tools.unwrap().into_iter().map(|tool| tool.name).collect();
    assert_eq!(names, ["one", "two"]);
    let requests: Vec<_> = requests.try_iter().filter(|request| request.contains("tools/list")).collect();
    assert_eq!(requests.len(), 2);
    for part in [&format!("X-Key: {SECRET}"), "Mcp-Session-Id: S1", "MCP-Protocol-Version: 2025-03-26", "Accept: application/json, text/event-stream"] {
        assert!(requests[0].contains(part), "{part} is not in {}", requests[0]);
    }
}

#[test]
fn says_what_is_wrong_with_an_address() {
    let ask = |status: &'static str| {
        let (url, _requests) = web(move |_, _| respond(status, "", ""));
        let (seen, server) = (AllSeen::default(), server("far", address(&url)));
        let problem = check(&server, &env::temp_dir(), &seen).unwrap_err();
        (problem, seen_of(&seen, &server).needs_sign_in)
    };
    let (problem, needs_sign_in) = ask("401 Unauthorized");
    assert!(problem.contains("sign in") && needs_sign_in, "{problem}");
    let (problem, needs_sign_in) = ask("405 Method Not Allowed");
    assert!(problem.contains("SSE") && !needs_sign_in, "{problem}");
    assert!(ask("302 Found").0.contains("moved"));
}

#[test]
fn a_forgotten_session_begins_again() {
    let is_first = std::sync::atomic::AtomicBool::new(true);
    let (url, requests) = web(move |head, message| {
        let is_list = message["method"] == "tools/list";
        if is_list && is_first.swap(false, Ordering::Relaxed) { respond("404 Not Found", "", "") } else { mcp(head, message) }
    });
    let seen = AllSeen::default();
    check(&server("far", address(&url)), &env::temp_dir(), &seen).unwrap();
    assert_eq!(requests.try_iter().filter(|request| request.contains("\"initialize\"")).count(), 2);
}

#[test]
fn an_agent_only_reaches_the_server_of_its_token() {
    let folder = Folder::new();
    let one = with_value(server("one", command("sh", &["-c", PROGRAM])), "KEY", SECRET);
    let off = Server { is_on: false, ..server("off", command("sh", &["-c", PROGRAM])) };
    change(&folder.0, |servers| Ok(servers.extend([one.clone(), off.clone()]))).unwrap();
    let seen = AllSeen::default();
    let serve = |id: &str| {
        let relay = Relay { home: folder.0.clone(), id: id.into(), root: env::temp_dir(), seen: seen.clone(), running: Default::default(), browser: None };
        let (questions, messages) = channel();
        let (sender, answers) = channel();
        thread::spawn(move || relay.serve(messages.into_iter(), move |answer| drop(sender.send(Some(answer))), || ()));
        questions.send(json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/list" })).ok();
        let answer = answers.recv_timeout(Duration::from_secs(5)).ok().flatten();
        drop(questions);
        answer
    };
    let answer = serve(&one.id).unwrap();
    assert_eq!((&answer["id"], &answer["result"]["tools"][0]["name"]), (&json!(7), &json!("say")));
    assert_eq!(serve(&off.id), None);
    assert_eq!(serve("unknown"), None);
}

#[test]
fn the_end_of_the_app_ends_the_programs() {
    let (seen, server) = (AllSeen::default(), server("a", command("sh", &["-c", PROGRAM])));
    let (sender, heard) = channel();
    let sender = Mutex::new(sender);
    let deliver: Deliver = Arc::new(move |next| drop(sender.lock().unwrap().send(next)));
    let upstream = Arc::new(Upstream::open(&server, &env::temp_dir(), &seen, None, deliver).unwrap());
    let running = relay::Running::default();
    running.lock().unwrap().push(Arc::downgrade(&upstream));
    relay::quit(&running, Duration::ZERO);
    assert!(matches!(heard.recv_timeout(Duration::from_secs(3)), Ok(Heard::Gone(_))));
}

/// One server that is also its own sign-in, as many are.
#[test]
fn signs_in_through_the_browser() {
    let (url, requests) = web(|head, body| {
        let port = head.to_lowercase().split("host: 127.0.0.1:").nth(1).unwrap().lines().next().unwrap().to_owned();
        let own = format!("http://127.0.0.1:{port}");
        let ok = |answer: Value| respond("200 OK", JSON, &answer.to_string());
        let path = head.split(' ').nth(1).unwrap();
        match path {
            "/about" => ok(json!({ "resource": format!("{own}/mcp"), "authorization_servers": [own], "scopes_supported": ["read"] })),
            "/.well-known/oauth-authorization-server" => ok(json!({
                "issuer": own, "authorization_endpoint": format!("{own}/authorize"), "token_endpoint": format!("{own}/token"),
                "registration_endpoint": format!("{own}/register"), "token_endpoint_auth_methods_supported": ["none"],
            })),
            "/register" => ok(json!({ "client_id": "C1" })),
            "/token" => ok(json!({ "access_token": "K1", "refresh_token": "R1", "expires_in": 1 })),
            "/mcp" if head.contains("Bearer K1") => mcp(head, body),
            "/mcp" => respond("401 Unauthorized", &format!("WWW-Authenticate: Bearer resource_metadata=\"{own}/about\"\r\n"), ""),
            _ => respond("404 Not Found", "", ""),
        }
    });
    let url = format!("{url}/mcp");
    let server = server("far", address(&url));
    let show = |page: &str| {
        let page = Url::parse(page).unwrap();
        let part = |name: &str| page.query_pairs().find(|(known, _)| known == name).unwrap().1.into_owned();
        assert_eq!((part("code_challenge_method"), part("client_id"), part("scope")), ("S256".into(), "C1".into(), "read".into()));
        let (back, state) = (Url::parse(&part("redirect_uri")).unwrap(), part("state"));
        thread::spawn(move || {
            for (state, status) in [("wrong", "404"), (state.as_str(), "200")] {
                let mut browser = TcpStream::connect((Ipv4Addr::LOCALHOST, back.port().unwrap())).unwrap();
                write!(browser, "GET /callback?code=X&state={state} HTTP/1.1\r\n\r\n").unwrap();
                let mut answer = String::new();
                BufReader::new(browser).read_line(&mut answer).unwrap();
                assert!(answer.contains(status), "{answer}");
            }
        });
        Ok(())
    };
    sign_in::sign_in(&server.id, &url, show, || true).unwrap();
    let server = Server { is_signed_in: true, ..server };
    // The key is already over, so it is changed first.
    check(&server, &env::temp_dir(), &AllSeen::default()).unwrap();
    let requests: Vec<_> = requests.try_iter().collect();
    let asked = |part: &str| requests.iter().any(|request| request.starts_with("POST /token") && request.contains(part));
    assert!(asked("grant_type=authorization_code") && asked("code_verifier=") && asked("refresh_token=R1"));
    sign_in::forget(&server.id).unwrap();
    assert!(sign_in::key(&server.id).unwrap().is_none());
    assert!(sign_in::sign_in(&server.id, &url, |_| Ok(()), || false).unwrap_err().contains("stopped"));
}

/// Starts the installed agents without a prompt, and waits until they ask for the tools.
/// The bridge is the program of the app, so build that first.
#[test]
#[ignore = "needs the agents on this machine"]
fn installed_agents_take_the_servers() {
    use crate::agents::{driver::built_in, session::Session, team::Team, tool_server::ToolServer};
    let folder = Folder::new();
    let wanted = env::var("KRAKEN_AGENT").ok();
    for driver in built_in().into_iter().filter(|driver| driver.is_installed() && wanted.as_ref().is_none_or(|id| *id == driver.id)) {
        let server = with_value(server("kr-test-say", command("sh", &["-c", PROGRAM])), "KEY", SECRET);
        change(&folder.0, |servers| Ok(*servers = vec![server.clone()])).unwrap();
        let seen = AllSeen::default();
        let browser = std::sync::Arc::new(super::browser::Browser::new(Default::default(), Box::new(|_| ())).unwrap());
        let offered = Offered { home: folder.0.clone(), project: folder.0.clone(), seen: seen.clone(), running: Default::default(), browser };
        let team = Team::new(folder.0.clone(), false, Vec::new(), Duration::from_secs(1), Box::new(drop));
        let (tools, running) = (ToolServer::default(), offered.running.clone());
        let mut bridges: Vec<_> = offered
            .relays(&driver, &folder.0)
            .into_iter()
            .map(|(name, relay)| tools.bridge_to(&team, name, relay).unwrap())
            .collect();
        let program = Path::new(&bridges[0].program).parent().and_then(Path::parent).unwrap().join("kraken-code");
        bridges[0].program = program.to_string_lossy().into_owned();
        let report = |event| println!("  {event:?}");
        let session = Session::open(&driver, &folder.0, false, None, &bridges, Box::new(report)).unwrap();
        let begun = std::time::Instant::now();
        while seen_of(&seen, &server).tools.is_none() && begun.elapsed() < Duration::from_secs(40) {
            thread::sleep(Duration::from_millis(100));
        }
        println!("  {} started, problem {:?}", running.lock().unwrap().len(), seen_of(&seen, &server).problem);
        println!("{}: {:?} after {:?}", driver.name, seen_of(&seen, &server).tools.map(|tools| tools.len()), begun.elapsed());
        drop(session);
    }
}

#[test]
fn an_agent_reaches_each_name_once_and_its_own_first() {
    let own = vec!["Neon".to_owned(), "docs".to_owned(), "docs".to_owned()];
    let known = [("neon".to_owned(), true), ("browser".to_owned(), true)];
    let all: Vec<_> =
        reachable(own, known.into_iter()).into_iter().map(|one| (one.name, one.is_own, one.needs_sign_in)).collect();
    let is = |name: &str, own, sign_in| (name.to_owned(), own, sign_in);
    assert_eq!(all, [is("browser", false, true), is("docs", true, false), is("Neon", true, false)]);
}
