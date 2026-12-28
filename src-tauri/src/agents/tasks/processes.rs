//! The processes of this computer, as far as background tasks need them.

use std::{cell::OnceCell, collections::{HashMap, HashSet}, fs::File, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// So much of an output is shown, from its end.
pub const LAST_BYTES: u64 = 8 * 1024;
/// A terminal shows more of it, and reads it in steps.
const MOST_HISTORY: u64 = 1024 * 1024;
const READ_SIZE: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Process {
    pub parent: u32,
    /// The same as its own id where there are no groups.
    pub group: u32,
    /// In seconds since 1970. With the id, it tells a process from a later one with the same id.
    pub started: u64,
}

/// A process that is still the same one.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Member {
    pub id: u32,
    pub started: u64,
}

/// What the tasks ask about the processes. The tests have one of their own.
pub trait World {
    fn processes(&self) -> &HashMap<u32, Process>;
    /// The program and its arguments. Empty when it cannot be read.
    fn command(&self, id: u32) -> Vec<String>;
    fn has_mark(&self, id: u32, mark: &str) -> bool;
    /// The ports that each process listens on.
    fn ports(&self) -> &HashMap<u32, Vec<u16>>;
    /// The file that takes what a process prints.
    fn output(&self, id: u32) -> Option<PathBuf>;
}

/// How it was at one moment. What costs more is read when it is asked for.
pub struct Machine {
    processes: HashMap<u32, Process>,
    ports: OnceCell<HashMap<u32, Vec<u16>>>,
}

impl Machine {
    /// `None` when the system does not tell.
    pub fn look() -> Option<Self> {
        let system = system(ProcessesToUpdate::All, ProcessRefreshKind::nothing())?;
        let processes = system.processes().iter().map(|(id, process)| {
            let id = id.as_u32();
            let parent = process.parent().map_or(0, Pid::as_u32);
            (id, Process { parent, group: group_of(id).unwrap_or(id), started: process.start_time() })
        });
        Some(Self { processes: processes.collect(), ports: OnceCell::new() })
    }
}

impl World for Machine {
    fn processes(&self) -> &HashMap<u32, Process> {
        &self.processes
    }

    fn command(&self, id: u32) -> Vec<String> {
        let words = |process: &sysinfo::Process| process.cmd().iter().map(|word| word.to_string_lossy().into_owned()).collect();
        read(id, ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always), words).unwrap_or_default()
    }

    fn has_mark(&self, id: u32, mark: &str) -> bool {
        let is_there = |process: &sysinfo::Process| process.environ().iter().any(|variable| variable == mark);
        read(id, ProcessRefreshKind::nothing().with_environ(UpdateKind::Always), is_there).unwrap_or(false)
    }

    fn ports(&self) -> &HashMap<u32, Vec<u16>> {
        self.ports.get_or_init(|| {
            let mut ports: HashMap<u32, Vec<u16>> = HashMap::new();
            let listeners = listeners::get_all().unwrap_or_else(|error| {
                eprintln!("could not read the ports of the background tasks: {error}");
                Default::default()
            });
            for listener in listeners {
                if listener.protocol == listeners::Protocol::TCP && listener.state == listeners::SocketState::Listen {
                    ports.entry(listener.process.pid).or_default().push(listener.socket.port());
                }
            }
            ports
        })
    }

    #[cfg(target_os = "macos")]
    fn output(&self, id: u32) -> Option<PathBuf> {
        let mut command = std::process::Command::new("/usr/sbin/lsof");
        // Only its standard output, one field per line: the type, then the name.
        let answer = command.args(["-a", "-d", "1", "-F", "tn", "-p", &id.to_string()]).output().ok()?;
        let answer = String::from_utf8_lossy(&answer.stdout);
        answer.lines().any(|line| line == "tREG").then_some(())?;
        answer.lines().find_map(|line| line.strip_prefix('n')).map(PathBuf::from)
    }

    #[cfg(target_os = "linux")]
    fn output(&self, id: u32) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{id}/fd/1")).ok().filter(|path| path.is_file())
    }

    /// Windows does not tell it.
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fn output(&self, _id: u32) -> Option<PathBuf> {
        None
    }
}

