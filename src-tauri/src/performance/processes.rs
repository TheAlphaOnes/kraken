//! Which processes belong to KrakenCode, and what they need.

use std::{collections::HashMap, time::Duration};

use serde::Serialize;
use sysinfo::{MemoryRefreshKind, Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};

/// The program of an agent, as the sessions know it.
pub struct Program {
    pub process: u32,
    /// The session of the chat that it works for.
    pub session: u32,
    /// The name of a subagent from another agent. Missing for the agent of the chat.
    pub subagent: Option<String>,
}

/// What one part needs. `cpu` is in percent of the whole processor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Need {
    pub memory: u64,
    pub cpu: f64,
}

impl Need {
    fn add(&mut self, other: Need) {
        self.memory += other.memory;
        self.cpu += other.cpu;
    }
}

/// An agent with what it started, such as its tool servers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AgentNeed {
    session: u32,
    subagent: Option<String>,
    #[serde(flatten)]
    need: Need,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// The app itself with its window and the pages of the Web view.
    pub app: Need,
    pub agents: Need,
    /// Terminals, and the commands that agents run through the app.
    pub terminals: Need,
    /// Tool servers, browsers of agents, Git and others.
    pub others: Need,
    pub each_agent: Vec<AgentNeed>,
    /// The system does not say which pages are ours, so `app` has only the program.
    pub misses_window: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Part {
    App,
    Agent(usize),
    Terminal,
    Other,
}

/// What is known about a process before it is measured.
#[derive(Clone, Copy, Debug)]
struct Known {
    parent: u32,
    /// It draws pages for the window.
    is_page: bool,
    /// The system says that it is there because of this app, also when its parent has ended.
    is_ours: bool,
    /// It has a terminal of its own. Only what the app starts in one has that.
    leads: bool,
}

/// Remembers the time that each process had used, because only the difference tells how busy it is.
#[derive(Default)]
pub struct Looker {
    used: HashMap<(u32, u64), u64>,
}

impl Looker {
    /// `elapsed` is the time since the last look. `None` when the system does not tell.
    pub fn look(&mut self, agents: &[Program], elapsed: Option<Duration>) -> Option<Look> {
        let own = std::process::id();
        let mut system = System::new().inspect_err(|error| eprintln!("could not read the processes: {error}")).ok()?;
        let names = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet).without_tasks();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, names);
        // In a development run, the system counts all of it to the terminal that began it.
        let misses_window = cfg!(target_os = "macos") && responsible(own) != Some(own);
        let known: HashMap<u32, Known> = system
            .processes()
            .iter()
            .map(|(id, process)| {
                let id = id.as_u32();
                let path = process.exe().map(|path| path.to_string_lossy().to_lowercase()).unwrap_or_default();
                let is_page = [".xpc/", "webkit", "webview2"].iter().any(|part| path.contains(part));
                let parent = process.parent().map_or(0, Pid::as_u32);
                let is_ours = !misses_window && responsible(id) == Some(own);
                (id, Known { parent, is_page, is_ours, leads: leads(id) })
            })
            .collect();
        let programs: HashMap<u32, usize> = agents.iter().enumerate().map(|(i, agent)| (agent.process, i)).collect();
        let parts: Vec<(u32, Part)> = known.keys().filter_map(|id| Some((*id, part_of(*id, own, &known, &programs)?))).collect();

        let ids: Vec<Pid> = parts.iter().map(|(id, _)| Pid::from_u32(*id)).collect();
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&ids), true, ProcessRefreshKind::nothing().with_cpu().with_memory().without_tasks());
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let mut used = HashMap::new();
        let mut look = Look {
            each_agent: agents.iter().map(|Program { session, subagent, .. }| AgentNeed { session: *session, subagent: subagent.clone(), need: Need::default() }).collect(),
            misses_window,
            ..Look::default()
        };
        for (id, part) in parts {
            // It can have ended meanwhile.
            let Some(process) = system.process(Pid::from_u32(id)) else { continue };
            let key = (id, process.start_time());
            let time = process.accumulated_cpu_time();
            used.insert(key, time);
            // One that is new to us has used its time at an unknown moment.
            let busy = self.used.get(&key).map_or(0, |before| time.saturating_sub(*before));
            let cpu = elapsed.map_or(0.0, |elapsed| busy as f64 / elapsed.as_millis().max(1) as f64 * 100.0 / cores as f64);
            let need = Need { memory: footprint(id).unwrap_or_else(|| process.memory()), cpu };
            match part {
                Part::App => look.app.add(need),
                Part::Terminal => look.terminals.add(need),
                Part::Other => look.others.add(need),
                Part::Agent(i) => {
                    look.agents.add(need);
                    look.each_agent[i].need.add(need);
                }
            }
        }
        self.used = used;
        Some(look)
    }
}

