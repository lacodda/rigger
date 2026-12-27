//! `rigger go` with a stand-in for the assistant: a script found on the `PATH`
//! the way an npm install is found, in a directory with a space in its name,
//! which writes down where it ran and what it was given and then does what the
//! test needs a session to have done.
//!
//! On Windows the stand-in is a batch file on purpose, because that is what
//! every npm install is there. The earlier `open` handed such an assistant a
//! packet on stdin, its test's stand-in read stdin happily, and Claude Code
//! itself refuses to start that way: a stand-in proves the path only if it
//! receives what the real thing would, so this one takes an argument and
//! nothing else.

use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::Command as TestCommand;
use assert_cmd::cargo::cargo_bin;
use serde_json::Value;

fn rigger(data: &Path) -> TestCommand {
    let mut cmd = TestCommand::cargo_bin("rigger").unwrap();
    cmd.env("RIGGER_DATA_DIR", data);
    cmd
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn commit(root: &Path, file: &str, message: &str) {
    std::fs::write(root.join(file), message).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", message]);
}

/// A project with a stage planned and one release behind it, its last sitting
/// over: nothing presses, and nothing is left over.
fn project(data: &Path, name: &str) -> PathBuf {
    let root = data.join("repos").join(name);
    let hub = data.join("hubs").join(name);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(hub.join("План.md"), "# План\n\n## v0.2.0 · Second\n\n- [ ] a task\n").unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&root, "a.txt", "feat: the first thing");
    git(&root, &["tag", "v0.1.0"]);
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["import", name, "--hub"]).arg(&hub).assert().success();
    rigger(data).args(["sync", name]).assert().success();
    rigger(data).args(["session", "start", name]).assert().success();
    rigger(data).args(["session", "end", name]).assert().success();
    // The record keeps seconds, and the order goes by the sitting's end.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    root
}

fn init(data: &Path) {
    rigger(data).arg("init").assert().success();
}

/// A stand-in for the assistant. Returns the directory to put on the `PATH`
/// and the file it logs to. `work` is lines both `cmd` and `sh` can run.
fn stand_in(data: &Path, work: &[String], code: i32) -> (PathBuf, PathBuf) {
    let dir = data.join("bin dir");
    std::fs::create_dir_all(&dir).unwrap();
    let log = data.join("assistant.log");
    let work = work.join("\n");
    if cfg!(windows) {
        let script = format!(
            "@echo off\r\necho cwd=%CD%>>\"{log}\"\r\necho args=%*>>\"{log}\"\r\n{}\r\nexit /b {code}\r\n",
            work.replace('\n', "\r\n"),
            log = log.display(),
        );
        std::fs::write(dir.join("stand-in.cmd"), script).unwrap();
    } else {
        let script = format!(
            "#!/bin/sh\necho \"cwd=$(pwd)\" >> '{log}'\necho \"args=$*\" >> '{log}'\n{work}\nexit {code}\n",
            log = log.display()
        );
        let path = dir.join("stand-in");
        std::fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    (dir, log)
}

/// `rigger go` with the stand-in as the assistant.
fn go(data: &Path, bin: &Path, args: &[&str]) -> TestCommand {
    let path = std::env::join_paths(std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))).unwrap();
    let mut cmd = rigger(data);
    cmd.env("PATH", path)
        .env("RIGGER_ASSISTANT", "stand-in")
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
        .arg("go")
        .args(args);
    cmd
}

fn stdout(assert: assert_cmd::assert::Assert) -> String {
    String::from_utf8(assert.get_output().stdout.clone()).unwrap()
}

fn json(cmd: &mut TestCommand) -> Value {
    serde_json::from_slice(&cmd.assert().success().get_output().stdout).unwrap()
}

/// The line the stand-in was given, and where it ran.
fn given(log: &Path) -> (String, String) {
    let text = std::fs::read_to_string(log).unwrap_or_else(|e| panic!("the assistant never ran: {e}"));
    let find = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key))
            .unwrap_or_else(|| panic!("no {key} in {text}"))
            .to_string()
    };
    (find("cwd="), find("args="))
}

/// A line of the stand-in's work that calls rigger. The record is inherited
/// through the environment, as a real session's would be.
fn rigger_line(args: &str) -> String {
    format!("\"{}\" {args}", cargo_bin("rigger").display())
}

