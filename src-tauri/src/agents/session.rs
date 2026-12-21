//! A running agent: its process, and the protocol that gives it meaning.

use std::{
    path::Path,
    sync::{Arc, Mutex, Weak, mpsc::Receiver},
    thread,
    time::Duration,
};

use super::{
    driver::Driver,
    process::{Process, Received},
    protocol::{Choice, Event, Output, Prompt, Protocol},
};

type Report = Box<dyn Fn(Event) + Send + Sync>;

pub struct Session {
    process: Process,
    protocol: Mutex<Box<dyn Protocol>>,
    report: Report,
    name: &'static str,
}

impl Session {
    pub fn open(driver: &Driver, root: &Path, report: Report) -> Result<Arc<Self>, String> {
        let (process, received) = Process::spawn(&mut driver.command(root)?)
            .map_err(|error| format!("Could not start {}: {error}", driver.name))?;
        let protocol = Mutex::new((driver.protocol)(root));
        let session = Arc::new(Self { process, protocol, report, name: driver.name });
        session.with(|protocol, out| protocol.start(out))?;
        let listener = Arc::downgrade(&session);
        thread::spawn(move || listen(&listener, &received));
        Ok(session)
    }

    pub fn prompt(&self, prompt: Prompt) -> Result<(), String> {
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
    for received in received {
        let Some(session) = session.upgrade() else { return };
        let result = match received {
            Received::Message(message) => {
                session.with(|protocol, out| protocol.receive(&message, out))
            }
            Received::Exit(reason) => {
                let message = format!("{} stopped unexpectedly. {reason}", session.name);
                (session.report)(Event::Exited { message: message.trim().to_owned() });
                Ok(())
            }
        };
        if let Err(error) = result {
            (session.report)(Event::Exited { message: error });
            return;
        }
    }
}
