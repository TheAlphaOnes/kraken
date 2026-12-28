//! The commands that the app runs itself for an agent, in a pseudo terminal. So it always has their output.
//! They are tasks like the others, but their end comes from waiting for them.

use std::{
    io::Read,
    path::Path,
    sync::{Arc, Weak, mpsc},
    thread,
    time::{Duration, Instant},
};

use portable_pty::{Child, CommandBuilder, ExitStatus, MasterPty, PtySize, native_pty_system};

use super::{Job, LONGEST_TITLE, MARK, MOST_LOOKS, Printed, Status, Tasks, now, processes};
use crate::{
    agents::environment,
    machines::{places, start},
};

pub const MOST_AT_ONCE: usize = 8;
/// What the processes of a task inherit: the mark of the session, a dot, and the id of the task.
const APP_MARK: &str = "KRAKEN_APP_TASK";
/// Output that comes after the end is awaited this long, such as from a program that left its group.
const LAST_OUTPUT_TIME: Duration = Duration::from_secs(1);
/// How long what a command left behind may take to end when it was asked to.
const LEFT_TIME: Duration = Duration::from_millis(300);
/// What the agent reads.
const MOST_LINES: usize = 200;
const MOST_BYTES: usize = 32 * 1024;

/// What only a task of the app has.
pub(super) struct App {
    pub leader: u32,
    pub command: String,
    pub exit: Option<ExitStatus>,
    /// The agent has seen how it ended.
    pub is_read: bool,
    /// It was told in a message.
    pub is_told: bool,
    /// The machine that it runs on, and its mark there.
    pub far: Option<(String, String)>,
}

impl App {
    /// On a machine it goes on without the terminal here.
    pub fn end_there(&self) {
        if let Some((machine, mark)) = &self.far {
            start::end(machine, mark);
        }
    }
}

/// A task that ended without the agent knowing.
pub struct End {
    pub id: String,
    pub title: String,
    pub exit: Option<String>,
    pub lines: String,
}

/// A task of the app, as the agent reads it.
pub struct Look {
    pub title: String,
    pub is_running: bool,
    pub was_stopped: bool,
    /// How it ended, such as "exit code 1".
    pub exit: Option<String>,
    pub port: Option<u16>,
    pub lines: String,
}

/// What names the processes of the tasks of one session.
pub(super) fn session_mark(mark: &str) -> String {
    format!("{APP_MARK}={mark}.")
}

impl Tasks {
    /// Runs one line with the shell of the user. Nothing is ever typed into it. `ended` is called when it is over.
    pub fn run(
        self: &Arc<Self>,
        command: &str,
        title: &str,
        folder: &Path,
        ended: impl FnOnce() + Send + 'static,
    ) -> Result<String, String> {
        // The terminal would use the home folder instead.
        if !folder.is_dir() {
            return Err(format!("The folder {} is not there.", folder.display()));
        }
        let (id, leader, master, reader, child) = self.change(|state| {
            if state.is_closed {
                return Err("This chat was closed.".to_owned());
            }
            let running = state.shown.iter().filter(|shown| shown.app.is_some() && shown.is_open()).count();
            if running >= MOST_AT_ONCE {
                return Err(format!("{MOST_AT_ONCE} tasks run already. Stop one first."));
            }
            let id = (state.last_id + 1).to_string();
            let mark = format!("{}.{id}", state.mark);
            let far = places::of(folder).map(|place| (place.machine, far_mark(&mark)));
            let (master, reader, mut child) = spawn(command, folder, &mark)?;
            // Without it, what it starts could not be found again.
            let Some(leader) = child.process_id().filter(|leader| *leader > 1) else {
                let _ = child.kill();
                return Err("Could not tell which process runs the command, so it was ended.".to_owned());
            };
            let title = if title.trim().is_empty() { command } else { title };
            let title: String = title.chars().filter(|c| !c.is_control()).take(LONGEST_TITLE).collect();
            let tool = format!("app-{id}");
            let started = now();
            // Known at once, so that a look at the processes neither lists it twice nor drops it.
            let member = processes::member(leader);
            let job = member.map(|member| {
                let (title, tool) = (title.clone(), tool.clone());
                let job = Job { members: vec![member], tool, title, subagent: None, started, left_at: None, is_task: Some(true) };
                state.jobs.insert(leader, job);
                leader
            });
            state.show(&title, None, started, tool, None);
            if let Some(shown) = state.shown.last_mut() {
                shown.task.title = title;
                shown.task.has_output = true;
                shown.job = job;
                // Its output is here, so no file is looked for.
                shown.looks = MOST_LOOKS;
                shown.app = Some(App { leader, command: command.to_owned(), exit: None, is_read: false, is_told: false, far });
            }
            state.has_run_app = true;
            Ok((id, leader, master, reader, child))
        })?;
        let read = keep(Arc::downgrade(self), id.clone(), reader);
        let (tasks, waited) = (self.clone(), id.clone());
        thread::spawn(move || {
            tasks.wait_for(&waited, leader, master, child, &read);
            ended();
        });
        Ok(id)
    }

