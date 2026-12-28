//! What the record has learnt already, said where it is needed: when it is
//! written down again, when a stage begins that something is known about, and
//! when a sitting opens.

use crate::common::*;
use serde_json::Value;
use std::path::Path;

const HASH: &str = "`gh run list --commit` takes the full hash only: given a short one it answers with an empty list";
const HASH_AGAIN: &str = "gh run list -c accepts only the full hash; given a short one, an empty list comes back and the loop never ends";
const LANTERN: &str = "Lanterns are lit by the hour of the sheet, not by the clock of the reader: midnight moves with the lantern";

fn record(data: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(data.join("profiles/line/rigger.db")).unwrap()
}

/// Something written down on a day of its own.
fn on(data: &Path, day: &str, project: &str, kind: &str, text: &str) -> i64 {
    let conn = record(data);
    conn.execute(
        "INSERT INTO events (project_id, kind, body, created_at) SELECT id, ?1, ?2, ?3 || 'T12:00:00Z' FROM projects WHERE name = ?4",
        [kind, text, day, project],
    )
    .unwrap();
    conn.last_insert_rowid()
}

/// Two projects, and enough written about other things for the record to tell
/// a rare word from a common one.
fn line() -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    for name in ["sample", "widget"] {
        let home = data.path().join(name);
        std::fs::create_dir(&home).unwrap();
        output(data.path(), &["project", "add", home.to_str().unwrap()]);
    }
    for n in 0..45 {
        on(
            data.path(),
            "2026-03-01",
            "sample",
            "finding",
            &format!("Sheet{n} breaks column{n} after footer{n} is sorted"),
        );
    }
    data
}

#[test]
fn a_lesson_written_a_second_time_names_the_first() {
    let data = line();
    let first = on(data.path(), "2026-03-11", "widget", "pitfall", HASH);
    let said = output(data.path(), &["note", "sample", HASH_AGAIN, "--kind", "finding"]);
    let second = first + 1;
    assert!(said.starts_with(&format!("Recorded a finding for sample [{second}]\n")), "{said}");
    assert!(said.contains(&format!("  [{first}] widget · 2026-03-11 · pitfall · ")), "{said}");

    let read = json(data.path(), &["event", &first.to_string()]);
    assert_eq!(read["event"]["same"][0]["id"], second, "the first one names the second as well");
    let whole = output(data.path(), &["event", &second.to_string()]);
    assert!(whole.contains(&format!("Written down on other days too:\n[{first}] widget")), "{whole}");
}

#[test]
fn what_is_news_is_taken_without_a_word_more() {
    let data = line();
    on(data.path(), "2026-03-11", "widget", "pitfall", HASH);
    let said = output(data.path(), &["note", "sample", LANTERN, "--kind", "pitfall"]);
    assert_eq!(said.lines().count(), 1, "{said}");
    // One sitting writes about one thing in parts, and that is no repetition.
    let part = json(data.path(), &["note", "widget", &format!("{LANTERN}, and so does noon"), "--kind", "pitfall"]);
    assert_eq!(part["known"], Value::Array(Vec::new()));
    // A wish asks for a thing, and says nothing of what was learnt.
    let wish = json(data.path(), &["wish", "sample", HASH_AGAIN]);
    assert_eq!(wish["known"], Value::Array(Vec::new()));
}

/// A decision taken again is one that changed or was kept to; a lesson about
/// the same thing did not come back.
#[test]
fn a_decision_is_held_against_decisions() {
    let data = line();
    on(data.path(), "2026-03-11", "widget", "pitfall", HASH);
    let decided = json(data.path(), &["note", "sample", HASH_AGAIN, "--kind", "decision"]);
    assert_eq!(decided["known"], Value::Array(Vec::new()));
    let earlier = on(data.path(), "2026-03-12", "widget", "decision", LANTERN);
    let changed = json(data.path(), &["note", "widget", &LANTERN.replace("not by", "and by"), "--kind", "decision"]);
    assert_eq!(changed["known"][0]["id"], earlier);
}

