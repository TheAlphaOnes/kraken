//! The user's own environment. An app opened from Finder does not get it, but
//! the agents need it: to be found, and for keys that a shell profile sets.

use std::{
    collections::HashMap,
    env,
    io::Read,
    path::PathBuf,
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

pub fn variables() -> &'static HashMap<String, String> {
    static VARIABLES: OnceLock<HashMap<String, String>> = OnceLock::new();
    VARIABLES.get_or_init(|| {
        let mut variables = from_login_shell().unwrap_or_else(|| {
            eprintln!("could not read the environment of the login shell");
            env::vars_os()
                .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
                .collect()
        });
        let path = with_usual_folders(variables.get("PATH").map_or("", String::as_str));
        variables.insert("PATH".to_owned(), path);
        variables
    })
}

/// Looks again each time, because the user may install a program meanwhile.
pub fn find(program: &str) -> Option<PathBuf> {
    env::split_paths(variables().get("PATH")?)
        .map(|folder| folder.join(program))
        .find(|path| path.is_file())
}

fn with_usual_folders(path: &str) -> String {
    let home = env::home_dir().unwrap_or_default();
    let mut folders: Vec<PathBuf> = env::split_paths(path).collect();
    let usual = USUAL_FOLDERS.iter().map(|folder| home.join(folder));
    for folder in usual.chain(SHARED_FOLDERS.iter().map(PathBuf::from)) {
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

    #[cfg(unix)]
    #[test]
    fn the_login_shell_gives_a_path() {
        assert!(from_login_shell().is_some_and(|variables| variables.contains_key("PATH")));
    }
}
