//! Starts an agent on the machine where the folder of its chat is, as if it ran here: `hop exec` passes on what
//! it reads and writes, also through a connection that was lost for a while.

use std::{
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

use portable_pty::CommandBuilder;
use serde_json::Value;

use super::{hop, places::{self, Place}};
use crate::project::program;

/// A profile of the shell has the PATH and the keys, as in a terminal there. It may print or ask something, so it
/// gets neither the input nor the output of the agent.
const RUN: &str = r#"case ${s##*/} in
  fish) exec "$s" -lic 'exec env $argv <&4 >&3' "$@" 3>&1 4<&0 >&2 </dev/null ;;
  *) exec "$s" -lic 'command -v "$1" >/dev/null || { echo "$1 is not installed there." >&2; exit 127; }
    exec "$@" <&4 >&3 3>&- 4<&-' "$s" "$@" 3>&1 4<&0 >&2 </dev/null ;;
esac"#;
/// A service often does not know the shell of the user.
const SHELL: &str = r#"s=$SHELL
[ -x "$s" ] || s=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7)
[ -x "$s" ] || s=/bin/sh
"#;
/// A terminal goes on when the connection ends, so it leaves a note for `END`.
const TERMINAL: &str = r#"d=$HOME/.cache/krakencode
mkdir -p "$d" && echo $$ >"$d/$1.pid"
trap 'rm -f "$d/$1.pid"' EXIT
if [ -n "$2" ]; then "$s" -lic "$2"; else "$s" -l; fi"#;
/// Ends a terminal with everything in it, also what put itself in the background. Another process can have its number by now, so it looks at the name.
const END: &str = r#"f=$HOME/.cache/krakencode/$1.pid
p=$(cat "$f" 2>/dev/null) || exit 0
case $(ps -o args= -p "$p") in *"$1"*) ;; *) rm -f "$f"; exit 0 ;; esac
tty=$(ps -o tty= -p "$p" | tr -d ' ')
case $tty in *[a-z]*) all=$(ps -A -o pid=,tty= | awk -v tty="$tty" '$2 == tty { print $1 }') ;; *) all=$p ;; esac
kill -HUP $all 2>/dev/null
sleep 1
kill -KILL $all 2>/dev/null
rm -f "$f""#;
/// Which agents are there, and whether they are signed in: an id, a program and how to ask it, each.
const LOOK: &str = r#"while [ $# -ge 3 ]; do
  (
    if ! command -v "$2" >/dev/null; then state=missing
    elif [ -z "$3" ] || "$2" $3 >/dev/null 2>&1 </dev/null; then state=ready
    else state=signedOut; fi
    echo "$1 $state"
  ) &
  shift 3
done
wait"#;
/// How long it goes on without a connection, such as while this computer sleeps. It ends at once when the app closes.
const KEEP: &str = "24h";
/// The same for a terminal, which goes on when the app ends in a way that nobody expected.
const KEEP_TERMINAL: &str = "2h";
/// An agent can take seconds to tell whether it is signed in.
const LOOK_TIME: Duration = Duration::from_secs(40);
/// What the app gives to each agent.
const OWN_VARIABLES: &str = "KRAKEN*";

/// The program, ready for its arguments. `names` are the variables that it needs, which the caller sets.
pub fn command<'a>(place: &Place, root: &Path, program: &str, names: impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let inside = root.strip_prefix(&place.top).map_err(|_| "This folder is not in the worktree.".to_owned())?;
    hop::check_name(&place.machine)?;
    let mut command = hop::command(&["exec", "--keep", KEEP, "--env", OWN_VARIABLES])?;
    for name in names {
        command.args(["--env", name]);
    }
    command.arg("--dir").arg(Path::new(&place.folder()).join(inside));
    command.args([place.machine.as_str(), "--", "/bin/sh", "-c", &format!("{SHELL}{RUN}"), "sh", program]);
    // Tells `paths_of` which folder it is.
    command.current_dir(root);
    Ok(command)
}