/// The whole of the command, as the owner meets it: it starts the assistant in
/// the project that comes next, on one line that says what the sitting is for,
/// with the sitting open from the first moment, and closes it afterwards.
#[test]
fn go_starts_the_assistant_on_what_comes_next() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    project(data.path(), "second");

    let during = data.path().join("during.json");
    let second_go = data.path().join("second-go.json");
    let (bin, log) = stand_in(
        data.path(),
        &[
            // The assistant's end-of-turn hook, mid-sitting: a held sitting is
            // closed by its holder when the assistant exits, not by a turn.
            rigger_line("session end --remind"),
            format!("{} > \"{}\"", rigger_line("queue --json"), during.display()),
            format!("{} > \"{}\"", rigger_line("go first --json"), second_go.display()),
        ],
        0,
    );
    let said = stdout(go(data.path(), &bin, &[]).assert().success());

    let (cwd, args) = given(&log);
    assert!(cwd.to_lowercase().ends_with("first"), "ran in {cwd}");
    assert!(args.contains("Work on first: one theme of v0.2.0"), "{args}");
    assert!(args.contains("rigger context first"), "{args}");
    assert!(args.contains("rigger rules first"), "{args}");

    assert!(said.contains("Work on first  v0.2.0 · Second"), "{said}");
    assert!(said.contains("Starting stand-in in"), "{said}");

    // While the assistant runs, a second `go` can see someone is at it - not
    // only that a sitting is open, but that an assistant is at work in it -
    // and starts nothing there, even asked for that project by name.
    let during: Value = serde_json::from_str(&std::fs::read_to_string(&during).unwrap()).unwrap();
    assert!(during["order"][0]["unfinished"]["sitting"].is_string(), "{during:#}");
    assert_eq!(during["order"][0]["unfinished"]["sitting_live"], true, "{during:#}");
    let second_go: Value = serde_json::from_str(&std::fs::read_to_string(&second_go).unwrap()).unwrap();
    assert_eq!(second_go["busy"]["project"], "first", "{second_go:#}");
    assert_eq!(second_go["busy"]["live"], true, "{second_go:#}");
    assert!(second_go["project"].is_null(), "{second_go:#}");

    // And when it has gone, nobody is. A closed task or a release ends a turn,
    // and there was neither, so it is still this project's.
    let after = json(rigger(data.path()).args(["queue", "--json"]));
    assert!(after["order"][0]["unfinished"].is_null(), "{after:#}");
    assert_eq!(after["order"][0]["project"], "first", "{after:#}");
    assert!(
        said.contains("first closed no task, made no release and left nothing over: it is still its turn."),
        "{said}"
    );
    assert!(!said.contains("Next:"), "{said}");
}

/// A release is what a turn is for, and the screen says it happened - read from
/// the repository, not from what the assistant reported.
#[test]
fn a_release_is_said_and_the_next_project_named() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    project(data.path(), "second");

    let (bin, _) = stand_in(
        data.path(),
        &[
            "git commit --quiet --allow-empty -m \"chore(release): v0.2.0\"".to_string(),
            "git tag v0.2.0".to_string(),
        ],
        0,
    );
    let said = stdout(go(data.path(), &bin, &[]).assert().success());

    assert!(said.contains("first v0.2.0 went out."), "{said}");
    assert!(said.contains("Next: second v0.2.0"), "{said}");
    assert!(!said.contains("not finished"), "{said}");
}

/// A turn is one theme. The assistant closes a task of the version and commits
/// it, and the line moves on with no tag made and no `--force`; the turn after
/// the version's last task is its release.
#[test]
fn a_task_closed_ends_the_turn_and_the_last_one_brings_the_release() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    project(data.path(), "second");
    rigger(data.path())
        .args(["version", "add", "first", "v0.2.0", "--task", "one more"])
        .assert()
        .success();
    let stage = json(rigger(data.path()).args(["version", "show", "first", "v0.2.0", "--json"]));
    let tasks: Vec<i64> = stage["tasks"].as_array().unwrap().iter().map(|t| t["id"].as_i64().unwrap()).collect();
    assert_eq!(tasks.len(), 2, "{stage:#}");
    let close = |task: i64, what: &str| {
        [
            rigger_line(&format!("task status {task} done")),
            format!("git commit --quiet --allow-empty -m \"feat: {what}\""),
        ]
    };

    let (bin, _) = stand_in(data.path(), &close(tasks[0], "half of it"), 0);
    let said = stdout(go(data.path(), &bin, &[]).assert().success());
    assert!(said.contains("first closed 1 task."), "{said}");
    assert!(said.contains("Next: second v0.2.0 - `rigger go`"), "{said}");
    let found = json(rigger(data.path()).args(["queue", "--json"]));
    assert_eq!(found["order"][1]["project"], "first", "{found:#}");
    assert_eq!(found["order"][1]["reason"], "turn", "{found:#}");

    // The last of them closed and no tag: its release is still to be made, so
    // it comes back, and that is what the next message asks for.
    let (bin, log) = stand_in(data.path(), &close(tasks[1], "the other half"), 0);
    std::fs::remove_file(&log).unwrap();
    let said = stdout(go(data.path(), &bin, &["first"]).assert().success());
    assert!(
        said.contains("first is not finished: every task of v0.2.0 is closed and it has no tag."),
        "{said}"
    );
    let (bin, log) = stand_in(data.path(), &["git tag v0.2.0".to_string()], 0);
    std::fs::remove_file(&log).unwrap();
    let said = stdout(go(data.path(), &bin, &[]).assert().success());
    let (_, args) = given(&log);
    assert!(args.contains("every task of v0.2.0 is closed, so this turn makes its release"), "{args}");
    assert!(said.contains("first v0.2.0 went out."), "{said}");
    assert!(said.contains("Next: second v0.2.0"), "{said}");
}

