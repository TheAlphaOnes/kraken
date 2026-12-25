//! Where an agent itself keeps what a command in the background prints. The
//! Agent Client Protocol has no message for it, and the command only writes
//! to its agent.

use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use serde_json::Value;

use super::processes::Member;

/// Each with the folder of the agent.
#[derive(Debug)]
pub enum Logs {
    /// One file for each call.
    Sarvam(PathBuf),
    /// One file for each command, which begins with its process.
    Cursor(PathBuf),
    /// One file for each task. The transcript tells which command it is.
    Antigravity(PathBuf),
}

/// What is known about a command.
pub struct Command<'a> {
    pub session: &'a str,
    pub tool: &'a str,
    pub title: &'a str,
    pub members: &'a [Member],
}

impl Logs {
    pub fn find(&self, command: &Command) -> Option<PathBuf> {
        let is_name = |id: &str| !id.is_empty() && !id.contains(['/', '\\']) && !id.contains("..");
        match self {
            Self::Sarvam(home) => {
                let file = is_name(command.tool).then(|| home.join("tool-out").join(format!("{}.txt", command.tool)));
                file.filter(|file| file.is_file())
            }
            Self::Cursor(home) => {
                let began = command.members.iter().map(|member| member.started).min()?;
                let began = SystemTime::UNIX_EPOCH + Duration::from_secs(began);
                let folders = fs::read_dir(home.join("projects")).ok()?.flatten();
                let files = folders.filter_map(|folder| fs::read_dir(folder.path().join("terminals")).ok()).flatten().flatten();
                let is_new = |file: &fs::DirEntry| file.metadata().and_then(|about| about.modified()).is_ok_and(|time| time >= began);
                files.filter(is_new).map(|file| file.path()).find(|file| {
                    let id = process_of(file);
                    command.members.iter().any(|member| Some(member.id) == id)
                })
            }
            Self::Antigravity(home) => {
                let place = is_name(command.session).then(|| home.join("antigravity-cli/brain").join(command.session))?;
                let transcript = fs::File::open(place.join(".system_generated/logs/transcript.jsonl")).ok()?;
                let lines = BufReader::new(transcript).lines().map_while(Result::ok);
                let said = lines.filter(|line| line.contains("Task logs are available at: ")).filter_map(|line| {
                    let line: Value = serde_json::from_str(&line).ok()?;
                    let (about, rest) = line["content"].as_str()?.split_once("\nTask logs are available at: file://")?;
                    let (_, title) = about.split_once("Task Description: ")?;
                    (super::short(title) == command.title).then(|| PathBuf::from(rest.lines().next().unwrap_or_default()))
                });
                // The same command can have run before.
                said.last().filter(|file| file.starts_with(&place) && file.is_file())
            }
        }
    }
}

fn process_of(file: &Path) -> Option<u32> {
    let mut lines = BufReader::new(fs::File::open(file).ok()?).lines().map_while(Result::ok);
    (lines.next()? == "---").then_some(())?;
    lines.next()?.strip_prefix("pid: ")?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_log_of_a_command() {
        let home = std::env::temp_dir().join(format!("kraken-logs-{}", std::process::id()));
        let add = |path: &str, text: &str| {
            let path = home.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        };
        let members = [Member { id: 7, started: 1 }, Member { id: 8, started: 1 }];
        let command = Command { session: "S", tool: "call-1", title: "npm run dev && x", members: &members };

        let log = add("tool-out/call-1.txt", "a");
        assert_eq!(Logs::Sarvam(home.clone()).find(&command), Some(log));
        assert_eq!(Logs::Sarvam(home.clone()).find(&Command { tool: "../call-1", ..command }), None);

        add("projects/a/terminals/1.txt", "---\npid: 9\n---\n");
        let log = add("projects/b/terminals/2.txt", "---\npid: 8\ncwd: \"/x\"\nstatus: running  \n---\nready\n");
        assert_eq!(Logs::Cursor(home.clone()).find(&command), Some(log.clone()));
        assert_eq!(super::super::processes::read_on(&log, None).unwrap().0, b"ready\n");
        assert_eq!(super::super::processes::last_lines(&log).unwrap(), "ready");

        let brain = "antigravity-cli/brain/S/.system_generated";
        let log = add(&format!("{brain}/tasks/task-3.log"), "ready");
        let said = |title: &str, file: &Path| {
            let text = format!("Tool is running as a background task with task id: S/task-3\nTask Description: {title}\nTask logs are available at: file://{}\nLog output:\n", file.display());
            serde_json::json!({ "content": text }).to_string() + "\n"
        };
        let transcript = format!("{brain}/logs/transcript.jsonl");
        add(&transcript, &(said("npm run dev && x", &log) + &said("other", Path::new("/etc/hosts"))));
        assert_eq!(Logs::Antigravity(home.clone()).find(&command), Some(log));
        assert_eq!(Logs::Antigravity(home.clone()).find(&Command { title: "other", ..command }), None, "not its own file");
        fs::remove_dir_all(&home).unwrap();
    }
}
