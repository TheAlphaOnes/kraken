//! The commands that KrakenCode runs itself for the agent of a chat, such as a server. The tools of the app never
//! ask by themselves, so running one asks the user here, as the mode of the chat says.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    app_tools, environment,
    protocol::{Approval, Choice, Event, Preview, ToolKind, text},
    tasks::{Tasks, app::{Look, MOST_AT_ONCE}},
    team::Team,
};

pub const RUN: &str = "app_run_task";
pub const READ: &str = "app_read_task";
pub const STOP: &str = "app_stop_task";
pub const ALL: [&str; 3] = [RUN, READ, STOP];

/// Tells these questions from those of the agents.
const PREFIX: &str = "run-";
const ALWAYS: &str = "Allow this exact command in this chat";
const PREVIEW: &str = "KrakenCode runs this in your shell, outside any sandbox of the agent.";
const FIRST_LOOK: Duration = Duration::from_secs(2);
/// Below the time that every agent waits for a tool.
const LONGEST_WAIT: Duration = Duration::from_secs(30);
const STOP_TIME: Duration = Duration::from_secs(5);
/// Left of the time of the agent, to start the command and to answer.
const MARGIN: Duration = Duration::from_secs(5);

/// What the chat keeps to decide whether a command may run.
#[derive(Default)]
pub struct Gate {
    /// The questions that wait for the user, each with its command.
    questions: HashMap<String, (Sender<Choice>, String)>,
    /// Until the agent of the chat closes.
    always: HashSet<String>,
    asked: u32,
    /// The agent has ended, or the chat.
    pub is_closed: bool,
}

impl Gate {
    /// Ends every wait without an answer. Returns the questions that are over.
    pub fn end_questions(&mut self) -> impl Iterator<Item = String> {
        self.questions.drain().map(|(id, _)| id)
    }
}

