//! One line per minute, one file per day. A line that is damaged is left out.

use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};

use super::processes::Look;

const DAY: u64 = 24 * 3600;
/// In days.
const KEPT: u64 = 30;
/// So many points has each range.
const POINTS: u64 = 96;

/// The app, the agents, the terminals, the others.
type Parts<T> = [T; 4];

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Minute {
    /// When it began, in seconds since 1970.
    at: u64,
    version: String,
    /// On average, in bytes.
    memory: Parts<u64>,
    /// The most that all parts needed together.
    peak: u64,
    /// On average, in percent of the whole processor.
    cpu: Parts<f64>,
    /// The most agents at once.
    agents: u32,
    /// How often the window did not answer, and the longest time in milliseconds.
    freezes: u32,
    longest: u32,
    /// How long the start took, in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    started: Option<u32>,
}

/// Puts the looks of a minute together.
#[derive(Default)]
pub struct Minutes {
    current: Minute,
    looks: u32,
}

impl Minutes {
    /// Gives back the last minute once it is over.
    pub fn add(&mut self, look: &Look, now: u64) -> Option<Minute> {
        let at = now / 60 * 60;
        let over = (self.looks > 0 && self.current.at != at).then(|| std::mem::take(self).current);
        let parts = [look.app, look.agents, look.terminals, look.others];
        let minute = &mut self.current;
        minute.at = at;
        minute.version = env!("CARGO_PKG_VERSION").to_owned();
        self.looks += 1;
        let count = f64::from(self.looks);
        for (i, part) in parts.iter().enumerate() {
            minute.memory[i] = (minute.memory[i] as f64 + (part.memory as f64 - minute.memory[i] as f64) / count) as u64;
            minute.cpu[i] += (part.cpu - minute.cpu[i]) / count;
        }
        minute.peak = minute.peak.max(parts.iter().map(|part| part.memory).sum());
        minute.agents = minute.agents.max(u32::try_from(look.each_agent.len()).unwrap_or(u32::MAX));
        over
    }

    pub fn froze(&mut self, milliseconds: u32) {
        self.current.freezes += 1;
        self.current.longest = self.current.longest.max(milliseconds);
    }

    pub fn started(&mut self, milliseconds: u32) {
        self.current.started = Some(milliseconds);
    }

    /// The minute that is not over yet.
    pub fn current(&self) -> Option<Minute> {
        (self.looks > 0).then(|| self.current.clone())
    }
}

/// Some minutes in a few numbers, for the reports that the user allows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub memory_mb: f64,
    pub peak_memory_mb: f64,
    pub cpu_percent: f64,
    pub freezes: u32,
    pub longest_freeze_ms: u32,
    pub agents: u32,
    pub start_ms: Option<u32>,
    /// Minutes in which the app alone kept more than half a core busy. A window that stutters with
    /// each word never hangs long enough to count as a freeze.
    pub busy_minutes: u32,
    pub minutes: u32,
}

pub fn summary(minutes: &[Minute], cores: usize) -> Option<Summary> {
    if minutes.is_empty() {
        return None;
    }
    let all = version("", &minutes.iter().collect::<Vec<_>>());
    let rounded = |number: f64| (number * 100.0).round() / 100.0;
    let megabytes = |bytes: u64| rounded(bytes as f64 / (1024.0 * 1024.0));
    Some(Summary {
        memory_mb: megabytes(all.memory),
        peak_memory_mb: megabytes(all.peak),
        cpu_percent: rounded(all.cpu),
        freezes: all.freezes,
        longest_freeze_ms: all.longest,
        agents: minutes.iter().map(|minute| minute.agents).max().unwrap_or(0),
        start_ms: all.start,
        busy_minutes: u32::try_from(minutes.iter().filter(|minute| minute.cpu[0] * cores as f64 > 50.0).count()).unwrap_or(u32::MAX),
        minutes: all.minutes,
    })
}

/// A part of the range. Without `minutes`, the app was closed.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Point {
    /// In milliseconds since 1970.
    start: u64,
    minutes: u32,
    memory: Parts<u64>,
    peak: u64,
    cpu: Parts<f64>,
    agents: u32,
    freezes: u32,
    longest: u32,
}

