//! The user's own environment. An app opened from Finder does not get it, but
//! the agents need it: to be found, and for keys that a shell profile sets.

use std::{
    collections::HashMap,
    env,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    sync::{OnceLock, mpsc::channel},
    thread,
    time::Duration,
};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

const MARK: &str = "__KRAKEN_ENVIRONMENT__";
/// These describe the shell that was asked, not the user's setup.
const OWN_VARIABLES: [&str; 5] = ["TERM", "SHLVL", "PWD", "OLDPWD", "_"];
/// A profile that asks something would never end.
const PATIENCE: Duration = Duration::from_secs(6);
/// Where installers put programs, for when the profile cannot be read.
const USUAL_FOLDERS: [&str; 4] = [".local/bin", ".bun/bin", ".opencode/bin", ".grok/bin"];
const SHARED_FOLDERS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
/// The same on Windows, each below the folder that a variable names. Claude does not add its own to the PATH,
/// and an app that was open before an installer ran does not see what it added.
const WINDOWS_FOLDERS: [(&str, &str); 14] = [
    ("USERPROFILE", r".local\bin"),
    ("LOCALAPPDATA", r"Programs\OpenAI\Codex\bin"),
    ("LOCALAPPDATA", "cursor-agent"),
    ("LOCALAPPDATA", r"agy\bin"),
    ("USERPROFILE", r".grok\bin"),
    ("USERPROFILE", r".opencode\bin"),
    ("APPDATA", "npm"),
    ("PNPM_HOME", ""),
    ("LOCALAPPDATA", r"pnpm\bin"),
    ("LOCALAPPDATA", "pnpm"),
    ("USERPROFILE", r".bun\bin"),
    ("USERPROFILE", r"scoop\shims"),
    ("LOCALAPPDATA", r"Volta\bin"),
    ("LOCALAPPDATA", r"Microsoft\WinGet\Links"),
];
/// What Windows starts without its ending. npm makes a `.cmd`, beside a file without an ending that is only for Unix.
const WINDOWS_ENDINGS: [&str; 3] = [".exe", ".cmd", ".bat"];
/// Longer ones work on Windows only with the prefix.
const LONGEST_PLAIN_PATH: usize = 259;

pub fn variables() -> &'static HashMap<String, String> {
    static VARIABLES: OnceLock<HashMap<String, String>> = OnceLock::new();
    VARIABLES.get_or_init(|| {
        // On Windows every app has the environment of the user, and there is no login shell.
        let from_shell = if cfg!(windows) { None } else { from_login_shell() };
        let mut variables = from_shell.unwrap_or_else(|| {
            if !cfg!(windows) {
                eprintln!("could not read the environment of the login shell");
            }
            let own = env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
            if cfg!(windows) { with_one_path(own) } else { own.collect() }
        });
        let path = with_usual_folders(&variables);
        variables.insert("PATH".to_owned(), path);
        variables
    })
}

/// Looks again each time, because the user may install a program meanwhile.
pub fn find(program: &str) -> Option<PathBuf> {
    let names = if cfg!(windows) { windows_names(program) } else { vec![program.to_owned()] };
    find_in(env::split_paths(variables().get("PATH")?), &names)
}

fn find_in(mut folders: impl Iterator<Item = PathBuf>, names: &[String]) -> Option<PathBuf> {
    folders.find_map(|folder| names.iter().map(|name| folder.join(name)).find(|path| path.is_file()))
}

fn windows_names(program: &str) -> Vec<String> {
    let lower = program.to_ascii_lowercase();
    if WINDOWS_ENDINGS.iter().any(|ending| lower.ends_with(ending)) {
        return vec![program.to_owned()];
    }
    WINDOWS_ENDINGS.iter().map(|ending| format!("{program}{ending}")).collect()
}

/// Windows does not care how a name is written, and usually has `Path`.
fn with_one_path(variables: impl Iterator<Item = (String, String)>) -> HashMap<String, String> {
    variables.map(|(name, value)| (if name.eq_ignore_ascii_case("PATH") { "PATH".to_owned() } else { name }, value)).collect()
}

/// A folder as other programs understand it. On Windows, the paths of the app begin with `\\?\`, and `cmd.exe`, which
/// runs what npm installed, then works in the folder of Windows.
pub fn plain(folder: &Path) -> PathBuf {
    match folder.to_str() {
        Some(path) if cfg!(windows) => without_prefix(path).into(),
        _ => folder.to_owned(),
    }
}

fn without_prefix(path: &str) -> &str {
    let is_drive = |rest: &str| rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && rest[1..].starts_with(r":\");
    path.strip_prefix(r"\\?\").filter(|rest| is_drive(rest) && rest.len() <= LONGEST_PLAIN_PATH).unwrap_or(path)
}

/// On Windows, each program of the console would open a black window.
pub fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000);
    #[cfg(not(windows))]
    let _ = command;
}

fn windows_folders(variables: &HashMap<String, String>) -> Vec<PathBuf> {
    let known = WINDOWS_FOLDERS.iter().filter_map(|(variable, folder)| {
        let base = variables.get(*variable).filter(|base| !base.is_empty())?;
        Some(if folder.is_empty() { PathBuf::from(base) } else { Path::new(base).join(folder) })
    });
    known.collect()
}

