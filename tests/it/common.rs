//! What the tests of the program share: rigger on a record of its own, and git
//! in the hands of nobody in particular.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use assert_cmd::Command;
use serde_json::Value;

/// What an assistant's terminal says of itself.
pub const ASSISTANTS: [&str; 8] = [
    "AI_AGENT",
    "CLAUDECODE",
    "CODEX_SANDBOX",
    "CURSOR_AGENT",
    "GEMINI_CLI",
    "CLAUDE_CODE_SESSION_ID",
    "CODEX_THREAD_ID",
    "CODEX_SESSION_ID",
];

/// Rigger on the record in `data`, and on nothing else of this machine: skills
/// are written beside the record, and no neighbour is asked. A test that wants
/// one of these names its own over them.
pub fn rigger(data: &Path) -> Command {
    let mut cmd = Command::cargo_bin("rigger").unwrap();
    cmd.env("RIGGER_DATA_DIR", data);
    cmd.env("RIGGER_SKILLS_DIR", data.join("skills"));
    cmd.env("CLAUDE_CONFIG_DIR", data.join("assistant"));
    cmd.env("CODEX_HOME", data.join("codex"));
    cmd.env("GEMINI_CLI_HOME", data.join("gemini"));
    cmd.env("PATH", without_assistants());
    for named in ["RIGGER_PROFILE", "RIGGER_INTAKE_DIRS", "RIGGER_KASL", "RIGGER_NOOMA", "RIGGER_GH"] {
        cmd.env_remove(named);
    }
    // Whose command it is follows from these, and a test has to say the same
    // from an assistant's terminal as from any other.
    for assistant in ASSISTANTS {
        cmd.env_remove(assistant);
    }
    cmd
}

/// The PATH of this machine with no assistant on it: what is said of those that
/// are there must not differ from one machine to the next.
pub fn without_assistants() -> &'static OsStr {
    static PATH: OnceLock<OsString> = OnceLock::new();
    PATH.get_or_init(|| {
        let has = |dir: &Path, name: &str| ["", ".cmd", ".exe"].iter().any(|ending| dir.join(format!("{name}{ending}")).is_file());
        let dirs = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|dir| has(dir, "git") || !["claude", "codex", "gemini"].iter().any(|name| has(dir, name)))
            .collect::<Vec<_>>();
        std::env::join_paths(dirs).unwrap()
    })
}

/// The program as a process a test talks to while it runs.
pub fn process() -> std::process::Command {
    process_of(&assert_cmd::cargo::cargo_bin("rigger"))
}

/// A copy of it in another place.
pub fn process_of(program: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    for assistant in ASSISTANTS {
        cmd.env_remove(assistant);
    }
    cmd
}

/// Puts a project into the record a day before the releases a test makes of it:
/// what went out before the record knew it is not counted as its work.
pub fn known_since_yesterday(data: &Path, project: &str) {
    rusqlite::Connection::open(data.join("profiles/line/rigger.db"))
        .unwrap()
        .execute(
            "UPDATE projects SET created_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 day') WHERE name = ?1",
            [project],
        )
        .unwrap();
}

/// A new record in `data`.
pub fn init(data: &Path) {
    rigger(data).arg("init").assert().success();
}