/// What one version needed in the range, to see whether a new one is better.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Version {
    version: String,
    minutes: u32,
    /// All parts, and the app alone, because the agents depend on the work.
    memory: u64,
    app: u64,
    peak: u64,
    cpu: f64,
    freezes: u32,
    longest: u32,
    /// The middle one of its starts, in milliseconds.
    start: Option<u32>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct History {
    points: Vec<Point>,
    /// How long each point is, in milliseconds.
    step: u64,
    /// The whole range.
    total: Version,
    /// The newest first.
    versions: Vec<Version>,
}

/// Adds a minute, and removes the days that are too old.
pub fn keep(folder: &Path, minute: &Minute) -> Result<(), String> {
    let problem = |error: std::io::Error| format!("Could not write to {}: {error}", folder.display());
    fs::create_dir_all(folder).map_err(problem)?;
    let day = minute.at / DAY;
    let path = folder.join(format!("{day}.jsonl"));
    let is_new = !path.exists();
    let line = serde_json::to_string(minute).map_err(|error| error.to_string())?;
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(problem)?;
    // In one piece, so that two copies of the app cannot mix their lines.
    file.write_all(format!("{line}\n").as_bytes()).map_err(problem)?;
    if is_new {
        for (old, path) in days(folder)? {
            if old + KEPT < day {
                fs::remove_file(path).map_err(problem)?;
            }
        }
    }
    Ok(())
}

/// Only the files that this module wrote.
fn days(folder: &Path) -> Result<Vec<(u64, std::path::PathBuf)>, String> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(|error| format!("Could not read {}: {error}", folder.display()))?,
    };
    let day = |path: &Path| path.file_name()?.to_str()?.strip_suffix(".jsonl")?.parse().ok();
    Ok(entries.flatten().filter_map(|entry| Some((day(&entry.path())?, entry.path()))).collect())
}

pub fn forget(folder: &Path) -> Result<(), String> {
    for (_, path) in days(folder)? {
        fs::remove_file(&path).map_err(|error| format!("Could not remove {}: {error}", path.display()))?;
    }
    Ok(())
}

pub fn read(folder: &Path, hours: u64, now: u64, current: Option<Minute>) -> Result<History, String> {
    let step = (hours * 3600 / POINTS).max(60);
    let first = (now / step + 1).saturating_sub(hours * 3600 / step) * step;
    let mut minutes = Vec::new();
    for (day, path) in days(folder)? {
        if (day + 1) * DAY <= first {
            continue;
        }
        let text = fs::read(&path).map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        minutes.extend(String::from_utf8_lossy(&text).lines().filter_map(|line| serde_json::from_str::<Minute>(line).ok()));
    }
    minutes.extend(current);
    minutes.retain(|minute| (first..=now).contains(&minute.at));
    Ok(sum_up(&minutes, first, step, now))
}

fn sum_up(minutes: &[Minute], first: u64, step: u64, now: u64) -> History {
    let mut points: Vec<Point> =
        (first..=now).step_by(usize::try_from(step).unwrap_or(usize::MAX)).map(|at| Point { start: at * 1000, ..Point::default() }).collect();
    for minute in minutes {
        let Some(point) = usize::try_from((minute.at - first) / step).ok().and_then(|i| points.get_mut(i)) else { continue };
        point.minutes += 1;
        let count = f64::from(point.minutes);
        for i in 0..4 {
            point.memory[i] = (point.memory[i] as f64 + (minute.memory[i] as f64 - point.memory[i] as f64) / count) as u64;
            point.cpu[i] += (minute.cpu[i] - point.cpu[i]) / count;
        }
        point.peak = point.peak.max(minute.peak);
        point.agents = point.agents.max(minute.agents);
        point.freezes += minute.freezes;
        point.longest = point.longest.max(minute.longest);
    }
    // By the last minute of each one, so that the newest comes first, also after going back to an older one.
    let mut versions: BTreeMap<&str, Vec<&Minute>> = BTreeMap::new();
    for minute in minutes {
        versions.entry(&minute.version).or_default().push(minute);
    }
    let mut versions: Vec<_> = versions.into_iter().collect();
    versions.sort_by_key(|(_, minutes)| std::cmp::Reverse(minutes.iter().map(|minute| minute.at).max()));
    History {
        points,
        step: step * 1000,
        total: version("", &minutes.iter().collect::<Vec<_>>()),
        versions: versions.iter().map(|(name, minutes)| version(name, minutes)).collect(),
    }
}

