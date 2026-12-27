//! The MCP server as a client meets it: a real process, real JSON-RPC lines.
//!
//! The unit tests beside the code check the shapes; these check the wire. A
//! server that builds a correct tool list and then writes something else to
//! stdout - a stray print, a missing flush, an answer to a notification - is
//! broken in exactly the way a client cannot recover from, and only a
//! process test sees it.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use assert_cmd::cargo::CommandCargoExt;
use serde_json::{Value, json};

/// A running server, with the pipes a client talks through.
struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<std::process::ChildStdout>,
}

impl Server {
    fn start(data: &Path) -> Server {
        Server::start_in(data, &std::env::current_dir().unwrap())
    }

    /// Started in a directory, as a client starts it in the one it works in.
    fn start_in(data: &Path, dir: &Path) -> Server {
        let mut child = Command::cargo_bin("rigger")
            .unwrap()
            .arg("mcp")
            .current_dir(dir)
            .env("RIGGER_DATA_DIR", data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Server { child, stdin, stdout }
    }

    /// Sends a request and reads the one line that answers it.
    fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("not JSON: {line:?} ({e})"));
        assert_eq!(response["jsonrpc"], "2.0", "{response}");
        assert_eq!(response["id"], id, "an answer must carry the id it answers");
        response
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Calls a tool and returns its text, asserting it did not fail.
    fn call(&mut self, id: i64, name: &str, arguments: Value) -> String {
        let response = self.request(id, "tools/call", json!({ "name": name, "arguments": arguments }));
        let result = &response["result"];
        assert!(result["isError"] != json!(true), "{name} failed: {result}");
        result["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// Closes stdin and waits: the server must end when the client goes away.
    fn finish(mut self) {
        drop(self.stdin);
        let status = self.child.wait().unwrap();
        assert!(status.success(), "the server exited with {status}");
    }
}

fn rigger(data: &Path) -> assert_cmd::Command {
    let mut cmd = assert_cmd::Command::cargo_bin("rigger").unwrap();
    cmd.env("RIGGER_DATA_DIR", data);
    cmd
}

/// A database with one project whose hub has been read: a stage with open
/// tasks, a shipped version, a question waiting for the owner.
fn project(data: &Path) -> std::path::PathBuf {
    let root = data.join("proj");
    let hub = root.join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"proj\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(
        hub.join("План.md"),
        "# План разработки\n\n## Ждёт решения владельца\n\n1. Pick a colour.\n\n## v0.2.0 · Second stage\n\n- [ ] first task\n- [ ] second task\n",
    )
    .unwrap();
    std::fs::write(
        hub.join("Изменения.md"),
        "# Изменения\n\n## v0.1.0 · First stage — выпущен 2026-09-01\n\n- Something shipped.\n",
    )
    .unwrap();
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["import", "proj", "--hub"]).arg(&hub).assert().success();
    root
}

/// The sitting left open on the record, if one is.
fn open_sitting(data: &Path) -> Option<i64> {
    let db = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap();
    db.query_row("SELECT id FROM sessions WHERE ended_at IS NULL", [], |r| r.get(0)).ok()
}

