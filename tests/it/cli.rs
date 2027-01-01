//! The binary surface as a user meets it, against a throwaway data directory.

use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;

use crate::common::{init, json, output, process, program, refusal, rigger};

fn repo(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    // A repository by kind: a directory without `.git` is a folder of work.
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"declared-elsewhere\"\nversion = \"0.1.0\"\n").unwrap();
}

#[test]
fn version_prints_the_crate_version() {
    Command::cargo_bin("rigger")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn help_describes_the_product() {
    Command::cargo_bin("rigger")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("One seat for all your projects and tasks"));
}

#[test]
fn init_creates_the_database_and_is_idempotent() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path())
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains("Created").and(predicate::str::contains("schema version")));
    assert!(data.path().join("profiles").join("line").join("rigger.db").exists());
    assert!(data.path().join("config.toml").exists(), "init writes the config with the default profile");

    rigger(data.path())
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains("Already initialised"));
}

#[test]
fn commands_before_init_point_at_init() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path())
        .args(["project", "list"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("run `rigger init` first"));
}

#[test]
fn project_add_names_the_project_after_its_directory() {
    // The manifest declares another name on purpose: the crate or package
    // name is the publishing name, not the one the owner calls the project.
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("repos").join("folder-name");
    repo(&root);
    rigger(data.path()).arg("init").assert().success();

    rigger(data.path())
        .args(["project", "add"])
        .arg(&root)
        .assert()
        .success()
        .stdout(predicate::str::contains("Recorded 'folder-name'").and(predicate::str::contains("remote: none")));

    rigger(data.path())
        .args(["project", "list"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("folder-name"));
}

#[test]
fn project_add_reads_the_origin_remote() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("remoted");
    repo(&root);
    std::fs::write(
        root.join(".git").join("config"),
        "[remote \"origin\"]\n\turl = https://example.com/remoted.git\n",
    )
    .unwrap();
    rigger(data.path()).arg("init").assert().success();

    rigger(data.path())
        .args(["project", "add"])
        .arg(&root)
        .assert()
        .success()
        .stdout(predicate::str::contains("remote: https://example.com/remoted.git"));

    rigger(data.path())
        .args(["project", "show", "remoted", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"remote\": \"https://example.com/remoted.git\""));
}

#[test]
fn name_can_be_overridden_and_must_be_unique() {
    let data = tempfile::tempdir().unwrap();
    let first = data.path().join("a").join("same");
    let second = data.path().join("b").join("same");
    repo(&first);
    repo(&second);
    rigger(data.path()).arg("init").assert().success();

    rigger(data.path()).args(["project", "add"]).arg(&first).assert().success();
    rigger(data.path())
        .args(["project", "add"])
        .arg(&second)
        .assert()
        .failure()
        .stderr(predicate::str::contains("a project named 'same' already exists"));
    rigger(data.path())
        .args(["project", "add", "--name", "other"])
        .arg(&second)
        .assert()
        .success()
        .stdout(predicate::str::contains("Recorded 'other'"));
}

#[test]
fn the_same_path_is_not_recorded_twice() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("once");
    repo(&root);
    rigger(data.path()).arg("init").assert().success();

    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path())
        .args(["project", "add"])
        .arg(&root)
        .assert()
        .failure()
        .stderr(predicate::str::contains("already recorded as project 'once'"));
}

#[test]
fn show_of_an_unknown_project_fails_with_a_pointer() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path())
        .args(["project", "show", "ghost"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no project named 'ghost'"));
}

/// A hub in the shape the real ones have: a plan with open stages and
/// questions, a changelog of shipped ones, a dated decision log.
fn hub(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("План.md"),
        "# План разработки\n\n## Ждёт решения владельца\n\n1. Pick a colour.\n2. Sign the binary.\n\n## v0.3.0 · Third stage\n\n- [ ] first task\n- [ ] second task\n\n## Бэклог без версии\n\n- [ ] someday, not a task of a stage\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Изменения.md"),
        "# Изменения\n\n## v0.2.0 · Second stage — выпущена 2026-09-03\n\n- Something shipped.\n\n## v0.1.0 · First stage — выпущен 2026-09-01\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Решения.md"),
        "# Журнал решений\n\n---\n\n## 2026-09-03 · The record is the database\n\nBecause prose cannot be filtered.\n",
    )
    .unwrap();
}

/// A database with one project named `proj`, whose repository carries a hub.
fn imported_project(data: &Path) -> std::path::PathBuf {
    let root = data.join("proj");
    repo(&root);
    hub(&root.join("hub"));
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    root
}

#[test]
fn import_reads_stages_tasks_decisions_and_questions() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());

    rigger(data.path())
        .args(["import", "proj", "--hub"])
        .arg(root.join("hub"))
        .assert()
        .success()
        .stdout(
            predicate::str::contains("versions   3 added")
                .and(predicate::str::contains("tasks      2 added"))
                .and(predicate::str::contains("decisions  1 added"))
                .and(predicate::str::contains("questions  2 added")),
        );

    rigger(data.path()).arg("doctor").assert().success().stdout(
        predicate::str::contains("versions:  3")
            .and(predicate::str::contains("tasks:     2"))
            .and(predicate::str::contains("events:    3")),
    );
}

#[test]
fn importing_an_unchanged_hub_again_changes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    let hub_dir = root.join("hub");

    rigger(data.path()).args(["import", "proj", "--hub"]).arg(&hub_dir).assert().success();
    rigger(data.path())
        .args(["import", "proj", "--hub"])
        .arg(&hub_dir)
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));

    // And the record did not grow behind the report.
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("versions:  3").and(predicate::str::contains("events:    3")));
}

#[test]
fn a_stage_that_shipped_is_updated_rather_than_duplicated() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    let hub_dir = root.join("hub");
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(&hub_dir).assert().success();

    // The stage moves from the plan to the changelog, as it does when a
    // version ships: same version, now with a date.
    std::fs::write(hub_dir.join("План.md"), "# План\n\n## Ждёт решения владельца\n\n- (пусто)\n").unwrap();
    std::fs::write(
        hub_dir.join("Изменения.md"),
        "# Изменения\n\n## v0.3.0 · Third stage — выпущена 2026-09-05\n\n## v0.2.0 · Second stage — выпущена 2026-09-03\n\n## v0.1.0 · First stage — выпущен 2026-09-01\n",
    )
    .unwrap();

    // Nothing is added: the stage that moved is the same stage, found by its
    // version. How many rows an update touches is not the claim - the claim
    // is that a stage moving between files does not become two stages, and
    // `doctor` below counts them.
    rigger(data.path())
        .args(["import", "proj", "--hub"])
        .arg(&hub_dir)
        .assert()
        .success()
        .stdout(predicate::str::contains("versions   0 added"));

    // And a second import of the same hub is quiet, so the record settles
    // rather than reporting an update for ever.
    rigger(data.path())
        .args(["import", "proj", "--hub"])
        .arg(&hub_dir)
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));

    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("versions:  3"));
}

/// A stage whose heading numbers it one way and its release another - a plan
/// writes `v1.9 · Title — closed, released **v1.9.0**` - is recorded under
/// the number git will carry. And a database that already held it under the
/// old number is corrected rather than left with two rows for one stage.
#[test]
fn a_stage_renumbered_by_its_release_replaces_the_old_row() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    let hub_dir = root.join("hub");

    std::fs::write(hub_dir.join("Изменения.md"), "# Изменения\n\n## v1.9 · Очередь — закрыт 2026-09-03\n").unwrap();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(&hub_dir).assert().success();

    // The heading now names the release the stage shipped as.
    std::fs::write(
        hub_dir.join("Изменения.md"),
        "# Изменения\n\n## v1.9 · Очередь — закрыт 2026-09-03, выпущен **v1.9.0**\n",
    )
    .unwrap();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(&hub_dir).assert().success();

    rigger(data.path())
        .args(["context", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Last shipped: v1.9.0"));

    // One stage, one row. Two versions in total: the plan's open stage and
    // this one - a twin left behind would make it three.
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("versions:  2"));
}