#[test]
fn lessons_met_more_than_once_are_listed() {
    let data = line();
    assert_eq!(output(data.path(), &["find", "--again"]), "No lesson was written down on more than one day.\n");
    let first = on(data.path(), "2026-03-11", "widget", "pitfall", HASH);
    let second = on(data.path(), "2026-03-14", "sample", "finding", HASH_AGAIN);
    on(data.path(), "2026-03-15", "sample", "finding", LANTERN);

    let found = json(data.path(), &["find", "--again"]);
    let lessons = found["lessons"].as_array().unwrap();
    assert_eq!(lessons.len(), 1, "{found}");
    assert_eq!(lessons[0]["times"], 2);
    assert_eq!(lessons[0]["projects"], serde_json::json!(["sample", "widget"]));
    assert_eq!(lessons[0]["last"]["id"], second);
    assert_eq!(lessons[0]["before"], serde_json::json!([first]));

    let none = |args: &[&str]| json(data.path(), args)["lessons"].as_array().unwrap().is_empty();
    assert!(none(&["find", "--again", "--since", "2026-03-15"]));
    assert!(none(&["find", "--again", "--kind", "pitfall"]), "it was put as a finding the last time");
    assert!(!none(&["find", "--again", "--project", "widget"]));
}

#[test]
fn a_stage_begins_with_what_is_known_about_its_tasks() {
    let data = line();
    let decided = on(data.path(), "2026-03-11", "sample", "decision", LANTERN);
    let theirs = on(data.path(), "2026-03-12", "widget", "decision", LANTERN);
    let add = [
        "version",
        "add",
        "sample",
        "v0.2.0",
        "--task",
        "Lanterns by the clock of the reader",
        "--task",
        "Tokens live for a day",
    ];
    let planned = output(data.path(), &add);
    assert!(planned.contains(&format!("  [{decided}] 2026-03-11 · decision · ")), "{planned}");

    let packet = json(data.path(), &["context", "sample"]);
    let known = packet["known"].as_array().unwrap();
    assert_eq!(known.len(), 1, "{known:?}");
    assert_eq!(known[0]["id"], decided, "and not {theirs}, which is another project's");
    assert_eq!(known[0]["task"], packet["current"]["tasks"][0]["id"]);
    let text = output(data.path(), &["context", "sample"]);
    assert!(text.contains("## Known about these tasks\n"), "{text}");
    assert_eq!(
        text.matches(&format!("- [{decided}] ")).count(),
        1,
        "told once, and not again among the recent: {text}"
    );
}

/// Who writes a plan has just taken the decisions it comes from.
#[test]
fn a_plan_is_not_told_what_was_decided_today() {
    let data = line();
    output(data.path(), &["note", "sample", LANTERN, "--kind", "decision"]);
    let planned = output(
        data.path(),
        &["version", "add", "sample", "v0.2.0", "--task", "Lanterns by the clock of the reader"],
    );
    assert_eq!(planned.lines().count(), 1, "{planned}");
}

#[test]
fn a_sitting_opens_with_what_more_than_one_project_fell_into() {
    let data = line();
    let opened = |project: &str| output(data.path(), &["session", "start", project]);
    on(data.path(), "2026-03-11", "widget", "pitfall", HASH);
    on(data.path(), "2026-03-12", "widget", "pitfall", &HASH_AGAIN.replace("never ends", "hangs"));
    assert!(
        !opened("sample").contains("Met in more than one project"),
        "one project's own lesson is its own"
    );
    let last = on(data.path(), "2026-03-14", "sample", "finding", HASH_AGAIN);
    let said = opened("widget");
    assert!(said.contains("Met in more than one project"), "{said}");
    assert!(said.contains(&format!("  [{last}] ")) && said.contains(" · sample, widget\n"), "{said}");
}

/// Two lessons about one thing, told apart by how they were put.
#[test]
fn a_sitting_is_not_told_one_thing_twice() {
    let data = line();
    let texts = [
        "Python writes CRLF in text mode on Windows, and a whole file shows up as changed in the diff",
        "Python writes CRLF in text mode on Windows, and a pipe to a subprocess carries carriage returns",
    ];
    for (at, text) in texts.iter().enumerate() {
        on(data.path(), &format!("2026-03-1{at}"), "sample", "pitfall", text);
        on(data.path(), &format!("2026-03-2{at}"), "widget", "pitfall", text);
    }
    let listed = json(data.path(), &["find", "--again"]);
    assert_eq!(listed["lessons"].as_array().unwrap().len(), 2, "two lessons, near to each other: {listed}");
    let said = output(data.path(), &["session", "start", "sample"]);
    let told = said.lines().filter(|line| line.ends_with(" · sample, widget")).count();
    assert_eq!(told, 1, "{said}");
}
