//! A task's status is a word from a vocabulary, not one of two.
//!
//! `new` is what a plan's empty box means; `active`, `waiting-handoff`
//! and `frozen` are what a desk needs to say about work that is neither
//! untouched nor done; `done` and `dropped` are the end. What the release
//! promises: the words are given and shown, a hub's box does not reset
//! them, and the count of open work counts all of them but the last two.

use std::path::Path;

use predicates::prelude::*;

use crate::old_record;

use crate::common::{json, output, refusal, rigger};

fn project(data: &Path) -> std::path::PathBuf {
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    let hub = data.join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(
        hub.join("План.md"),
        "# План\n\n## v0.2.0 · Второй\n\n- [ ] сделать одно\n- [ ] сделать другое\n",
    )
    .unwrap();
    rigger(data).args(["import", "sample", "--hub"]).arg(&hub).assert().success();
    hub
}

/// The id of the first task, as the plan lists it.
fn first_task(data: &Path) -> String {
    let db = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap();
    let id: i64 = db.query_row("SELECT id FROM tasks ORDER BY id LIMIT 1", [], |r| r.get(0)).unwrap();
    id.to_string()
}

#[test]
fn a_status_is_given_shown_and_counted() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let id = first_task(data.path());

    let out = output(data.path(), &["task", "status", &id, "active"]);
    assert!(out.contains("is now active (was new)"), "{out}");
    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("- сделать одно (active)"), "{packet}");
    assert!(packet.contains("- сделать другое [task "), "a new task carries no mark: {packet}");
    assert!(packet.contains("2 tasks open"), "active is still open work: {packet}");

    output(data.path(), &["task", "status", &id, "waiting-handoff"]);
    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("(waiting-handoff)") && packet.contains("2 tasks open"), "{packet}");

    output(data.path(), &["task", "status", &id, "done"]);
    let packet = output(data.path(), &["context", "sample"]);
    assert!(!packet.contains("сделать одно"), "done leaves the stage's list: {packet}");
    assert!(packet.contains("1 task open"), "{packet}");
}

#[test]
fn a_status_outside_the_vocabulary_is_refused_by_name() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let id = first_task(data.path());
    rigger(data.path())
        .args(["task", "status", &id, "sleeping"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("'sleeping' is not a status").and(predicate::str::contains("waiting-handoff")));
}

/// Struck by hand: the task leaves the stage's list and count and the export,
/// and is kept in the record, so a word brings it back.
#[test]
fn a_task_is_struck_by_hand_and_brought_back_by_a_word() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    let id = first_task(data.path());

    let out = output(data.path(), &["task", "status", &id, "dropped"]);
    assert!(out.contains("is now dropped (was new): сделать одно"), "{out}");
    let stage = output(data.path(), &["version", "show", "sample", "v0.2.0"]);
    assert!(stage.contains("1 open of 1") && !stage.contains("сделать одно"), "{stage}");
    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("1 task open") && !packet.contains("сделать одно"), "{packet}");

    let out = data.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    rigger(data.path()).args(["export", "sample", "--move", "--hub"]).arg(&out).assert().success();
    let plan = std::fs::read_to_string(out.join("План.md")).unwrap();
    assert!(!plan.contains("сделать одно"), "{plan}");

    output(data.path(), &["task", "status", &id, "new"]);
    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("2 tasks open") && packet.contains("сделать одно"), "{packet}");
}

/// The copy a renumbered plan left behind: one text in two stages still to
/// come. The doctor names it with both ids, and once the one not meant is
/// struck, says nothing.
#[test]
fn a_copy_in_a_second_stage_is_named_by_the_doctor_until_it_is_struck() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    output(
        data.path(),
        &["version", "add", "sample", "v0.3.0", "--task", "сделать одно", "--task", "третье"],
    );

    let doctor = output(data.path(), &["doctor"]);
    assert!(doctor.contains("one task in two open stages (1):"), "{doctor}");
    assert!(doctor.contains("sample       сделать одно - v0.2.0 [1], v0.3.0 [3]"), "{doctor}");
    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["doctor", "--json"])).unwrap();
    let copy = json["doubled_tasks"][0]["tasks"][1]["id"].as_i64().unwrap().to_string();
    assert_eq!(json["doubled_tasks"][0]["tasks"][1]["version"], "v0.3.0");

    output(data.path(), &["task", "status", &copy, "dropped"]);
    assert!(!output(data.path(), &["doctor"]).contains("one task in two open stages"));
}