/// The packet names the newest release, and versions are numbered, not
/// lettered: v0.10.0 comes after v0.9.0. Hubs list their changelog
/// newest-first, so ordering by row put the oldest entry on top.
#[test]
fn the_newest_release_is_the_highest_number_not_the_last_row() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    let hub_dir = root.join("hub");

    // Written the way a hub writes it: newest at the top, one date for all.
    std::fs::write(
        hub_dir.join("Изменения.md"),
        "# Изменения\n\n## v0.10.0 · Tenth — выпущена 2026-09-02\n\n## v0.9.0 · Ninth — выпущена 2026-09-02\n\n## v0.1.0 · First — выпущена 2026-09-02\n",
    )
    .unwrap();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(&hub_dir).assert().success();

    rigger(data.path())
        .args(["context", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Last shipped: v0.10.0"));
}

/// A hub that is not there is refused, not read as an empty one.
///
/// It used to report the files it had wanted and succeed, having changed
/// nothing - which was true only because the project was empty. With
/// versions in the record an empty reading names no stage, and what no
/// reading names is struck: a mistyped path arrived as an instruction to
/// strike every version of the project, and said so while exiting zero.
#[test]
fn import_of_a_missing_hub_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());

    rigger(data.path())
        .args(["import", "proj", "--hub"])
        .arg(root.join("no-such-hub"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("is not there"));
}

#[test]
fn import_of_an_unknown_project_fails() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    rigger(data.path())
        .args(["import", "ghost", "--hub"])
        .arg(root.join("hub"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("no project named 'ghost'"));
}

#[test]
fn context_shows_where_the_project_stands_and_what_is_next() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    rigger(data.path()).args(["context", "proj"]).assert().success().stdout(
        // The state line, the stage in progress with its open tasks, the
        // owner's queue and the decision - in that order.
        predicate::str::contains("Last shipped: v0.2.0 on 2026-09-03")
            .and(predicate::str::contains("## Current stage: v0.3.0 · Third stage"))
            .and(predicate::str::contains("- first task"))
            .and(predicate::str::contains("## Waiting for the owner"))
            .and(predicate::str::contains("Pick a colour."))
            .and(predicate::str::contains("The record is the database")),
    );
}