/// A sitting opened from an assistant the owner started directly - no `go`
/// around it - used to be held by nothing, so the end-of-turn hook closed it
/// at the end of the first turn and the rest of the conversation was written
/// outside any sitting. The server the assistant keeps running holds it now:
/// the hook leaves it open, and it closes when the client goes away.
#[test]
fn the_server_holds_the_sitting_of_its_directory_until_its_client_goes() {
    let data = tempfile::tempdir().unwrap();
    let root = project(data.path());
    let mut server = Server::start_in(data.path(), &root);
    server.request(1, "initialize", json!({ "protocolVersion": "2025-06-18" }));

    // Opened after the server started, the way an assistant opens one.
    rigger(data.path()).args(["session", "start"]).current_dir(&root).assert().success();
    let id = open_sitting(data.path()).expect("the sitting is open");
    let lock = data.path().join("profiles").join("line").join("sittings").join(format!("{id}.lock"));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !lock.exists() {
        assert!(std::time::Instant::now() < until, "the server never held the sitting");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    // The end of a turn is not the end of the sitting.
    rigger(data.path()).args(["session", "end", "--remind"]).current_dir(&root).assert().success();
    assert_eq!(open_sitting(data.path()), Some(id), "the hook closed a sitting the server holds");
    let queue = server.call(2, "queue", json!({}));
    assert!(queue.contains("a sitting at work since"), "{queue}");

    // The client goes away, and the sitting goes with it.
    server.finish();
    assert_eq!(open_sitting(data.path()), None, "the server left its sitting open");
    assert!(!lock.exists(), "{} was left behind", lock.display());
}

#[test]
fn a_session_reads_the_record_and_writes_to_it() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());

    let init = server.request(1, "initialize", json!({ "protocolVersion": "2025-06-18" }));
    assert_eq!(init["result"]["serverInfo"]["name"], "rigger");
    assert!(init["result"]["capabilities"]["tools"].is_object(), "{init}");
    assert!(init["result"]["capabilities"]["prompts"].is_object(), "{init}");

    // The specification forbids answering a notification; a client that
    // counts messages hangs forever if the server does.
    server.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));

    let listed = server.request(2, "tools/list", json!({}));
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"context"), "{names:?}");
    assert!(names.contains(&"record_decision"), "{names:?}");

    let packet = server.call(3, "context", json!({ "project": "proj" }));
    assert!(packet.contains("Last shipped: v0.1.0"), "{packet}");
    assert!(packet.contains("Current stage: v0.2.0"), "{packet}");
    assert!(packet.contains("Pick a colour"), "the owner's question belongs in the packet: {packet}");

    let recorded = server.call(4, "record_decision", json!({ "project": "proj", "text": "The record is the database." }));
    assert!(recorded.contains("Recorded a decision"), "{recorded}");

    server.call(5, "set_next_step", json!({ "project": "proj", "text": "Ship the exporter." }));
    server.call(6, "ask_owner", json!({ "project": "proj", "text": "Which tier is this project?" }));
    server.call(7, "wish", json!({ "project": "proj", "text": "Count days without a commit." }));

    // Everything written comes back through the same door it went in.
    let packet = server.call(8, "context", json!({ "project": "proj" }));
    assert!(packet.contains("The record is the database."), "{packet}");
    assert!(packet.contains("Ship the exporter."), "{packet}");
    assert!(packet.contains("Which tier is this project?"), "{packet}");
    assert!(packet.contains("Count days without a commit."), "{packet}");

    // With no project named, the tool says which one, as `rigger queue` does.
    let picked = server.call(9, "queue", json!({}));
    assert!(picked.starts_with("Next: proj  v0.2.0 · Second stage"), "{picked}");
    assert!(picked.contains("2 questions wait on the owner"), "{picked}");

    // A line the packet names reads whole by its id alone: the id is the
    // record's, and what comes back says whose it is.
    let id = packet
        .lines()
        .find(|l| l.contains("Count days without a commit."))
        .and_then(|l| l.split('[').nth(1))
        .and_then(|r| r.split(']').next())
        .unwrap_or_else(|| panic!("{packet}"))
        .parse::<i64>()
        .unwrap();
    let whole = server.call(10, "event", json!({ "id": id }));
    assert!(whole.starts_with(&format!("[{id}] wish · proj · ")), "{whole}");
    let listed = server.request(11, "tools/list", json!({}));
    let event = listed["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "event").unwrap();
    assert_eq!(event["inputSchema"]["required"], json!(["id"]), "{event}");

    server.finish();
}

