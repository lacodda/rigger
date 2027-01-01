//! The MCP server as a client meets it: a real process, real JSON-RPC lines.
//!
//! The unit tests beside the code check the shapes; these check the wire. A
//! server that builds a correct tool list and then writes something else to
//! stdout - a stray print, a missing flush, an answer to a notification - is
//! broken in exactly the way a client cannot recover from, and only a
//! process test sees it.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};

use serde_json::{Value, json};

use crate::common::{process, process_of, put_program, rigger};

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
        Server::start_as(process(), data, dir)
    }

    fn start_as(mut program: std::process::Command, data: &Path, dir: &Path) -> Server {
        let mut child = program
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

    /// Calls a tool that has to refuse, and returns what it said.
    fn refused(&mut self, id: i64, name: &str, arguments: Value) -> String {
        let response = self.request(id, "tools/call", json!({ "name": name, "arguments": arguments }));
        let result = &response["result"];
        assert_eq!(result["isError"], json!(true), "{name} was carried out: {result}");
        result["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// Closes stdin and waits: the server must end when the client goes away.
    fn finish(mut self) {
        drop(self.stdin);
        let status = self.child.wait().unwrap();
        assert!(status.success(), "the server exited with {status}");
    }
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

/// Waits until a server holds a sitting, and names the file it holds it by.
fn once_held(data: &Path, id: i64) -> std::path::PathBuf {
    let lock = data.join("profiles").join("line").join("sittings").join(format!("{id}.lock"));
    let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !lock.exists() {
        assert!(std::time::Instant::now() < until, "the server never held the sitting");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    lock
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
    let lock = once_held(data.path(), id);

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

/// Codex says whose a conversation is to its commands and its hooks, and to a
/// server not a word; and it stops the server the same way.
#[test]
fn a_server_told_nothing_knows_the_conversation_by_the_sitting_it_holds() {
    let data = tempfile::tempdir().unwrap();
    let root = project(data.path());
    let other = data.path().join("other");
    std::fs::create_dir(&other).unwrap();
    rigger(data.path()).args(["project", "add"]).arg(&other).assert().success();
    let mut server = Server::start_in(data.path(), &root);
    server.request(1, "initialize", json!({ "protocolVersion": "2025-06-18" }));
    rigger(data.path())
        .args(["session", "start"])
        .env("CODEX_THREAD_ID", "thread-1")
        .current_dir(&root)
        .assert()
        .success();
    let id = open_sitting(data.path()).unwrap();
    once_held(data.path(), id);

    // What it decides about a neighbour is this conversation's work.
    server.call(2, "record_decision", json!({ "project": "other", "text": "Keep the format plain." }));
    let db = rusqlite::Connection::open(data.path().join("profiles/line/rigger.db")).unwrap();
    let whose: Option<i64> = db
        .query_row("SELECT session_id FROM events WHERE body = 'Keep the format plain.'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(whose, Some(id));

    // Over is over for the conversation that says so, and for no other.
    let over = |thread: &str| {
        rigger(data.path())
            .args(["session", "end", "--remind"])
            .current_dir(&root)
            .write_stdin(json!({ "session_id": thread, "hook_event_name": "SessionEnd", "reason": "other" }).to_string())
            .assert()
            .success();
    };
    over("thread-2");
    assert_eq!(open_sitting(data.path()), Some(id), "another conversation closed it");
    over("thread-1");
    assert_eq!(open_sitting(data.path()), None);
    server.finish();
}

/// A sitting on a ticket is held in the repository it is worked in, and a
/// ticket is named to a tool where a project is.
#[test]
fn a_ticket_is_worked_on_through_the_server_of_its_repository() {
    let data = tempfile::tempdir().unwrap();
    let root = project(data.path());
    for args in [
        &["task", "new", "Export drops the footer", "--id", "ACME-1"][..],
        &["task", "link", "ACME-1", "proj"],
    ] {
        rigger(data.path()).args(args).assert().success();
    }
    let mut server = Server::start_in(data.path(), &root);
    server.request(1, "initialize", json!({ "protocolVersion": "2025-06-18" }));
    rigger(data.path()).args(["session", "start", "ACME-1"]).current_dir(&root).assert().success();
    let id = open_sitting(data.path()).unwrap();
    once_held(data.path(), id);

    assert!(
        server
            .call(2, "context", json!({ "project": "ACME-1" }))
            .contains("# ACME-1 · Export drops the footer")
    );
    let decided = server.call(3, "record_decision", json!({ "project": "acme-1", "text": "Draw it in the page." }));
    assert!(decided.starts_with("Recorded a decision on ACME-1 ["), "{decided}");
    let asked = server.call(4, "ask_owner", json!({ "project": "ACME-1", "text": "Is the invoice in scope?" }));
    assert!(asked.contains("it waits in ACME-1's packet"), "{asked}");
    server.call(5, "set_next_step", json!({ "project": "ACME-1", "text": "Look at the rtf." }));
    let packet = server.request(6, "resources/read", json!({ "uri": "rigger://ACME-1/context" }));
    let packet = packet["result"]["contents"][0]["text"].as_str().unwrap();
    for said in ["Draw it in the page.", "Is the invoice in scope?", "Look at the rtf."] {
        assert!(packet.contains(said), "{packet}");
    }
    let refused = server.request(7, "tools/call", json!({ "name": "plan", "arguments": { "project": "ACME-1" } }));
    assert!(refused.to_string().contains("ACME-1 is a card"), "{refused}");

    server.finish();
    assert_eq!(open_sitting(data.path()), None, "the server left its sitting open");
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

    // Several are closed at once, and none of them when one is refused.
    let second = id + 1;
    let refused = server.refused(5, "close_task", json!({ "project": "proj", "tasks": [second, 9999] }));
    assert!(refused.contains("9999"), "{refused}");
    assert!(server.call(6, "plan", json!({ "project": "proj" })).contains("second task"));
    let closed = server.call(7, "close_task", json!({ "project": "proj", "tasks": [id, second] }));
    assert_eq!(closed.lines().count(), 2, "{closed}");
    assert!(server.refused(8, "close_task", json!({ "project": "proj" })).contains("needs a `task` id"));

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

    // One line in, one line out, and no id to give it: a client that counts
    // answers by their ids is not thrown off by this one.
    let mut line = String::new();
    server.stdout.read_line(&mut line).unwrap();
    let answer: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(answer["error"]["code"], -32700, "{answer}");
    assert!(answer.get("id").is_none(), "{answer}");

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
    assert!(listing.contains("vision (vision) - Vision; changed 2"), "{listing}");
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
    // Read from a hub and not changed since: the listing does not make up a
    // day for it.
    assert!(!listing.contains("changed 2"), "{listing}");
    assert_eq!(
        listing.lines().filter(|l| l.ends_with("; day of the last change unknown")).count(),
        listing.lines().count()
    );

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
    let dated: Vec<&str> = listing.lines().filter(|l| l.contains("; changed 2")).collect();
    assert!(matches!(dated.as_slice(), [one] if one.starts_with("План.md (prose")), "{listing}");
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

    server.finish();
}

/// Everything the server is asked for in the transcript, in order: every
/// tool once it can answer, the ways a tool refuses, the prompt and the
/// resources. A later line stands on what an earlier one wrote.
fn asked() -> Vec<(&'static str, Value)> {
    let call = |name: &str, arguments: Value| ("tools/call", json!({ "name": name, "arguments": arguments }));
    vec![
        (
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "sample client", "version": "1.0.0" } }),
        ),
        ("ping", json!({})),
        ("tools/list", json!({})),
        ("prompts/list", json!({})),
        ("resources/list", json!({})),
        call("context", json!({ "project": "sample" })),
        call("context", json!({ "project": "sample", "budget": 200 })),
        call("plan", json!({ "project": "sample" })),
        call(
            "record_decision",
            json!({ "project": "sample", "text": "Read sheets with one library, not two.", "principle": "one door" }),
        ),
        call("record_decision", json!({ "project": "widget", "text": "  The record is the database.  " })),
        call(
            "record_finding",
            json!({ "project": "sample", "text": "A merged cell is read as its first cell." }),
        ),
        call("record_pitfall", json!({ "project": "sample", "text": "An empty sheet has one empty row." })),
        call("record_change", json!({ "project": "sample", "text": "The report has a heading." })),
        call("set_next_step", json!({ "project": "sample", "text": "Draw the first chart." })),
        call(
            "ask_owner",
            json!({ "project": "sample", "text": "Which formats come first?", "due": "2040-01-10" }),
        ),
        call("ask_owner", json!({ "project": "sample", "text": "Which colour is the axis?" })),
        call("wish", json!({ "project": "sample", "text": "Count the empty rows." })),
        call(
            "wish",
            json!({ "project": "widget", "text": "Say which sheet failed.", "from": "sample", "waits": true }),
        ),
        call("event", json!({ "id": 4 })),
        call("event", json!({ "id": 9000 })),
        call(
            "correct",
            json!({ "id": 4, "text": "A merged cell is read as its first cell, and says how far it runs." }),
        ),
        call("event", json!({ "id": 4 })),
        call("correct", json!({ "id": 9000, "text": "x" })),
        call("resolve", json!({ "id": 8, "answer": "CSV; the rest later." })),
        call("resolve", json!({ "id": 10 })),
        call("resolve", json!({ "id": 11, "built": true })),
        call("resolve", json!({ "id": 12 })),
        call("resolve", json!({ "id": 9000 })),
        // A call of a tool by what it does not take, without what it needs,
        // and with a value of another kind.
        call("resolve", json!({ "project": "sample", "id": 9000 })),
        call("event", json!({})),
        call("close_task", json!({ "project": "sample", "task": "1" })),
        // Its theme begins with a mockup the owner has not said yes to.
        call("close_task", json!({ "project": "sample", "task": 1 })),
        call("resolve", json!({ "id": 1, "approve": true })),
        call("set_task_status", json!({ "project": "sample", "task": 1, "status": "active" })),
        call("set_task_status", json!({ "project": "sample", "task": 1, "status": "asleep" })),
        call("close_task", json!({ "project": "sample", "task": 1 })),
        call("close_task", json!({ "project": "sample", "task": 1 })),
        call("plan", json!({ "project": "sample" })),
        call(
            "record_shipped",
            json!({ "project": "widget", "tag": "v0.2.0", "release": true, "registries": ["crates.io", "npm"], "installed": true, "text": "Went out at once." }),
        ),
        call(
            "record_blocker",
            json!({ "project": "widget", "text": "The signing key has expired.", "waits_for": "owner" }),
        ),
        call(
            "record_blocker",
            json!({ "project": "widget", "text": "The registry is down.", "waits_for": "weather" }),
        ),
        call("close_task", json!({ "project": "widget", "theme": 2 })),
        call("close_task", json!({ "project": "widget", "theme": 2 })),
        call("close_task", json!({ "project": "widget", "theme": 1 })),
        call("close_task", json!({ "project": "widget", "theme": 9000 })),
        call("plan", json!({ "project": "widget" })),
        call("queue", json!({})),
        call("resolve", json!({ "id": 15, "still": true })),
        call("doc_show", json!({ "project": "sample" })),
        call(
            "doc_write",
            json!({ "project": "sample", "slug": "sheets", "kind": "research", "title": "Sheets", "body": "# Sheets\n\nThree kinds." }),
        ),
        call("doc_write", json!({ "project": "sample", "slug": "sheets", "body": "# Sheets\n\nFour kinds." })),
        call("doc_write", json!({ "project": "sample", "slug": "sheets", "body": "  " })),
        call("doc_show", json!({ "project": "sample", "slug": "sheets" })),
        call("doc_show", json!({ "project": "sample", "slug": "nowhere" })),
        call("task_find", json!({ "query": "acme-7310 merged cells" })),
        call("task_find", json!({ "query": "print the report" })),
        call("record_plan", json!({ "task": "ACME-7310", "text": "Read the span before the cell." })),
        call(
            "record_finding",
            json!({ "task": "ACME-7310", "text": "The span is in the sheet, not in the cell." }),
        ),
        call("set_next_step", json!({ "task": "ACME-7310", "text": "Write the test first." })),
        call("task_context", json!({ "task": "ACME-7310" })),
        call("task_context", json!({ "task": "ACME-0" })),
        call("record_finding", json!({ "project": "ghost", "text": "x" })),
        call("record_finding", json!({ "text": "x" })),
        call("record_finding", json!({ "project": "sample", "text": "   " })),
        call("context", json!({ "project": "sample" })),
        // A question with its parts.
        call(
            "ask_owner",
            json!({
                "project": "sample", "text": "Sign the archives?", "options": ["Pay for a key", "Live with the warning"],
                "advice": "The warning, until people come.", "opens": ["the installer"],
            }),
        ),
        call("ask_owner", json!({ "project": "sample", "text": "The key of the registry", "kind": "give" })),
        call("ask_owner", json!({ "project": "sample", "text": "Which icon?", "kind": "guess" })),
        call("event", json!({ "id": 19 })),
        call("resolve", json!({ "id": 19, "option": 3 })),
        call("resolve", json!({ "id": 19, "option": 2, "answer": "Ask again in spring." })),
        call("resolve", json!({ "id": 20, "later": "2040-01-10" })),
        call("resolve", json!({ "id": 20, "approve": true })),
        call("close_task", json!({ "project": "sample", "task": 2 })),
        call("plan", json!({ "project": "sample" })),
        ("prompts/get", json!({ "name": "start session", "arguments": { "project": "sample" } })),
        ("prompts/get", json!({ "name": "start session" })),
        ("prompts/get", json!({ "name": "start session", "arguments": { "project": "ghost" } })),
        ("prompts/get", json!({ "name": "end session" })),
        ("resources/read", json!({ "uri": "rigger://widget/context" })),
        ("resources/read", json!({ "uri": "rigger://ghost/context" })),
        ("resources/read", json!({ "uri": "https://example.com" })),
        ("resources/subscribe", json!({ "uri": "rigger://widget/context" })),
        ("tools/call", json!({})),
        call(
            "ask_owner",
            json!({ "project": "widget", "text": "Does it start there?", "kind": "check", "at": "desk" }),
        ),
        call("ask_owner", json!({ "project": "widget", "text": "Does it stop there?", "at": "Desk" })),
        call("resolve", json!({ "id": 23, "into": 22 })),
        call("event", json!({ "id": 22 })),
        call("event", json!({ "id": 23 })),
    ]
}

/// Two made-up projects and a card on the desk.
fn two_projects(data: &Path) {
    rigger(data).arg("init").assert().success();
    for name in ["sample", "widget"] {
        let root = data.join(name);
        let hub = data.join(format!("{name}-hub"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        std::fs::write(
            hub.join("План.md"),
            "# План разработки\n\n## v0.2.0 · Charts\n\n- **The first chart**\n  - [ ] draw a chart\n  - [ ] name the axis\n\n## v0.3.0 · Export\n\n- [ ] write a file\n",
        )
        .unwrap();
        std::fs::write(
            hub.join("Изменения.md"),
            "# Изменения\n\n## v0.1.0 · First light — выпущен 2026-09-01\n\n- A sheet is read.\n",
        )
        .unwrap();
        rigger(data).args(["project", "add"]).arg(&root).assert().success();
        rigger(data).args(["import", name, "--hub"]).arg(&hub).assert().success();
    }
    rigger(data)
        .args(["version", "add", "widget", "v1.0.0", "--title", "By itself", "--task", "the schedule"])
        .assert()
        .success();
    rigger(data)
        .args([
            "milestone",
            "set",
            "widget",
            "v1.0.0",
            "--promise",
            "It runs by itself",
            "--condition",
            "It runs at night",
        ])
        .assert()
        .success();
    rigger(data).args(["milestone", "alpha", "widget", "v1.0.0"]).assert().success();
    rigger(data)
        .args(["task", "new", "merged cells are lost", "--id", "acme-7310", "--project", "sample"])
        .assert()
        .success();
    rigger(data).args(["theme", "mockup", "1", "--url", "https://example.com/m"]).assert().success();
}

/// An answer with what differs from run to run taken out of it: where the
/// record is, the moments it was written at, the version that answered.
fn settled(answer: &Value, data: &Path) -> Value {
    match answer {
        Value::String(text) => Value::String(settled_text(text, data)),
        Value::Array(items) => items.iter().map(|item| settled(item, data)).collect(),
        Value::Object(map) => map.iter().map(|(key, value)| (key.clone(), settled(value, data))).collect(),
        other => other.clone(),
    }
}

fn settled_text(text: &str, data: &Path) -> String {
    let mut text = text.to_string();
    // The directory as it was made and as the system spells it: a short name
    // on Windows, a link on macOS.
    let whole = data.canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
    for spelled in [whole, data.to_string_lossy().to_string()] {
        text = text.replace(&spelled, "<data>");
    }
    text = text.replace(r"<data>\", "<data>/");
    if text == env!("CARGO_PKG_VERSION") {
        return "<version>".into();
    }
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("20") {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let shaped = |shape: &str| {
            from.len() >= shape.len()
                && from
                    .bytes()
                    .zip(shape.bytes())
                    .all(|(b, s)| if s == b'0' { b.is_ascii_digit() } else { b == s })
        };
        // The days the transcript itself names stay: a release imported from
        // a changelog, a question due years from now.
        let kept = ["2040-01-10", "2001-01-10", "2026-09-01"].iter().any(|day| from.starts_with(day));
        let (said, taken) = if shaped("0000-00-00T00:00:00Z") {
            ("<moment>", 20)
        } else if shaped("0000-00-00") && !kept {
            ("<day>", 10)
        } else {
            ("20", 2)
        };
        out.push_str(said);
        rest = &from[taken..];
    }
    out + rest
}

/// What the server answers, word for word, held to a transcript.
///
/// The protocol is one crate and the tools are another file, and either can
/// change an answer without meaning to: a client reads the words, and the
/// model acts on them. So everything the server says to a made-up record is
/// written down in `tests/mcp/transcript.json`, and an answer that differs is
/// a red test. One changed on purpose is written down again with
/// `RIGGER_RECORD=1 cargo test --test it transcript`, and the diff of that
/// file says what a client will see.
#[test]
fn every_answer_is_the_one_in_the_transcript() {
    let data = tempfile::tempdir().unwrap();
    two_projects(data.path());
    let mut server = Server::start(data.path());
    let said: Vec<Value> = asked()
        .into_iter()
        .zip(1..)
        .map(|((method, params), id)| {
            let mut answer = server.request(id, method, params.clone());
            let answer = answer.as_object_mut().unwrap();
            answer.remove("jsonrpc");
            answer.remove("id");
            json!({ "method": method, "params": params, "answer": settled(&Value::Object(answer.clone()), data.path()) })
        })
        .collect();
    server.finish();

    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mcp/transcript.json");
    if std::env::var_os("RIGGER_RECORD").is_some() {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, serde_json::to_string_pretty(&said).unwrap() + "\n").unwrap();
    }
    let written: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    for (said, written) in said.iter().zip(&written) {
        assert_eq!(
            said,
            written,
            "\nthe server says something else than the transcript:\n{}\n",
            serde_json::to_string_pretty(said).unwrap()
        );
    }
    assert_eq!(said.len(), written.len(), "the transcript is of another conversation");
}

/// The transcript is only as good as what it covers: a tool added without a
/// line there is a tool nobody holds.
#[test]
fn the_transcript_calls_every_tool() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());
    let listed = server.request(1, "tools/list", json!({}));
    let asked = asked();
    let missed: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .filter(|name| !asked.iter().any(|(_, params)| params["name"] == *name))
        .collect();
    assert!(missed.is_empty(), "no line in the transcript calls {missed:?}");
    server.finish();
}

/// A server outlives the update of its program: what is asked afterwards is the
/// new one's to answer, and the old one writes nothing more by its own rules.
#[test]
fn a_server_hands_its_calls_to_the_program_installed_since() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let here = assert_cmd::cargo::cargo_bin("rigger");
    let bin = data.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let installed = bin.join(here.file_name().unwrap());
    put_program(&here, &installed);

    let mut server = Server::start_as(process_of(&installed), data.path(), data.path());
    server.call(1, "record_finding", json!({ "project": "proj", "text": "Written by the first program" }));

    // What lies in its place now is no program at all: the call is not carried
    // out by the one that was there.
    std::fs::rename(&installed, bin.join("before")).unwrap();
    std::fs::write(&installed, "not a program").unwrap();
    let said = server.refused(2, "record_finding", json!({ "project": "proj", "text": "Written by nobody" }));
    assert!(said.contains("rigger was updated while this conversation was going on"), "{said}");
    assert!(said.contains("Nothing was done: ask again in a moment"), "{said}");

    std::fs::remove_file(&installed).unwrap();
    put_program(&here, &installed);
    // A copy has the day of what it was copied from on Windows, and this is an
    // update.
    if cfg!(windows) {
        let file = std::fs::File::options().write(true).open(&installed).unwrap();
        file.set_modified(std::time::SystemTime::now()).unwrap();
    }
    server.call(3, "record_finding", json!({ "project": "proj", "text": "Written by the next program" }));
    let said = server.refused(4, "record_finding", json!({ "project": "nobody", "text": "Nowhere to go" }));
    assert!(said.contains("nobody"), "{said}");
    let packet = server.request(5, "prompts/get", json!({ "name": "start session", "arguments": { "project": "proj" } }));
    let text = packet["result"]["messages"][0]["content"]["text"].as_str().unwrap();
    assert!(
        text.contains("Written by the next program") && text.contains("Written by the first program"),
        "{text}"
    );
    assert!(!text.contains("Written by nobody"), "{text}");
    let refused = server.request(6, "prompts/get", json!({ "name": "no such", "arguments": {} }));
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    let read = server.request(7, "resources/read", json!({ "uri": "rigger://proj/context" }));
    assert!(read["result"]["contents"][0]["text"].as_str().unwrap().contains("proj"), "{read}");
    server.finish();
}

/// Another program than the one in its place may have moved the record on, and
/// then the server says so instead of writing into what it cannot read.
#[test]
fn a_server_writes_nothing_into_a_record_grown_past_it() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let mut server = Server::start(data.path());
    server.call(1, "context", json!({ "project": "proj" }));
    let record = rusqlite::Connection::open(data.path().join("profiles/line/rigger.db")).unwrap();
    record.execute_batch("UPDATE open_to SET schema = 9999; PRAGMA user_version = 9999;").unwrap();
    let said = server.refused(2, "record_finding", json!({ "project": "proj", "text": "Too late" }));
    assert!(said.contains("newer than this rigger understands"), "{said}");
    let written: i64 = record
        .query_row("SELECT COUNT(*) FROM events WHERE body = 'Too late'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(written, 0);
    server.finish();
}