#[test]
fn a_recorded_note_reaches_the_packet_and_a_next_step_stands_alone() {
    let data = tempfile::tempdir().unwrap();
    imported_project(data.path());

    rigger(data.path())
        .args(["note", "proj", "The parser must take hubs as they are.", "--kind", "finding"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Recorded a finding for proj"));
    rigger(data.path())
        .args(["note", "proj", "Ship the importer next.", "--kind", "next"])
        .assert()
        .success();
    rigger(data.path()).args(["wish", "proj", "Show days without a commit."]).assert().success();

    rigger(data.path()).args(["context", "proj"]).assert().success().stdout(
        predicate::str::contains("finding · The parser must take hubs as they are.")
            .and(predicate::str::contains("## Wishes, not yet sorted"))
            .and(predicate::str::contains("Show days without a commit."))
            .and(predicate::str::contains("## Next step\n(left "))
            .and(predicate::str::contains(")\nShip the importer next."))
            // A next step is not repeated among the recent events.
            .and(predicate::str::contains("next · Ship").not()),
    );
}

/// The budget is a gate, not a hope: a project with a long history must still
/// produce a packet that fits, and say what it left out.
/// The token cost of a packet, from its own `--explain` line.
fn packet_cost(data: &Path, args: &[&str]) -> (usize, String) {
    let mut cmd = rigger(data);
    cmd.args(["context", "proj", "--explain"]).args(args);
    let text = String::from_utf8(cmd.output().unwrap().stdout).unwrap();
    let total = text
        .lines()
        .find(|l| l.starts_with("total"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no total line in:\n{text}"));
    (total, text)
}

#[test]
fn the_packet_holds_the_budget_and_reports_what_it_dropped() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    // Enough decisions, each as long as the real hubs carry, that no budget
    // could hold them all - the packet must choose and say so.
    let body = "**A decision that took a paragraph.**\n\n".to_string() + &"Reasoning that runs on and on. ".repeat(40);
    for i in 0..60 {
        rigger(data.path())
            .args(["note", "proj", &format!("{body} number {i} of sixty"), "--kind", "decision"])
            .assert()
            .success();
    }

    let (total, text) = packet_cost(data.path(), &[]);
    assert!(total <= 3000, "packet is {total} tokens, over the budget:\n{text}");

    // Under a budget that cannot hold them, the packet says how many it left
    // out - the silent truncation this command exists to avoid.
    let (total, text) = packet_cost(data.path(), &["--budget", "600"]);
    assert!(total <= 600, "packet is {total} tokens, over the 600 asked for:\n{text}");
    assert!(text.contains("left out by the budget"), "the packet did not say what it dropped:\n{text}");

    // And `--explain` names them, one line each with the reason. A count
    // tells a session that something is missing; only the names let it go
    // and get the one it needs.
    let out = rigger(data.path()).args(["context", "proj", "--budget", "600", "--explain"]).assert().success();
    let explained = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(explained.contains("## Left out"), "--explain did not name what was dropped:\n{explained}");
    assert!(
        explained.contains("A decision that took a paragraph"),
        "the dropped lines must be recognisable:\n{explained}"
    );
    assert!(explained.contains("over the budget"), "each dropped line says why:\n{explained}");
}

/// The owner's queue is held to the budget too. A real wish runs to
/// paragraphs, and on a real record forty of them filled the packet twice
/// over before a single event - while the packet called itself in budget,
/// because the queue was never counted. Now a wish is one line, the queue
/// has a share, and what was decided last is still there to read.
#[test]
fn a_long_queue_leaves_room_for_what_was_decided() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    let near = data.path().join("near");
    repo(&near);
    rigger(data.path()).args(["project", "add"]).arg(&near).assert().success();

    // Two orders from a neighbour, placed before anything else: the oldest
    // wishes of all, and still the first the queue pays for.
    for title in ["Read the sheet by name", "Keep the margins wide"] {
        rigger(data.path())
            .args([
                "wish",
                "proj",
                &format!("**{title}**\n\nThe neighbour needs it for its next stage."),
                "--from",
                "near",
            ])
            .assert()
            .success();
    }

    // Two hundred wishes of three paragraphs each, the way a hub keeps them.
    let reasoning = "A paragraph of reasoning that runs on. ".repeat(25);
    let mut file = String::from("# Хотелки\n\n---\n\n");
    for i in 0..200 {
        file.push_str(&format!(
            "**05.09.2026 · Wish {i:03} says what it is about**\n\n{reasoning}\n\nHow to fix it: one more paragraph.\n\n"
        ));
    }
    std::fs::write(root.join("hub").join("Хотелки.md"), file).unwrap();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();
    rigger(data.path())
        .args(["note", "proj", "The newest decision: one reader for every format.", "--kind", "decision"])
        .assert()
        .success();

    let (total, text) = packet_cost(data.path(), &[]);
    assert!(total <= 3000, "packet is {total} tokens, over the budget:\n{text}");
    let packet = text.split("\n## Cost\n").next().unwrap();

    // What was decided last is not crowded out by what is queued.
    assert!(packet.contains("The newest decision"), "the queue crowded the events out:\n{packet}");
    // A wish is the line it is known by, with a pointer to the rest.
    assert!(!packet.contains("A paragraph of reasoning"), "a wish came whole:\n{packet}");
    assert!(
        packet.contains("Wish 199 says what it is about (+"),
        "the newest wish, by its heading:\n{packet}"
    );
    // The neighbours' orders are paid for first, the oldest wishes last.
    assert_eq!(packet.matches("(near asks) Read the sheet by name").count(), 1, "{packet}");
    assert_eq!(packet.matches("(near asks) Keep the margins wide").count(), 1, "{packet}");
    assert!(!packet.contains("Wish 000"), "the oldest wish is the first to go:\n{packet}");
    assert!(packet.contains("Pick a colour."), "{packet}");
    assert!(packet.contains("more wishes left out by the budget"), "{packet}");
    assert!(packet.contains("rigger event <id>"), "the packet says how to read a line whole:\n{packet}");

    // What was left out is named with its id, and the id reads it whole.
    let (_, explained) = text.split_once("\n## Left out\n").expect("--explain names what it left out");
    let line = explained.lines().find(|l| l.contains("Wish 000")).unwrap_or_else(|| panic!("{explained}"));
    assert!(line.contains("the queue's share of the budget is spent"), "{line}");
    let id = line.split('[').nth(1).and_then(|r| r.split(']').next()).unwrap();
    rigger(data.path())
        .args(["event", id])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wish 000").and(predicate::str::contains("How to fix it: one more paragraph.")));
}

/// One event whole, by the id alone - whichever project's it is, since ids
/// are counted across the whole record and the record knows whose it is.
/// A dash is standard input wherever an event's text is taken. It used to be
/// recorded as the text: several paragraphs sent down a pipe left a decision
/// saying `-`, and a record takes nothing back.
#[test]
fn a_dash_reads_the_text_of_an_event_from_standard_input() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let root = data.path().join("proj");
    repo(&root);
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["task", "new", "A card", "--id", "ACME-1"]).assert().success();

    let text = "First paragraph.

Second paragraph.";
    let piped = |args: &[&str]| -> serde_json::Value {
        let out = rigger(data.path())
            .args(args)
            .arg("--json")
            .write_stdin(format!(
                "{text}
"
            ))
            .assert()
            .success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    };
    assert_eq!(piped(&["note", "proj", "-", "--kind", "decision"])["event"]["body"], text);
    assert_eq!(piped(&["task", "note", "ACME-1", "-"])["event"]["body"], text);
    let wish = piped(&["wish", "proj", "-"]);
    assert_eq!(wish["event"]["body"], text);

    rigger(data.path()).args(["ask", "proj", "Which one?"]).assert().success();
    let inbox = rigger(data.path()).args(["inbox", "--json"]).assert().success();
    let inbox: serde_json::Value = serde_json::from_slice(&inbox.get_output().stdout).unwrap();
    let id = inbox["waiting"][0]["id"].to_string();
    piped(&["resolve", &id, "-"]);
    rigger(data.path())
        .args(["find", "Second paragraph", "--kind", "decision", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Which one?"));

    // What there is to know about a stage, and what a ritual came to, are
    // texts as much as a decision is.
    assert_eq!(piped(&["version", "add", "proj", "v0.2.0", "--notes", "-"])["notes"], text);
    piped(&["later", "add", "proj", "Charts", "--kind", "reserve", "--notes", "-"]);
    piped(&["ideas", "add", "proj", "-"]);
    piped(&["tail", "done", "proj", "-"]);
    piped(&["refactor", "done", "proj", "-"]);
    let said = rigger(data.path()).args(["find", "Second paragraph", "--json"]).assert().success();
    let said = String::from_utf8(said.get_output().stdout.clone()).unwrap();
    for kind in ["idea", "tail", "refactor"] {
        assert!(said.contains(&format!("\"{kind}\"")), "no {kind} says it: {said}");
    }
    rigger(data.path())
        .args(["later", "list", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Second paragraph."));

    // Nothing down the pipe is nothing to record.
    rigger(data.path())
        .args(["note", "proj", "-"])
        .write_stdin(
            "
",
        )
        .assert()
        .failure()
        .stderr(predicate::str::contains("the text is empty"));
}

#[test]
fn an_event_is_read_whole_by_its_id() {
    let data = tempfile::tempdir().unwrap();
    imported_project(data.path());
    let other = data.path().join("other");
    repo(&other);
    rigger(data.path()).args(["project", "add"]).arg(&other).assert().success();

    let text = "**Ship the reader first.**\n\nThe writer waits on it.\n\nA third paragraph the packet never shows.";
    let out = rigger(data.path()).args(["wish", "proj", text, "--from", "other", "--json"]).output().unwrap();
    let written: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = written["event"]["id"].as_i64().unwrap().to_string();

    rigger(data.path())
        .args(["context", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("- [{id}] (other asks) Ship the reader first. (+")).and(predicate::str::contains("A third paragraph").not()));
    // Read from anywhere - here from the other project's directory, where
    // `rigger` would take `other` for the project in hand - it is still
    // proj's wish, and the first line says so.
    rigger(data.path()).current_dir(&other).args(["event", &id]).assert().success().stdout(
        predicate::str::starts_with(format!("[{id}] wish · proj · "))
            .and(predicate::str::contains("asked by other"))
            .and(predicate::str::contains("A third paragraph the packet never shows."))
            .and(predicate::str::contains("from the commit").not()),
    );

    // The pair of a write: the same event, in the form `wish --json` printed.
    let out = rigger(data.path()).args(["event", &id, "--json"]).output().unwrap();
    let read: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(read["event"], written["event"]);
    assert!(read["event"]["commit_hash"].is_null(), "{read}");

    // The form that named the project too is gone, not half-kept: a
    // project name is not an id.
    rigger(data.path()).args(["event", "proj", &id]).assert().failure();
    rigger(data.path())
        .args(["event", "999999"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("there is no [999999] in the record"));
}

/// A budget too small even for the fixed sections still produces a usable
/// packet: the state and the current stage are never dropped, and the
/// owner's queue, when it cannot be paid for, is counted where it would be.
#[test]
fn the_essentials_survive_an_impossible_budget() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    let (_, text) = packet_cost(data.path(), &["--budget", "1"]);
    assert!(text.contains("## Current stage: v0.3.0"), "{text}");
    assert!(text.contains("## Waiting for the owner"), "{text}");
    assert!(text.contains("left out by the budget"), "{text}");
}

#[test]
fn context_as_json_carries_the_same_facts() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    rigger(data.path()).args(["context", "proj", "--json"]).assert().success().stdout(
        predicate::str::contains("\"project\": \"proj\"")
            .and(predicate::str::contains("\"version\": \"v0.3.0\""))
            .and(predicate::str::contains("\"events_omitted\": 0")),
    );
}

#[test]
fn backup_copies_the_database_beside_itself() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path())
        .arg("backup")
        .assert()
        .success()
        .stdout(predicate::str::contains("Copied to"));

    // Beside the database, which is the profile's.
    let copies: Vec<_> = std::fs::read_dir(data.path().join("profiles").join("line"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".bak.gz"))
        .collect();
    assert_eq!(copies.len(), 1, "expected one backup, found {copies:?}");
    // Stamped with the schema it holds, so a restore says what it restores.
    let name = copies[0].file_name().to_string_lossy().to_string();
    assert!(
        name.starts_with("rigger.v") && name.contains('-'),
        "a backup must name the schema it holds: {name}"
    );
}

/// The copies directory, newest first, as the product sorts them.
fn copies(data: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(data.join("profiles").join("line"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.contains(".bak"))
        .collect();
    // Sorted the way the product sorts: by the moment in the name, then by
    // the suffix as a number, so a text sort here cannot mask one there.
    found.sort_by_key(|name| {
        let stem = name.split(".bak").next().unwrap_or(name);
        let tail = stem.rsplit_once(".v").map(|(_, t)| t).unwrap_or("");
        let mut parts = tail.split('-');
        let moment = format!("{}{}", parts.nth(1).unwrap_or(""), parts.next().unwrap_or(""));
        let seq: u32 = parts.next().map(|n| n.parse().unwrap_or(0)).unwrap_or(1);
        (moment, seq, name.clone())
    });
    found.reverse();
    found
}

/// Writes a copy whose name says it was taken `days` ago.
///
/// The age is read from the name, so a test can age one without waiting.
fn copy_aged(data: &Path, days: i64) -> String {
    let at = jiff::Timestamp::now().as_second() - days * 86_400;
    let stamp = jiff::Timestamp::from_second(at).unwrap().to_string();
    let (date, time) = stamp.split_once('T').unwrap();
    let name = format!(
        "rigger.v1-{}-{}.bak",
        date.replace('-', ""),
        time.chars().filter(char::is_ascii_digit).take(6).collect::<String>()
    );
    std::fs::write(data.join("profiles").join("line").join(&name), b"not a database, only a name").unwrap();
    name
}

#[test]
fn backup_keeps_the_newest_copies_and_deletes_the_rest() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();

    // Four copies, taken inside one second: the stamp is second-resolution,
    // so this is also the check that they do not overwrite one another.
    for _ in 0..4 {
        rigger(data.path()).arg("backup").arg("--keep").arg("10").assert().success();
    }
    assert_eq!(copies(data.path()).len(), 4, "four copies must be four files: {:?}", copies(data.path()));

    rigger(data.path())
        .arg("backup")
        .arg("--keep")
        .arg("2")
        .assert()
        .success()
        .stdout(predicate::str::contains("Deleted 3 older copies"));

    // The fifth copy plus the one kept beside it.
    let left = copies(data.path());
    assert_eq!(left.len(), 2, "--keep 2 must leave two copies, found {left:?}");
}

/// The defect a text sort hides: `...-2.bak` sorts BEFORE the unsuffixed
/// name it was taken after, so "newest first" was backwards inside one
/// second - and rotation, which deletes from the end, would have thrown
/// away the copy it had just taken.
#[test]
fn a_copy_taken_in_the_same_second_is_the_newer_of_the_two() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    for _ in 0..4 {
        rigger(data.path()).arg("backup").arg("--keep").arg("10").assert().success();
    }

    // Whatever the names came out as, the last one taken must head the list.
    let listed = rigger(data.path()).arg("backup").arg("--list").arg("--keep").arg("10").assert().success();
    let out = String::from_utf8(listed.get_output().stdout.clone()).unwrap();
    let first = out.lines().nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    let newest = copies(data.path()).first().unwrap().clone();
    assert_eq!(
        first, newest,
        "the list must open with the newest copy
{out}"
    );

    // And rotation must keep that one rather than delete it.
    rigger(data.path()).arg("backup").arg("--keep").arg("1").assert().success();
    let left = copies(data.path());
    assert_eq!(left.len(), 1, "expected one copy, found {left:?}");
    rigger(data.path())
        .arg("backup")
        .arg("--list")
        .assert()
        .success()
        .stdout(predicate::str::contains("unknown").not());
}