/// A text in a stage that shipped and again in one to come is not a copy:
/// only stages still to come are a plan that counts it twice.
#[test]
fn a_text_in_a_shipped_stage_and_an_open_one_is_not_a_copy() {
    let data = tempfile::tempdir().unwrap();
    project(data.path());
    output(data.path(), &["version", "add", "sample", "v0.3.0", "--task", "сделать одно"]);
    let db = rusqlite::Connection::open(data.path().join("profiles").join("line").join("rigger.db")).unwrap();
    db.execute("UPDATE versions SET status = 'shipped', shipped_at = '2026-01-01' WHERE name = 'v0.2.0'", [])
        .unwrap();
    assert!(!output(data.path(), &["doctor"]).contains("one task in two open stages"));
}

/// A hub's empty box means "not done": reading the hub again leaves an
/// active task active, and exporting it writes the box back empty.
#[test]
fn a_hubs_box_neither_resets_nor_loses_a_status() {
    let data = tempfile::tempdir().unwrap();
    let hub = project(data.path());
    let id = first_task(data.path());
    output(data.path(), &["task", "status", &id, "frozen"]);

    rigger(data.path()).args(["import", "sample", "--hub"]).arg(&hub).assert().success();
    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("(frozen)"), "a re-read hub does not reset the status: {packet}");

    let out = data.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    rigger(data.path()).args(["export", "sample", "--move", "--hub"]).arg(&out).assert().success();
    let plan = std::fs::read_to_string(out.join("План.md")).unwrap();
    assert!(plan.contains("- [ ] сделать одно\n- [ ] сделать другое\n"), "{plan}");

    // And once done, the box is ticked, whatever the word before was.
    output(data.path(), &["task", "status", &id, "done"]);
    rigger(data.path()).args(["export", "sample", "--move", "--hub"]).arg(&out).assert().success();
    let plan = std::fs::read_to_string(out.join("План.md")).unwrap();
    assert!(plan.contains("- [x] сделать одно\n- [ ] сделать другое\n"), "{plan}");
}

/// A record from before the vocabulary had `open`; the migration reads it
/// as `new`, and nothing about it is lost.
#[test]
fn an_open_task_from_before_reads_as_new() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let root = data.path().join("sample");
    std::fs::create_dir_all(&root).unwrap();
    // What an older rigger wrote, at the schema it wrote it at.
    let db_path = old_record::path(data.path());
    let db = old_record::at(&db_path, 16);
    db.execute(
        "INSERT INTO projects (id, name, path, created_at) VALUES (1, 'sample', ?1, '2026-09-01T00:00:00Z')",
        [root.to_str().unwrap()],
    )
    .unwrap();
    db.execute_batch(
        "INSERT INTO versions (id, project_id, name, title) VALUES (1, 1, 'v0.2.0', 'Second');
         INSERT INTO tasks (project_id, version_id, title, status, created_at, position) VALUES
             (1, 1, 'do one thing', 'open', '2026-09-01T00:00:00Z', 0),
             (1, 1, 'do another', 'open', '2026-09-01T00:00:00Z', 1);",
    )
    .unwrap();
    drop(db);

    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("2 tasks open"), "{packet}");
    let db = rusqlite::Connection::open(&db_path).unwrap();
    let left: i64 = db.query_row("SELECT COUNT(*) FROM tasks WHERE status = 'open'", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0, "no task is left under the old word");
    let new: i64 = db.query_row("SELECT COUNT(*) FROM tasks WHERE status = 'new'", [], |r| r.get(0)).unwrap();
    assert_eq!(new, 2, "both are read under the new one");
}

