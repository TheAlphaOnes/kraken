//! Loads things from the internet with `curl`, which comes with the system, so
//! that the app needs no library for it. Nothing that comes back is trusted.

use std::process::{Command, Stdio};

use crate::agents::environment;

#[derive(Debug)]
pub enum Failure {
    /// The server answered with this and not with the thing.
    Status(u16),
    TooLarge,
    /// Without an answer, such as without a network.
    Unreachable(String),
}

/// For addresses with HTTPS, of which each answer has at most this many bytes.
pub fn curl(largest: usize) -> Command {
    let mut command = Command::new("curl");
    command
        // First, so that the settings of the user cannot change the rest.
        .arg("--disable")
        .args(["--silent", "--show-error", "--fail", "--location", "--max-redirs", "3", "--max-time", "20"])
        .args(["--proto", "=https", "--max-filesize", &largest.to_string()])
        // Has the proxy of the user.
        .envs(environment::variables())
        .stdin(Stdio::null());
    environment::hide_window(&mut command);
    command
}

pub fn load(command: &mut Command) -> Result<Vec<u8>, Failure> {
    let output = command.output().map_err(|error| Failure::Unreachable(error.to_string()))?;
    if output.status.success() { Ok(output.stdout) } else { Err(failure(output.status.code(), &output.stderr)) }
}

/// Curl tells a status only in words: `The requested URL returned error: 404`.
fn failure(code: Option<i32>, stderr: &[u8]) -> Failure {
    let words = String::from_utf8_lossy(stderr);
    let status = words.lines().find_map(|line| {
        let after = line.split("returned error: ").nth(1)?;
        after.split_whitespace().next()?.parse().ok()
    });
    match (status, code) {
        (Some(status), _) => Failure::Status(status),
        (None, Some(63)) => Failure::TooLarge,
        _ => Failure::Unreachable(words.trim().trim_start_matches("curl: ").to_owned()),
    }
}

/// A part of an address. A `/` stays, so that it also takes a path.
pub fn escape(part: &str) -> String {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte);
    part.bytes().map(|byte| if is_plain(byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_what_has_a_meaning() {
        assert_eq!(escape("a b/c#[1]?é.md"), "a%20b/c%23%5B1%5D%3F%C3%A9.md");
    }

    #[test]
    fn tells_what_went_wrong() {
        let missing = failure(Some(22), b"curl: (22) The requested URL returned error: 404\n");
        assert!(matches!(missing, Failure::Status(404)));
        assert!(matches!(failure(Some(63), b"curl: (63) Maximum file size exceeded"), Failure::TooLarge));
        let Failure::Unreachable(words) = failure(Some(6), b"curl: (6) Could not resolve host: x\n") else { panic!() };
        assert_eq!(words, "(6) Could not resolve host: x");
    }
}