/// Rotation must never delete every copy, whatever it is asked for.
#[test]
fn keeping_none_still_keeps_the_copy_just_taken() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).arg("backup").assert().success();
    rigger(data.path()).arg("backup").arg("--keep").arg("0").assert().success();

    let left = copies(data.path());
    assert_eq!(left.len(), 1, "`--keep 0` must keep the copy it just took, found {left:?}");
}

#[test]
fn doctor_reports_the_age_of_the_newest_copy() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();

    // No copy at all is the state worth naming loudest: one file, no insurance.
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("backup:    none"));

    copy_aged(data.path(), 3);
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("3 days ago").and(predicate::str::contains("older than a day")));

    // A week is the point where the copy stops resembling the record. The
    // fresher copy goes first: what is reported is the age of the NEWEST,
    // and adding an older one beside it must not change that.
    let newer = copy_aged(data.path(), 3);
    copy_aged(data.path(), 9);
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("3 days ago"));
    // Every copy of that day, not the one name just made. A stamp has
    // second resolution, so the two `copy_aged(3)` calls above are the same
    // file only when they land in the same second - and when they do not,
    // removing one name leaves a three-day copy behind, the week-old one is
    // never the newest, and the test passes or fails on how busy the
    // machine is. Caught by a full run under a gate, not by running this
    // file alone.
    let day = newer.split('-').nth(1).expect("a copy's name carries the day it was taken").to_string();
    for name in copies(data.path()).into_iter().filter(|n| n.contains(&day)) {
        std::fs::remove_file(data.path().join("profiles").join("line").join(&name)).unwrap();
    }
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("older than a week"));

    // And a copy from today is not advice at all.
    copy_aged(data.path(), 0);
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("backup:    today").and(predicate::str::contains("older than").not()));
}

/// The age is read from the name, not from the file's own mtime: a copied
/// or restored file carries a time that says when it was moved.
#[test]
fn a_copy_whose_name_holds_no_moment_is_not_given_an_age() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    // Right shape, impossible day: a month 13 must not be read as a date.
    std::fs::write(data.path().join("profiles").join("line").join("rigger.v1-20261345-080501.bak"), b"x").unwrap();

    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("backup:    none"));

    // `doctor` alone cannot say WHICH layer refused it - the name parser or
    // the clock behind it - and a test that cannot fail for the reason it
    // names proves nothing. `--list` prints the age of each copy, so it
    // shows the name parser itself refusing to turn month 13 into a date,
    // while a well-formed neighbour on the same screen still gets one.
    copy_aged(data.path(), 2);
    rigger(data.path())
        .arg("backup")
        .arg("--list")
        .assert()
        .success()
        .stdout(predicate::str::contains("20261345").and(predicate::str::contains("unknown")))
        .stdout(predicate::str::contains("2 days ago"));
}

#[test]
fn ending_a_session_insures_the_record_when_the_newest_copy_is_a_day_old() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("here");
    repo(&root);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path())
        .arg("project")
        .arg("add")
        .arg(&root)
        .arg("--name")
        .arg("here")
        .assert()
        .success();

    // No copy yet: the first close must take one.
    rigger(data.path()).arg("session").arg("start").arg("here").assert().success();
    rigger(data.path())
        .arg("session")
        .arg("end")
        .arg("here")
        .assert()
        .success()
        .stdout(predicate::str::contains("copied the database"));
    assert_eq!(copies(data.path()).len(), 1, "the close must leave a copy: {:?}", copies(data.path()));

    // A second sitting on the same day does not: today's copy is insurance enough.
    rigger(data.path()).arg("session").arg("start").arg("here").assert().success();
    rigger(data.path())
        .arg("session")
        .arg("end")
        .arg("here")
        .assert()
        .success()
        .stdout(predicate::str::contains("copied the database").not());
    assert_eq!(copies(data.path()).len(), 1, "a fresh copy must not be taken twice a day");

    // Age the only copy past a day, and the next close insures again.
    for name in copies(data.path()) {
        std::fs::remove_file(data.path().join("profiles").join("line").join(name)).unwrap();
    }
    copy_aged(data.path(), 2);
    rigger(data.path()).arg("session").arg("start").arg("here").assert().success();
    rigger(data.path())
        .arg("session")
        .arg("end")
        .arg("here")
        .assert()
        .success()
        .stdout(predicate::str::contains("copied the database"));
    assert_eq!(copies(data.path()).len(), 2, "a stale copy must be joined by a fresh one");
}