/// The tiers a record kept become weights the first time this version opens it,
/// so that a project keeps its place in the rotation, and one that sat out
/// stays out.
#[test]
fn tiers_become_weights() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let names = ["high", "normal", "low", "aside", "none"];
    let db = old_record::at(&old_record::path(data.path()), 31);
    for name in names {
        let root = data.path().join(name);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        db.execute(
            "INSERT INTO projects (name, path, created_at) VALUES (?1, ?2, '2026-09-01T00:00:00Z')",
            [name, root.to_str().unwrap()],
        )
        .unwrap();
    }
    db.execute_batch(
        "UPDATE projects SET tier = 'A', rhythm_weeks = 2 WHERE name = 'high';
         UPDATE projects SET tier = 'B', rhythm_weeks = 4 WHERE name = 'normal';
         UPDATE projects SET tier = 'C', rhythm_weeks = 6 WHERE name = 'low';
         UPDATE projects SET tier = 'out' WHERE name = 'aside';
         INSERT INTO settings (key, value) VALUES ('week_toast', '2026-W45');",
    )
    .unwrap();
    drop(db);

    let out = rigger(data.path()).args(["priority", "--json"]).assert().success();
    let found: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let weight = |name: &str| {
        found["weights"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["project"] == name)
            .unwrap_or_else(|| panic!("{name} is missing: {found}"))["weight"]
            .as_i64()
            .unwrap()
    };
    assert_eq!(names.map(weight), [3, 2, 1, 0, 2], "{found}");
}

/// A turn closes several lines of a plan, and each was a call of its own.
#[test]
fn several_tasks_take_a_status_at_once_or_none_does() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let shown = json(data, &["version", "show", "sample"]);
    let ids: Vec<String> = shown["tasks"].as_array().unwrap().iter().map(|task| task["id"].to_string()).collect();
    let (one, two) = (ids[0].as_str(), ids[1].as_str());
    let statuses = || -> Vec<String> {
        let shown = json(data, &["version", "show", "sample", "v0.2.0"]);
        shown["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|task| task["status"].as_str().unwrap().to_string())
            .collect()
    };

    let refused = refusal(data, &["task", "status", one, two, "9999", "done"]);
    assert!(refused.contains("9999"), "{refused}");
    assert_eq!(statuses(), ["new", "new"], "one that is refused holds all of them");

    let said = output(data, &["task", "status", one, two, "active"]);
    assert_eq!(said.lines().count(), 2, "{said}");
    let closed = json(data, &["task", "close", one, two]);
    assert_eq!(closed["tasks"].as_array().unwrap().len(), 2, "{closed}");
    assert_eq!(statuses(), ["done", "done"]);

    // Said again, it leaves the moment each was closed as it was.
    let db = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap();
    db.execute("UPDATE tasks SET closed_at = '2026-01-05T09:00:00Z'", []).unwrap();
    assert!(output(data, &["task", "status", one, "done"]).contains("was already done"));
    let moment: String = db.query_row("SELECT min(closed_at) || max(closed_at) FROM tasks", [], |r| r.get(0)).unwrap();
    assert_eq!(moment, "2026-01-05T09:00:00Z".repeat(2));
}

#[test]
fn several_versions_are_shown_in_one_call() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    output(data, &["version", "add", "sample", "v0.3.0", "--title", "Third", "--task", "a reader"]);
    let said = output(data, &["version", "show", "sample", "v0.3", "v0.2.0"]);
    let (third, second) = (said.find("sample v0.3.0 · Third\n").unwrap(), said.find("\n\nsample v0.2.0 · ").unwrap());
    assert!(third < second, "{said}");
    let shown = json(data, &["version", "show", "sample", "v0.3.0", "v0.2.0"]);
    let names: Vec<&str> = shown["versions"].as_array().unwrap().iter().map(|v| v["version"].as_str().unwrap()).collect();
    assert_eq!(names, ["v0.3.0", "v0.2.0"]);
}