/// The owner's rule. A turn left unfinished stops the line: the next `go`
/// returns to the same project and says what was left, and only `--force`
/// walks past it, saying whom it walked past.
#[test]
fn an_unfinished_turn_comes_back_until_forced_past() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    project(data.path(), "second");

    let (bin, log) = stand_in(data.path(), &["echo work> left.txt".to_string()], 0);
    let said = stdout(go(data.path(), &bin, &[]).assert().success());
    assert!(said.contains("first is not finished: 1 untracked file."), "{said}");
    assert!(said.contains("`rigger go` comes back to it; `rigger go --force` goes past it."), "{said}");
    assert!(!said.contains("Next:"), "{said}");

    std::fs::remove_file(&log).unwrap();
    let said = stdout(go(data.path(), &bin, &[]).assert().success());
    let (cwd, args) = given(&log);
    assert!(cwd.to_lowercase().ends_with("first"), "went on to {cwd}: {said}");
    assert!(args.contains("It was left unfinished (1 untracked file): finish that first."), "{args}");

    std::fs::remove_file(&log).unwrap();
    let said = stdout(go(data.path(), &bin, &["--force"]).assert().success());
    let (cwd, args) = given(&log);
    assert!(cwd.to_lowercase().ends_with("second"), "stayed in {cwd}: {said}");
    assert!(!args.contains("left unfinished"), "{args}");
    assert!(said.contains("Going past first."), "{said}");
}

/// A sitting open elsewhere may be someone at work: `go` starts nothing and
/// says so. Naming the project joins it, and leaves it open for whoever opened
/// it; `--force` goes past it.
#[test]
fn an_open_sitting_stops_go_and_naming_the_project_joins_it() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    project(data.path(), "second");
    rigger(data.path()).args(["session", "start", "second"]).assert().success();

    let (bin, log) = stand_in(data.path(), &[], 0);
    let failed = go(data.path(), &bin, &[]).assert().failure();
    let said = String::from_utf8(failed.get_output().stderr.clone()).unwrap();
    assert!(said.contains("second has a sitting open since"), "{said}");
    assert!(said.contains("rigger go --force"), "{said}");
    assert!(!log.exists(), "an assistant was started beside the one at work");

    go(data.path(), &bin, &["second"]).assert().success();
    let (cwd, _) = given(&log);
    assert!(cwd.to_lowercase().ends_with("second"), "{cwd}");
    let still = json(rigger(data.path()).args(["queue", "--json"]));
    assert_eq!(still["order"][0]["project"], "second", "{still:#}");
    assert!(
        still["order"][0]["unfinished"]["sitting"].is_string(),
        "the joined sitting was closed: {still:#}"
    );

    std::fs::remove_file(&log).unwrap();
    go(data.path(), &bin, &["--force"]).assert().success();
    let (cwd, _) = given(&log);
    assert!(cwd.to_lowercase().ends_with("first"), "{cwd}");
}

/// A conversation left open in the project's directory takes a sitting it sees
/// free, and `go` used to open its own seconds before it held it: kasl was told
/// in between. The conversation won, the assistant never started, and the next
/// `go` was told the project is at work. Held from its first moment, the
/// sitting is never seen free.
#[test]
fn a_conversation_left_open_does_not_take_the_sitting_go_opens() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let root = project(data.path(), "first");
    let mut left_open = std::process::Command::new(assert_cmd::cargo::cargo_bin("rigger"))
        .arg("mcp")
        .current_dir(&root)
        .env("RIGGER_DATA_DIR", data.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));

    // A kasl that takes longer over its answer than the server waits.
    let slow = if cfg!(windows) {
        data.path().join("kasl.cmd")
    } else {
        data.path().join("kasl")
    };
    let body = if cfg!(windows) {
        "@ping -n 5 127.0.0.1 >nul\r\n"
    } else {
        "#!/bin/sh\nsleep 4\n"
    };
    std::fs::write(&slow, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (bin, log) = stand_in(data.path(), &[], 0);
    let ran = go(data.path(), &bin, &[]).env("RIGGER_KASL", &slow).assert();

    drop(left_open.stdin.take());
    left_open.wait().unwrap();
    ran.success();
    assert!(log.exists(), "the assistant was not started");
}