/// `None` for a process that is not ours.
fn part_of(id: u32, own: u32, known: &HashMap<u32, Known>, agents: &HashMap<u32, usize>) -> Option<Part> {
    if id == own {
        return Some(Part::App);
    }
    let mut at = id;
    // A parent can be wrong for a moment, so the way up has an end.
    for _ in 0..64 {
        if let Some(agent) = agents.get(&at) {
            return Some(Part::Agent(*agent));
        }
        let process = known.get(&at)?;
        if process.parent == own {
            return Some(if process.is_page {
                Part::App
            } else if process.leads {
                Part::Terminal
            } else {
                Part::Other
            });
        }
        if !known.contains_key(&process.parent) || process.parent <= 1 {
            break;
        }
        at = process.parent;
    }
    let process = known.get(&id)?;
    process.is_ours.then_some(if process.is_page { Part::App } else { Part::Other })
}

pub fn machine_memory() -> u64 {
    let kind = RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram());
    System::new_with_specifics(kind).map_or(0, |system| system.total_memory())
}

#[cfg(unix)]
fn leads(id: u32) -> bool {
    let id = i32::try_from(id).ok().and_then(rustix::process::Pid::from_raw);
    id.is_some_and(|id| rustix::process::getsid(Some(id)) == Ok(id))
}

#[cfg(not(unix))]
fn leads(_id: u32) -> bool {
    false
}

/// The app that the system blames for a process. The pages of a window have no other tie to it.
#[cfg(target_os = "macos")]
fn responsible(id: u32) -> Option<u32> {
    unsafe extern "C" {
        fn responsibility_get_pid_responsible_for_pid(id: libc::pid_t) -> libc::pid_t;
    }
    // SAFETY: it takes and returns a number, and answers -1 for a process that is gone.
    let answer = unsafe { responsibility_get_pid_responsible_for_pid(i32::try_from(id).ok()?) };
    u32::try_from(answer).ok()
}

#[cfg(not(target_os = "macos"))]
fn responsible(_id: u32) -> Option<u32> {
    None
}

/// The memory as the Activity Monitor shows it. What processes share would count several times else.
#[cfg(target_os = "macos")]
fn footprint(id: u32) -> Option<u64> {
    let id = i32::try_from(id).ok()?;
    // SAFETY: all its fields are numbers, for which zero is a value.
    let mut usage: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    // SAFETY: the buffer has the size of the version that is asked for.
    let status = unsafe { libc::proc_pid_rusage(id, libc::RUSAGE_INFO_V2, (&raw mut usage).cast()) };
    (status == 0).then_some(usage.ri_phys_footprint)
}

#[cfg(not(target_os = "macos"))]
fn footprint(_id: u32) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: u32 = 10;

    fn known(processes: &[(u32, u32, bool, bool, bool)]) -> HashMap<u32, Known> {
        processes.iter().map(|&(id, parent, is_page, is_ours, leads)| (id, Known { parent, is_page, is_ours, leads })).collect()
    }

    #[test]
    fn finds_the_part_of_each_process() {
        let known = known(&[
            (1, 0, false, false, true),
            (OWN, 1, false, true, false),
            // A page of the window, which the system starts.
            (20, 1, true, true, false),
            // An agent with a server, which has a shell.
            (30, OWN, false, true, false),
            (31, 30, false, true, false),
            (32, 31, false, true, true),
            // A terminal with a program.
            (40, OWN, false, true, true),
            (41, 40, false, true, false),
            // Git, and a browser whose parent has ended.
            (50, OWN, false, true, false),
            (51, 1, false, true, true),
            // Of somebody else.
            (60, 1, true, false, false),
            (61, 60, false, false, false),
        ]);
        let agents = HashMap::from([(30, 0)]);
        let part = |id| part_of(id, OWN, &known, &agents);
        assert_eq!([part(OWN), part(20)], [Some(Part::App); 2]);
        assert_eq!([part(30), part(31), part(32)], [Some(Part::Agent(0)); 3]);
        assert_eq!([part(40), part(41)], [Some(Part::Terminal); 2]);
        assert_eq!([part(50), part(51)], [Some(Part::Other); 2]);
        assert_eq!([part(1), part(60), part(61), part(99)], [None; 4]);
    }

    #[test]
    fn measures_itself() {
        let mut looker = Looker::default();
        let first = looker.look(&[], None).unwrap();
        assert!(first.app.memory > 1_000_000 && first.app.cpu == 0.0);
        let began = std::time::Instant::now();
        let mut sum = 0_u64;
        while began.elapsed() < Duration::from_millis(300) {
            sum = std::hint::black_box(sum.wrapping_add(1));
        }
        assert!(looker.look(&[], Some(began.elapsed())).unwrap().app.cpu > 0.5);
    }
}
