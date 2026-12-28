//! Runs `hop`, the program of the user that reaches their other computers. Only this file starts it.
//!
//! Its output comes from another computer, so it is data and never a command.

use std::{path::PathBuf, process::Command, time::Duration};

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{agents::environment, project::program};

pub const PROGRAM: &str = "hop";
/// How long a command goes on without a connection, such as while this computer sleeps. It ends at once when the app closes.
pub const KEEP: &str = "24h";
/// A machine that is asleep does not answer at all.
const PATIENCE: Duration = Duration::from_secs(30);
/// Installed programs are not always in the PATH of a service.
const FOLDERS: &str = r#"PATH="$PATH:/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin"; export PATH"#;

pub fn command(args: &[&str]) -> Result<Command, String> {
    let program = environment::find(PROGRAM).ok_or("hop is not installed. Get it in the settings, under Machines.")?;
    let mut command = Command::new(program);
    command.args(args).env_clear().envs(environment::variables()).current_dir(home()?);
    environment::hide_window(&mut command);
    Ok(command)
}

fn home() -> Result<PathBuf, String> {
    std::env::home_dir().ok_or_else(|| "This computer has no home folder.".to_owned())
}

pub fn run(args: &[&str]) -> Result<Vec<u8>, String> {
    program::run(PROGRAM, &mut command(args)?, Some(PATIENCE), b"").map_err(|error| plain(&error))
}

/// One request to `hop api`, for what must not stand in an argument.
pub fn ask(request: &Value) -> Result<Value, String> {
    let output = program::run(PROGRAM, &mut command(&["api"])?, Some(PATIENCE), format!("{request}\n").as_bytes()).map_err(|error| plain(&error))?;
    let answer = output.split(|byte| *byte == b'\n').next().and_then(|line| serde_json::from_slice::<Value>(line).ok());
    let answer = answer.ok_or("hop gave no answer. Update it.")?;
    match answer.get("error") {
        None => Ok(answer),
        Some(error) => Err(plain(error.get("message").and_then(Value::as_str).or(error.as_str()).unwrap_or("It failed and gave no reason."))),
    }
}

pub fn read<T: DeserializeOwned>(args: &[&str]) -> Result<T, String> {
    serde_json::from_slice(&run(args)?).map_err(|error| format!("Could not understand hop. Update it. ({error})"))
}

/// Runs one of our scripts on a machine, in its shared folder. The values go beside the script, never into it.
pub fn script(machine: &str, script: &str, values: &[&str]) -> Result<Command, String> {
    script_in(machine, "", script, values)
}

/// The same, in a folder of the shared one.
pub fn script_in(machine: &str, folder: &str, script: &str, values: &[&str]) -> Result<Command, String> {
    check_name(machine)?;
    let mut command = command(&["exec", "--keep", KEEP])?;
    if !folder.is_empty() {
        command.args(["--dir", folder]);
    }
    command.args([machine, "--", "/bin/sh", "-c", &format!("{FOLDERS}\n{script}"), "sh"]);
    command.args(values);
    Ok(command)
}

/// Whether a job there is one of them, and not what the user or an agent runs.
pub fn is_script(command: &[String]) -> bool {
    command.get(2).is_some_and(|text| text.starts_with(FOLDERS))
}

pub fn run_script(machine: &str, text: &str, values: &[&str]) -> Result<Vec<u8>, String> {
    program::run(PROGRAM, &mut script(machine, text, values)?, Some(PATIENCE * 4), b"").map_err(|error| plain(&error))
}

/// It comes from the page, and must not be read as an option.
pub fn check_name(machine: &str) -> Result<(), String> {
    let is_name = !machine.is_empty() && !machine.starts_with('-') && !machine.contains(char::is_control);
    is_name.then_some(()).ok_or_else(|| "This is not the name of a machine.".to_owned())
}

/// Without `hop: hop: ` before the words for the user.
pub fn plain(error: &str) -> String {
    let words = error.trim_start_matches("hop: ");
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_jobs_of_our_own_scripts() {
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
        let own = format!("{FOLDERS}\n# Tells how the folder of a chat is now");
        assert!(is_script(&words(&["/bin/sh", "-c", &own, "sh"])));
        assert!(!is_script(&words(&["/bin/sh", "-c", "sleep 60", "sh"])));
        assert!(!is_script(&words(&["/bin/sh", "-c"])));
    }
}