/// A conversation holds its sitting until it is closed, long after its work is
/// done, so whoever is stopped by one is told to close it.
#[test]
fn what_stops_go_is_named_when_it_is_an_open_conversation() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let root = project(data.path(), "first");
    let mut at_work = std::process::Command::new(assert_cmd::cargo::cargo_bin("rigger"))
        .arg("mcp")
        .current_dir(&root)
        .env("RIGGER_DATA_DIR", data.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    rigger(data.path()).args(["session", "start", "first"]).assert().success();
    let busy = || json(rigger(data.path()).args(["go", "--json"]))["busy"].clone();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while busy()["live"] != true {
        assert!(std::time::Instant::now() < until, "the conversation never held its sitting");
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert_eq!(busy()["holder"], "conversation");
    let (bin, log) = stand_in(data.path(), &[], 0);
    let failed = go(data.path(), &bin, &["first"]).assert().failure();
    let said = String::from_utf8(failed.get_output().stderr.clone()).unwrap();
    assert!(said.contains("Close that conversation if it is done"), "{said}");
    assert!(!log.exists());
    drop(at_work.stdin.take());
    at_work.wait().unwrap();
}

/// A sitting whose `go` has gone - its terminal closed, the machine slept and
/// woke without it - is work left unfinished, not someone at work: the next
/// `go` takes it over, says how it was left, and closes it when it is done.
#[test]
fn a_sitting_whose_assistant_has_gone_is_taken_over() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    project(data.path(), "second");
    let opened = json(rigger(data.path()).args(["session", "start", "second", "--json"]));
    let id = opened["session"]["id"].as_i64().unwrap();
    // What a `go` that died leaves behind: its sitting's file, and no lock on
    // it, because the operating system let go of the lock with the process.
    let doctor = json(rigger(data.path()).args(["doctor", "--json"]));
    let sittings = Path::new(doctor["database"].as_str().unwrap()).parent().unwrap().join("sittings");
    std::fs::create_dir_all(&sittings).unwrap();
    std::fs::write(sittings.join(format!("{id}.lock")), "").unwrap();

    let queue = json(rigger(data.path()).args(["queue", "--json"]));
    assert_eq!(queue["order"][0]["project"], "second", "{queue:#}");
    assert_eq!(queue["order"][0]["unfinished"]["sitting_live"], false, "{queue:#}");

    let (bin, log) = stand_in(data.path(), &[], 0);
    go(data.path(), &bin, &[]).assert().success();
    let (cwd, args) = given(&log);
    assert!(cwd.to_lowercase().ends_with("second"), "{cwd}");
    assert!(args.contains("by an assistant that has gone"), "{args}");
    // Taken over, it was this turn's to close, and the file went with it.
    let after = rigger(data.path()).args(["session", "end", "second"]).assert().success();
    assert!(stdout(after).contains("No session is open"));
    assert!(!sittings.join(format!("{id}.lock")).exists());
}