#[test]
fn the_plan_hands_out_the_ids_close_task_takes() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());

    let plan = server.call(1, "plan", json!({ "project": "proj" }));
    assert!(plan.contains("v0.2.0"), "{plan}");
    assert!(plan.contains("first task"), "{plan}");

    // The id the plan printed is the one close_task accepts - a title would
    // not do: two stages can spell the same step.
    let id: i64 = plan
        .lines()
        .find(|l| l.contains("first task"))
        .and_then(|l| l.split(['[', ']']).nth(1).map(str::to_string))
        .expect("the plan must print an id")
        .parse()
        .unwrap();

    let closed = server.call(2, "close_task", json!({ "project": "proj", "task": id }));
    assert!(closed.contains("first task"), "{closed}");

    let plan = server.call(3, "plan", json!({ "project": "proj" }));
    assert!(!plan.contains("first task"), "a closed task must leave the plan: {plan}");
    assert!(plan.contains("second task"), "{plan}");

    // Closing it twice says so rather than pretending it did something.
    let again = server.call(4, "close_task", json!({ "project": "proj", "task": id }));
    assert!(again.contains("already done"), "{again}");

    server.finish();
}

/// A task put to sleep leaves the packet, stays in the plan with its day -
/// the plan is where the id to wake it comes from - and wakes on the same
/// tool without a day.
#[test]
fn a_task_is_put_to_sleep_and_woken_through_the_same_door() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());

    let plan = server.call(1, "plan", json!({ "project": "proj" }));
    let id: i64 = plan
        .lines()
        .find(|l| l.contains("first task"))
        .and_then(|l| l.split(['[', ']']).nth(1).map(str::to_string))
        .unwrap()
        .parse()
        .unwrap();

    let slept = server.call(2, "snooze_task", json!({ "project": "proj", "task": id, "until": "2w" }));
    assert!(slept.contains("sleeps until"), "{slept}");
    let packet = server.call(3, "context", json!({ "project": "proj" }));
    assert!(!packet.contains("first task") && packet.contains("(1 task asleep until "), "{packet}");
    let plan = server.call(4, "plan", json!({ "project": "proj" }));
    assert!(plan.contains(&format!("[{id}] first task (asleep until ")), "{plan}");

    let woken = server.call(5, "snooze_task", json!({ "project": "proj", "task": id }));
    assert!(woken.contains("is awake"), "{woken}");
    let packet = server.call(6, "context", json!({ "project": "proj" }));
    assert!(packet.contains("- first task\n"), "{packet}");

    server.finish();
}

#[test]
fn the_packet_is_served_as_a_prompt_and_as_a_resource() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());

    let prompts = server.request(1, "prompts/list", json!({}));
    assert_eq!(prompts["result"]["prompts"][0]["name"], "start session");

    let prompt = server.request(2, "prompts/get", json!({ "name": "start session", "arguments": { "project": "proj" } }));
    let text = prompt["result"]["messages"][0]["content"]["text"].as_str().unwrap();
    assert!(text.contains("Current stage: v0.2.0"), "{text}");
    assert!(text.contains("record_decision"), "the prompt must point at the tools, not at the CLI: {text}");

    let resources = server.request(3, "resources/list", json!({}));
    let uri = resources["result"]["resources"][0]["uri"].as_str().unwrap().to_string();
    assert_eq!(uri, "rigger://proj/context");

    let read = server.request(4, "resources/read", json!({ "uri": uri }));
    let text = read["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(text.contains("Current stage: v0.2.0"), "{text}");

    server.finish();
}

#[test]
fn a_failure_is_reported_where_the_model_can_read_it() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());

    // A tool that runs and fails answers the model, not the client.
    let response = server.request(
        1,
        "tools/call",
        json!({ "name": "record_finding", "arguments": { "project": "ghost", "text": "x" } }),
    );
    assert!(response["error"].is_null(), "{response}");
    assert_eq!(response["result"]["isError"], true, "{response}");
    let text = response["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("no project named 'ghost'"), "{text}");
    assert!(!text.contains("stack backtrace"), "an error must read as a sentence: {text}");

    // A method the server does not serve is a protocol error, and the server
    // keeps going: one bad request does not end a session.
    let response = server.request(2, "resources/subscribe", json!({}));
    assert_eq!(response["error"]["code"], -32601);

    let packet = server.call(3, "context", json!({ "project": "proj" }));
    assert!(packet.contains("Current stage"), "the server must survive a bad request: {packet}");

    server.finish();
}

