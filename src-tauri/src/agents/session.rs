//! A running agent: its process, and the protocol that gives it meaning.

use std::{
    path::Path,
    sync::{Arc, Mutex, Weak, mpsc::{Receiver, RecvTimeoutError}},
    thread,
    time::Duration,
};

use super::{
    app_tools,
    bridge::Bridge,
    credit::Credit,
    driver::Driver,
    environment,
    past::check_id,
    process::{GRACE, Process, Received},
    protocol::{Choice, Earlier, Event, Output, Prompt, Protocol},
    tasks::{FAREWELL, Follower, MARK, Tasks},
};
use crate::machines::{door::Door, places};

pub type Report = Box<dyn Fn(Event) + Send + Sync>;

pub struct Session {
    process: Process,
    protocol: Mutex<Box<dyn Protocol>>,
    report: Arc<dyn Fn(Event) + Send + Sync>,
    tasks: Arc<Tasks>,
    /// Until a message has told it to the agent.
    credit: Mutex<Option<Credit>>,
    /// The same for the tools of the app. It has whether the agent gets a browser too.
    app: Mutex<Option<bool>>,
    has_app: bool,
    /// Whether it was told to draw the architecture first.
    draws_first: Mutex<bool>,
    name: String,
    /// To the tools of the app, for an agent on a machine.
    _door: Option<Door>,
}

impl Session {
    pub fn open(driver: &Driver, root: &Path, credits: bool, earlier: Option<Earlier>, bridges: &[Bridge], report: Report) -> Result<Arc<Self>, String> {
        let credit = credits.then_some(driver.credit);
        let root = &environment::plain(root);
        let mut command = driver.command(root)?;
        if let Some(credit) = credit {
            credit.add_to_command(&mut command);
        }
        let mut protocol = (driver.protocol)(driver, root);
        if let Some(earlier) = earlier {
            check_id(earlier.session)?;
            protocol.resume(earlier, &mut command);
        }
        let place = places::of(root).filter(|_| !bridges.is_empty());
        let (door, there) = place.map(|place| Door::open(&place, bridges)).transpose()?.unzip();
        for bridge in there.as_deref().unwrap_or(bridges) {
            protocol.connect(bridge, &mut command);
        }
        let mut mark = [0; 8];
        getrandom::fill(&mut mark).map_err(|error| error.to_string())?;
        let mark: String = mark.iter().map(|byte| format!("{byte:02x}")).collect();
        command.env(MARK, &mark);
        let (process, received) = Process::spawn(&mut command)
            .map_err(|error| format!("Could not start {}: {error}", driver.name))?;
        let protocol = Mutex::new(protocol);
        let app = bridges.iter().any(Bridge::is_own).then(|| bridges.iter().any(|bridge| bridge.name == crate::servers::BROWSER));
        let report: Arc<dyn Fn(Event) + Send + Sync> = report.into();
        let tasks = Tasks::new(process.id(), mark, driver.task_logs.and_then(|logs| logs(driver)), report.clone());
        let session = Arc::new(Self { process, protocol, report, tasks, credit: Mutex::new(credit), app: Mutex::new(app), has_app: app.is_some(), draws_first: Mutex::default(), name: driver.name.clone(), _door: door });
        session.with(|protocol, out| protocol.start(out))?;
        let listener = Arc::downgrade(&session);
        thread::spawn(move || listen(&listener, &received));
        Ok(session)
    }

    pub fn prompt(&self, mut prompt: Prompt) -> Result<(), String> {
        let mut credit = self.credit.lock().map_err(|error| error.to_string())?;
        if credit.is_some_and(|credit| credit.add_to_prompt(&mut prompt)) {
            *credit = None;
        }
        let mut app = self.app.lock().map_err(|error| error.to_string())?;
        if app.is_some_and(|has_browser| app_tools::add_note(&mut prompt, has_browser)) {
            *app = None;
        }
        let mut draws_first = self.draws_first.lock().map_err(|error| error.to_string())?;
        if self.has_app && prompt.draws_first != *draws_first && app_tools::add_drawing_note(&mut prompt) {
            *draws_first = prompt.draws_first;
        }
        self.with(|protocol, out| protocol.prompt(prompt, out))
    }

    /// Whether the agent takes a message in the middle of its reply.
    pub fn steer(&self, prompt: &Prompt) -> Result<bool, String> {
        let mut is_taken = false;
        self.with(|protocol, out| is_taken = protocol.steer(prompt, out))?;
        Ok(is_taken)
    }

