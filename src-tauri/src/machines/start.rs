//! Starts an agent on the machine where the folder of its chat is, as if it ran here: `hop exec` passes on what
//! it reads and writes, also through a connection that was lost for a while.

use std::{path::Path, process::Command};

use serde_json::Value;

use super::{hop, places::{self, Place}};

/// A profile of the shell has the PATH and the keys, as in a terminal there. It may print or ask something, so it
/// gets neither the input nor the output of the agent.
const RUN: &str = r#"s=$SHELL
[ -x "$s" ] || s=$(getent passwd "$(id -un)" 2>/dev/null | cut -d: -f7)
[ -x "$s" ] || s=/bin/sh
case ${s##*/} in
  fish) exec "$s" -lic 'exec env $argv <&4 >&3' "$@" 3>&1 4<&0 >&2 </dev/null ;;
  *) exec "$s" -lic 'exec "$@" <&4 >&3 3>&- 4<&-' "$s" "$@" 3>&1 4<&0 >&2 </dev/null ;;
esac"#;
/// How long it goes on without a connection, such as while this computer sleeps. It ends at once when the app closes.
const KEEP: &str = "24h";
/// What the app gives to each agent.
const OWN_VARIABLES: &str = "KRAKEN*";

/// The program, ready for its arguments. `names` are the variables that it needs, which the caller sets.
pub fn program<'a>(place: &Place, root: &Path, program: &str, names: impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let inside = root.strip_prefix(&place.top).map_err(|_| "This folder is not in the worktree.".to_owned())?;
    let folder = Path::new(&place.folder()).join(inside);
    let mut command = hop::command(&["exec", "--keep", KEEP, "--env", OWN_VARIABLES])?;
    for name in names {
        command.args(["--env", name]);
    }
    hop::check_name(&place.machine)?;
    command.arg("--dir").arg(folder).args([place.machine.as_str(), "--", "/bin/sh", "-c", RUN, "sh", program]);
    // Tells `paths_of` which folder it is.
    command.current_dir(root);
    Ok(command)
}

/// Whether the machine has the program. An error when it cannot be asked.
pub fn has(place: &Place, root: &Path, wanted: &str) -> Result<bool, String> {
    let output = program(place, root, "sh", std::iter::empty())?
        .args(["-c", r#"if command -v "$1" >/dev/null; then echo yes; else echo no; fi"#, "sh", wanted])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Could not start hop: {error}"))?;
    match String::from_utf8_lossy(&output.stdout).trim() {
        "yes" => Ok(true),
        "no" => Ok(false),
        _ => Err(hop::plain(String::from_utf8_lossy(&output.stderr).trim())),
    }
}

/// The same worktree, as both sides call it.
#[derive(Clone, Debug)]
pub struct Paths {
    here: String,
    there: String,
}

/// For a command from `program`. `None` for a program of this computer.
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
