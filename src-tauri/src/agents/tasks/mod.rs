//! What an agent leaves running after the call that started it, such as a server.
//! Some agents tell about it. For all of them, a look at the processes finds it.

pub mod app;
pub mod logs;
mod processes;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use logs::Logs;
use processes::{Machine, Member, Process, World};
use serde::Serialize;

use super::{codex::unwrap_shell, protocol::{Event, ToolKind}};

/// Every process of an agent inherits it, so that one that left its parent is still known.
pub const MARK: &str = "KRAKEN_SESSION_MARK";
const LOOK_TIME: Duration = Duration::from_millis(2500);
/// What ends together with its call takes a moment to do so.
const SETTLE_TIME: u64 = 1500;
/// How long the outcome of a task stays.
const KEEP_TIME: u64 = 12_000;
/// How long a task may take to end when it was asked to.
const PATIENCE: Duration = Duration::from_secs(3);
/// How long the word of the agent is awaited after the processes of a task ended.
const WORD_TIME: u64 = 10_000;
/// So many ended tasks of the app stay, for the agent to read.
const MOST_KEPT: usize = 16;
/// Not every task prints to a file.
const MOST_LOOKS: u8 = 3;
const LONGEST_TITLE: usize = 300;
const LONGEST_OUTPUT: usize = 256 * 1024;
/// They serve no page: SSH, databases, and the debugger of Node.
const NOT_FOR_BROWSERS: [u16; 9] = [22, 3306, 5432, 5433, 6379, 9229, 9230, 11211, 27017];
/// They stay to make the next call faster. Nobody started them on purpose.
const HELPERS: [&str; 10] =
    ["git", "ssh", "ssh-agent", "gpg-agent", "watchman", "sccache", "GradleDaemon", "KotlinCompileDaemon", "typescript-language-server", "tsserver.js"];
const SHELLS: [&str; 9] = ["sh", "bash", "zsh", "dash", "fish", "ksh", "pwsh", "powershell", "cmd"];

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Running,
    /// The user stops it.
    Stopping,
    Ended,
    Failed,
    Stopped,
}

/// One task as the page shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    /// The command.
    pub title: String,
    /// The subagent that started it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subagent: Option<String>,
    /// Both in milliseconds since 1970.
    pub started_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<u64>,
    /// The port of a server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    pub has_output: bool,
    pub status: Status,
}

/// What a task printed, as far as the agent tells it.
#[derive(Default)]
struct Printed {
    text: String,
    /// So many bytes before the text are forgotten.
    cut: usize,
}

impl Printed {
    fn add(&mut self, piece: &str) {
        self.text.push_str(piece);
        if self.text.len() > LONGEST_OUTPUT {
            let cut = self.text.ceil_char_boundary(self.text.len() - LONGEST_OUTPUT / 2);
            self.text.drain(..cut);
            self.cut += cut;
        }
    }

    fn last_lines(&self) -> String {
        let start = self.text.len().saturating_sub(processes::LAST_BYTES as usize);
        processes::readable(&self.text[self.text.ceil_char_boundary(start)..])
    }

    /// What came after a place, and the place after it.
    fn read_on(&self, from: Option<u64>) -> (Vec<u8>, u64) {
        let from = from.map_or(0, |from| usize::try_from(from).unwrap_or(usize::MAX));
        let start = from.saturating_sub(self.cut).min(self.text.len());
        (self.text.as_bytes()[start..].to_vec(), (self.cut + self.text.len()) as u64)
    }
}

/// What an agent itself says about its tasks.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// The call of a tool goes on in the background. `task` is what the agent calls it.
    Detached { tool: String, task: String, title: String },
    Output { tool: String, piece: String },
    Ended { task: String, status: Status, output: Option<PathBuf> },
}

/// A command that the agent waits for. What starts meanwhile belongs to it.
struct Run {
    tool: String,
    command: String,
    subagent: Option<String>,
    began: u64,
    ended: Option<u64>,
    output: Printed,
    /// The file an agent saves the output of a background command to, when it says so.
    file: Option<PathBuf>,
    /// What the agent got as the result of the call.
    result: String,
    /// The process that it became, when the agent tells that. OpenCode begins it in a service of its own.
    process: Option<u32>,
}

/// Processes that began with one call.
struct Job {
    members: Vec<Member>,
    tool: String,
    title: String,
    subagent: Option<String>,
    started: u64,
    /// When nobody waited for it any more.
    left_at: Option<u64>,
    /// `None` until it is known whether the user wants to see it.
    is_task: Option<bool>,
}

struct Shown {
    task: Task,
    tool: String,
    /// What the agent calls it, when it told about it.
    told: Option<String>,
    job: Option<u32>,
    /// Since when its processes are gone, while the agent has not said a word.
    gone_at: Option<u64>,
    file: Option<PathBuf>,
    /// How often the file was looked for.
    looks: u8,
    output: Printed,
    /// Better than nothing, when what it prints cannot be read.
    result: String,
    /// For one that the app runs itself.
    app: Option<app::App>,
    /// Out of the list of the user. The agent can still read it.
    is_gone: bool,
}

impl Shown {
    fn is_open(&self) -> bool {
        self.task.ended_at.is_none()
    }

    fn end(&mut self, status: Status, now: u64) {
        self.task.status = if self.task.status == Status::Stopping { Status::Stopped } else { status };
        self.task.ended_at = Some(now);
        self.job = None;
    }
}

#[derive(Default)]
struct State {
    /// The process id of the agent, which is also its group.
    agent: u32,
    mark: String,
    logs: Option<Logs>,
    /// What the agent calls it.
    session: String,
    runs: Vec<Run>,
    /// By their group, or by the first process when they are in the group of the agent.
    jobs: HashMap<u32, Job>,
    shown: Vec<Shown>,
    last_id: u32,
    /// The session ends, so that nothing new starts.
    is_closed: bool,
    /// Then something of the app's tasks can still run, also after the list is empty.
    has_run_app: bool,
}

/// The background tasks of one session of an agent.
pub struct Tasks {
    state: Mutex<State>,
    report: Arc<dyn Fn(Event) + Send + Sync>,
    /// A task of the app ended.
    ended: Condvar,
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(now.as_millis()).unwrap_or(u64::MAX)
}