fn read<T>(id: u32, what: ProcessRefreshKind, pick: impl Fn(&sysinfo::Process) -> T) -> Option<T> {
    let id = Pid::from_u32(id);
    system(ProcessesToUpdate::Some(&[id]), what)?.process(id).map(pick)
}

fn system(which: ProcessesToUpdate, what: ProcessRefreshKind) -> Option<System> {
    let mut system = System::new().inspect_err(|error| eprintln!("could not read the processes: {error}")).ok()?;
    system.refresh_processes_specifics(which, true, what.without_tasks());
    Some(system)
}

#[cfg(unix)]
fn group_of(id: u32) -> Option<u32> {
    let id = rustix::process::Pid::from_raw(i32::try_from(id).ok()?)?;
    let group = rustix::process::getpgid(Some(id)).ok()?;
    u32::try_from(group.as_raw_nonzero().get()).ok()
}

#[cfg(not(unix))]
fn group_of(_id: u32) -> Option<u32> {
    None
}

pub fn member(id: u32) -> Option<Member> {
    read(id, ProcessRefreshKind::nothing(), |process| Member { id, started: process.start_time() })
}

/// The processes of the group of a leader, those that have a variable which begins with the mark, and what they started.
pub fn family(leader: Option<u32>, mark: Option<&str>) -> Vec<Member> {
    let what = match mark {
        Some(_) => ProcessRefreshKind::nothing().with_environ(UpdateKind::Always),
        None => ProcessRefreshKind::nothing(),
    };
    let Some(system) = system(ProcessesToUpdate::All, what) else { return Vec::new() };
    let own = Pid::from_u32(std::process::id());
    let has_mark = |process: &sysinfo::Process| {
        mark.is_some_and(|mark| process.environ().iter().any(|variable| variable.to_string_lossy().starts_with(mark)))
    };
    let is_root = |id: &Pid, process: &sysinfo::Process| {
        *id != own && (leader.is_some_and(|leader| id.as_u32() == leader || group_of(id.as_u32()) == Some(leader)) || has_mark(process))
    };
    let mut found: HashSet<Pid> = system.processes().iter().filter(|(id, process)| is_root(id, process)).map(|(id, _)| *id).collect();
    loop {
        let more: Vec<_> = system
            .processes()
            .iter()
            .filter(|(id, process)| !found.contains(id) && process.parent().is_some_and(|parent| found.contains(&parent)))
            .map(|(id, _)| *id)
            .collect();
        if more.is_empty() {
            break;
        }
        found.extend(more);
    }
    let processes = found.iter().filter_map(|id| system.process(*id));
    let living = processes.filter(|process| process.status() != sysinfo::ProcessStatus::Zombie);
    living.map(|process| Member { id: process.pid().as_u32(), started: process.start_time() }).collect()
}

/// Those with a variable which begins with the mark, and what they started.
pub fn marked(mark: &str) -> Vec<Member> {
    family(None, Some(mark))
}

/// Those that still run. An id alone is not enough, because it is used again.
pub fn living(members: &[Member]) -> Vec<Member> {
    let ids: Vec<_> = members.iter().map(|member| Pid::from_u32(member.id)).collect();
    // Without an answer, none of them is touched.
    let Some(system) = system(ProcessesToUpdate::Some(&ids), ProcessRefreshKind::nothing()) else { return Vec::new() };
    let is_same = |member: &&Member| {
        let process = system.process(Pid::from_u32(member.id));
        process.is_some_and(|process| process.start_time() == member.started && process.status() != sysinfo::ProcessStatus::Zombie)
    };
    members.iter().filter(is_same).copied().collect()
}

