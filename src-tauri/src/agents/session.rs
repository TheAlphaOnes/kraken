//! A running agent: its process, and the protocol that gives it meaning.

use std::{
    path::Path,
    sync::{Arc, Mutex, Weak, mpsc::{Receiver, RecvTimeoutError}},
    thread,
    time::Duration,
};

use super::{
    bridge::Bridge,
    credit::Credit,
    driver::Driver,
    past::check_id,
    process::{Process, Received},
    protocol::{Choice, Event, Output, Prompt, Protocol},
};

pub type Report = Box<dyn Fn(Event) + Send + Sync>;

pub struct Session {
    process: Process,
    protocol: Mutex<Box<dyn Protocol>>,
    report: Report,
    /// Until a message has told it to the agent.
    credit: Mutex<Option<Credit>>,
    name: String,
}

impl Session {
    pub fn open(driver: &Driver, root: &Path, credits: bool, earlier: Option<&str>, bridges: &[Bridge], report: Report) -> Result<Arc<Self>, String> {
        let credit = credits.then_some(driver.credit);
        let mut command = driver.command(root)?;
        if let Some(credit) = credit {
            credit.add_to_command(&mut command);
        }
        let mut protocol = (driver.protocol)(driver, root);
        if let Some(session) = earlier {
            check_id(session)?;
            protocol.resume(session, &mut command);
        }
        for bridge in bridges {
            protocol.connect(bridge, &mut command);
        }
        let (process, received) = Process::spawn(&mut command)
            .map_err(|error| format!("Could not start {}: {error}", driver.name))?;
        let protocol = Mutex::new(protocol);
        let session = Arc::new(Self { process, protocol, report, credit: Mutex::new(credit), name: driver.name.clone() });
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
        self.with(|protocol, out| protocol.prompt(prompt, out))
    }

    pub fn answer(&self, approval: &str, choice: Choice) -> Result<(), String> {
        self.with(|protocol, out| protocol.answer(approval, choice, out))
    }

    pub fn stop(&self) -> Result<(), String> {
        self.with(|protocol, out| protocol.stop(out))
    }

    pub fn end(&self, grace: Duration) {
        self.process.end(grace);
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
        out.events.into_iter().for_each(&self.report);
        Ok(())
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
        super::{driver::built_in, team::Team, tool_server::ToolServer},
        *,
    };

    /// One short turn of a real agent, which uses the plan of the user:
    /// `KRAKEN_AGENT=antigravity KRAKEN_EFFORT=low cargo test real_turn -- --ignored --nocapture`
    /// `KRAKEN_TEAM=codex` lets it use Codex, and `KRAKEN_PROMPT` asks something else.
    /// The bridge is the program of the app, so build that first.
    #[test]
    #[ignore = "asks a real model"]
    fn a_real_turn() {
        let Ok(wanted) = std::env::var("KRAKEN_AGENT") else { return println!("KRAKEN_AGENT names no agent") };
        let find = |id: &str| built_in().into_iter().find(|driver| driver.id == id).expect("no such agent");
        let driver = find(&wanted);
        let team = std::env::var("KRAKEN_TEAM").unwrap_or_default();
        let team: Vec<_> = team.split(',').filter(|id| !id.is_empty()).map(find).collect();
        let has_team = !team.is_empty();
        let root = std::env::temp_dir().join("kraken-real-turn");
        std::fs::create_dir_all(&root).unwrap();
        let (sender, events) = channel();
        let report = Box::new(move |event| drop(sender.send(event)));
        let team = Team::new(root.clone(), false, team, driver.tool_time, report);
        let server = ToolServer::default();
        let mut bridge = server.bridge(&team).unwrap();
        let folder = std::path::Path::new(&bridge.program).parent().and_then(Path::parent).unwrap();
        bridge.program = folder.join("kraken-code").to_string_lossy().into_owned();
        let listener = team.clone();
        let report = Box::new(move |event| listener.pass_on(event));
        let session = Session::open(&driver, &root, false, std::env::var("KRAKEN_SESSION").ok().as_deref(), if has_team { std::slice::from_ref(&bridge) } else { &[] }, report).unwrap();
        let usual = "Create a file a.txt with the word hello. Then run the command `ls`. Then reply with OK.";
        team.begin_reply(&Prompt::default());
        session
            .prompt(Prompt {
                text: std::env::var("KRAKEN_PROMPT").unwrap_or_else(|_| usual.to_owned()),
                model: std::env::var("KRAKEN_MODEL").ok(),
                effort: std::env::var("KRAKEN_EFFORT").ok(),
                ..Prompt::default()
            })
            .unwrap();
        loop {
            let event = events.recv_timeout(Duration::from_secs(90)).expect("the agent went silent");
            println!("{event:?}");
            match event {
                Event::Approval(approval) => {
                    // The first option of every question.
                    let answers = approval.questions.iter();
                    let answers = answers.map(|asked| (asked.id.clone(), vec![asked.options[0].name.clone()])).collect();
                    let choice = if approval.questions.is_empty() { Choice::Once } else { Choice::Answers(answers) };
                    if !team.answer(&approval.id, &choice).unwrap() {
                        session.answer(&approval.id, choice).unwrap();
                    }
                }
                Event::Done => break,
                Event::Failed { message } | Event::Exited { message } => panic!("{message}"),
                _ => {}
            }
        }
    }
}
