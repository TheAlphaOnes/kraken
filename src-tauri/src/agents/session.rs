//! A running agent: its process, and the protocol that gives it meaning.

use std::{
    path::Path,
    sync::{Arc, Mutex, Weak, mpsc::{Receiver, RecvTimeoutError}},
    thread,
    time::Duration,
};

use super::{
    credit::Credit,
    driver::Driver,
    process::{Process, Received},
    protocol::{Choice, Event, Output, Prompt, Protocol},
};

type Report = Box<dyn Fn(Event) + Send + Sync>;

pub struct Session {
    process: Process,
    protocol: Mutex<Box<dyn Protocol>>,
    report: Report,
    /// Until a message has told it to the agent.
    credit: Mutex<Option<Credit>>,
    name: String,
}

impl Session {
    pub fn open(driver: &Driver, root: &Path, credits: bool, report: Report) -> Result<Arc<Self>, String> {
        let credit = credits.then_some(driver.credit);
        let mut command = driver.command(root)?;
        if let Some(credit) = credit {
            credit.add_to_command(&mut command);
        }
        let (process, received) = Process::spawn(&mut command)
            .map_err(|error| format!("Could not start {}: {error}", driver.name))?;
        let protocol = Mutex::new((driver.protocol)(driver, root));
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