/// The sessions to look after. One look serves them all.
static LOOKED_AFTER: Mutex<(Vec<Weak<Tasks>>, bool)> = Mutex::new((Vec::new(), false));

fn looked_after() -> MutexGuard<'static, (Vec<Weak<Tasks>>, bool)> {
    LOOKED_AFTER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ends when no session lives.
fn look_after_all() {
    loop {
        thread::sleep(LOOK_TIME);
        let sessions: Vec<_> = {
            let mut all = looked_after();
            all.0.retain(|tasks| tasks.strong_count() > 0);
            all.1 = !all.0.is_empty();
            if !all.1 {
                return;
            }
            all.0.iter().filter_map(Weak::upgrade).filter(|tasks| tasks.state().has_to_look()).collect()
        };
        // Nothing runs that could be a task, which is the usual case.
        if sessions.is_empty() {
            continue;
        }
        let Some(machine) = Machine::look() else { continue };
        sessions.iter().for_each(|tasks| tasks.change(|state| state.look(&machine, now())));
    }
}

impl Tasks {
    pub fn new(agent: u32, mark: String, logs: Option<Logs>, report: Arc<dyn Fn(Event) + Send + Sync>) -> Arc<Self> {
        let tasks = Arc::new(Self { state: Mutex::new(State { agent, mark, logs, ..State::default() }), report, ended: Condvar::new() });
        let mut all = looked_after();
        all.0.push(Arc::downgrade(&tasks));
        if !std::mem::replace(&mut all.1, true) {
            thread::spawn(look_after_all);
        }
        tasks
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reports the list when it is another one. With the lock, so that no older list comes later.
    fn change<T>(&self, work: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state();
        let before = state.tasks();
        let result = work(&mut state);
        let tasks = state.tasks();
        if tasks != before {
            (self.report)(Event::Tasks { of: None, tasks });
        }
        result
    }

    /// What the agent of the session does.
    pub fn watch(&self, event: &Event) {
        self.change(|state| state.watch(event, None, now()));
    }

    pub fn hear(&self, told: Told) {
        self.change(|state| state.hear(told, now()));
    }

    /// Stops a task. `ask` tells the agent to do it, and is false when the agent cannot.
    pub fn stop(self: &Arc<Self>, id: &str, ask: impl FnOnce(&str) -> Result<bool, String>) -> Result<(), String> {
        let told = self.change(|state| {
            let shown = state.shown.iter_mut().find(|shown| shown.task.id == id && shown.is_open())?;
            shown.task.status = Status::Stopping;
            Some(shown.told.clone())
        });
        // It has ended meanwhile.
        let Some(told) = told else { return Ok(()) };
        // Without the lock, because the session reports while it holds its own.
        let is_asked = told.map_or(Ok(false), |told| ask(&told))?;
        let (tasks, id) = (self.clone(), id.to_owned());
        thread::spawn(move || {
            if is_asked {
                thread::sleep(PATIENCE);
            }
            // Kept, because one whose parent has ended is not found again.
            let mut members = Vec::new();
            for is_forced in [false, true] {
                members.extend(tasks.reach(&id));
                processes::end(&members, tasks.state().agent, is_forced);
                thread::sleep(if is_forced { SETTLE } else { PATIENCE });
            }
            // The user can try once more.
            members.extend(tasks.reach(&id));
            let members = processes::living(&members);
            tasks.change(|state| {
                let Some(shown) = state.shown.iter_mut().find(|shown| shown.task.id == id && shown.is_open()) else { return };
                // Waiting for it tells how it ended.
                if shown.app.is_some() && members.is_empty() {
                    return;
                }
                if members.is_empty() && shown.job.is_some() { shown.end(Status::Stopped, now()) } else { shown.task.status = Status::Running }
            });
        });
        Ok(())
    }

    /// The processes of a task. Those of the app are looked for again, because a look can be seconds old.
    fn reach(&self, id: &str) -> Vec<Member> {
        let (mut members, app) = {
            let state = self.state();
            let shown = state.shown.iter().find(|shown| shown.task.id == id && shown.is_open());
            let app = shown.and_then(|shown| shown.app.as_ref());
            (state.members_of(id), app.map(|app| (app.leader, format!("{}{id}", app::session_mark(&state.mark)))))
        };
        if let Some((leader, mark)) = app {
            members.extend(processes::family(Some(leader), Some(&mark)));
        }
        members
    }

    /// The last lines that a task printed.
    pub fn output(&self, id: &str) -> Result<String, String> {
        let state = self.state();
        let shown = state.shown.iter().find(|shown| shown.task.id == id).ok_or("This task is over.")?;
        match shown.file.clone() {
            Some(file) => {
                drop(state);
                processes::last_lines(&file)
            }
            None => Ok(shown.output.last_lines()),
        }
    }

    /// The session ends, and nothing that it started stays. Returns what has to end.
    pub fn leave(&self) -> Leftover {
        let (mark, leaders) = {
            let mut state = self.state();
            state.is_closed = true;
            if !state.has_to_look() && !state.has_run_app {
                return Leftover::default();
            }
            let open = state.shown.iter().filter(|shown| shown.is_open());
            let leaders: Vec<_> = open.filter_map(|shown| shown.app.as_ref()).inspect(|app| app.end_there()).map(|app| app.leader).collect();
            (state.has_run_app.then(|| app::session_mark(&state.mark)), leaders)
        };
        // Also what left the group of its task, such as a server that put itself in the background.
        let mut app = mark.map_or_else(Vec::new, |mark| processes::marked(&mark));
        app.extend(leaders.into_iter().flat_map(|leader| processes::family(Some(leader), None)));
        let machine = Machine::look();
        let left = self.change(|state| {
            let now = now();
            if let Some(machine) = &machine {
                state.look(machine, now);
            }
            let jobs = state.jobs.values().filter(|job| job.is_task != Some(false));
            let members = jobs.flat_map(|job| job.members.clone()).chain(app).collect();
            let left = Leftover { members, agent: state.agent };
            state.shown.iter_mut().filter(|shown| shown.is_open()).for_each(|shown| {
                shown.task.status = Status::Stopping;
                shown.end(Status::Stopped, now);
            });
            state.runs.clear();
            state.jobs.clear();
            processes::end(&left.members, left.agent, false);
            left
        });
        self.ended.notify_all();
        left
    }

    /// Nothing is told about this session any more.
    pub fn forget(&self) {
        self.change(|state| state.shown.clear());
    }
}

/// Reads on what a task prints, for a terminal. Does not keep the session alive.
pub struct Follower {
    tasks: Weak<Tasks>,
    id: String,
    at: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    Printed(Vec<u8>),
    Nothing,
    /// Nothing, and it is not known where the output goes.
    Unknown,
    Over(Status),
}

impl Follower {
    pub fn new(tasks: &Arc<Tasks>, id: String) -> Self {
        Self { tasks: Arc::downgrade(tasks), id, at: None }
    }