    fn wait_for(
        &self,
        id: &str,
        leader: u32,
        master: Box<dyn MasterPty + Send>,
        mut child: Box<dyn Child + Send + Sync>,
        read: &mpsc::Receiver<()>,
    ) {
        let exit = child.wait().inspect_err(|error| eprintln!("could not wait for a task: {error}")).ok();
        // Like a closed terminal: what the command left behind ends with it, also what a look saw
        // leave its group. For one that is stopped, also what has the mark.
        let (agent, mark) = {
            let state = self.state();
            let shown = state.shown.iter().find(|shown| shown.task.id == id);
            let is_stopped = shown.is_some_and(|shown| shown.task.status == Status::Stopping);
            (state.agent, is_stopped.then(|| format!("{}{id}", session_mark(&state.mark))))
        };
        if let Some(app) = self.state().shown.iter().find(|shown| shown.task.id == id).and_then(|shown| shown.app.as_ref()) {
            app.end_there();
        }
        let mut rest = self.state().jobs.get(&leader).map(|job| job.members.clone()).unwrap_or_default();
        rest.extend(processes::family(Some(leader), mark.as_deref()));
        if !processes::living(&rest).is_empty() {
            processes::end(&rest, agent, false);
            thread::sleep(LEFT_TIME);
            rest.extend(processes::family(Some(leader), mark.as_deref()));
            processes::end(&rest, agent, true);
        }
        drop(master);
        // Fails when something still holds the terminal open.
        let _ = read.recv_timeout(LAST_OUTPUT_TIME);
        self.change(|state| {
            let Some(shown) = state.shown.iter_mut().find(|shown| shown.task.id == id && shown.is_open()) else { return };
            let status = if exit.as_ref().is_some_and(ExitStatus::success) { Status::Ended } else { Status::Failed };
            if let Some(app) = &mut shown.app {
                app.exit = exit;
            }
            shown.end(status, now());
            state.jobs.remove(&leader);
        });
        self.ended.notify_all();
    }

    /// Waits until a task of the app is over, but no longer than the time.
    pub fn wait_end(&self, id: &str, time: Duration) {
        let deadline = Instant::now() + time;
        let mut state = self.state();
        while state.shown.iter().any(|shown| shown.task.id == id && shown.app.is_some() && shown.is_open()) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            state = self.ended.wait_timeout(state, left).unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
    }

    /// Only a task of the app, so that an agent reads no others.
    pub fn read(&self, id: &str) -> Result<Look, String> {
        let mut state = self.state();
        let shown = state.shown.iter_mut().find(|shown| shown.task.id == id);
        let is_over = shown.as_ref().is_some_and(|shown| !shown.is_open());
        if let Some(app) = shown.and_then(|shown| shown.app.as_mut()) {
            app.is_read |= is_over;
        }
        let shown = state.shown.iter().find(|shown| shown.task.id == id);
        let Some((shown, app)) = shown.and_then(|shown| Some((shown, shown.app.as_ref()?))) else {
            return Err(format!("There is no task with the id “{id}” in this chat, or it ended long ago."));
        };
        Ok(Look {
            title: shown.task.title.clone(),
            is_running: shown.is_open(),
            was_stopped: shown.task.status == Status::Stopped,
            exit: app.exit.as_ref().map(describe),
            port: shown.task.port,
            lines: last_lines(&shown.output),
        })
    }

    /// Those that the agent has not read, and that nobody stopped. Tells each once.
    pub fn take_ends(&self) -> Vec<End> {
        let mut state = self.state();
        let ended = state.shown.iter_mut().filter(|shown| !shown.is_open() && shown.task.status != Status::Stopped);
        ended
            .filter_map(|shown| {
                let app = shown.app.as_mut().filter(|app| !app.is_read && !app.is_told)?;
                app.is_told = true;
                let (id, title) = (shown.task.id.clone(), shown.task.title.clone());
                Some(End { id, title, exit: app.exit.as_ref().map(describe), lines: last_lines(&shown.output) })
            })
            .collect()
    }

    /// The message with them did not reach the agent.
    pub fn untell(&self, ids: &[String]) {
        for shown in self.state().shown.iter_mut().filter(|shown| ids.contains(&shown.task.id)) {
            if let Some(app) = &mut shown.app {
                app.is_told = false;
            }
        }
    }
}

fn describe(exit: &ExitStatus) -> String {
    if exit.success() { "exit code 0".to_owned() } else { exit.to_string().replace("Exited with code", "exit code") }
}

/// Without the codes for colors, which the terminal of the user gets.
fn last_lines(output: &Printed) -> String {
    let start = output.text.len().saturating_sub(MOST_BYTES);
    let text = processes::readable(&output.text[output.text.ceil_char_boundary(start)..]);
    let skipped = text.lines().count().saturating_sub(MOST_LINES);
    text.lines().skip(skipped).collect::<Vec<_>>().join("\n")
}