/// A blocker lets the line go on without `--force`, and says how it comes
/// back: `resolve`, or a later release.
#[test]
fn a_blocker_takes_a_project_out_of_the_way_and_is_lifted() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let first = project(data.path(), "first");
    project(data.path(), "second");

    let (bin, _) = stand_in(
        data.path(),
        &[
            "echo work> left.txt".to_string(),
            rigger_line("note first \"The signing key has expired\" --kind blocker --waits-for owner"),
        ],
        0,
    );
    let said = stdout(go(data.path(), &bin, &[]).assert().success());
    assert!(said.contains("first is blocked: The signing key has expired."), "{said}");
    assert!(said.contains("Next: second v0.2.0"), "{said}");

    // No force needed, though first holds an untracked file.
    let found = json(rigger(data.path()).args(["queue", "--json"]));
    assert_eq!(found["order"][0]["project"], "second", "{found:#}");
    assert_eq!(found["left_out"][0]["why"], "blocked");
    let id = found["left_out"][0]["blocker"]["id"].as_i64().unwrap().to_string();
    assert!(said.contains(&format!("rigger resolve {id}`")), "{said}");

    // A session on it hears of it first.
    let packet = stdout(rigger(data.path()).args(["context", "first"]).assert().success());
    assert!(packet.contains("The signing key has expired"), "{packet}");
    assert!(packet.contains("## Blocked"), "{packet}");

    // Cleared, it is back - and still unfinished, so it comes first.
    let cleared = stdout(rigger(data.path()).args(["resolve", &id]).assert().success());
    assert!(cleared.contains(&format!("Cleared [{id}]")), "{cleared}");
    let found = json(rigger(data.path()).args(["queue", "--json"]));
    assert_eq!(found["order"][0]["project"], "first", "{found:#}");
    assert_eq!(found["order"][0]["reason"], "unfinished");

    // A release settles one nobody cleared: it did not stop that tag.
    rigger(data.path())
        .args(["note", "first", "The runner is down", "--kind", "blocker", "--waits-for", "service"])
        .assert()
        .success();
    assert_eq!(json(rigger(data.path()).args(["queue", "--json"]))["order"][0]["project"], "second");
    std::fs::remove_file(first.join("left.txt")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    commit(&first, "b.txt", "feat: the second thing");
    git(&first, &["tag", "v0.2.0"]);
    let found = json(rigger(data.path()).args(["queue", "--json"]));
    assert!(found["left_out"].as_array().unwrap().iter().all(|l| l["why"] != "blocked"), "{found:#}");
}

/// Named outright, a project starts even though the rule leaves it out: that
/// is how work on a blocked one resumes. A name that is no project is a typo.
#[test]
fn a_named_project_starts_and_a_wrong_name_is_refused() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    project(data.path(), "second");
    rigger(data.path())
        .args(["note", "second", "No signing key", "--kind", "blocker", "--waits-for", "service"])
        .assert()
        .success();

    let (bin, log) = stand_in(data.path(), &[], 0);
    let said = stdout(go(data.path(), &bin, &["second"]).assert().success());
    let (cwd, _) = given(&log);
    assert!(cwd.to_lowercase().ends_with("second"), "{cwd}");
    assert!(said.contains("blocked since today, waits for a service outside: No signing key"), "{said}");

    std::fs::remove_file(&log).unwrap();
    go(data.path(), &bin, &["no-such-project"]).assert().failure();
    assert!(!log.exists());
}

#[test]
fn the_assistants_exit_status_becomes_ours_after_the_report() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    let (bin, _) = stand_in(data.path(), &[], 3);
    let said = stdout(go(data.path(), &bin, &[]).assert().code(3));
    assert!(said.contains("first closed no task, made no release"), "{said}");
}

#[test]
fn a_missing_assistant_is_named() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    rigger(data.path())
        .env("RIGGER_ASSISTANT", "no-such-assistant-binary")
        .arg("go")
        .assert()
        .failure()
        .stderr(predicates::str::contains("cannot run `no-such-assistant-binary`"));
}

/// Flags travel with the command the owner names, on the way through `cmd` too.
#[test]
fn flags_given_with_the_assistant_reach_it() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    let (bin, log) = stand_in(data.path(), &[], 0);
    let path = std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))).unwrap();
    rigger(data.path())
        .env("PATH", path)
        .env("RIGGER_ASSISTANT", "stand-in --model opus")
        .arg("go")
        .assert()
        .success();
    let (_, args) = given(&log);
    assert!(args.starts_with("--model opus "), "{args}");
    assert!(args.contains("Work on first"), "{args}");
}

/// A program reading JSON is not a person about to work in a terminal: nothing
/// starts, and the answer says what would have.
#[test]
fn json_says_what_would_start_and_starts_nothing() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "first");
    let second = project(data.path(), "second");
    std::fs::write(second.join("left.txt"), "work").unwrap();

    let (bin, log) = stand_in(data.path(), &[], 0);
    let found: Value = serde_json::from_slice(&go(data.path(), &bin, &["--json"]).assert().success().get_output().stdout).unwrap();
    assert!(!log.exists(), "--json started the assistant");
    assert_eq!(found["project"], "second");
    assert_eq!(found["version"], "v0.2.0");
    assert_eq!(found["reason"], "unfinished");
    assert_eq!(found["unfinished"]["untracked"], 1);
    assert!(found["message"].as_str().unwrap().starts_with("Work on second"));
    assert_eq!(found["passed_over"].as_array().unwrap().len(), 0);

    let forced: Value = serde_json::from_slice(&go(data.path(), &bin, &["--force", "--json"]).assert().success().get_output().stdout).unwrap();
    assert_eq!(forced["project"], "first");
    assert_eq!(forced["passed_over"][0], "second");
}