/// A data directory with one project in it, for the document tests.
fn with_project(data: &Path, name: &str) {
    let root = data.join(name);
    repo(&root);
    rigger(data).arg("init").assert().success();
    rigger(data).arg("project").arg("add").arg(&root).arg("--name").arg(name).assert().success();
}

#[test]
fn a_document_is_written_read_back_and_listed() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");

    rigger(data.path())
        .arg("doc")
        .arg("list")
        .arg("demo")
        .assert()
        .success()
        .stdout(predicate::str::contains("no documents yet"));

    rigger(data.path())
        .args(["doc", "add", "demo", "Vision", "--kind", "vision", "--body", "# Vision\n\nBecause."])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wrote vision"));

    // `show` prints the body and nothing else, so it can be redirected into
    // a file without a header glued to the top.
    let shown = rigger(data.path()).args(["doc", "show", "demo", "vision"]).assert().success();
    let out = String::from_utf8(shown.get_output().stdout.clone()).unwrap();
    assert_eq!(out.trim(), "# Vision\n\nBecause.", "show prints the body alone, got: {out:?}");

    rigger(data.path())
        .args(["doc", "list", "demo"])
        .assert()
        .success()
        .stdout(predicate::str::contains("vision").and(predicate::str::contains("today")));
}

/// Hundreds of lines of rules are asked one thing at a time.
#[test]
fn a_text_is_asked_about_one_thing() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let line = "# The line\n\n## The gate\n\n- Nothing is released on red.\n- The slow checks run too.";
    let own = "# Demo\n\n## Releasing\n\nRead the changelog.\n\n- Tag it.\n\n## Stack\n\nWeekly.";
    output(data.path(), &["doc", "add", "line", "Rituals", "--kind", "rituals", "--body", line]);
    output(data.path(), &["doc", "add", "demo", "Rituals", "--kind", "rituals", "--body", own]);

    let both = "# The line\n\n## The gate\n\n- Nothing is released on red.\n\n# Demo\n\n## Releasing\n\nRead the changelog.\n\n- Tag it.\n";
    assert_eq!(output(data.path(), &["rules", "demo", "RELEAS"]), both);
    let one = output(data.path(), &["rules", "demo", "slow", "checks"]);
    assert_eq!(one, "# The line\n\n## The gate\n\n- The slow checks run too.\n");
    assert_eq!(json(data.path(), &["rules", "demo", "slow"])["project_rules"], serde_json::Value::Null);

    assert_eq!(
        output(data.path(), &["doc", "show", "demo", "rituals", "weekly"]),
        "# Demo\n\n## Stack\n\nWeekly.\n"
    );
    let silent = refusal(data.path(), &["rules", "demo", "postgres"]);
    assert_eq!(
        silent.trim(),
        "error: what is written down for demo says nothing of 'postgres'; `rigger rules demo` prints it whole"
    );
    assert!(refusal(data.path(), &["doc", "show", "demo", "rituals", "postgres"]).contains("`rigger doc show demo rituals` prints it whole"));
}

/// A project has one vision. A second one is refused by name rather than
/// made, because two visions means nobody reads either.
#[test]
fn a_second_document_of_a_singular_kind_is_refused() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    rigger(data.path())
        .args(["doc", "add", "demo", "Vision", "--kind", "vision", "--body", "one"])
        .assert()
        .success();

    rigger(data.path())
        .args(["doc", "add", "demo", "Another", "--kind", "vision", "--body", "two"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("already has a vision").and(predicate::str::contains("doc edit demo vision")));

    // Research notes are many, and must not be caught by the same rule.
    rigger(data.path())
        .args(["doc", "add", "demo", "First", "--kind", "research", "--body", "a"])
        .assert()
        .success();
    rigger(data.path())
        .args(["doc", "add", "demo", "Second", "--kind", "research", "--body", "b"])
        .assert()
        .success();
}

