//! Another product of the line, asked through its command line.
//!
//! A neighbour is optional: a machine without it loses what it would have said
//! and nothing else. So a run comes to one of three things - it said something,
//! it is not here, it said no - and none of them is an error of rigger's.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What running a neighbour came to.
pub enum Ran {
    /// It succeeded, and this is what it printed.
    Said(String),
    Absent,
    /// It failed, with the first line it said about it.
    Refused(String),
}

/// The program to run for a neighbour: the one its environment variable names,
/// or its own name on the `PATH`. A scratch record reaches only the first (see
/// `paths::scratch`), which is how the tests see one at all.
pub fn program(name: &str, env: &str) -> Option<OsString> {
    match std::env::var_os(env) {
        Some(named) if !named.is_empty() => Some(named),
        _ if crate::paths::scratch() => None,
        _ => Some(name.into()),
    }
}

/// Runs a neighbour and waits for it, within the patience given.
///
/// Both of its streams are read while it runs, each on a thread of its own:
/// a long answer is more than a pipe holds, and a program blocked on writing to
/// a pipe nobody reads would look exactly like one that does not answer.
pub fn run(program: &OsStr, args: &[impl AsRef<OsStr>], patience: Duration) -> Ran {
    let name = std::path::Path::new(program).file_stem().unwrap_or(program).to_string_lossy().into_owned();
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ran::Absent,
        Err(e) => return Ran::Refused(e.to_string()),
    };
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if began.elapsed() < patience => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Ran::Refused(format!("{name} did not answer within {} seconds", patience.as_secs()));
            }
            Err(e) => return Ran::Refused(e.to_string()),
        }
    };
    let said = stdout.join().unwrap_or_default();
    if status.success() {
        return Ran::Said(said);
    }
    let complaint = stderr.join().unwrap_or_default();
    let no = format!("{name} said no");
    let first = complaint.lines().find(|l| !l.trim().is_empty()).unwrap_or(&no).trim();
    // Its own `error:` would stand beside rigger's: "error: ... error: ...".
    let first = first.strip_prefix("error:").map(str::trim).unwrap_or(first);
    Ran::Refused(first.to_string())
}

fn drain<R: Read + Send + 'static>(stream: Option<R>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}