pub fn list() -> Vec<Value> {
    let text = |description: &str| json!({ "type": "string", "description": description });
    vec![
        json!({
            "name": RUN,
            "description": format!(
                "Runs a command in the folder of this chat, in a terminal that the user sees. Use it for what goes on for long \
                 or stays, such as a server, a watcher or a long build. Returns the id of the task and what it printed at first. \
                 The user may be asked first. Nothing can be typed into it, and what it starts ends with it, so do not add “&”. \
                 At most {MOST_AT_ONCE} run at once."
            ),
            "inputSchema": {
                "type": "object",
                "properties": { "command": text("One line."), "title": text("What it is, in a few words. The user sees it.") },
                "required": ["command"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": READ,
            "description": format!("Reads the last lines of a task that {RUN} started, and tells whether it runs, how it ended and its port."),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task": text("The id of the task."),
                    "wait": {
                        "type": "number",
                        "description": format!("Seconds to wait for its end first, at most {}.", LONGEST_WAIT.as_secs()),
                    },
                },
                "required": ["task"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": STOP,
            "description": format!("Stops a task that {RUN} started, with everything that it started."),
            "inputSchema": {
                "type": "object",
                "properties": { "task": text("The id of the task.") },
                "required": ["task"],
                "additionalProperties": false,
            },
        }),
    ]
}

pub fn call(team: &Arc<Team>, tool: &str, arguments: &Value) -> Result<String, String> {
    if tool == RUN {
        let command = text(arguments, "/command");
        check(command)?;
        let ends = team.permit(command)?;
        let (tasks, id) = team.start_task(command, text(arguments, "/title"), ends)?;
        tasks.wait_end(&id, FIRST_LOOK);
        return Ok(describe(&id, &tasks.read(&id)?));
    }
    let tasks = team.tasks()?;
    let id = arguments["task"].as_u64().map_or_else(|| text(arguments, "/task").to_owned(), |id| id.to_string());
    if tool == STOP {
        // Also tells an id that is not one.
        tasks.read(&id)?;
        tasks.stop(&id, |_| Ok(false))?;
        tasks.wait_end(&id, STOP_TIME);
    } else {
        let wait = arguments["wait"].as_f64().unwrap_or_default().clamp(0.0, LONGEST_WAIT.as_secs_f64());
        tasks.wait_end(&id, Duration::from_secs_f64(wait).min(team.patience().saturating_sub(MARGIN)));
    }
    Ok(describe(&id, &tasks.read(&id)?))
}

fn describe(id: &str, look: &Look) -> String {
    let state = match &look.exit {
        _ if look.is_running => look.port.map_or_else(|| "runs".to_owned(), |port| format!("runs, on port {port}")),
        _ if look.was_stopped => "was stopped".to_owned(),
        Some(exit) => format!("ended with {exit}"),
        None => "ended".to_owned(),
    };
    let lines = if look.lines.is_empty() { "It printed nothing yet." } else { &look.lines };
    format!("Task {id} (“{}”) {state}.\n\n{lines}", look.title)
}

/// The user must see exactly what would run.
fn check(command: &str) -> Result<(), String> {
    app_tools::check_command(command)?;
    // These turn or hide the letters around them.
    let is_hidden = |c| matches!(c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    if command.chars().any(is_hidden) {
        return Err("The command has characters that cannot be seen. Write it without them.".to_owned());
    }
    // The shell would read it as an option of its own.
    if command.trim_start().starts_with('-') {
        return Err("A command cannot begin with “-”.".to_owned());
    }
    Ok(())
}

impl Team {
    /// Waits for the user when the mode of the chat asks. Returns the number of the reply that may start the command.
    fn permit(&self, command: &str) -> Result<u32, String> {
        let over = || "The reply is over. Nothing was started.".to_owned();
        let (id, answer, ends) = {
            let mut state = self.state();
            if !state.is_replying || state.gate.is_closed {
                return Err(over());
            }
            if state.is_planning {
                return Err("The chat only plans now, so nothing runs. Ask the user to change the mode.".to_owned());
            }
            if state.is_risky || state.gate.always.contains(command) {
                return Ok(state.ends);
            }
            state.gate.asked += 1;
            let id = format!("{PREFIX}{}-{}", self.name(), state.gate.asked);
            let (sender, answer) = channel();
            state.gate.questions.insert(id.clone(), (sender, command.to_owned()));
            // With the lock, so that it cannot come after the end of the reply.
            self.tell(Event::Approval(Approval {
                id: id.clone(),
                agent: None,
                kind: ToolKind::Run,
                target: command.to_owned(),
                preview: Preview::plain(PREVIEW),
                always: Some(ALWAYS.to_owned()),
                options: Vec::new(),
                questions: Vec::new(),
            }));
            (id, answer, state.ends)
        };
        let patience = self.patience();
        match answer.recv_timeout(patience.saturating_sub(MARGIN).max(patience / 2)) {
            Ok(choice) if choice.allows() => Ok(ends),
            Ok(_) => Err("The user denied this command.".to_owned()),
            Err(RecvTimeoutError::Disconnected) => Err(over()),
            Err(RecvTimeoutError::Timeout) => {
                let mut state = self.state();
                if state.gate.questions.remove(&id).is_some() {
                    self.tell(Event::ApprovalEnd { id });
                }
                Err("The user did not answer in time. Nothing was started.".to_owned())
            }
        }
    }

    fn start_task(&self, command: &str, title: &str, ends: u32) -> Result<(Arc<Tasks>, String), String> {
        let tasks = self.tasks()?;
        // Read the first time without the lock, because it asks the shell.
        environment::variables();
        // Held until it runs, so that no stop comes between the check and the start.
        let state = self.state();
        if state.ends != ends || !state.is_replying || state.gate.is_closed || state.is_planning {
            return Err("The reply is over. Nothing was started.".to_owned());
        }
        let id = tasks.run(command, title, self.root())?;
        drop(state);
        Ok((tasks, id))
    }

    /// False when the question is not about a command of the app. A late answer means nothing.
    pub(super) fn answer_task(&self, approval: &str, choice: &Choice) -> bool {
        if !approval.starts_with(PREFIX) {
            return false;
        }
        let mut state = self.state();
        if let Some((sender, command)) = state.gate.questions.remove(approval) {
            if *choice == Choice::Always {
                state.gate.always.insert(command);
            }
            // Fails when the wait has just ended.
            let _ = sender.send(choice.clone());
        }
        true
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{
        path::Path,
        sync::mpsc::Receiver,
        thread::{self, JoinHandle},
        time::Instant,
    };

    use super::{super::{protocol::Prompt, tasks::{Status, Task}}, *};

    const LONG: Duration = Duration::from_secs(60);

    struct Chat {
        team: Arc<Team>,
        tasks: Arc<Tasks>,
        events: Receiver<Event>,
    }

    impl Chat {
        fn new(patience: Duration) -> Self {
            let (sender, events) = channel();
            let listed = sender.clone();
            let tasks = Tasks::new(u32::MAX, "test".to_owned() + &unique(), None, Arc::new(move |event| drop(listed.send(event))));
            let report = Box::new(move |event| drop(sender.send(event)));
            let team = Team::new(std::env::temp_dir(), false, Vec::new(), patience, report);
            team.use_tasks(tasks.clone());
            Self { team, tasks, events }
        }

        fn reply(mode: &str) -> Self {
            let chat = Self::new(LONG);
            chat.begin(mode);
            chat
        }

        fn begin(&self, mode: &str) {
            let prompt = Prompt { mode: Some(mode.to_owned()), is_risky: mode == "risky", ..Prompt::default() };
            self.team.begin_reply(&prompt);
        }

        fn call(&self, tool: &str, arguments: Value) -> Result<String, String> {
            call(&self.team, tool, &arguments)
        }

        fn run(&self, command: &str) -> JoinHandle<Result<String, String>> {
            let (team, arguments) = (self.team.clone(), json!({ "command": command }));
            thread::spawn(move || call(&team, RUN, &arguments))
        }

        fn question(&self) -> Approval {
            loop {
                if let Event::Approval(approval) = self.events.recv_timeout(Duration::from_secs(10)).unwrap() {
                    return approval;
                }
            }
        }

        fn has_asked(&self) -> bool {
            self.events.try_iter().any(|event| matches!(event, Event::Approval(_)))
        }

        fn list(&self) -> Vec<Task> {
            let mut list = Vec::new();
            for event in self.events.try_iter() {
                if let Event::Tasks { tasks, .. } = event {
                    list = tasks;
                }
            }
            list
        }
    }

    impl Drop for Chat {
        fn drop(&mut self) {
            self.tasks.leave().end();
        }
    }

    fn unique() -> String {
        let mut bytes = [0; 8];
        getrandom::fill(&mut bytes).unwrap();
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn lives(id: &str) -> bool {
        let status = std::process::Command::new("/bin/kill").args(["-0", id]).stderr(std::process::Stdio::null()).status();
        status.unwrap().success()
    }

    fn gone(id: &str) {
        let started = Instant::now();
        while lives(id) {
            assert!(started.elapsed() < Duration::from_secs(8), "{id} still runs");
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// The number that a command wrote into a file, once it is there.
    fn written(path: &Path) -> String {
        let started = Instant::now();
        loop {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if text.ends_with('\n') {
                return text.trim().to_owned();
            }
            assert!(started.elapsed() < Duration::from_secs(10), "{path:?}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn file() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("kraken-app-task-{}", unique()))
    }

    #[test]
    fn tells_the_output_and_the_exit_code() {
        let chat = Chat::reply("risky");
        let done = chat.call(RUN, json!({ "command": "printf 'a\\033[31mb\\n'; exit 3", "title": "Try" })).unwrap();
        assert!(done.starts_with("Task 1 (“Try”) ended with exit code 3.\n\nab"), "{done}");
        assert_eq!(chat.call(READ, json!({ "task": "1" })).unwrap(), done);
        assert!(chat.call(RUN, json!({ "command": "printf yes" })).unwrap().contains("exit code 0"));
        assert!(!chat.has_asked(), "a risky chat asks nothing");
        let list = chat.tasks.output("1").unwrap();
        assert_eq!(list, "ab");
        assert!(chat.call(READ, json!({ "task": "9" })).unwrap_err().contains("no task"));
    }

    #[test]
    fn a_stop_ends_also_what_the_command_started() {
        let chat = Chat::reply("risky");
        let (pid, escaped) = (file(), file());
        // The second one leaves the group, and ignores the request to end.
        let command = format!(
            "sleep 60 & echo $! > {}; perl -MPOSIX -e 'if (fork) {{ sleep 60 }} else {{ setsid; $SIG{{TERM}}=q(IGNORE); \
             open F, q(>), q({}); print F qq($$\\n); close F; sleep 60 }}'",
            pid.display(),
            escaped.display()
        );
        assert!(chat.call(RUN, json!({ "command": command })).unwrap().contains("runs"));
        let (child, escaped_child) = (written(&pid), written(&escaped));
        // One task, although it has several processes.
        assert_eq!(chat.list().len(), 1);
        let stopped = chat.call(STOP, json!({ "task": 1 })).unwrap();
        assert!(stopped.contains("was stopped"), "{stopped}");
        gone(&child);
        gone(&escaped_child);
        [pid, escaped].iter().for_each(|path| std::fs::remove_file(path).unwrap());
    }

    #[test]
    fn what_a_task_leaves_behind_ends_with_it() {
        let chat = Chat::reply("risky");
        let pid = file();
        let command = format!("nohup sleep 60 >/dev/null 2>&1 & echo $! > {}", pid.display());
        assert!(chat.call(RUN, json!({ "command": command })).unwrap().contains("exit code 0"));
        gone(&written(&pid));
        std::fs::remove_file(pid).unwrap();
    }

    #[test]
    fn the_end_of_the_chat_ends_its_tasks() {
        let chat = Chat::reply("risky");
        let pid = file();
        let command = format!("echo $$ > {}; exec sleep 60", pid.display());
        chat.call(RUN, json!({ "command": command })).unwrap();
        let leader = written(&pid);
        chat.tasks.leave().end();
        gone(&leader);
        assert!(chat.call(RUN, json!({ "command": "printf late" })).unwrap_err().contains("closed"));
        std::fs::remove_file(pid).unwrap();
    }

    #[test]
    fn nothing_starts_without_a_yes() {
        let marker = file();
        let command = format!("touch {}", marker.display());
        let chat = Chat::reply("ask");

        let denied = chat.run(&command);
        let question = chat.question();
        assert_eq!((question.target.as_str(), question.kind), (command.as_str(), ToolKind::Run));
        assert_eq!(question.always.as_deref(), Some(ALWAYS));
        assert_eq!(chat.team.answer(&question.id, &Choice::Deny), Ok(true));
        assert!(denied.join().unwrap().unwrap_err().contains("denied"));
        // A second answer to the same question.
        assert_eq!(chat.team.answer(&question.id, &Choice::Once), Ok(true));

        let stopped = chat.run(&command);
        let question = chat.question();
        chat.team.stop();
        assert!(chat.events.try_iter().any(|event| event == Event::ApprovalEnd { id: question.id.clone() }));
        chat.team.answer(&question.id, &Choice::Always).unwrap();
        assert!(stopped.join().unwrap().unwrap_err().contains("over"));

        // The yes is there, but the reply stops before the command runs.
        chat.begin("ask");
        let asked = {
            let (team, command) = (chat.team.clone(), command.clone());
            thread::spawn(move || team.permit(&command))
        };
        chat.team.answer(&chat.question().id, &Choice::Once).unwrap();
        let ends = asked.join().unwrap().unwrap();
        chat.team.stop();
        assert!(chat.team.start_task(&command, "", ends).is_err());

        chat.begin("ask");
        let exited = chat.run(&command);
        let question = chat.question();
        chat.team.pass_on(Event::Exited { message: "gone".into() });
        chat.team.answer(&question.id, &Choice::Once).unwrap();
        assert!(exited.join().unwrap().is_err());
        assert!(chat.run(&command).join().unwrap().is_err());
        assert!(!marker.exists());
    }

    #[test]
    fn a_question_runs_out_of_time() {
        let marker = file();
        let chat = Chat::new(Duration::from_millis(400));
        chat.begin("ask");
        let waits = chat.run(&format!("touch {}", marker.display()));
        let question = chat.question();
        assert!(waits.join().unwrap().unwrap_err().contains("in time"));
        assert!(chat.events.try_iter().any(|event| event == Event::ApprovalEnd { id: question.id.clone() }));
        chat.team.answer(&question.id, &Choice::Once).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(!marker.exists());
    }

    #[test]
    fn planning_refuses_and_always_is_for_the_exact_command() {
        let chat = Chat::reply("plan");
        assert!(chat.call(RUN, json!({ "command": "printf no" })).unwrap_err().contains("plans"));
        assert!(!chat.has_asked());

        chat.begin("ask");
        let first = chat.run("printf one");
        chat.team.answer(&chat.question().id, &Choice::Always).unwrap();
        assert!(first.join().unwrap().unwrap().contains("one"));
        assert!(chat.call(RUN, json!({ "command": "printf one" })).is_ok());
        assert!(!chat.has_asked());
        for other in ["printf one ", "printf one; true"] {
            let waits = chat.run(other);
            chat.team.answer(&chat.question().id, &Choice::Deny).unwrap();
            assert!(waits.join().unwrap().is_err(), "{other}");
        }
        chat.begin("plan");
        assert!(chat.call(RUN, json!({ "command": "printf one" })).is_err());
    }

    #[test]
    fn only_a_command_that_can_be_seen_runs() {
        for command in ["", "a\nb", "echo \u{202e}fdp", "-i", "  --version"] {
            assert!(check(command).is_err(), "{command:?}");
        }
        assert_eq!(check("echo ü && ls -a"), Ok(()));
    }

    #[test]
    fn a_task_reads_as_failed_in_the_list() {
        let chat = Chat::reply("risky");
        chat.call(RUN, json!({ "command": "false" })).unwrap();
        let list = chat.list();
        assert_eq!((list.len(), list[0].status, list[0].has_output), (1, Status::Failed, true));
    }
}