/// Whether the machine has the program. An error when it cannot be asked.
pub fn has(place: &Place, root: &Path, wanted: &str) -> Result<bool, String> {
    let output = command(place, root, "sh", std::iter::empty())?
        .args(["-c", r#"if command -v "$1" >/dev/null; then echo yes; else echo no; fi"#, "sh", wanted])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Could not start hop: {error}"))?;
    match String::from_utf8_lossy(&output.stdout).trim() {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(hop::plain(String::from_utf8_lossy(&output.stderr).trim())),
    }
}

/// The shell of the user on the machine, or one command in it. `end` ends it with the same mark.
pub fn terminal(place: &Place, root: &Path, mark: &str, line: Option<&str>) -> Result<Command, String> {
    let inside = root.strip_prefix(&place.top).map_err(|_| "This folder is not in the worktree.".to_owned())?;
    hop::check_name(&place.machine)?;
    let mut command = hop::command(&["exec", "--tty", "--keep", KEEP_TERMINAL])?;
    for name in ["TERM", "COLORTERM", "TERM_PROGRAM"] {
        command.args(["--env", name]);
    }
    command.arg("--dir").arg(Path::new(&place.folder()).join(inside));
    command.args([&place.machine, "--", "/bin/sh", "-c", &format!("{SHELL}{TERMINAL}"), "sh", mark, line.unwrap_or_default()]);
    Ok(command)
}

/// For `terminal`.
pub fn mark() -> Result<String, String> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    Ok(format!("kraken-{}", bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>()))
}

/// The same command, for a pseudo terminal.
pub fn builder(command: &Command) -> CommandBuilder {
    let mut builder = CommandBuilder::new(command.get_program());
    builder.args(command.get_args());
    builder.env_clear();
    command.get_envs().filter_map(|(name, value)| Some((name, value?))).for_each(|(name, value)| builder.env(name, value));
    if let Some(folder) = command.get_current_dir() {
        builder.cwd(folder);
    }
    builder
}

/// Does not wait, and goes on when the app closes meanwhile.
pub fn end(machine: &str, mark: &str) {
    let started = hop::script(machine, END, &[mark]).and_then(|mut command| {
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|error| error.to_string())
    });
    match started {
        // Nobody else would remove it from the list of processes.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => eprintln!("could not end a terminal on {machine}: {error}"),
    }
}

/// Such as `("codex", "signedOut")`, of these: an id, a program, and the words that ask whether it is signed in.
pub fn agents(machine: &str, wanted: &[[String; 3]]) -> Result<Vec<(String, String)>, String> {
    hop::check_name(machine)?;
    let mut command = hop::command(&["exec", machine, "--", "/bin/sh", "-c", &format!("{SHELL}{RUN}"), "sh", "sh", "-c", LOOK, "sh"])?;
    command.args(wanted.as_flattened());
    let output = program::run(hop::PROGRAM, &mut command, Some(LOOK_TIME), b"").map_err(|error| hop::plain(&error))?;
    let output = String::from_utf8_lossy(&output);
    Ok(output.lines().filter_map(|line| line.split_once(' ')).map(|(id, state)| (id.to_owned(), state.to_owned())).collect())
}

/// The same worktree, as both sides call it.
#[derive(Clone, Debug)]
pub struct Paths {
    here: String,
    there: String,
}

/// For a command from `command`. `None` for a program of this computer.
pub fn paths_of(command: &Command) -> Option<Paths> {
    let is_hop = Path::new(command.get_program()).file_stem().is_some_and(|name| name == hop::PROGRAM);
    paths(&places::of(command.get_current_dir().filter(|_| is_hop)?)?)
}

/// `None` before the first files were sent.
pub fn paths(place: &Place) -> Option<Paths> {
    Some(Paths { here: place.top.to_string_lossy().into_owned(), there: place.there.clone()? })
}

impl Paths {
    /// For what goes to the machine.
    pub fn to_there(&self, message: &mut Value) {
        swap(message, &self.here, &self.there);
    }

    /// For what comes from it.
    pub fn to_here(&self, message: &mut Value) {
        swap(message, &self.there, &self.here);
    }
}

fn swap(value: &mut Value, from: &str, to: &str) {
    match value {
        Value::String(text) => {
            if let Some(changed) = swapped(text, from, to) {
                *text = changed;
            }
        }
        Value::Array(values) => values.iter_mut().for_each(|value| swap(value, from, to)),
        Value::Object(fields) => {
            fields.values_mut().for_each(|value| swap(value, from, to));
            // Codex lists the files that it changes by their path.
            let paths: Vec<_> = fields.keys().filter_map(|key| Some((key.clone(), swapped(key, from, to)?))).collect();
            for (old, new) in paths {
                if let Some(value) = fields.remove(&old) {
                    fields.insert(new, value);
                }
            }
        }
        _ => {}
    }
}

/// `None` when it is not in the text. The folder “work-2” is another one than “work”.
fn swapped(text: &str, from: &str, to: &str) -> Option<String> {
    let mut parts = text.split(from);
    let mut changed = parts.next()?.to_owned();
    let mut is_in = false;
    for part in parts {
        let is_longer = part.starts_with(|next: char| next.is_alphanumeric() || next == '-' || next == '_');
        changed.push_str(if is_longer { from } else { to });
        changed.push_str(part);
        is_in |= !is_longer;
    }
    is_in.then_some(changed)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_side_reads_its_own_paths() {
        let paths = Paths { here: "/a b/work".into(), there: "/home/me/work".into() };
        let mut message = json!({
            "cwd": "/a b/work",
            "changes": { "/a b/work/x.rs": ["see /a b/work/y and /a b/work-2/z."] },
            "count": 1,
        });
        let before = message.clone();
        paths.to_there(&mut message);
        assert_eq!(
            message,
            json!({
                "cwd": "/home/me/work",
                "changes": { "/home/me/work/x.rs": ["see /home/me/work/y and /a b/work-2/z."] },
                "count": 1,
            })
        );
        paths.to_here(&mut message);
        assert_eq!(message, before);
    }
}