/// The owner's hub is in Russian, and a title with no ASCII in it slugs to
/// nothing. An empty address is no address, so one is made from the kind.
#[test]
fn a_title_with_no_ascii_still_gets_an_address_that_can_be_typed() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");

    rigger(data.path())
        .args(["doc", "add", "demo", "Исследование", "--kind", "research", "--body", "текст"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wrote research"));

    // A second one cannot take the same address, and is numbered.
    rigger(data.path())
        .args(["doc", "add", "demo", "Ещё одно", "--kind", "research", "--body", "ещё"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wrote research-2"));

    rigger(data.path())
        .args(["doc", "show", "demo", "research"])
        .assert()
        .success()
        .stdout(predicate::str::contains("текст"));
}

#[test]
fn editing_replaces_the_body_and_keeps_the_day_it_was_started() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    rigger(data.path())
        .args(["doc", "add", "demo", "Vision", "--kind", "vision", "--body", "first"])
        .assert()
        .success();

    let before = rigger(data.path()).args(["doc", "show", "demo", "vision", "--json"]).assert().success();
    let before: serde_json::Value = serde_json::from_slice(&before.get_output().stdout).unwrap();

    rigger(data.path())
        .args(["doc", "edit", "demo", "vision", "--body", "second"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Wrote vision"));

    let after = rigger(data.path()).args(["doc", "show", "demo", "vision", "--json"]).assert().success();
    let after: serde_json::Value = serde_json::from_slice(&after.get_output().stdout).unwrap();

    assert_eq!(after["body"], "second");
    assert_eq!(after["created_at"], before["created_at"], "a rewrite must not restart the document's life");
    // The kind survives an edit that did not mention it.
    assert_eq!(after["kind"], "vision");

    // A title given alone changes the title and leaves the body be, without
    // opening an editor there is no terminal for.
    rigger(data.path())
        .args(["doc", "edit", "demo", "vision", "--title", "The vision"])
        .assert()
        .success();
    let renamed = rigger(data.path()).args(["doc", "show", "demo", "vision", "--json"]).assert().success();
    let renamed: serde_json::Value = serde_json::from_slice(&renamed.get_output().stdout).unwrap();
    assert_eq!(renamed["title"], "The vision");
    assert_eq!(renamed["body"], "second", "a rename must not touch the body");
}

#[test]
fn a_wrong_address_is_answered_with_the_addresses_there_are() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");

    rigger(data.path())
        .args(["doc", "show", "demo", "vision"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("none at all yet"));

    rigger(data.path())
        .args(["doc", "add", "demo", "Vision", "--kind", "vision", "--body", "x"])
        .assert()
        .success();
    rigger(data.path())
        .args(["doc", "show", "demo", "plan"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("it has vision"));
}

/// A kind outside the vocabulary is refused with the list, rather than
/// quietly making a document nothing will ever look for.
#[test]
fn a_kind_rigger_does_not_know_is_refused_with_the_list() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    rigger(data.path())
        .args(["doc", "add", "demo", "Plan", "--kind", "plan", "--body", "x"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("vision").and(predicate::str::contains("research")));
}

#[test]
fn a_document_can_be_removed() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    rigger(data.path()).args(["doc", "add", "demo", "Notes", "--body", "x"]).assert().success();
    rigger(data.path())
        .args(["doc", "remove", "demo", "notes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Removed notes"));
    rigger(data.path())
        .args(["doc", "list", "demo"])
        .assert()
        .success()
        .stdout(predicate::str::contains("no documents yet"));
}

/// A new document does not start blank: it starts from the questions its
/// kind exists to answer.
#[test]
fn a_new_document_is_seeded_with_the_skeleton_of_its_kind() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");

    rigger(data.path())
        .args(["doc", "template", "vision"])
        .assert()
        .success()
        .stdout(predicate::str::contains("## Why").and(predicate::str::contains("the built-in one")));

    // What the editor is handed is that skeleton, with the title in it.
    let shown = rigger(data.path())
        .args(["doc", "add", "demo", "Vision of demo", "--kind", "vision"])
        .env("RIGGER_EDITOR", editor_that_prints(data.path()))
        .assert()
        .success();
    let seed = String::from_utf8(shown.get_output().stdout.clone()).unwrap();
    assert!(seed.contains("# Vision of demo"), "the skeleton carries the title: {seed}");
    assert!(seed.contains("## Why"), "the skeleton carries its questions: {seed}");

    // Each kind asks its own.
    let research = rigger(data.path())
        .args(["doc", "add", "demo", "A question", "--kind", "research"])
        .env("RIGGER_EDITOR", editor_that_prints(data.path()))
        .assert()
        .success();
    let seed = String::from_utf8(research.get_output().stdout.clone()).unwrap();
    assert!(seed.contains("## The question"), "a research note asks its own questions: {seed}");
}

/// What rigger ships is in English, because everything it ships is. The
/// headings a person writes under are their own, and the record keeps them:
/// a file beside it was in no copy of it.
#[test]
fn a_skeleton_of_your_own_replaces_the_one_that_ships() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");

    // Written with the placeholder in it, and refused twice over so an edited
    // skeleton is never silently replaced.
    rigger(data.path())
        .args(["doc", "template", "vision", "--write"])
        .assert()
        .success()
        .stdout(predicate::str::contains("rigger doc edit line skeleton-vision"));
    rigger(data.path())
        .args(["doc", "template", "vision", "--write"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("the record has one already"));

    rigger(data.path())
        .args([
            "doc",
            "edit",
            "line",
            "skeleton-vision",
            "--body",
            "# Видение {{title}}\n\n## 1. Зачем\n\n\n## 2. Главная идея\n",
        ])
        .assert()
        .success();
    rigger(data.path())
        .args(["doc", "template", "vision"])
        .assert()
        .success()
        .stdout(predicate::str::contains("## 1. Зачем").and(predicate::str::contains("from the record")));

    let shown = rigger(data.path())
        .args(["doc", "add", "demo", "gadget", "--kind", "vision"])
        .env("RIGGER_EDITOR", editor_that_prints(data.path()))
        .assert()
        .success();
    let seed = String::from_utf8(shown.get_output().stdout.clone()).unwrap();
    assert!(seed.contains("# Видение gadget"), "the placeholder becomes the title: {seed}");
    assert!(!seed.contains("## Why"), "the built-in skeleton must be gone: {seed}");

    // A kind the line wrote none for still gets what ships.
    let research = rigger(data.path())
        .args(["doc", "add", "demo", "A question", "--kind", "research"])
        .env("RIGGER_EDITOR", editor_that_prints(data.path()))
        .assert()
        .success();
    let seed = String::from_utf8(research.get_output().stdout.clone()).unwrap();
    assert!(seed.contains("## The question"), "an unoverridden kind keeps its skeleton: {seed}");
}

/// Two rigger processes editing a document of the same name - two projects
/// each with a `vision`, or two sittings at once - must not share one
/// scratch file. They did: the name was `rigger-<project>-<slug>.md` in the
/// shared temporary directory, so the process that saved second won and the
/// other's prose vanished. Found by two tests colliding in parallel.
#[test]
fn two_processes_editing_the_same_document_name_do_not_share_a_scratch_file() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    with_project(a.path(), "demo");
    with_project(b.path(), "demo");

    // An editor that takes its time, so the two overlap for certain.
    let slow = editor_script(a.path(), "slow", "sleep 1; cat \"$1\"", "ping -n 2 127.0.0.1 >nul & type %1");

    let mut first = process();
    first
        .env("RIGGER_DATA_DIR", a.path())
        .env("RIGGER_EDITOR", slow)
        .args(["doc", "add", "demo", "Vision", "--kind", "vision"])
        .stdout(std::process::Stdio::piped());
    let first = first.spawn().unwrap();

    // Both must go through an editor: `--body` never opens a scratch file,
    // so a test where one takes that path cannot collide at all.
    let overwrite = editor_script(
        b.path(),
        "overwrite",
        "echo written by the other process > \"$1\"",
        "echo written by the other process> %1",
    );
    rigger(b.path())
        .args(["doc", "add", "demo", "Vision", "--kind", "vision"])
        .env("RIGGER_EDITOR", overwrite)
        .assert()
        .success();

    let out = first.wait_with_output().unwrap();
    assert!(out.status.success(), "the first process must survive the second");

    // Each kept its own text.
    rigger(b.path())
        .args(["doc", "show", "demo", "vision"])
        .assert()
        .success()
        .stdout(predicate::str::contains("written by the other process"));
    rigger(a.path())
        .args(["doc", "show", "demo", "vision"])
        .assert()
        .success()
        .stdout(predicate::str::contains("## Why").and(predicate::str::contains("written by the other process").not()));
}

/// An "editor" as a script on disk, and the path that runs it.
///
/// Not a one-liner with quotes in it: `RIGGER_EDITOR` is split on
/// whitespace and quoting is deliberately unsupported, so `sh -c '...'`
/// arrives at the shell in pieces. That is the product's documented
/// behaviour, and a test has to live with it the way a person would - by
/// putting the script in a file. Found by CI: the quoted form passed on
/// Windows and failed on Linux and macOS.
fn editor_script(dir: &Path, name: &str, unix_body: &str, windows_body: &str) -> String {
    program(dir, name, windows_body, unix_body).display().to_string()
}

/// An "editor" that prints the file it is given and leaves it alone, so a
/// test can see what a person would have been shown.
fn editor_that_prints(dir: &Path) -> String {
    editor_script(dir, "print", "cat \"$1\"", "type %1")
}

/// A plan the record wrote cannot overrule the record.
///
/// Its empty boxes are a picture of how things stood at the last export,
/// not a decision about the work. Three tasks closed minutes earlier were
/// silently reopened by importing this project's own generated hub - the
/// version had not shipped, so the guard that protects a shipped stage's
/// tasks did not cover them.
#[test]
fn a_generated_plan_does_not_reopen_a_task_the_record_closed() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    let plan = "# План\n\n## v0.9.0 · Stage\n\n- [ ] first\n- [ ] second\n";

    // By hand first: an empty box there really does mean "not done".
    std::fs::write(hub.join("План.md"), plan).unwrap();
    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();
    let by_hand = open_task_id(data.path(), "first");
    rigger(data.path()).args(["task", "status", &by_hand, "done"]).assert().success();
    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();
    assert!(
        !task_is_done(data.path(), &by_hand),
        "a hub kept by hand is the owner's pen: its empty box reopens the task"
    );

    // The same file, marked as written by the record: now it cannot.
    std::fs::write(
        hub.join("План.md"),
        format!("<!-- generated by rigger; edits here are overwritten -->\n\n{plan}"),
    )
    .unwrap();
    // The same task throughout: an id does not move, and looking it up in
    // the packet again would fail exactly when it is closed.
    let generated = by_hand;
    rigger(data.path()).args(["task", "status", &generated, "done"]).assert().success();
    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();
    assert!(task_is_done(data.path(), &generated), "a generated plan must not reopen what the record closed");
}

/// The id of a task by the words in its title, as the packet lists it.
fn open_task_id(data: &Path, title: &str) -> String {
    let out = rigger(data).args(["context", "demo", "--json"]).assert().success();
    let packet: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    packet["current"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["title"].as_str().unwrap().contains(title))
        .map(|t| t["id"].as_i64().unwrap().to_string())
        .unwrap_or_else(|| panic!("no task titled {title} in {packet}"))
}

/// Whether a task is closed in the record.
///
/// Asked of the record, not of the packet. A closed task leaves the packet,
/// because the stage in view is the earliest unshipped one, so reading its
/// absence there as "not done" is exactly the confusion this project has a
/// rule about. `task status` says what the status was before it set it.
fn task_is_done(data: &Path, id: &str) -> bool {
    let out = rigger(data).args(["task", "status", id, "done"]).assert().success();
    let said = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    said.contains("was already done")
}

/// A hub kept five files the record could not rebuild - the vision, the
/// rituals, the preamble of the decisions journal and the research notes.
/// Those are the reason a hub had to exist; `import` brings them in.
#[test]
fn importing_a_hub_takes_in_its_handwritten_texts() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(hub.join("Исследования")).unwrap();
    std::fs::write(hub.join("Видение.md"), "# Видение demo\n\n## 1. Зачем\n\nЗатем.\n").unwrap();
    std::fs::write(hub.join("Ритуалы.md"), "# Ритуалы demo\n\nПравила.\n").unwrap();
    std::fs::write(
        hub.join("Решения.md"),
        "# Журнал решений\n\nappend-only, новые сверху.\n\n---\n\n## 2026-09-11 · Что-то\n\nТекст решения.\n",
    )
    .unwrap();
    std::fs::write(hub.join("Исследования").join("2026-09-04 — Инструмент.md"), "# Инструмент\n\nЧто?\n").unwrap();

    rigger(data.path())
        .args(["import", "demo", "--hub"])
        .arg(&hub)
        .assert()
        .success()
        .stdout(predicate::str::contains("documents  4 added"));

    // Each kind is there, under an address that can be typed.
    let listed = rigger(data.path()).args(["doc", "list", "demo"]).assert().success();
    let out = String::from_utf8(listed.get_output().stdout.clone()).unwrap();
    for slug in ["vision", "rituals", "decisions", "2026-09-04"] {
        assert!(out.contains(slug), "{slug} must be in the list:\n{out}");
    }

    // The decisions journal is split: its preamble is a document, while the
    // entries below it are events the record already holds.
    let shown = rigger(data.path()).args(["doc", "show", "demo", "decisions"]).assert().success();
    let preamble = String::from_utf8(shown.get_output().stdout.clone()).unwrap();
    assert!(preamble.contains("append-only"), "the preamble is the document: {preamble}");
    assert!(
        !preamble.contains("Текст решения"),
        "an entry is an event, not part of the document: {preamble}"
    );
}