    /// The command, and when it began in milliseconds since 1970.
    pub fn about(&self) -> Option<(String, u64)> {
        let tasks = self.tasks.upgrade()?;
        let state = tasks.state();
        let shown = state.shown.iter().find(|shown| shown.task.id == self.id)?;
        let command = shown.app.as_ref().map_or(&shown.task.title, |app| &app.command);
        Some((command.clone(), shown.task.started_at))
    }

    pub fn next(&mut self) -> Result<Next, String> {
        let Some(tasks) = self.tasks.upgrade() else { return Ok(Next::Over(Status::Ended)) };
        let state = tasks.state();
        let Some(shown) = state.shown.iter().find(|shown| shown.task.id == self.id) else {
            return Ok(Next::Over(Status::Ended));
        };
        let (status, is_open, file) = (shown.task.status, shown.is_open(), shown.file.clone());
        let is_known = file.is_some() || !shown.output.text.is_empty();
        let (bytes, at) = match file {
            Some(file) => {
                drop(state);
                processes::read_on(&file, self.at)?
            }
            None => shown.output.read_on(self.at),
        };
        // Until there is something, it can still turn out to be in a file.
        if at > 0 {
            self.at = Some(at);
        }
        Ok(match bytes.is_empty() {
            false => Next::Printed(bytes),
            true if is_open && is_known => Next::Nothing,
            true if is_open => Next::Unknown,
            true => Next::Over(status),
        })
    }
}

const SETTLE: Duration = Duration::from_millis(SETTLE_TIME);
/// How long the outcomes stay after the end of the session.
pub const FAREWELL: Duration = Duration::from_millis(KEEP_TIME);

/// What a session leaves behind.
#[derive(Default)]
pub struct Leftover {
    members: Vec<Member>,
    agent: u32,
}

impl Leftover {
    /// Ends those that did not when they were asked to.
    pub fn end(&self) {
        if !self.members.is_empty() {
            processes::end(&self.members, self.agent, true);
        }
    }
}

impl State {
    fn has_to_look(&self) -> bool {
        !self.runs.is_empty() || self.shown.iter().any(|shown| !shown.is_gone) || self.jobs.values().any(|job| job.is_task != Some(false))
    }

    fn tasks(&self) -> Vec<Task> {
        self.shown.iter().filter(|shown| !shown.is_gone).map(|shown| shown.task.clone()).collect()
    }

    fn members_of(&self, id: &str) -> Vec<Member> {
        let shown = self.shown.iter().find(|shown| shown.task.id == id && shown.is_open());
        shown.and_then(|shown| self.jobs.get(&shown.job?)).map(|job| job.members.clone()).unwrap_or_default()
    }

    fn watch(&mut self, event: &Event, subagent: Option<&str>, now: u64) {
        match event {
            Event::Session { id } if subagent.is_none() => self.session.clone_from(id),
            Event::ToolStart { id, kind: ToolKind::Run, target } => match self.runs.iter_mut().find(|run| run.tool == *id) {
                Some(run) => run.command.clone_from(target),
                None => self.runs.push(Run {
                    tool: id.clone(),
                    command: target.clone(),
                    subagent: subagent.map(str::to_owned),
                    began: now,
                    ended: None,
                    output: Printed::default(),
                    file: None,
                    result: String::new(),
                    process: None,
                }),
            },
            Event::ToolEnd { id, output, .. } => {
                let file = output.as_ref().and_then(|preview| output_file(&preview.output));
                self.runs.iter_mut().filter(|run| run.tool == *id).for_each(|run| {
                    run.ended = Some(now);
                    run.process = output.as_ref().and_then(|preview| process_in(&preview.output));
                    run.result = output.as_ref().map(|preview| preview.output.clone()).unwrap_or_default();
                    if file.is_some() {
                        run.file = file.clone();
                    }
                });
                // Claude tells about the task first, and then where its output goes.
                if let Some(shown) = self.shown.iter_mut().find(|shown| shown.tool == *id && shown.is_open() && file.is_some()) {
                    shown.file = file;
                    shown.task.has_output = true;
                }
            }
            Event::SubagentWork { id, work } => self.watch(work, Some(id), now),
            Event::Done | Event::Failed { .. } | Event::Exited { .. } => {
                self.runs.iter_mut().for_each(|run| run.ended = run.ended.or(Some(now)));
            }
            _ => {}
        }
    }

