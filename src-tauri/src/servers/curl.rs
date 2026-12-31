//! Requests with the `curl` of the system, as in `agents/registry.rs`. The address, the
//! headers and the body go to its input, because others can see its arguments.

use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStderr, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};

use tauri::Url;

use crate::agents::environment;

const CONNECT_TIME: &str = "15";
/// More is not an answer that anybody waits for.
const LONGEST_BODY: u64 = 64 * 1024 * 1024;

pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// `None` for one that lasts as long as its work.
    pub limit: Option<Duration>,
}

pub struct Response {
    pub status: u16,
    headers: Vec<(String, String)>,
    pub body: BufReader<ChildStdout>,
    errors: ChildStderr,
    call: Call,
}

/// Ends the request, also while another thread reads the answer.
#[derive(Clone)]
pub struct Call(Arc<Mutex<Child>>);

impl Call {
    pub fn is_over(&self) -> bool {
        self.0.lock().is_ok_and(|mut child| !matches!(child.try_wait(), Ok(None)))
    }

    pub fn end(&self) {
        if let Ok(mut child) = self.0.lock() {
            // Both fail when it has already ended.
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Response {
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map_or("", |(_, value)| value)
    }

    pub fn text(&mut self) -> Result<String, String> {
        let mut text = String::new();
        let read = self.body.by_ref().take(LONGEST_BODY).read_to_string(&mut text);
        read.map_err(|_| "The answer is not text.".to_owned())?;
        Ok(text)
    }

    /// Ends it from elsewhere.
    pub fn call(&self) -> Call {
        self.call.clone()
    }

    /// Why it ended, in the words of `curl`.
    pub fn complaint(&mut self) -> String {
        complaint(&mut self.errors)
    }
}

impl Drop for Response {
    fn drop(&mut self) {
        self.call.end();
    }
}

fn complaint(errors: &mut ChildStderr) -> String {
    let mut text = String::new();
    // What it says is only a help. Without it, the caller has words of its own.
    let _ = errors.read_to_string(&mut text);
    text.trim().trim_start_matches("curl: ").to_owned()
}

/// `started` gets a way to end it before there is an answer.
pub fn send(request: &Request, started: impl FnOnce(Call)) -> Result<Response, String> {
    let mut settings = format!("url = {}\nrequest = {}\n", quoted(request.url)?, quoted(request.method)?);
    for (name, value) in &request.headers {
        settings.push_str(&format!("header = {}\n", quoted(&format!("{name}: {value}"))?));
    }
    if let Some(body) = &request.body {
        // Without the last header, a large body waits for a permission that some servers never give.
        settings.push_str(&format!("data-raw = {}\nheader = \"Expect:\"\n", quoted(body)?));
    }
    let mut command = Command::new("curl");
    command
        // First, so that the settings of the user cannot change the rest.
        .arg("--disable")
        .args(["--silent", "--show-error", "--no-buffer", "--include", "--globoff", "--suppress-connect-headers"])
        // A redirect is never followed, because it could take the values elsewhere.
        .args(["--proto", "=http,https", "--connect-timeout", CONNECT_TIME, "--config", "-"])
        // Has the proxy of the user.
        .env_clear()
        .envs(environment::variables())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(limit) = request.limit {
        command.args(["--max-time", &limit.as_secs().to_string()]);
    }
    if is_here(request.url) {
        command.args(["--noproxy", "*"]);
    }
    environment::hide_window(&mut command);
    let mut child = command.spawn().map_err(|error| format!("Could not start curl: {error}"))?;
    let (Some(mut input), Some(output), Some(mut errors)) = (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err("curl has no input or output.".to_owned());
    };
    let call = Call(Arc::new(Mutex::new(child)));
    started(call.clone());
    // Fails only when it has ended, and then it has said why.
    let _ = input.write_all(settings.as_bytes());
    drop(input);
    let mut body = BufReader::new(output);
    loop {
        let Some((status, headers)) = head(&mut body) else {
            let reason = complaint(&mut errors);
            call.end();
            return Err(if reason.is_empty() { "The server did not answer.".to_owned() } else { reason });
        };
        // Only says that the real answer follows.
        if status >= 200 {
            return Ok(Response { status, headers, body, errors, call });
        }
    }
}

/// `None` when there is no answer.
fn head(body: &mut impl BufRead) -> Option<(u16, Vec<(String, String)>)> {
    let mut line = String::new();
    body.read_line(&mut line).ok()?;
    let status = line.strip_prefix("HTTP/")?.split_whitespace().nth(1)?.parse().ok()?;
    let mut headers = Vec::new();
    loop {
        line.clear();
        if body.read_line(&mut line).ok()? == 0 || line.trim_end().is_empty() {
            return Some((status, headers));
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
}

/// For the settings of `curl`. A line break would begin another one.
pub fn quoted(text: &str) -> Result<String, String> {
    if text.chars().any(char::is_control) {
        return Err("The address or a value has a line break or a character that cannot be sent.".to_owned());
    }
    Ok(format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")))
}

/// True for an address on this computer.
pub fn is_here(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else { return false };
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']);
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
}

/// Values may go there: nobody on the way can read them.
pub fn is_private(url: &str) -> bool {
    Url::parse(url).is_ok_and(|parsed| parsed.scheme() == "https" || parsed.scheme() == "http" && is_here(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_cannot_become_a_setting_of_curl() {
        assert_eq!(quoted(r#"a "b" \n"#).unwrap(), r#""a \"b\" \\n""#);
        assert!(quoted("a\noutput = x").is_err());
    }

    #[test]
    fn values_go_only_where_nobody_can_read_them() {
        assert!(is_private("https://a.example/mcp"));
        assert!(is_private("http://localhost:3000") && is_private("http://[::1]:3000") && is_private("http://127.0.0.1"));
        assert!(!is_private("http://a.example") && !is_private("http://localhost.example") && !is_private("ftp://localhost"));
    }
}