/// Re-reading an unchanged hub must change nothing. What becomes of a text
/// the record has moved on from is in `reimport.rs`.
#[test]
fn importing_the_same_hub_twice_changes_nothing_the_second_time() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(hub.join("Видение.md"), "# Видение demo\n\nТекст.\n").unwrap();

    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();
    rigger(data.path())
        .args(["import", "demo", "--hub"])
        .arg(&hub)
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));

    // A file that really changed is taken in.
    std::fs::write(hub.join("Видение.md"), "# Видение demo\n\nДругой текст.\n").unwrap();
    rigger(data.path())
        .args(["import", "demo", "--hub"])
        .arg(&hub)
        .assert()
        .success()
        .stdout(predicate::str::contains("documents  0 added, 1 updated"));
}

/// `2026-09-04 — Инструмент` slugs to `2026-09-04`, because slugify keeps
/// only ASCII and these titles are Russian after the date. Two notes from
/// one day then shared an address and the second overwrote the first - a
/// research note lost without a word.
#[test]
fn two_research_notes_from_one_day_both_survive_the_import() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let notes = data.path().join("hub").join("Исследования");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("2026-09-04 — Первое.md"), "# Первое\n\nA\n").unwrap();
    std::fs::write(notes.join("2026-09-04 — Второе.md"), "# Второе\n\nB\n").unwrap();
    std::fs::write(notes.join("2026-09-05 — Третье.md"), "# Третье\n\nC\n").unwrap();

    rigger(data.path())
        .args(["import", "demo", "--hub"])
        .arg(data.path().join("hub"))
        .assert()
        .success()
        .stdout(predicate::str::contains("documents  3 added"));

    let listed = rigger(data.path()).args(["doc", "list", "demo", "--json"]).assert().success();
    let docs: serde_json::Value = serde_json::from_slice(&listed.get_output().stdout).unwrap();
    let titles: Vec<&str> = docs.as_array().unwrap().iter().map(|d| d["title"].as_str().unwrap()).collect();
    assert_eq!(titles.len(), 3, "every note must survive: {titles:?}");
    for title in ["Первое", "Второе", "Третье"] {
        assert!(titles.contains(&title), "{title} was lost: {titles:?}");
    }
}

/// `- (пусто)` under an empty queue is the template saying "nothing here",
/// and it read as a question. Two of them sat in the owner's inbox for four
/// days - as "пусто)", the display having eaten the opening bracket.
#[test]
fn a_placeholder_under_an_empty_queue_is_not_a_question() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    // Bare, and with the explanation a hub writes after it - which is the
    // form that got through.
    std::fs::write(
        hub.join("План.md"),
        "# План\n\n## Ждёт решения владельца\n\n- (пусто) — модель решается замером (v0.6).\n",
    )
    .unwrap();

    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();
    rigger(data.path())
        .args(["inbox"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Nothing is waiting on you").or(predicate::str::contains("пусто").not()));
}

/// The subject of a question keeps an opening bracket: stripping every
/// non-alphanumeric leader turned `(пусто) — ...` into `пусто) — ...`.
#[test]
fn a_question_that_opens_with_a_bracket_keeps_it() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(
        hub.join("План.md"),
        "# План\n\n## Ждёт решения владельца\n\n- (в работе) стоит ли поднимать мажор\n",
    )
    .unwrap();

    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();
    rigger(data.path())
        .args(["inbox"])
        .assert()
        .success()
        .stdout(predicate::str::contains("(в работе)"));
}

/// `--check` named the files that would change and left the person to
/// guess what was in them - no use at all when the question is "have I
/// written something here the record would throw away".
#[test]
fn checking_an_export_shows_what_would_be_lost() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(hub.join("План.md"), "# План\n\n## v0.9.0 · Stage\n\n- [ ] first\n").unwrap();
    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();
    rigger(data.path()).args(["export", "demo", "--adopt", "--hub"]).arg(&hub).assert().success();

    let mut plan = std::fs::read_to_string(hub.join("План.md")).unwrap();
    plan.push_str("\nРукописная строка.\n");
    std::fs::write(hub.join("План.md"), plan).unwrap();

    rigger(data.path())
        .args(["export", "demo", "--check", "--hub"])
        .arg(&hub)
        .assert()
        .success()
        .stdout(predicate::str::contains("would change").and(predicate::str::contains("- Рукописная строка.")));

    // A check writes nothing.
    assert!(
        std::fs::read_to_string(hub.join("План.md")).unwrap().contains("Рукописная строка."),
        "--check must not write"
    );
}