    fn hear(&mut self, told: Told, now: u64) {
        match told {
            Told::Detached { tool, task, title } => {
                if self.shown.iter().any(|shown| shown.told.as_ref() == Some(&task) && shown.is_open()) {
                    return;
                }
                let run = self.runs.iter_mut().find(|run| run.tool == tool);
                let (title, subagent, output, began, file) = match run {
                    Some(run) => {
                        run.ended = run.ended.or(Some(now));
                        // Only a command says more than the words of the agent.
                        let is_command = run.command.contains([' ', '/', '.']);
                        let title = if is_command || title.is_empty() { run.command.clone() } else { title };
                        (title, run.subagent.clone(), std::mem::take(&mut run.output), run.began, run.file.clone())
                    }
                    None => (title, None, Printed::default(), now, None),
                };
                self.show(&title, subagent, began, tool, Some(task));
                if let Some(shown) = self.shown.last_mut() {
                    shown.task.has_output = !output.text.is_empty() || file.is_some();
                    shown.output = output;
                    shown.file = file;
                }
            }
            Told::Output { tool, piece } => {
                let shown = self.shown.iter_mut().find(|shown| shown.tool == tool && shown.told.is_some());
                let output = match shown {
                    Some(shown) => {
                        shown.task.has_output = true;
                        &mut shown.output
                    }
                    None => match self.runs.iter_mut().find(|run| run.tool == tool) {
                        Some(run) => &mut run.output,
                        None => return,
                    },
                };
                output.add(&piece);
            }
            Told::Ended { task, status, output } => {
                let Some(shown) = self.shown.iter_mut().find(|shown| shown.told.as_ref() == Some(&task) && shown.is_open())
                else {
                    return;
                };
                let job = shown.job;
                shown.end(status, now);
                shown.file = shown.file.take().or(output.filter(|path| path.is_file()));
                shown.task.has_output |= shown.file.is_some();
                // What it left behind is a task of its own.
                if let Some(job) = job.and_then(|job| self.jobs.get_mut(&job)) {
                    job.left_at = Some(now);
                    job.is_task = None;
                }
            }
        }
    }

    fn show(&mut self, title: &str, subagent: Option<String>, started_at: u64, tool: String, told: Option<String>) {
        self.last_id += 1;
        let task = Task {
            id: self.last_id.to_string(),
            title: short(title),
            subagent,
            started_at,
            ended_at: None,
            port: None,
            has_output: false,
            status: Status::Running,
        };
        self.shown.push(Shown { task, tool, told, job: None, gone_at: None, file: None, looks: 0, output: Printed::default(), result: String::new(), app: None, is_gone: false });
    }

    /// Finds what runs now.
    fn look(&mut self, world: &dyn World, now: u64) {
        self.find_jobs(world, now);
        for (key, job) in &mut self.jobs {
            // The agent told about it already.
            let is_same = |shown: &&mut Shown| shown.is_open() && shown.told.is_some() && shown.tool == job.tool;
            if let Some(shown) = self.shown.iter_mut().filter(|shown| shown.job.is_none()).find(is_same)
                && job.left_at.is_none()
            {
                shown.job = Some(*key);
                job.is_task = Some(true);
            }
        }
        self.show_jobs(world, now);
        for shown in self.shown.iter_mut().filter(|shown| shown.is_open()) {
            let Some(key) = shown.job else { continue };
            let Some(job) = self.jobs.get(&key) else {
                // Waiting for it tells how it ended.
                if shown.app.is_some() {
                    continue;
                }
                // The agent can say how it ended.
                let gone_at = *shown.gone_at.get_or_insert(now);
                if shown.told.is_none() || now.saturating_sub(gone_at) >= WORD_TIME {
                    shown.end(Status::Ended, now);
                }
                continue;
            };
            let ports = job.members.iter().filter_map(|member| world.ports().get(&member.id)).flatten();
            shown.task.port = ports.filter(|port| !NOT_FOR_BROWSERS.contains(port)).min().copied();
            if shown.file.is_none() && shown.output.text.is_empty() && shown.looks < MOST_LOOKS {
                shown.looks += 1;
                let command = logs::Command { session: &self.session, tool: &shown.tool, title: &shown.task.title, members: &job.members };
                let own = self.logs.as_ref().and_then(|logs| logs.find(&command));
                shown.file = own.or_else(|| job.members.iter().find_map(|member| world.output(member.id)));
                if shown.file.is_none() && shown.looks == MOST_LOOKS {
                    shown.output.add(&shown.result);
                }
                shown.task.has_output = shown.file.is_some() || !shown.output.text.is_empty();
            }
        }
        let is_old = |shown: &Shown| shown.task.ended_at.is_some_and(|ended| now.saturating_sub(ended) >= KEEP_TIME);
        self.shown.iter_mut().filter(|shown| shown.app.is_some() && is_old(shown)).for_each(|shown| shown.is_gone = true);
        self.shown.retain(|shown| shown.app.is_some() || !is_old(shown));
        let mut extra = self.shown.iter().filter(|shown| shown.is_gone).count().saturating_sub(MOST_KEPT);
        self.shown.retain(|shown| {
            // The agent still has to hear of the others.
            let is_heard = shown.task.status == Status::Stopped || shown.app.as_ref().is_some_and(|app| app.is_read || app.is_told);
            let is_dropped = shown.is_gone && is_heard && extra > 0;
            extra -= usize::from(is_dropped);
            !is_dropped
        });
        self.runs.retain(|run| run.ended.is_none_or(|ended| now.saturating_sub(ended) < SETTLE_TIME));
    }

    /// Sorts the processes of the agent into jobs. A process belongs to the
    /// agent when one of its ancestors does, or when it has the mark.
    fn find_jobs(&mut self, world: &dyn World, now: u64) {
        let processes = world.processes();
        let member = |id: u32, process: &Process| Member { id, started: process.started };
        let mut known: HashMap<Member, u32> =
            self.jobs.iter().flat_map(|(key, job)| job.members.iter().map(|member| (*member, *key))).collect();
        self.jobs.values_mut().for_each(|job| job.members.clear());
        // The first ones first, so that a job is there before what it started.
        let mut order: Vec<_> = processes.iter().collect();
        order.sort_by_key(|(id, process)| (process.started, **id));
        for (&id, process) in order {
            let mut path = vec![(id, process)];
            let key = loop {
                let &(first, top) = path.last().expect("it begins with one");
                if first == self.agent {
                    break None;
                }
                if self.is_named(world, first, top, now) {
                    break self.begin_job(world, first, top, now);
                }
                if let Some(key) = known.get(&member(first, top)) {
                    break Some(*key);
                }
                match processes.get(&top.parent) {
                    // The parents of a process can never be in a circle, but the list was not read at one moment.
                    Some(parent) if top.parent > 1 && path.len() < 64 => path.push((top.parent, parent)),
                    // Its parent is gone. A shell in the background leaves its group behind.
                    _ if self.jobs.contains_key(&top.group) => break Some(top.group),
                    _ if self.run_at(top.started, now).is_some()
                        && world.has_mark(first, &format!("{MARK}={}", self.mark)) =>
                    {
                        break self.begin_job(world, first, top, now);
                    }
                    _ => break None,
                }
            };
            let key = key.or_else(|| {
                // The oldest one that began with a call. What was there before is the agent itself, or its servers.
                let position = path.iter().rposition(|(first, _)| *first == self.agent)?;
                let below = path[..position].iter().rev();
                let mut started = below.filter(|(_, process)| self.run_at(process.started, now).is_some());
                let &(top, process) = started.find(|(first, _)| !is_waiting_shell(&world.command(*first)))?;
                self.begin_job(world, top, process, now)
            });
            if let Some(key) = key
                && let Some(job) = self.jobs.get_mut(&key)
            {
                job.members.push(member(id, process));
                known.insert(member(id, process), key);
            }
        }
        self.jobs.retain(|_, job| !job.members.is_empty());
    }

