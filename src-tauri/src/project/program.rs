//! Runs a program such as Git to its end, and gives what it wrote.

use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// `name` is for the user. Without `patience` it can take as long as it wants, such as an upload.
pub fn run(name: &str, command: &mut Command, patience: Option<Duration>, input: &[u8]) -> Result<Vec<u8>, String> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000); // No window.
    let mut child = command.spawn().map_err(|error| format!("Could not start {name}: {error}"))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Err(format!("{name} has no input or output."));
    };
    let input = input.to_owned();
    // Fails when the program ends early, which its status tells.
    thread::spawn(move || drop(stdin.write_all(&input)));
    let (output, problem) = (read(stdout), read(stderr));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if patience.is_some_and(|patience| started.elapsed() > patience) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name} took too long."));
        }
        // Short for Git, which is often done at once. Longer for what takes time anyway.
        thread::sleep(Duration::from_millis(if started.elapsed().as_secs() < 1 { 2 } else { 50 }));
    };
    let unreadable = |_| format!("Could not read from {name}.");
    let output = output.join().map_err(unreadable)?;
    if status.success() {
        return Ok(output);
    }
    let problem = problem.join().map_err(unreadable)?;
    // Some reasons, such as "nothing to commit", are only in the output.
    let reason = [problem, output].iter().map(|text| String::from_utf8_lossy(text).trim().to_owned()).find(|text| !text.is_empty());
    Err(format!("{name}: {}", reason.unwrap_or_else(|| "It failed and gave no reason.".to_owned())))
}

fn read(mut from: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut all = Vec::new();
        // What came before a failure is still worth showing.
        let _ = from.read_to_end(&mut all);
        all
    })
}