/// The handwritten texts go back out as files when asked, and come back in
/// unchanged: a research note keeps the date its filename is addressed by.
#[test]
fn exporting_documents_writes_files_that_import_reads_back_unchanged() {
    let data = tempfile::tempdir().unwrap();
    with_project(data.path(), "demo");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(hub.join("Исследования")).unwrap();
    std::fs::write(hub.join("Видение.md"), "# Видение demo\n\nТекст.\n").unwrap();
    std::fs::write(hub.join("Ритуалы.md"), "# Ритуалы demo\n\nПравила.\n").unwrap();
    // A title that is not the filename, which is the case that broke: the
    // export composed a name from the title and wrote a second file beside
    // the one the note came from, so one note became two.
    std::fs::write(hub.join("Исследования").join("2026-09-04 — Заметка.md"), "# Заметка о другом\n\nТело.\n").unwrap();
    rigger(data.path()).args(["import", "demo", "--hub"]).arg(&hub).assert().success();

    let out = data.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    rigger(data.path())
        .args(["export", "demo", "--adopt", "--docs", "--move", "--hub"])
        .arg(&out)
        .assert()
        .success();

    assert!(out.join("Видение.md").is_file(), "the vision must be written");
    assert!(out.join("Ритуалы.md").is_file(), "the rituals must be written");
    assert!(
        out.join("Исследования").join("2026-09-04 — Заметка.md").is_file(),
        "a research note keeps the date it is addressed by: {:?}",
        std::fs::read_dir(out.join("Исследования"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect::<Vec<_>>()
    );

    // One note, one file: written back under the name it came in as.
    let names: Vec<String> = std::fs::read_dir(out.join("Исследования"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 1, "one note must not become two files: {names:?}");

    // Read back, they say the same thing: nothing changed.
    rigger(data.path())
        .args(["import", "demo", "--hub"])
        .arg(&out)
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));

    // Without --docs they are not written at all: they are a cache, and
    // four more files in every diff serve nobody.
    let bare = data.path().join("bare");
    std::fs::create_dir_all(&bare).unwrap();
    rigger(data.path())
        .args(["export", "demo", "--adopt", "--move", "--hub"])
        .arg(&bare)
        .assert()
        .success();
    assert!(!bare.join("Видение.md").exists(), "documents are written only when asked for");
}

/// The command tree is deep enough that clap's derived parser overflowed
/// the 1 MB stack Windows gives the main thread, in debug builds only -
/// `rigger --version` died before reaching any code of ours, and every
/// test runs a debug binary. The work runs on a thread with room now.
#[test]
fn the_command_tree_is_walked_without_overflowing_the_stack() {
    Command::cargo_bin("rigger").unwrap().arg("--version").assert().success();
    Command::cargo_bin("rigger").unwrap().arg("--help").assert().success();
    // The deepest branch of the tree, which is what actually walks it.
    Command::cargo_bin("rigger").unwrap().args(["doc", "add", "--help"]).assert().success();
}

/// rigger never exits 2, whatever it is asked.
///
/// 2 is clap's own code for a usage error, and it is also the code an
/// assistant's Stop hook uses to refuse the stop and hold the turn open. A
/// hook is written once into a settings file and never looked at again, so
/// a typo in it - or an older rigger on the PATH without the subcommand -
/// would wedge every session it fired in. Found by installing the hook for
/// real: the rigger on PATH was one release behind, and the command exited
/// 2 rather than being ignored.
#[test]
fn a_usage_error_never_exits_with_the_code_that_blocks_a_hook() {
    let data = tempfile::tempdir().unwrap();
    for args in [vec!["no-such-command"], vec!["session", "end", "--no-such-flag"], vec!["project"]] {
        let out = rigger(data.path()).args(&args).assert().failure();
        let code = out.get_output().status.code();
        assert_eq!(code, Some(1), "{args:?} exited {code:?}, and 2 blocks a Stop hook");
    }

    // Help and version are answers, not failures.
    for args in [vec!["--help"], vec!["--version"]] {
        rigger(data.path()).args(&args).assert().success();
    }
}

#[test]
fn doctor_reports_the_database_before_and_after_init() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("missing - run `rigger init`"));

    let root = data.path().join("one");
    repo(&root);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    rigger(data.path())
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains("schema:    version").and(predicate::str::contains("projects:  1")));
    rigger(data.path())
        .args(["doctor", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"schema_version\":"));
}

/// A reader that stops reading is not a failure of the writer: `rigger
/// doctor | head -3` used to end in a panic and code 101 the moment `head`
/// went away. The output here is a megabyte, far past any pipe's buffer,
/// so the writing is still going on when the reader leaves.
#[test]
fn a_reader_that_leaves_early_is_not_an_error() {
    use std::io::Read;
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    let body = "a line of a long document\n".repeat(40_000);
    rigger(data.path())
        .args(["doc", "add", "sample", "Long", "--slug", "long", "--body", "-"])
        .write_stdin(body)
        .assert()
        .success();

    let mut child = process()
        .args(["doc", "show", "sample", "long"])
        .env("RIGGER_DATA_DIR", data.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = [0u8; 64];
    child.stdout.take().unwrap().read_exact(&mut first).unwrap();
    // The read end is dropped here, with most of the document unwritten.
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "a closed pipe ended the run with {:?}: {stderr}", out.status);
    assert!(!stderr.contains("panicked"), "{stderr}");
}

/// `rigger later` used to print its help and fail, when what was asked is what
/// there is.
#[test]
fn a_group_without_a_word_is_its_list() {
    let data = tempfile::tempdir().unwrap();
    let root = imported_project(data.path());
    let said = |args: &[&str]| {
        let out = rigger(data.path()).current_dir(&root).args(args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    };
    for group in ["project", "profile", "task", "tray", "version", "later", "link", "doc"] {
        let bare = said(&[group, "--json"]);
        assert_eq!(bare, said(&[group, "list", "--json"]), "{group}");
        assert!(bare.trim_start().starts_with(['{', '[']), "{group}: {bare}");
    }
    // Where there is no project here, the ones about a project say what to name.
    rigger(data.path())
        .current_dir(data.path())
        .arg("version")
        .assert()
        .failure()
        .stderr(predicate::str::contains("no project recorded at"));
}

/// The first thing typed after an install is the name alone, and it has to say
/// what to type next.
#[test]
fn rigger_alone_says_how_to_begin_before_there_is_a_record() {
    let data = tempfile::tempdir().unwrap();
    let said = output(data.path(), &[]);
    for next in [
        "There is no record on this computer yet",
        "rigger init",
        "rigger project add <PATH>",
        "rigger adopt <ROOT>",
    ] {
        assert!(said.contains(next), "{said}");
    }
    for typed in ["today", "show", "update"] {
        assert!(
            said.lines().any(|line| line.trim_start().starts_with(typed)),
            "{typed} is not in the short help: {said}"
        );
    }
    init(data.path());
    assert!(!output(data.path(), &[]).contains("There is no record"));
}

/// A rehearsal meant for a copy ran under `RIGGER_DATA`, a name nobody reads,
/// and wrote into the real record.
#[test]
fn a_misnamed_variable_stops_the_command_before_it_writes() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path())
        .env("RIGGER_DATA", "elsewhere")
        .arg("init")
        .assert()
        .failure()
        .stderr(predicate::str::contains("RIGGER_DATA is set").and(predicate::str::contains("RIGGER_DATA_DIR")));
    assert_eq!(std::fs::read_dir(data.path()).unwrap().count(), 0, "a refused command wrote something");
    rigger(data.path()).env("RIGGER_OF_ANOTHER_KIND", "1").arg("init").assert().success();
}