    /// Whether an agent told that this process is its command. Any output can say
    /// that, so it must also have begun with the call, run the command, and have
    /// a group of its own, which is what ends with it.
    fn is_named(&self, world: &dyn World, id: u32, process: &Process, now: u64) -> bool {
        let mut runs = self.runs.iter().filter(|run| run.process == Some(id) && process.group == id);
        runs.any(|run| is_during(run, process.started, now) && says(&run.command, &world.command(id)))
    }

    /// The call during which something began.
    fn run_at(&self, started: u64, now: u64) -> Option<&Run> {
        self.runs.iter().find(|run| is_during(run, started, now))
    }

    fn begin_job(&mut self, world: &dyn World, first: u32, process: &Process, now: u64) -> Option<u32> {
        let key = if process.group == self.agent || process.group == 0 { first } else { process.group };
        if !self.jobs.contains_key(&key) {
            let command = world.command(first);
            let runs: Vec<_> = self.runs.iter().filter(|run| is_during(run, process.started, now)).collect();
            let is_free = |run: &&&Run| self.jobs.values().all(|job| job.tool != run.tool);
            let is_named = |run: &&&Run| says(&run.command, &command);
            // Several calls can run at the same time, also with the same command.
            let run = runs.iter().filter(is_named).find(is_free);
            let run = run.or_else(|| runs.iter().find(is_named)).or_else(|| runs.last())?;
            let (tool, title, subagent) = (run.tool.clone(), run.command.clone(), run.subagent.clone());
            let started = process.started * 1000;
            self.jobs.insert(key, Job { members: Vec::new(), tool, title, subagent, started, left_at: None, is_task: None });
        }
        Some(key)
    }

    /// Shows the jobs that outlived their call.
    fn show_jobs(&mut self, world: &dyn World, now: u64) {
        let mut found = Vec::new();
        for (&key, job) in self.jobs.iter_mut().filter(|(_, job)| job.is_task.is_none()) {
            let run = self.runs.iter().find(|run| run.tool == job.tool);
            let left_at = job.left_at.or(run.map_or(Some(0), |run| run.ended));
            if left_at.is_none_or(|left_at| now.saturating_sub(left_at) < SETTLE_TIME) {
                continue;
            }
            let is_task = is_task(world, job, self.agent);
            job.is_task = Some(is_task);
            if is_task {
                found.push((key, job.title.clone(), job.subagent.clone(), job.started, job.tool.clone()));
            }
        }
        found.sort_by_key(|(_, _, _, started, _)| *started);
        for (key, title, subagent, started, tool) in found {
            let run = self.runs.iter().find(|run| run.tool == tool);
            let (file, result) = run.map(|run| (run.file.clone(), run.result.clone())).unwrap_or_default();
            self.show(&title, subagent, started, tool, None);
            if let Some(shown) = self.shown.last_mut() {
                shown.job = Some(key);
                shown.file = file;
                shown.result = result;
                shown.task.has_output = shown.file.is_some();
            }
        }
    }
}

/// The file that an agent saves the output of a background command to, when it says so.
fn output_file(text: &str) -> Option<PathBuf> {
    // Claude ends the sentence after it, and the others the line.
    let rest = ["being written to: ", "is streaming to: ", "saved to "].iter().find_map(|words| Some(text.split_once(words)?.1))?;
    let line = rest.lines().next()?.trim();
    let sentence = line.split_once(". ").map_or(line, |(path, _)| path);
    [line, sentence].iter().map(PathBuf::from).find(|path| path.is_file())
}

/// The process of a command that OpenCode moved to the background.
fn process_in(text: &str) -> Option<u32> {
    let rest = text.strip_prefix("Command moved to the background")?;
    rest.lines().find_map(|line| line.strip_prefix("PID: "))?.trim().parse().ok()
}

/// The start of a process is only known to the second.
fn is_during(run: &Run, started: u64, now: u64) -> bool {
    let started = started * 1000;
    started + 1999 >= run.began && started <= run.ended.unwrap_or(now) + 1000
}

fn name_of(command: &[String]) -> &str {
    let program = command.first().map(String::as_str).unwrap_or_default();
    let name = program.rsplit(['/', '\\']).next().unwrap_or_default();
    name.trim_start_matches('-').trim_end_matches(".exe")
}

fn is_shell(command: &[String]) -> bool {
    SHELLS.contains(&name_of(command))
}

/// Has a command in its arguments, such as `sh -lc 'npm run dev'`.
fn has_command(command: &[String]) -> bool {
    let is_flag = |word: &String| (word.starts_with('-') && !word.starts_with("--") && word.ends_with('c')) || word == "/c";
    command.iter().skip(1).any(|word| is_flag(word) || word.eq_ignore_ascii_case("-command"))
}

/// A shell that an agent keeps for all of its commands.
fn is_waiting_shell(command: &[String]) -> bool {
    is_shell(command) && !has_command(command) && command.iter().skip(1).all(|word| word.starts_with('-'))
}

/// Whether a command that the agent gave is what a process runs. A shell puts
/// quotes around it, or lets the last program take its place.
fn says(asked: &str, command: &[String]) -> bool {
    let plain = |text: &str| text.chars().filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '\\')).collect::<String>();
    let (asked, words) = (plain(asked), plain(&command.get(1..).unwrap_or_default().concat()));
    if asked.is_empty() || command.is_empty() {
        return false;
    }
    let name = name_of(command).to_lowercase();
    words.contains(&asked) || (asked.contains(&words) && (words.len() >= 6 || asked.to_lowercase().contains(&name)))
}