#[test]
fn a_line_that_is_not_json_does_not_end_the_session() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());

    writeln!(server.stdin, "this is not JSON").unwrap();
    server.stdin.flush().unwrap();

    // Nothing was written to stdout for that line, so this answer is the
    // next request's - if the server had answered the noise, the ids would
    // not line up.
    let packet = server.call(1, "context", json!({ "project": "proj" }));
    assert!(packet.contains("Current stage"), "{packet}");

    server.finish();
}

#[test]
fn without_a_database_the_server_says_so_rather_than_serving_nothing() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path())
        .arg("mcp")
        .write_stdin("")
        .assert()
        .failure()
        .stderr(predicates::prelude::predicate::str::contains("run `rigger init` first"));
}

/// The assistant writes a research note or corrects the vision into the
/// record, not into a file: the whole point of documents living there.
#[test]
fn an_assistant_reads_and_writes_the_handwritten_texts() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    rigger(data.path())
        .args(["doc", "add", "proj", "Vision", "--kind", "vision", "--body", "# Vision\n\nText."])
        .assert()
        .success();
    let mut server = Server::start(data.path());
    server.request(1, "initialize", json!({ "protocolVersion": "2025-06-18" }));

    let listed = server.request(2, "tools/list", json!({}));
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"doc_show"), "{names:?}");
    assert!(names.contains(&"doc_write"), "{names:?}");

    // Without a slug it lists; with one it gives the body alone.
    let listing = server.call(3, "doc_show", json!({ "project": "proj" }));
    assert!(listing.contains("vision (vision)"), "{listing}");
    let body = server.call(4, "doc_show", json!({ "project": "proj", "slug": "vision" }));
    assert_eq!(body.trim(), "# Vision\n\nText.");

    // A new research note, written by the assistant.
    let made = server.call(
        5,
        "doc_write",
        json!({ "project": "proj", "slug": "2026-09-15-note", "kind": "research", "title": "A note", "body": "# A note\n\nFound." }),
    );
    assert!(made.contains("Wrote 2026-09-15-note (research)"), "{made}");

    // A correction to an existing one keeps what it was not told to change:
    // an assistant must not silently retitle a vision or change its kind.
    let fixed = server.call(6, "doc_write", json!({ "project": "proj", "slug": "vision", "body": "# Vision\n\nCorrected." }));
    assert!(fixed.contains("Rewrote vision (vision)"), "{fixed}");
    let body = server.call(7, "doc_show", json!({ "project": "proj", "slug": "vision" }));
    assert_eq!(body.trim(), "# Vision\n\nCorrected.");

    // Emptying a document is not how one is removed.
    let emptied = server.request(
        8,
        "tools/call",
        json!({ "name": "doc_write", "arguments": { "project": "proj", "slug": "vision", "body": "   " } }),
    );
    assert_eq!(emptied["result"]["isError"], true, "{emptied}");
}

/// The prose of the plan has the same door: listed by address, read, and
/// corrected there. An address that finds nothing is a mistake and not the
/// name of a document to make.
#[test]
fn an_assistant_corrects_the_prose_of_the_plan() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());
    server.request(1, "initialize", json!({ "protocolVersion": "2025-06-18" }));

    let listing = server.call(2, "doc_show", json!({ "project": "proj" }));
    assert!(listing.contains("План.md (prose"), "{listing}");
    assert!(listing.contains("План.md#Ждёт решения владельца (prose"), "{listing}");

    let body = "# План разработки\n\nOne theme per version.";
    let wrote = server.call(3, "doc_write", json!({ "project": "proj", "slug": "План.md", "body": body }));
    assert!(wrote.starts_with("Wrote План.md (prose"), "{wrote}");
    let read = server.call(4, "doc_show", json!({ "project": "proj", "slug": "План.md" }));
    assert_eq!(read, body);
    let again = server.call(5, "doc_write", json!({ "project": "proj", "slug": "План.md", "body": body }));
    assert!(again.contains("already said that"), "{again}");

    let lost = server.request(
        6,
        "tools/call",
        json!({ "name": "doc_write", "arguments": { "project": "proj", "slug": "План.md#Карта", "body": "## Карта\n\nText." } }),
    );
    assert_eq!(lost["result"]["isError"], true, "{lost}");
    let listing = server.call(7, "doc_show", json!({ "project": "proj" }));
    assert!(!listing.contains("Карта"), "a wrong address made a document: {listing}");
}

