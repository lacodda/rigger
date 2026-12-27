//! The server as a process, met through its pipes: what only a process can
//! get wrong. A word on standard output that is not a message, a session that
//! ends in a failure because the client left - a client cannot recover from
//! the first and reports the second.
//!
//! This program is both ends: asked to `serve` it is the server, and
//! otherwise it starts itself and is the client. A test harness would print
//! its own lines on standard output, among the answers.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};

use lacodda_mcp::{Server, Tool};
use serde_json::{Value, json};

fn main() {
    if std::env::args().nth(1).as_deref() == Some("serve") {
        return serve();
    }
    let checks: [(&str, fn()); 3] = [
        ("what_a_tool_prints_never_reaches_the_client", what_a_tool_prints_never_reaches_the_client),
        (
            "a_client_that_closes_the_stream_ends_the_session_well",
            a_client_that_closes_the_stream_ends_the_session_well,
        ),
        ("a_client_that_stops_reading_ends_it_well_too", a_client_that_stops_reading_ends_it_well_too),
    ];
    for (name, check) in checks {
        check();
        println!("{name} ... ok");
    }
}

/// A server whose tools do what a tool must not.
fn serve() {
    let quiet = |name: &str| Tool::reads(name, "Prints on standard output, which is not its to use.");
    let server = Server::new("sample", "1.0.0")
        .tool(quiet("print"), |(), _| {
            println!("a line from the tool");
            Ok::<_, String>("printed")
        })
        .tool(quiet("start"), |(), _| {
            // A program started by a tool has the same standard output unless
            // it is told otherwise. This one prints a line and is done.
            let started = Command::new(std::env::current_exe().unwrap()).arg("serve").stdin(Stdio::null()).status();
            started.map(|status| format!("started: {}", status.success()))
        })
        .tool(quiet("panic"), |(), _| -> Result<String, String> { panic!("a shelf fell") })
        .tool(quiet("mumble"), |(), _| {
            print!("no end of line");
            Ok::<_, String>("mumbled")
        });
    println!("before the server");
    server.serve(&mut ()).unwrap();
    println!("after the server");
}

fn start() -> Child {
    Command::new(std::env::current_exe().unwrap())
        .arg("serve")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn call(id: i64, name: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name } })
}

/// The program prints before it serves, while it serves - from a tool, from a
/// program a tool starts, in a line left unfinished - and after. The client
/// reads the answers alone, and the rest is where a person looks for it.
fn what_a_tool_prints_never_reaches_the_client() {
    let mut child = start();
    let mut input = child.stdin.take().unwrap();
    // The unfinished line comes last: a whole one after it would carry it out.
    for (name, id) in ["print", "start", "panic", "print", "mumble"].into_iter().zip(1..) {
        writeln!(input, "{}", call(id, name)).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "the server ended with {}", output.status);

    let out = String::from_utf8(output.stdout).unwrap();
    let mut lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.first(), Some(&"before the server"), "{out}");
    assert_eq!(lines.pop(), Some("after the server"), "the stream was not given back: {out}");
    let answers: Vec<Value> = lines[1..]
        .iter()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("not a message on standard output: {line:?} ({e})")))
        .collect();
    let said: Vec<&str> = answers.iter().map(|answer| answer["result"]["content"][0]["text"].as_str().unwrap()).collect();
    assert_eq!(
        said,
        [
            "printed",
            "started: true",
            "sample failed over `panic`, which is a defect in sample and not in the call: a shelf fell",
            "printed",
            "mumbled",
        ]
    );

    let err = String::from_utf8(output.stderr).unwrap();
    for printed in ["a line from the tool", "before the server", "a shelf fell", "no end of line"] {
        assert!(err.contains(printed), "`{printed}` was lost: {err}");
    }
}

fn a_client_that_closes_the_stream_ends_the_session_well() {
    let mut child = start();
    drop(child.stdin.take());
    let mut out = String::new();
    child.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    assert_eq!(out.lines().collect::<Vec<_>>(), ["before the server", "after the server"]);
    assert!(child.wait().unwrap().success());
}

/// A client that is killed takes both ends with it, and a server may be
/// writing to it at that moment.
fn a_client_that_stops_reading_ends_it_well_too() {
    let mut child = start();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "before the server");
    drop(output);
    // The stream is still open for requests; only the answers have nowhere to
    // go. The server may be gone before the last of these is written.
    for id in 0..3 {
        let _ = writeln!(input, "{}", call(id, "print"));
    }
    let output = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&output.stderr);
    // The line this program prints afterwards has nowhere to go either, and
    // that is its own failure: what is asked here is how the server ended.
    assert!(!err.contains("called `Result::unwrap()`"), "the server failed over a client that left: {err}");
}