/// Not a server of tools, a language server, or another helper of the agent.
fn is_task(world: &dyn World, job: &Job, agent: u32) -> bool {
    let processes = world.processes();
    // The first one, or what is left when it ended.
    let Some(first) = job.members.first() else { return false };
    let command = world.command(first.id);
    let is_helper = |word: &str| HELPERS.contains(&word);
    let last_word = |word: &String| is_helper(word.rsplit(['/', '.']).next().unwrap_or_default());
    if is_helper(name_of(&command)) || command.iter().skip(1).any(last_word) {
        return false;
    }
    let parent = processes.get(&first.id).map_or(0, |process| process.parent);
    let has_left = parent <= 1 || !processes.contains_key(&parent);
    let has_port = || job.members.iter().any(|member| world.ports().contains_key(&member.id));
    has_left || is_shell(&command) || says(&job.title, &command) || (parent == agent && has_port())
}

/// The command alone, without the way to its folder.
fn short(title: &str) -> String {
    let title = unwrap_shell(title).split_whitespace().collect::<Vec<_>>().join(" ");
    let rest = title.strip_prefix("cd ").and_then(|rest| rest.split_once("&& ")).map(|(_, rest)| rest.to_owned());
    rest.filter(|rest| !rest.is_empty()).unwrap_or(title).chars().take(LONGEST_TITLE).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: u32 = 100;

    /// Processes as the test wants them: id, parent, group, start, command.
    #[derive(Default)]
    struct Fake {
        processes: HashMap<u32, Process>,
        commands: HashMap<u32, Vec<String>>,
        ports: HashMap<u32, Vec<u16>>,
        marked: Vec<u32>,
    }

    impl Fake {
        fn new(processes: &[(u32, u32, u32, u64, &[&str])]) -> Self {
            let mut world = Self::default();
            for &(id, parent, group, started, command) in processes {
                world.processes.insert(id, Process { parent, group, started });
                world.commands.insert(id, command.iter().map(|word| (*word).to_owned()).collect());
            }
            world
        }
    }

    impl World for Fake {
        fn processes(&self) -> &HashMap<u32, Process> {
            &self.processes
        }
        fn command(&self, id: u32) -> Vec<String> {
            self.commands[&id].clone()
        }
        fn has_mark(&self, id: u32, mark: &str) -> bool {
            mark == "KRAKEN_SESSION_MARK=m" && self.marked.contains(&id)
        }
        fn ports(&self) -> &HashMap<u32, Vec<u16>> {
            &self.ports
        }
        fn output(&self, _id: u32) -> Option<PathBuf> {
            None
        }
    }

    fn start(id: &str, target: &str) -> Event {
        Event::ToolStart { id: id.into(), kind: ToolKind::Run, target: target.into() }
    }

    fn end(id: &str) -> Event {
        Event::ToolEnd { id: id.into(), failed: false, output: None }
    }

    /// One call, from second 10 to second 12.
    fn after(command: &str) -> State {
        let mut state = State { agent: AGENT, mark: "m".into(), ..State::default() };
        state.watch(&start("t", command), None, 10_000);
        state.watch(&end("t"), None, 12_000);
        state
    }

    fn titles(state: &State) -> Vec<(String, Status, Option<u16>)> {
        state.tasks().into_iter().map(|task| (task.title, task.status, task.port)).collect()
    }

    const CLAUDE: (u32, u32, u32, u64, &[&str]) = (AGENT, 50, AGENT, 1, &["claude"]);

    #[test]
    fn shows_what_outlived_its_call() {
        let mut world = Fake::new(&[
            CLAUDE,
            (50, 1, 50, 1, &["KrakenCode"]),
            (101, 100, 100, 1, &["node", "/x/mcp.js"]),
            (102, 100, 100, 11, &["/x/kraken-code", "agent-bridge"]),
            (103, 100, 103, 11, &["node", "late-mcp.js"]),
            (104, 101, 104, 11, &["Chrome", "--headless"]),
            (110, 100, 110, 11, &["/bin/zsh", "-c", "source x && eval 'npm run dev' < /dev/null"]),
            (111, 110, 110, 11, &["node", "vite"]),
            (112, 111, 110, 20, &["esbuild"]),
            (120, 1, 120, 11, &["Safari"]),
        ]);
        world.ports.insert(111, vec![5432, 5173]);
        world.ports.insert(104, vec![9222]);
        let mut state = after("cd /app/web && npm run dev");
        state.look(&world, 12_100);
        assert!(titles(&state).is_empty(), "it could still end with its call");
        state.look(&world, 14_000);
        assert_eq!(titles(&state), [("npm run dev".into(), Status::Running, Some(5173))]);
        assert_eq!(state.tasks()[0].started_at, 11_000);

        // Its shell and the agent's call are gone, and a child came later.
        world.processes.remove(&110);
        world.processes.get_mut(&111).unwrap().parent = 1;
        world.processes.insert(130, Process { parent: 111, group: 130, started: 60 });
        state.look(&world, 61_000);
        assert_eq!(titles(&state).len(), 1);
        assert_eq!(state.members_of("1").len(), 3);

        for id in [111, 112, 130] {
            world.processes.remove(&id);
        }
        // The same ids, used again by programs of the user.
        world.processes.insert(111, Process { parent: 1, group: 111, started: 70 });
        state.look(&world, 71_000);
        assert_eq!(titles(&state), [("npm run dev".into(), Status::Ended, Some(5173))]);
        assert!(state.members_of("1").is_empty());
        state.look(&world, 84_000);
        assert!(titles(&state).is_empty() && !state.has_to_look());
    }

    #[test]
    fn finds_what_left_its_parent() {
        let mut world = Fake::new(&[
            CLAUDE,
            (200, 1, 200, 11, &["python3", "-m", "http.server"]),
            (201, 1, 201, 11, &["python3", "-m", "http.server"]),
            (202, 1, 202, 11, &["git", "fsmonitor--daemon"]),
            (203, 1, 203, 30, &["python3", "-m", "http.server"]),
        ]);
        world.marked = vec![200, 202, 203];
        let mut state = after("nohup python3 -m http.server &");
        state.look(&world, 14_000);
        assert_eq!(titles(&state).len(), 1, "not the one of the user, not a helper, and not one that no call began");
        assert_eq!(state.members_of("1"), [Member { id: 200, started: 11 }]);
    }

    #[test]
    fn takes_the_process_that_the_agent_names() {
        let service = (27, 1, 27, 1, &["opencode", "serve"] as &[&str]);
        let world = Fake::new(&[
            CLAUDE,
            service,
            (500, 27, 500, 11, &["/bin/zsh", "-c", "npm run dev"]),
            (501, 500, 500, 11, &["node", "vite"]),
            (600, 1, 600, 11, &["Safari"]),
            (700, 27, 27, 11, &["/bin/zsh", "-c", "npm run dev"]),
        ]);
        let found = |id: u32| {
            let mut state = State { agent: AGENT, mark: "m".into(), ..State::default() };
            state.watch(&start("t", "npm run dev"), None, 10_000);
            let output = format!("Command moved to the background (shell ID: sh_1).\nPID: {id}\nOutput is streaming to: /x\n");
            let output = Some(super::super::protocol::Preview { output, language: None });
            state.watch(&Event::ToolEnd { id: "t".into(), failed: false, output }, None, 12_000);
            state.look(&world, 14_000);
            state.members_of("1").iter().map(|member| member.id).collect::<Vec<_>>()
        };
        assert_eq!(found(500), [500, 501]);
        assert!(found(600).is_empty(), "not what the call began");
        assert!(found(700).is_empty(), "its group is that of the service");
    }

    #[test]
    fn a_shell_that_waits_for_commands_is_no_task() {
        let mut world = Fake::new(&[CLAUDE, (300, 100, 100, 11, &["-zsh", "-i"])]);
        let mut state = after("ls");
        state.look(&world, 14_000);
        assert!(titles(&state).is_empty());
        state.watch(&start("u", "sleep 900 &"), None, 20_000);
        state.watch(&end("u"), None, 21_000);
        world.processes.insert(301, Process { parent: 300, group: 301, started: 20 });
        world.commands.insert(301, vec!["sleep".into(), "900".into()]);
        state.look(&world, 23_000);
        assert_eq!(titles(&state), [("sleep 900 &".into(), Status::Running, None)]);
    }

    #[test]
    fn the_word_of_the_agent_and_the_processes_are_one_task() {
        let told = |tool: &str| Told::Detached { tool: tool.into(), task: format!("task-{tool}"), title: "Serve".into() };
        let mut state = State { agent: AGENT, mark: "m".into(), ..State::default() };
        let inner = Event::SubagentWork { id: "s".into(), work: Box::new(start("u", "npm run api")) };
        state.watch(&start("t", "npm run dev"), None, 10_000);
        state.watch(&inner, None, 10_000);
        state.hear(Told::Output { tool: "t".into(), piece: "ready".into() }, 11_000);
        state.hear(told("t"), 11_000);
        state.hear(told("u"), 11_000);
        state.hear(told("t"), 11_000);
        let world = Fake::new(&[
            CLAUDE,
            (400, 100, 400, 11, &["sh", "-c", "npm run api"]),
            (401, 100, 401, 11, &["sh", "-c", "npm run dev"]),
        ]);
        state.look(&world, 14_000);
        let tasks = state.tasks();
        assert_eq!(tasks.iter().map(|task| task.title.as_str()).collect::<Vec<_>>(), ["npm run dev", "npm run api"]);
        assert_eq!((tasks[0].has_output, tasks[1].subagent.as_deref()), (true, Some("s")));
        assert_eq!((state.members_of("1")[0].id, state.members_of("2")[0].id), (401, 400));

        state.shown[0].task.status = Status::Stopping;
        state.hear(Told::Ended { task: "task-t".into(), status: Status::Failed, output: None }, 20_000);
        assert_eq!(state.tasks()[0].status, Status::Stopped, "the user wanted it");
        // Without a word of the agent, the processes decide.
        let empty = Fake::new(&[CLAUDE]);
        state.look(&empty, 21_000);
        assert_eq!(state.tasks()[1].status, Status::Running);
        state.look(&empty, 33_000);
        let last = state.tasks();
        assert_eq!((last.len(), last[0].status), (1, Status::Ended));
    }

    #[test]
    fn knows_the_command_behind_a_shell() {
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
        assert!(says("echo 'a b'; ls", &words(&["/bin/zsh", "-c", r#"eval 'echo '"'"'a b'"'"'; ls' < /dev/null"#])));
        assert!(says("python3 -m http.server 8765", &words(&["/x/MacOS/Python", "-m", "http.server", "8765"])));
        assert!(says("sleep 9", &words(&["sleep", "9"])));
        assert!(!says("playwright: open", &words(&["node", "/x/mcp.js"])));
        assert_eq!(short("cd /a/b && npm run dev"), "npm run dev");
        assert_eq!(processes::readable("\x1b[32mready\x1b[0m\r\n10%\r100%\n"), "ready\n100%");
    }

    #[test]
    fn reads_the_output_file_that_the_agent_names() {
        let path = std::env::temp_dir().join(format!("kraken-task-named-{}.txt", std::process::id()));
        std::fs::write(&path, "ready\n").unwrap();
        let text = format!(
            "Chunk ID: aabbbf\nWall time: 2.0016 seconds\nProcess running with session ID 47095 (poll with write_stdin(session_id=47095), kill with kill_exec(session_id=47095)); all of its output, including the exit code when it ends, is being saved to {}\nOriginal token count: 7\nOutput:\n[04:32:09] demo tick 1/30\n",
            path.display()
        );
        assert_eq!(output_file(&text), Some(path.clone()));
        let claude = format!("Command running in background with ID: b1. Output is being written to: {}. You will be notified when it completes.", path.display());
        assert_eq!(output_file(&claude), Some(path.clone()));
        let opencode = format!("PID: 5\nOutput is streaming to: {}\nYou will be notified", path.display());
        assert_eq!(output_file(&opencode), Some(path.clone()));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_task_keeps_the_output_file_from_its_call() {
        let path = std::env::temp_dir().join(format!("kraken-task-output-{}.txt", std::process::id()));
        std::fs::write(&path, "ready\n").unwrap();
        let mut state = State { agent: AGENT, mark: "m".into(), ..State::default() };
        state.watch(&start("t", "npm run dev"), None, 10_000);
        state.watch(
            &Event::ToolEnd {
                id: "t".into(),
                failed: false,
                output: Some(super::super::protocol::Preview {
                    output: format!("saved to {}", path.display()),
                    language: None,
                }),
            },
            None,
            12_000,
        );
        let world = Fake::new(&[CLAUDE, (110, 100, 110, 11, &["/bin/zsh", "-c", "npm run dev"])]);
        state.look(&world, 14_000);
        let task = state.tasks().into_iter().next().unwrap();
        assert!(task.has_output);
        let file = state.shown[0].file.as_ref().unwrap();
        assert_eq!(processes::last_lines(file).unwrap(), "ready");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn follows_what_a_task_prints() {
        let path = std::env::temp_dir().join(format!("kraken-task-follow-{}.txt", std::process::id()));
        let tasks = Tasks::new(AGENT, "m".into(), None, Arc::new(|_| {}));
        tasks.watch(&start("t", "npm run dev"));
        tasks.hear(Told::Detached { tool: "t".into(), task: "b".into(), title: "Serve".into() });
        let mut follower = Follower::new(&tasks, "1".into());
        assert_eq!(follower.about().unwrap().0, "npm run dev");
        assert_eq!(follower.next(), Ok(Next::Unknown));

        // Claude names the file after it told about the task.
        std::fs::write(&path, "one\n").unwrap();
        let said = format!("Output is being written to: {}. You will be notified", path.display());
        let output = Some(super::super::protocol::Preview { output: said, language: None });
        tasks.watch(&Event::ToolEnd { id: "t".into(), failed: false, output });
        assert!(tasks.state().tasks()[0].has_output);
        assert_eq!(follower.next(), Ok(Next::Printed(b"one\n".to_vec())));
        assert_eq!(follower.next(), Ok(Next::Nothing));
        std::fs::write(&path, "one\ntwo\n").unwrap();
        tasks.hear(Told::Ended { task: "b".into(), status: Status::Failed, output: None });
        assert_eq!(follower.next(), Ok(Next::Printed(b"two\n".to_vec())));
        assert_eq!(follower.next(), Ok(Next::Over(Status::Failed)));
        std::fs::remove_file(&path).unwrap();
        tasks.forget();
        assert_eq!(follower.next(), Ok(Next::Over(Status::Ended)));
    }

    #[test]
    fn reads_on_after_a_part_is_forgotten() {
        let mut printed = Printed::default();
        printed.add("ab");
        assert_eq!(printed.read_on(None), (b"ab".to_vec(), 2));
        printed.add("c");
        assert_eq!(printed.read_on(Some(2)), (b"c".to_vec(), 3));
        printed.add(&"x".repeat(LONGEST_OUTPUT));
        assert!(printed.cut > 3);
        assert_eq!(printed.read_on(Some(3)), (printed.text.clone().into_bytes(), LONGEST_OUTPUT as u64 + 3));
    }

    /// A server that the test starts itself, in the way of an agent.
    #[cfg(unix)]
    #[test]
    fn finds_and_stops_a_real_tree() {
        use std::{os::unix::process::CommandExt, process::{Command, Stdio}, sync::mpsc::channel};

        let output = std::env::temp_dir().join(format!("kraken-task-{}.log", std::process::id()));
        // The stand-in for the agent starts a command in a group of its own, which ignores a polite request.
        let script = r#"
import os, subprocess, sys, time
time.sleep(1)
job = 'echo begun; trap "" TERM; sleep 987 & sleep 986; sleep 985'
subprocess.Popen(["/bin/sh", "-c", job], stdout=open(sys.argv[1], "w"), start_new_session=True)
time.sleep(60)
"#;
        let mut agent = Command::new("python3");
        agent.args(["-c", script]).arg(&output).env(MARK, "real").stdin(Stdio::null()).process_group(0);
        let mut agent = agent.spawn().unwrap();
        let (sender, events) = channel();
        let sender = Mutex::new(sender);
        let report = Arc::new(move |event| drop(sender.lock().unwrap().send(event)));
        let tasks = Tasks::new(agent.id(), "real".into(), None, report);
        tasks.watch(&start("t", r#"echo begun; trap "" TERM; sleep 987 & sleep 986; sleep 985"#));
        thread::sleep(Duration::from_millis(1500));
        tasks.watch(&end("t"));
        let next = |wanted: Status| loop {
            let Ok(Event::Tasks { tasks, .. }) = events.recv_timeout(Duration::from_secs(15)) else { panic!("no {wanted:?}") };
            if let Some(task) = tasks.into_iter().find(|task| task.status == wanted) {
                break task;
            }
        };
        let task = next(Status::Running);
        let members = tasks.state().members_of(&task.id);
        assert!(members.len() >= 3, "{members:?}");
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            assert_eq!(tasks.output(&task.id).unwrap(), "begun");
        }
        let later: Vec<_> = members.iter().map(|member| Member { started: member.started + 9, ..*member }).collect();
        processes::end(&later, agent.id(), true);
        assert_eq!(processes::living(&members).len(), members.len(), "another process with the same id is not touched");

        tasks.stop(&task.id, |_| Ok(false)).unwrap();
        next(Status::Stopped);
        assert!(processes::living(&members).is_empty());
        assert!(agent.try_wait().unwrap().is_none(), "the agent goes on");
        agent.kill().unwrap();
        agent.wait().unwrap();
        std::fs::remove_file(output).unwrap();
    }

    /// What one look costs: `cargo test a_look_is_cheap -- --ignored --nocapture`
    #[test]
    #[ignore = "measures"]
    fn a_look_is_cheap() {
        for _ in 0..3 {
            let begin = std::time::Instant::now();
            let machine = Machine::look().unwrap();
            let look = begin.elapsed();
            let ports = machine.ports().len();
            println!("{} processes in {look:?}, {ports} with ports in {:?}", machine.processes().len(), begin.elapsed() - look);
        }
    }
}