fn unix_folders() -> Vec<PathBuf> {
    let home = env::home_dir().unwrap_or_default();
    USUAL_FOLDERS.iter().map(|folder| home.join(folder)).chain(SHARED_FOLDERS.iter().map(PathBuf::from)).collect()
}

fn with_usual_folders(variables: &HashMap<String, String>) -> String {
    let path = variables.get("PATH").map_or("", String::as_str);
    let mut folders: Vec<PathBuf> = env::split_paths(path).collect();
    for folder in if cfg!(windows) { windows_folders(variables) } else { unix_folders() } {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    env::join_paths(folders)
        .map_or_else(|_| path.to_owned(), |path| path.to_string_lossy().into_owned())
}

/// Uses a pseudo terminal of its own. An interactive shell would otherwise take
/// over the terminal that the app was started from.
fn from_login_shell() -> Option<HashMap<String, String>> {
    let pair = native_pty_system().openpty(PtySize::default()).ok()?;
    let shell = CommandBuilder::new_default_prog().get_shell();
    let mut command = CommandBuilder::new(shell);
    command.args(["-ilc", &format!("printf {MARK}; /usr/bin/env -0; printf {MARK}")]);
    command.env("TERM", "dumb");
    let mut child = pair.slave.spawn_command(command).ok()?;
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader().ok()?;
    let (sender, output) = channel();
    thread::spawn(move || {
        let (mut output, mut chunk) = (Vec::new(), [0; 8192]);
        while let Ok(count @ 1..) = reader.read(&mut chunk) {
            output.extend_from_slice(&chunk[..count]);
            if let Some(variables) = parse(&String::from_utf8_lossy(&output)) {
                let _ = sender.send(variables);
                return;
            }
        }
    });
    let variables = output.recv_timeout(PATIENCE).ok();
    // Fails when the shell has already ended.
    let _ = child.kill();
    let _ = child.wait();
    variables
}

/// `None` until both marks are there.
fn parse(output: &str) -> Option<HashMap<String, String>> {
    let mut parts = output.split(MARK).skip(1);
    let (listed, _) = (parts.next()?, parts.next()?);
    let variables = listed.replace("\r\n", "\n");
    Some(
        variables
            .split('\0')
            .filter_map(|line| line.split_once('='))
            .filter(|(name, _)| !OWN_VARIABLES.contains(name))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_variables_between_the_marks() {
        let output = format!("Welcome!\r\n{MARK}PATH=/bin\0NOTE=a=b\r\nc\0TERM=dumb\0{MARK}");
        let variables = parse(&output).unwrap();
        assert_eq!(variables["PATH"], "/bin");
        assert_eq!(variables["NOTE"], "a=b\nc");
        assert!(!variables.contains_key("TERM"));
        assert!(parse(&format!("{MARK}PATH=/bin\0")).is_none());
    }

    #[test]
    fn finds_what_windows_would_start() {
        let folder = env::temp_dir().join(format!("kraken-find-{}", std::process::id()));
        let (first, second) = (folder.join("first"), folder.join("second"));
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        // As npm leaves them, and then the maker's own installer.
        for file in [first.join("codex"), first.join("codex.cmd"), second.join("codex.exe"), second.join("claude.exe")] {
            std::fs::write(file, "").unwrap();
        }
        let look = |program: &str| find_in([first.clone(), second.clone()].into_iter(), &windows_names(program));
        assert_eq!(look("codex"), Some(first.join("codex.cmd")));
        assert_eq!(look("claude"), Some(second.join("claude.exe")));
        assert_eq!(look("claude.exe"), Some(second.join("claude.exe")));
        assert_eq!(look("grok"), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn reads_the_path_of_windows() {
        let own = [("Path", r"C:\Windows"), ("USERPROFILE", r"C:\Users\a"), ("APPDATA", "")];
        let variables = with_one_path(own.into_iter().map(|(name, value)| (name.to_owned(), value.to_owned())));
        assert_eq!(variables["PATH"], r"C:\Windows");
        assert!(!variables.contains_key("Path"));
        let folders = windows_folders(&variables);
        assert!(folders.contains(&Path::new(r"C:\Users\a").join(r".local\bin")));
        // Without the variable there is no such folder, and not one beside the app.
        assert_eq!(folders.len(), 5);
    }

    #[test]
    fn other_programs_get_a_plain_path() {
        assert_eq!(without_prefix(r"\\?\C:\work\app"), r"C:\work\app");
        assert_eq!(without_prefix(r"C:\work"), r"C:\work");
        assert_eq!(without_prefix(r"\\?\UNC\server\share"), r"\\?\UNC\server\share");
        assert_eq!(without_prefix("/home/a"), "/home/a");
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(without_prefix(&long), long);
    }

    #[cfg(unix)]
    #[test]
    fn the_login_shell_gives_a_path() {
        assert!(from_login_shell().is_some_and(|variables| variables.contains_key("PATH")));
    }
}
