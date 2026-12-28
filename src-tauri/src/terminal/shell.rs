//! The shell process and its pseudo terminal.

use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc::{Sender, channel},
    thread,
};

use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::{
    agents::environment,
    machines::{self, start},
};

pub struct Shell {
    program: Option<Program>,
}

struct Program {
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    writer: Sender<Vec<u8>>,
    pid: Option<u32>,
    /// The machine that it runs on, and its mark there.
    far: Option<(String, String)>,
}

/// What the caller reads from a new shell.
pub struct ShellOutput {
    pub reader: Box<dyn Read + Send>,
    pub child: Box<dyn Child + Send + Sync>,
}

impl Shell {
    /// Behind a terminal that only shows something.
    pub fn none() -> Self {
        Self { program: None }
    }

    pub fn is_none(&self) -> bool {
        self.program.is_none()
    }

    /// In a folder that is on a machine, it is the shell there.
    pub fn spawn(size: PtySize, folder: Option<PathBuf>, places: Vec<(&'static str, PathBuf)>) -> Result<(Self, ShellOutput), String> {
        let there = folder.as_deref().and_then(|folder| Some((machines::places::of(folder)?, folder)));
        let pair = native_pty_system()
            .openpty(size)
            .map_err(|error| format!("Could not create a terminal: {error}"))?;

        // The default program is the user's login shell.
        let mut command = CommandBuilder::new_default_prog();
        let mut far = None;
        if let Some((place, folder)) = there {
            let mark = start::mark()?;
            command = start::builder(&start::terminal(&place, folder, &mark, None)?);
            far = Some((place.machine, mark));
        }
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "KrakenCode");
        command.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        // An app opened from Finder has no locale, which breaks non-English text.
        if std::env::var_os("LANG").is_none() {
            command.env("LANG", "en_US.UTF-8");
        }
        for (name, place) in places {
            command.env(name, place);
        }
        if let Some(folder) = folder.or_else(std::env::home_dir) {
            command.cwd(environment::plain(&folder));
        }

        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|error| format!("Could not start your shell: {error}"))?;
        // Without this the reader never sees the end of the output.
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| error.to_string())?;
        let writer = pair.master.take_writer().map_err(|error| error.to_string())?;
        let program = Program {
            killer: child.clone_killer(),
            pid: child.process_id(),
            writer: start_writer(writer),
            master: pair.master,
            far,
        };
        Ok((Self { program: Some(program) }, ShellOutput { reader, child }))
    }

    pub fn write(&self, data: impl Into<Vec<u8>>) {
        let data = data.into();
        if let Some(program) = self.program.as_ref().filter(|_| !data.is_empty()) {
            // Fails only after the shell has ended, which is reported separately.
            let _ = program.writer.send(data);
        }
    }

    pub fn resize(&self, size: PtySize) {
        if let Some(Err(error)) = self.program.as_ref().map(|program| program.master.resize(size)) {
            eprintln!("could not resize the terminal: {error}");
        }
    }

    /// Whether something other than the shell itself is running in front.
    pub fn is_busy(&self) -> bool {
        #[cfg(unix)]
        if let Some(Program { master, pid: Some(shell), .. }) = &self.program
            && let Some(front) = master.process_group_leader()
        {
            return u32::try_from(front).is_ok_and(|front| front != *shell);
        }
        false
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // Fails when the shell has already ended.
        let _ = self.program.as_mut().map(|program| program.killer.kill());
        // It would go on without this terminal.
        if let Some((machine, mark)) = self.program.as_ref().and_then(|program| program.far.as_ref()) {
            start::end(machine, mark);
        }
    }
}

/// Writes on its own thread. A program that does not read its input would
/// otherwise block the engine, which then could not drain the program's output.
fn start_writer(mut writer: Box<dyn Write + Send>) -> Sender<Vec<u8>> {
    let (sender, receiver) = channel::<Vec<u8>>();
    thread::spawn(move || {
        for data in receiver {
            if writer.write_all(&data).and_then(|()| writer.flush()).is_err() {
                return;
            }
        }
    });
    sender
}