/// Asks these processes and their groups to end, or ends them. Never the group
/// of the agent, nor that of the app.
#[cfg(unix)]
pub fn end(members: &[Member], agent: u32, is_forced: bool) {
    use rustix::process::{Pid, Signal, kill_process, kill_process_group};

    let signal = if is_forced { Signal::KILL } else { Signal::TERM };
    let of = |id: u32| i32::try_from(id).ok().and_then(Pid::from_raw);
    let guarded = [Some(agent), group_of(std::process::id()), Some(1), Some(0)];
    let mut groups = Vec::new();
    for member in living(members) {
        // Each of them fails when the process has ended meanwhile.
        match group_of(member.id) {
            Some(group) if !guarded.contains(&Some(group)) => {
                if !groups.contains(&group) {
                    groups.push(group);
                    let _ = of(group).map(|group| kill_process_group(group, signal));
                }
            }
            _ if member.id == agent => {}
            _ => drop(of(member.id).map(|id| kill_process(id, signal))),
        }
    }
}

/// Windows has no way to ask, so nothing happens until it is forced.
#[cfg(not(unix))]
pub fn end(members: &[Member], agent: u32, is_forced: bool) {
    let members: Vec<_> = living(members).iter().filter(|member| member.id != agent).map(|member| Pid::from_u32(member.id)).collect();
    let Some(system) = system(ProcessesToUpdate::Some(&members), ProcessRefreshKind::nothing()) else { return };
    for process in members.iter().filter(|_| is_forced).filter_map(|id| system.process(*id)) {
        process.kill();
    }
}

/// Where the output begins. Cursor writes what it knows about the command above it.
fn first_byte(file: &mut File) -> std::io::Result<u64> {
    const LINE: &[u8] = b"\n---\n";
    let mut head = Vec::new();
    file.take(READ_SIZE).read_to_end(&mut head)?;
    let end = head.windows(LINE.len()).position(|part| part == LINE).filter(|_| head.starts_with(b"---\npid: "));
    Ok(end.map_or(0, |end| (end + LINE.len()) as u64))
}

/// What a file has from a place on, and the place after it. Without a place it
/// begins with the first whole line of its last part.
pub fn read_on(path: &Path, from: Option<u64>) -> Result<(Vec<u8>, u64), String> {
    let problem = |error: std::io::Error| format!("Could not read the output of this task: {error}");
    let mut file = File::open(path).map_err(problem)?;
    let size = file.metadata().map_err(problem)?.len();
    // A shorter one was written again from its start.
    let first = first_byte(&mut file).map_err(problem)?;
    let start = from.map_or(size.saturating_sub(MOST_HISTORY).max(first), |from| if from > size { 0 } else { from });
    file.seek(SeekFrom::Start(start)).map_err(problem)?;
    let mut bytes = Vec::new();
    file.take(READ_SIZE).read_to_end(&mut bytes).map_err(problem)?;
    let next = start + bytes.len() as u64;
    if from.is_none() && start > first {
        let line = bytes.iter().position(|&byte| byte == b'\n').map_or(0, |end| end + 1);
        bytes.drain(..line);
    }
    Ok((bytes, next))
}

/// The last lines of a file, without the codes for colors.
pub fn last_lines(path: &Path) -> Result<String, String> {
    let problem = |error: std::io::Error| format!("Could not read the output of this task: {error}");
    let mut file = File::open(path).map_err(problem)?;
    let size = file.metadata().map_err(problem)?.len();
    let first = first_byte(&mut file).map_err(problem)?;
    let start = size.saturating_sub(LAST_BYTES).max(first);
    file.seek(SeekFrom::Start(start)).map_err(problem)?;
    let mut bytes = Vec::new();
    file.take(LAST_BYTES).read_to_end(&mut bytes).map_err(problem)?;
    let text = String::from_utf8_lossy(&bytes);
    // The first line is cut off.
    let text = if start > first { text.split_once('\n').map_or(&*text, |(_, rest)| rest) } else { &text };
    Ok(readable(text))
}

/// As a terminal would show it, line by line.
pub fn readable(text: &str) -> String {
    let codes = regex::Regex::new(r"\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-_])").expect("a fixed pattern");
    let text = codes.replace_all(text, "").replace("\r\n", "\n");
    // What a progress bar wrote over is gone.
    let lines = text.lines().map(|line| line.trim_end_matches('\r').rsplit('\r').next().unwrap_or_default());
    lines.collect::<Vec<_>>().join("\n").trim_end().to_owned()
}