/// A question with a day, and a release as the engine made it: the two
/// facts this door gained in v0.23.0, each read back through the packet
/// and the version it closed.
#[test]
fn a_question_carries_its_day_and_a_release_closes_its_version() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());
    server.request(1, "initialize", json!({ "protocolVersion": "2025-06-18" }));

    let asked = server.call(
        2,
        "ask_owner",
        json!({ "project": "proj", "text": "Which registry first?", "due": "2020-01-10" }),
    );
    assert!(asked.contains("due 2020-01-10"), "{asked}");
    let packet = server.call(3, "context", json!({ "project": "proj" }));
    assert!(packet.contains("(overdue since 2020-01-10) Which registry first?"), "{packet}");

    // A day on anything but a question is refused, not dropped.
    let refused = server.request(
        4,
        "tools/call",
        json!({ "name": "wish", "arguments": { "project": "proj", "text": "x", "due": "tomorrow" } }),
    );
    assert_eq!(refused["result"]["isError"], true, "{refused}");

    let shipped = server.call(
        5,
        "record_shipped",
        json!({ "project": "proj", "tag": "v0.2.0", "release": true, "registries": ["crates.io"] }),
    );
    assert!(shipped.contains("v0.2.0 shipped - released and published"), "{shipped}");
    let packet = server.call(6, "context", json!({ "project": "proj" }));
    assert!(packet.contains("Last shipped: v0.2.0"), "{packet}");
    server.finish();
}

/// `record_blocker` takes the project out of the pick the same tool answers,
/// and `resolve` puts it back.
#[test]
fn a_blocker_recorded_over_mcp_takes_the_project_out_of_the_pick() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("alpha");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    assert_cmd::Command::cargo_bin("rigger")
        .unwrap()
        .env("RIGGER_DATA_DIR", data.path())
        .arg("init")
        .assert()
        .success();
    assert_cmd::Command::cargo_bin("rigger")
        .unwrap()
        .env("RIGGER_DATA_DIR", data.path())
        .args(["project", "add"])
        .arg(&root)
        .assert()
        .success();
    assert_cmd::Command::cargo_bin("rigger")
        .unwrap()
        .env("RIGGER_DATA_DIR", data.path())
        .args(["version", "add", "alpha", "v0.1.0", "--task", "a task"])
        .assert()
        .success();

    let mut server = Server::start(data.path());
    server.request(1, "initialize", json!({}));
    let said = server.call(2, "queue", json!({}));
    assert!(said.starts_with("Next: alpha"), "{said}");

    let said = server.call(
        3,
        "record_blocker",
        json!({ "project": "alpha", "text": "The signing key has expired", "waits_for": "owner" }),
    );
    assert!(said.contains("blocker"), "{said}");
    let said = server.call(4, "queue", json!({}));
    assert!(said.contains("Nothing in the queue"), "{said}");
    assert!(said.contains("The signing key has expired"), "{said}");

    let packet = server.call(5, "context", json!({ "project": "alpha" }));
    assert!(packet.contains("The signing key has expired"), "{packet}");
    let id: i64 = said.split('[').nth(1).unwrap().split(']').next().unwrap().parse().unwrap();

    server.call(6, "resolve", json!({ "id": id }));
    let said = server.call(7, "queue", json!({}));
    assert!(said.starts_with("Next: alpha"), "{said}");

    // The owner's "raise it" and "it cannot wait", said to the assistant.
    let said = server.call(8, "set_priority", json!({ "project": "alpha", "change": "up" }));
    assert!(said.contains("weight 3"), "{said}");
    let said = server.call(9, "set_priority", json!({ "project": "alpha", "change": "7" }));
    assert!(said.contains("weight 7"), "{said}");
    server.call(10, "move_first", json!({ "project": "alpha", "why": "the owner needs it for Monday" }));
    let said = server.call(11, "queue", json!({}));
    assert!(said.contains("moved up: the owner needs it for Monday"), "{said}");
    server.finish();
}