    /// The same, and `then` hears it before anything else happens in the reply.
    pub fn steer_then(&self, prompt: &Prompt, then: impl FnOnce(bool)) -> Result<(), String> {
        self.with(|protocol, out| then(protocol.steer(prompt, out)))
    }

    /// Whether the agent can give back a message that it did not read yet.
    pub fn take_back(&self, later: usize) -> Result<bool, String> {
        let mut is_asked = false;
        self.with(|protocol, out| is_asked = protocol.take_back(later, out))?;
        Ok(is_asked)
    }

    pub fn answer(&self, approval: &str, choice: Choice) -> Result<(), String> {
        self.with(|protocol, out| protocol.answer(approval, choice, out))
    }

    pub fn stop(&self) -> Result<(), String> {
        self.with(|protocol, out| protocol.stop(out))
    }

    pub fn stop_task(&self, id: &str) -> Result<(), String> {
        self.tasks.stop(id, |task| {
            let mut is_asked = false;
            self.with(|protocol, out| is_asked = protocol.stop_task(task, out)).map(|()| is_asked)
        })
    }

    pub fn stop_subagent(&self, id: &str) -> Result<(), String> {
        let mut is_asked = false;
        self.with(|protocol, out| is_asked = protocol.stop_subagent(id, out))?;
        if is_asked { Ok(()) } else { Err(format!("{} cannot stop one subagent alone, or it has already ended.", self.name)) }
    }

    pub fn task_output(&self, id: &str) -> Result<String, String> {
        self.tasks.output(id)
    }

    /// Does not keep the session alive.
    pub fn tasks(&self) -> Arc<Tasks> {
        self.tasks.clone()
    }

    pub fn follow_task(&self, id: String) -> Follower {
        Follower::new(&self.tasks, id)
    }

    pub fn end(&self, grace: Duration) {
        let left = self.tasks.leave();
        self.process.end(grace);
        left.end();
    }

    fn patience(&self) -> Option<Duration> {
        self.protocol.lock().ok()?.patience()
    }

    /// Keeps the lock while it delivers, so nothing changes its order.
    fn with(&self, work: impl FnOnce(&mut dyn Protocol, &mut Output)) -> Result<(), String> {
        let mut protocol = self.protocol.lock().map_err(|error| error.to_string())?;
        let mut out = Output::default();
        work(protocol.as_mut(), &mut out);
        out.messages.into_iter().for_each(|message| self.process.send(message));
        for event in out.events {
            self.tasks.watch(&event);
            (self.report)(event);
        }
        out.told.into_iter().for_each(|told| self.tasks.hear(told));
        Ok(())
    }
}

impl Drop for Session {
    /// What the agent started in groups of their own does not end with it.
    fn drop(&mut self) {
        let tasks = self.tasks.clone();
        thread::spawn(move || {
            let left = tasks.leave();
            thread::sleep(GRACE);
            left.end();
            thread::sleep(FAREWELL);
            tasks.forget();
        });
    }
}