fn version(name: &str, minutes: &[&Minute]) -> Version {
    let count = (minutes.len() as u64).max(1);
    let mut starts: Vec<u32> = minutes.iter().filter_map(|minute| minute.started).collect();
    starts.sort_unstable();
    Version {
        version: name.to_owned(),
        minutes: u32::try_from(minutes.len()).unwrap_or(u32::MAX),
        memory: minutes.iter().map(|minute| minute.memory.iter().sum::<u64>()).sum::<u64>() / count,
        app: minutes.iter().map(|minute| minute.memory[0]).sum::<u64>() / count,
        peak: minutes.iter().map(|minute| minute.peak).max().unwrap_or(0),
        cpu: minutes.iter().map(|minute| minute.cpu.iter().sum::<f64>()).sum::<f64>() / count as f64,
        freezes: minutes.iter().map(|minute| minute.freezes).sum(),
        longest: minutes.iter().map(|minute| minute.longest).max().unwrap_or(0),
        start: starts.get(starts.len() / 2).copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::processes::Need, *};

    fn look(memory: u64, cpu: f64) -> Look {
        Look { app: Need { memory, cpu }, ..Look::default() }
    }

    #[test]
    fn a_minute_is_the_average_of_its_looks() {
        let mut minutes = Minutes::default();
        minutes.started(900);
        assert_eq!(minutes.current(), None);
        assert_eq!(minutes.add(&look(100, 1.0), 120), None);
        assert_eq!(minutes.add(&look(300, 3.0), 150), None);
        minutes.froze(400);
        let over = minutes.add(&look(50, 0.0), 180).unwrap();
        assert_eq!((over.at, over.memory[0], over.cpu[0], over.peak), (120, 200, 2.0, 300));
        assert_eq!((over.freezes, over.longest, over.started), (1, 400, Some(900)));
        let current = minutes.current().unwrap();
        assert_eq!((current.at, current.memory[0], current.freezes, current.started), (180, 50, 0, None));
    }

    #[test]
    fn a_report_has_all_its_minutes() {
        const MB: u64 = 1024 * 1024;
        let minute = |memory: u64, freezes, longest, started| Minute {
            memory: [memory * MB, 0, 0, 0], peak: memory * MB, agents: freezes, freezes, longest, started, ..Minute::default()
        };
        assert_eq!(summary(&[], 10), None);
        let busy = Minute { cpu: [6.0, 90.0, 0.0, 0.0], ..minute(300, 1, 400, None) };
        let all = summary(&[minute(100, 2, 700, Some(900)), busy], 10).unwrap();
        assert_eq!((all.busy_minutes, all.minutes), (1, 2));
        assert_eq!((all.memory_mb, all.peak_memory_mb, all.agents), (200.0, 300.0, 2));
        assert_eq!((all.freezes, all.longest_freeze_ms, all.start_ms), (3, 700, Some(900)));
    }

    #[test]
    fn keeps_reads_and_forgets() {
        let folder = std::env::temp_dir().join(format!("kraken-performance-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let now = 40 * DAY;
        let minute = |at: u64, version: &str, memory: u64| Minute {
            at, version: version.to_owned(), memory: [memory, 0, 0, 0], peak: memory, started: Some(100), ..Minute::default()
        };
        assert_eq!(read(&folder, 24, now, None).unwrap().total.minutes, 0);
        keep(&folder, &minute(5 * DAY, "0.1", 1)).unwrap();
        keep(&folder, &minute(now - 3600, "0.9", 10)).unwrap();
        // A crash in the middle of a line, and a file that is not ours.
        let today = folder.join(format!("{}.jsonl", now / DAY));
        fs::write(&today, "{\"at\":34\n").unwrap();
        fs::write(folder.join("notes.txt"), "mine").unwrap();
        keep(&folder, &minute(now, "0.10", 30)).unwrap();
        let history = read(&folder, 24, now, Some(minute(now, "0.10", 50))).unwrap();
        assert_eq!(history.points.len() as u64, POINTS);
        assert_eq!(history.points.last().map(|point| (point.minutes, point.memory[0], point.peak)), Some((2, 40, 50)));
        assert_eq!(history.versions.iter().map(|one| (one.version.as_str(), one.memory)).collect::<Vec<_>>(), [("0.10", 40), ("0.9", 10)]);
        assert_eq!((history.total.minutes, history.total.start), (3, Some(100)));
        // A new day removes those that are too old.
        keep(&folder, &minute(now + DAY, "0.10", 1)).unwrap();
        assert!(!folder.join("5.jsonl").exists() && today.exists());
        forget(&folder).unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