/// What a command that succeeds prints.
pub fn output(data: &Path, args: &[&str]) -> String {
    let out = rigger(data).args(args).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

/// What a command that is refused says.
pub fn refusal(data: &Path, args: &[&str]) -> String {
    let out = rigger(data).args(args).assert().failure();
    String::from_utf8(out.get_output().stderr.clone()).unwrap()
}

/// The document a command prints with `--json`.
pub fn json(data: &Path, args: &[&str]) -> Value {
    let out = rigger(data).args(args).arg("--json").assert().success();
    serde_json::from_slice(&out.get_output().stdout).unwrap_or_else(|e| panic!("rigger {args:?} --json: {e}"))
}

pub fn queue(data: &Path) -> Value {
    json(data, &["queue"])
}

/// Runs git in `dir`, and gives back what it printed.
pub fn git(dir: &Path, args: &[&str]) -> String {
    run_git(dir, args, None)
}

/// The same at a moment of its own: the author's date and the committer's.
pub fn git_at(dir: &Path, args: &[&str], at: &str) -> String {
    run_git(dir, args, Some(at))
}

fn run_git(dir: &Path, args: &[&str], at: Option<&str>) -> String {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    if let Some(at) = at {
        cmd.env("GIT_AUTHOR_DATE", at).env("GIT_COMMITTER_DATE", at);
    }
    let out = cmd.output().unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Commits `file` with the message as its text, which makes every commit of a
/// test a change.
pub fn commit(root: &Path, file: &str, message: &str) {
    write_message(root, file, message);
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", message]);
}

pub fn commit_at(root: &Path, file: &str, message: &str, at: &str) {
    write_message(root, file, message);
    git(root, &["add", "."]);
    git_at(root, &["commit", "--quiet", "-m", message], at);
}

fn write_message(root: &Path, file: &str, message: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, message).unwrap();
}

/// A program that stands in for a neighbour: a batch file on Windows, a shell
/// script elsewhere.
pub fn program(dir: &Path, name: &str, windows: &str, unix: &str) -> PathBuf {
    if cfg!(windows) {
        let path = dir.join(format!("{name}.cmd"));
        std::fs::write(&path, format!("@echo off\r\n{}\r\n", windows.replace('\n', "\r\n"))).unwrap();
        path
    } else {
        let path = dir.join(name);
        let text = dir.join(format!("{name}.sh"));
        std::fs::write(&text, format!("#!/bin/sh\n{unix}\n")).unwrap();
        put_program(&text, &path);
        path
    }
}

/// Puts a program where a test will start it from.
///
/// Another process writes it on Unix. Written by this one, the file could still
/// be open for writing in a child another test was starting at that moment, and
/// Linux refuses to run a program that is: "Text file busy", one run in many.
pub fn put_program(from: &Path, to: &Path) {
    if cfg!(windows) {
        std::fs::copy(from, to).unwrap();
        return;
    }
    let put = std::process::Command::new("install").args(["-m", "755"]).arg(from).arg(to).status().unwrap();
    assert!(put.success(), "{} was not put in its place", to.display());
}

/// An ffmpeg that takes every recording for one of ninety seconds and every
/// frame of it for the same picture, for `RIGGER_FFMPEG`.
pub fn ffmpeg(dir: &Path) -> PathBuf {
    program(dir, "ffprobe", "echo video,90.000000", "echo video,90.000000");
    program(
        dir,
        "ffmpeg",
        "setlocal enabledelayedexpansion\nfor %%a in (%*) do set \"last=%%~a\"\necho a picture> \"!last!\"",
        "for last; do :; done\necho 'a picture' > \"$last\"",
    )
}

/// A page of releases on this machine that answers as GitHub does: the newest
/// stable one by where `latest` leads, all of them as a list of `tags`, and the
/// files that lie in `files`. Gives back its address, for `RIGGER_RELEASES`.
pub fn releases(stable: &str, tags: &[&str], files: &Path) -> String {
    use std::io::{BufRead, BufReader, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let place = format!("http://{}/releases", server.local_addr().unwrap());
    let targets = ["x86_64-pc-windows-msvc.zip", "x86_64-unknown-linux-musl.tar.gz", "aarch64-apple-darwin.tar.gz"];
    let list: Vec<Value> = tags
        .iter()
        .map(|tag| {
            let assets = targets.map(|target| serde_json::json!({ "name": format!("rigger-{tag}-{target}") }));
            serde_json::json!({ "tag_name": tag, "assets": assets })
        })
        .collect();
    let (list, latest, files) = (Value::from(list).to_string(), format!("{place}/tag/{stable}"), files.to_path_buf());
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
            let asked = lines.next().unwrap_or_default();
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let path = asked.split(' ').nth(1).unwrap_or_default();
            let (status, body) = if path.ends_with("/latest") {
                (format!("302 Found\r\nLocation: {latest}"), Vec::new())
            } else if path.contains("?per_page") {
                ("200 OK\r\nContent-Type: application/json".to_string(), list.clone().into_bytes())
            } else {
                match std::fs::read(files.join(path.rsplit('/').next().unwrap_or_default())) {
                    Ok(file) => ("200 OK\r\nContent-Type: application/octet-stream".to_string(), file),
                    Err(_) => ("404 Not Found".to_string(), Vec::new()),
                }
            };
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
        }
    });
    place
}