/// Ends with the program, or when nobody holds the session any more.
fn listen(session: &Weak<Session>, received: &Receiver<Received>) {
    loop {
        // Not kept while it waits, so that the last holder can close it.
        let Some(patience) = session.upgrade().map(|session| session.patience()) else { return };
        let next = match patience {
            Some(patience) => received.recv_timeout(patience),
            None => received.recv().map_err(RecvTimeoutError::from),
        };
        let Some(session) = session.upgrade() else { return };
        let result = match next {
            Ok(Received::Message(message)) => session.with(|protocol, out| protocol.receive(&message, out)),
            Ok(Received::Exit(reason)) => {
                let message = format!("{} stopped unexpectedly. {reason}", session.name);
                (session.report)(Event::Exited { message: message.trim().to_owned() });
                Ok(())
            }
            Err(RecvTimeoutError::Timeout) => session.with(|protocol, out| protocol.look(out)),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Err(error) = result {
            (session.report)(Event::Exited { message: error });
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::{
        super::{driver::built_in, tasks::Next, team::{Team, Work}, tool_server::ToolServer},
        *,
    };

    /// A terminal on a machine ends with everything in it: `KRAKEN_MACHINE=<name> cargo test ends_there -- --ignored`
    #[test]
    #[ignore = "needs a machine"]
    fn what_the_app_runs_ends_there() {
        use crate::machines::start;
        let machine = std::env::var("KRAKEN_MACHINE").expect("KRAKEN_MACHINE");
        let root = std::env::temp_dir().join("kraken-far-task");
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let place = on_machine(&root, machine.clone());
        let tasks = Tasks::new(0, "0123".into(), None, Arc::new(|_| {}));
        let (sender, ended) = channel();
        let id = tasks.run("pwd; echo out-$((40 + 2)); (sleep 31234 &) ; sleep 31234", "Test", &root, move || drop(sender.send(()))).unwrap();
        thread::sleep(Duration::from_secs(2));
        let look = tasks.read(&id).unwrap();
        println!("{}", look.lines);
        assert!(look.is_running && look.lines.contains("out-42") && look.lines.contains("krakencode-turn/"));
        let count = || start::command(&place, &root, "sh", std::iter::empty()).unwrap().args(["-c", "pgrep -f '^sleep 31234' | wc -l"]).output().unwrap();
        let count = || String::from_utf8(count().stdout).unwrap().trim().to_owned();
        assert_eq!(count(), "2");
        tasks.stop(&id, |_| Ok(false)).unwrap();
        ended.recv_timeout(Duration::from_secs(5)).unwrap();
        thread::sleep(Duration::from_secs(2));
        assert_eq!(count(), "0");
        // Its own way out.
        let id = tasks.run("exit 3", "Test", &root, || {}).unwrap();
        tasks.wait_end(&id, Duration::from_secs(5));
        assert_eq!(tasks.read(&id).unwrap().exit.unwrap(), "exit code 3");
        crate::project::mirror::leave(&place).unwrap();
    }

    /// The folder of the test, as the worktree of a chat on that machine.
    fn on_machine(root: &Path, machine: String) -> places::Place {
        let git = |args: &[&str]| {
            let own = ["-c", "user.name=t", "-c", "user.email=t@t.invalid", "-c", "commit.gpgsign=false"];
            assert!(std::process::Command::new("git").current_dir(root).args(own).args(args).status().unwrap().success());
        };
        let _ = std::fs::remove_dir_all(root.join(".git"));
        for file in std::fs::read_dir(root).unwrap() {
            let _ = std::fs::remove_file(file.unwrap().path());
        }
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "x"]);
        let config = std::env::temp_dir().join("kraken-real-turn-config");
        std::fs::create_dir_all(&config).unwrap();
        places::restore(&config).unwrap();
        let name = std::process::id().to_string();
        let place = places::Place { top: root.to_owned(), machine, project: "krakencode-turn".into(), name, there: None, is_left: false };
        places::keep(place.clone()).unwrap();
        crate::project::mirror::send(&place).unwrap();
        place
    }

    /// One short turn of a real agent, which uses the plan of the user:
    /// `KRAKEN_AGENT=antigravity KRAKEN_EFFORT=low cargo test real_turn -- --ignored --nocapture`
    /// `KRAKEN_TEAM=codex` lets it use Codex, and `KRAKEN_PROMPT` asks something else.
    /// `KRAKEN_STAY=20` waits so many seconds for the background tasks after the reply, then stops them.
    /// `KRAKEN_STOP=5` stops the reply so many seconds after a subagent began, which has to go on. With `KRAKEN_STAY`,
    /// what still works after that time is stopped alone.
    /// `KRAKEN_STEER=3` sends a second message so many seconds after the first tool, subagent or text.
    /// With `KRAKEN_BACK=1` it is asked back one second later, and must not be read.
    /// `KRAKEN_ASSIGN=codex` gives work of the user to that agent, and more to the same session when it is done.
    /// `KRAKEN_APP=1` offers the tools of the app, with its note. Here they do nothing and only answer.
    /// `KRAKEN_WRITE=0` with `KRAKEN_ASSIGN` writes to that subagent after so many seconds, while it works.
    /// `KRAKEN_DRAW=1` also asks to draw the architecture first.
    /// `KRAKEN_CREDIT=1` names KrakenCode in the commits, as the setting does.
    /// `KRAKEN_MACHINE=<name>` lets it work on that machine of hop, and its files have to come here.
    /// The bridge is the program of the app, so build that first.
    #[test]
    #[ignore = "asks a real model"]
    fn a_real_turn() {
        let Ok(wanted) = std::env::var("KRAKEN_AGENT") else { return println!("KRAKEN_AGENT names no agent") };
        let find = |id: &str| built_in().into_iter().find(|driver| driver.id == id).expect("no such agent");
        let driver = find(&wanted);
        let team = std::env::var("KRAKEN_TEAM").unwrap_or_default();
        let team: Vec<_> = team.split(',').filter(|id| !id.is_empty()).map(find).collect();
        let has_app = std::env::var("KRAKEN_APP").is_ok();
        let has_bridge = has_app || !team.is_empty();
        let root = std::env::temp_dir().join("kraken-real-turn");
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let place = std::env::var("KRAKEN_MACHINE").ok().map(|machine| on_machine(&root, machine));
        let (sender, events) = channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(root.clone(), false, team, driver.tool_time, report);
        let server = ToolServer::default();
        let mut bridge = server.bridge(&team).unwrap();
        let folder = std::path::Path::new(&bridge.program).parent().and_then(Path::parent).unwrap();
        bridge.program = folder.join("kraken-code").to_string_lossy().into_owned();
        let listener = team.clone();
        let report = Box::new(move |event| listener.pass_on(event));
        let session = Session::open(&driver, &root, std::env::var("KRAKEN_CREDIT").is_ok(), std::env::var("KRAKEN_SESSION").ok().as_deref().map(|session| Earlier { session, is_copy: std::env::var("KRAKEN_COPY").is_ok() }), if has_bridge { std::slice::from_ref(&bridge) } else { &[] }, report).unwrap();
        team.attach(&session);
        let usual = "Create a file a.txt with the word hello. Then run the command `ls`. Then reply with OK.";
        let stay = std::env::var("KRAKEN_STAY").ok().and_then(|seconds| seconds.parse().ok()).map(Duration::from_secs);
        let mut tasks = Vec::new();
        team.begin_reply(&Prompt::default());
        let mut prompt = Prompt {
            text: std::env::var("KRAKEN_PROMPT").unwrap_or_else(|_| usual.to_owned()),
            model: std::env::var("KRAKEN_MODEL").ok(),
            effort: std::env::var("KRAKEN_EFFORT").ok(),
            draws_first: std::env::var("KRAKEN_DRAW").is_ok(),
            ..Prompt::default()
        };
        if has_app {
            app_tools::add_note(&mut prompt, false);
        }
        session.prompt(prompt).unwrap();
        let mut stop = std::env::var("KRAKEN_STOP").ok().and_then(|seconds| seconds.parse().ok()).map(Duration::from_secs);
        let mut steer = std::env::var("KRAKEN_STEER").ok().and_then(|seconds| seconds.parse().ok()).map(Duration::from_secs);
        let (began, mut stop_at) = (std::time::Instant::now(), None);
        let is_steered = steer.is_some();
        let mut has_read = false;
        let takes_back = std::env::var("KRAKEN_BACK").is_ok();
        let mut is_back = false;
        let mut known = None;
        let assignee = std::env::var("KRAKEN_ASSIGN").ok().map(|id| find(&id));
        let assign = |text: &str, earlier: Option<String>| {
            let prompt = Prompt { text: text.to_owned(), ..Prompt::default() };
            let work = Work { title: text.to_owned(), prompt, earlier, knows_mode: false };
            team.assign(assignee.clone().unwrap(), work).unwrap();
        };
        if assignee.is_some() {
            assign("Remember the word PLUM. Answer only with OK.", None);
        }
        let write = std::env::var("KRAKEN_WRITE").ok().and_then(|seconds| seconds.parse().ok()).map(Duration::from_secs_f32);
        if let Some(wait) = write {
            let team = team.clone();
            thread::spawn(move || {
                thread::sleep(wait);
                let text = "Now answer with the word PEAR instead.".to_owned();
                let prompt = Prompt { text: text.clone(), ..Prompt::default() };
                let own = team.own();
                let id = own.split("(id: ").nth(1).and_then(|rest| rest.split(',').next()).expect("a subagent");
                println!("--- written {:?}", team.write_to(id, text, prompt, super::super::protocol::Author::User));
            });
        }
        let mut subagents = std::collections::HashSet::new();
        let follow = |subagents: &mut std::collections::HashSet<String>, event: &Event| match event {
            Event::SubagentStart { id, .. } => drop(subagents.insert(id.clone())),
            Event::SubagentEnd { id, .. } => drop(subagents.remove(id)),
            _ => {}
        };
        loop {
            let left = stop_at.map_or(Duration::from_secs(90), |at: std::time::Instant| at.saturating_duration_since(std::time::Instant::now()));
            let event = match events.recv_timeout(left) {
                Ok(event) => event,
                Err(_) if stop_at.take().is_some() => {
                    println!("{:.1} --- stop", began.elapsed().as_secs_f32());
                    team.stop();
                    session.stop().unwrap();
                    continue;
                }
                Err(_) => panic!("the agent went silent"),
            };
            println!("{:.1} {event:?}", began.elapsed().as_secs_f32());
            has_read |= event == Event::Steered;
            is_back |= event == Event::TakenBack;
            if matches!(event, Event::ToolStart { .. } | Event::SubagentStart { .. } | Event::Text { .. })
                && let Some(wait) = steer.take()
            {
                let (session, team) = (session.clone(), team.clone());
                thread::spawn(move || {
                    thread::sleep(wait);
                    let text = "Also end your answer with the word PEAR.".to_owned();
                    let is_taken = session.steer(&Prompt { text, ..Prompt::default() });
                    println!("{:.1} --- steer {is_taken:?}", began.elapsed().as_secs_f32());
                    team.nudge();
                    if takes_back {
                        thread::sleep(Duration::from_secs(1));
                        println!("{:.1} --- take back {:?}", began.elapsed().as_secs_f32(), session.take_back(0));
                    }
                });
            }
            follow(&mut subagents, &event);
            match event {
                Event::SubagentStart { .. } if stop.is_some() => stop_at = stop.take().map(|stop| std::time::Instant::now() + stop),
                Event::Tasks { tasks: known, .. } => tasks = known,
                Event::Approval(approval) => {
                    // The first option of every question.
                    let answers = approval.questions.iter();
                    let answers = answers.map(|asked| (asked.id.clone(), vec![asked.options[0].name.clone()])).collect();
                    let choice = if approval.questions.is_empty() { Choice::Once } else { Choice::Answers(answers) };
                    if !team.answer(&approval.id, &choice).unwrap() {
                        session.answer(&approval.id, choice).unwrap();
                    }
                }
                Event::AppCall { id, .. } => assert!(team.answer_call(&id, Ok("Done.".to_owned()))),
                Event::SubagentSession { session, .. } => known = Some(session),
                Event::Done => break,
                Event::Failed { message } | Event::Exited { message } => panic!("{message}"),
                _ => {}
            }
        }
        if let Some(place) = &place {
            println!("{:?}", crate::project::mirror::bring(place).unwrap());
            println!("files here: {:?}", std::fs::read_dir(&root).unwrap().map(|file| file.unwrap().file_name()).collect::<Vec<_>>());
        }
        assert_eq!(is_steered, has_read || is_back, "the second message");
        assert_eq!(is_back, takes_back);
        if assignee.is_some() {
            // Also between two replies.
            let mut answers = Vec::new();
            let deadline = Duration::from_secs(90);
            while answers.len() < 2 {
                let Some(news) = team.news() else {
                    match events.recv_timeout(deadline).expect("the subagent went silent") {
                        Event::SubagentSession { session, .. } => known = Some(session),
                        event => println!("{:.1} assigned: {event:?}", began.elapsed().as_secs_f32()),
                    }
                    continue;
                };
                println!("{news}");
                known = known.or_else(|| events.try_iter().find_map(|event| match event {
                    Event::SubagentSession { session, .. } => Some(session),
                    _ => None,
                }));
                if answers.is_empty() {
                    assign("Which word did I ask you to remember?", Some(known.clone().expect("a session")));
                }
                answers.push(news);
            }
            assert!(write.is_none() || answers[0].contains("PEAR"), "it read what was written to it");
            assert!(answers[1].contains("PLUM"), "it goes on with the same session");
        }
        let Some(stay) = stay else { return };
        for (time, has_to_stop) in [(stay, true), (Duration::from_secs(10), false)] {
            let end = std::time::Instant::now() + time;
            while let Ok(event) = events.recv_timeout(end.saturating_duration_since(std::time::Instant::now())) {
                println!("{:.1} later: {event:?}", began.elapsed().as_secs_f32());
                follow(&mut subagents, &event);
                if let Event::Approval(approval) = &event
                    && !team.answer(&approval.id, &Choice::Once).unwrap()
                {
                    session.answer(&approval.id, Choice::Once).unwrap();
                }
                if let Event::Tasks { tasks: known, .. } = event {
                    tasks = known;
                }
            }
            for id in subagents.iter().filter(|_| has_to_stop) {
                println!("stop {id} alone: {:?}", if team.stop_child(id) { Ok(()) } else { session.stop_subagent(id) });
            }
            for task in tasks.iter().filter(|task| has_to_stop && task.ended_at.is_none()) {
                println!("output of {}: {:?}", task.title, session.task_output(&task.id));
                let mut follower = session.follow_task(task.id.clone());
                println!("in its terminal: {:?}", follower.next().map(|next| match next {
                    Next::Printed(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                    other => format!("{other:?}"),
                }));
                session.stop_task(&task.id).unwrap();
            }
        }
        assert!(tasks.iter().all(|task| task.ended_at.is_some()), "{tasks:?}");
        assert!(subagents.is_empty(), "{subagents:?}");
    }
}