fn far_mark(mark: &str) -> String {
    format!("kraken-{mark}")
}

type Spawned = (Box<dyn MasterPty + Send>, Box<dyn Read + Send>, Box<dyn Child + Send + Sync>);

fn spawn(command: &str, folder: &Path, mark: &str) -> Result<Spawned, String> {
    let size = PtySize { rows: 40, cols: 120, ..PtySize::default() };
    let pair = native_pty_system().openpty(size).map_err(|error| format!("Could not create a terminal: {error}"))?;
    // The same shell and environment as for the agents, see `environment.rs`.
    let place = places::of(folder);
    let mut program = CommandBuilder::new(CommandBuilder::new_default_prog().get_shell());
    program.args([if cfg!(windows) { "/c" } else { "-c" }, command]);
    if let Some(place) = &place {
        program = start::builder(&start::terminal(place, folder, &far_mark(mark), Some(command))?);
    }
    program.env_clear();
    let variables = environment::variables();
    for (name, value) in variables {
        program.env(name, value);
    }
    program.env_remove(MARK);
    program.env(APP_MARK, mark);
    program.env("TERM", "xterm-256color");
    program.env("COLORTERM", "truecolor");
    program.env("TERM_PROGRAM", "KrakenCode");
    if !variables.contains_key("LANG") {
        program.env("LANG", "en_US.UTF-8");
    }
    program.cwd(environment::plain(folder));
    let child = pair.slave.spawn_command(program).map_err(|error| format!("Could not start your shell: {error}"))?;
    // Without this the reader never sees the end of the output.
    drop(pair.slave);
    let reader = pair.master.try_clone_reader().map_err(|error| format!("Could not read the terminal: {error}"))?;
    Ok((pair.master, reader, child))
}

/// Keeps what the task prints. The receiver hears when nothing more can come.
fn keep(tasks: Weak<Tasks>, id: String, mut reader: Box<dyn Read + Send>) -> mpsc::Receiver<()> {
    let (done, read) = mpsc::channel();
    thread::spawn(move || {
        let (mut chunk, mut carried) = ([0; 8192], Vec::new());
        while let Ok(count @ 1..) = reader.read(&mut chunk) {
            let text = decode(&mut carried, &chunk[..count]);
            let Some(tasks) = tasks.upgrade() else { return };
            let mut state = tasks.state();
            let Some(shown) = state.shown.iter_mut().find(|shown| shown.task.id == id) else { return };
            shown.output.add(&text);
        }
        // Fails when nobody waits for it any more.
        let _ = done.send(());
    });
    read
}

/// A letter can be cut between two reads. Its first bytes wait for the others.
fn decode(carried: &mut Vec<u8>, piece: &[u8]) -> String {
    carried.extend_from_slice(piece);
    let mut text = String::new();
    loop {
        let problem = match std::str::from_utf8(carried) {
            Ok(rest) => {
                text.push_str(rest);
                carried.clear();
                return text;
            }
            Err(problem) => problem,
        };
        let valid = problem.valid_up_to();
        text.push_str(&String::from_utf8_lossy(&carried[..valid]));
        let Some(wrong) = problem.error_len() else {
            carried.drain(..valid);
            return text;
        };
        text.push(char::REPLACEMENT_CHARACTER);
        carried.drain(..valid + wrong);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_cut_between_two_reads_stays_whole() {
        let bytes = "a€🐙z".as_bytes();
        for cut in 0..bytes.len() {
            let mut carried = Vec::new();
            let text = decode(&mut carried, &bytes[..cut]) + &decode(&mut carried, &bytes[cut..]);
            assert_eq!(text, "a€🐙z", "{cut}");
        }
        assert_eq!(decode(&mut Vec::new(), b"a\xffb"), "a\u{fffd}b");
    }

    #[cfg(unix)]
    #[test]
    fn a_task_of_the_app_is_listed_once() {
        let tasks = Tasks::new(u32::MAX, "once".to_owned(), None, Arc::new(|_| {}));
        let id = tasks.run("sleep 20 & sleep 20", "", &std::env::temp_dir(), || {}).unwrap();
        for later in [0, 10_000, 20_000] {
            let machine = processes::Machine::look().unwrap();
            tasks.change(|state| state.look(&machine, now() + later));
        }
        let listed: Vec<_> = tasks.state().tasks().into_iter().map(|task| (task.id, task.status)).collect();
        assert_eq!(listed, [(id, Status::Running)]);
        assert_eq!(tasks.state().jobs.len(), 1);
        tasks.leave().end();
    }

    #[test]
    fn the_agent_reads_the_last_lines_without_colors() {
        let mut output = Printed::default();
        (1..=300).for_each(|line| output.add(&format!("\x1b[31m{line}\x1b[0m\r\n")));
        let lines = last_lines(&output);
        assert_eq!(lines.lines().count(), MOST_LINES);
        assert!(lines.starts_with("101\n") && lines.ends_with("\n300"), "{lines}");
    }
}
