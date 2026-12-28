//! Why a task was done, and what a project decided on the way to what it is.

use std::path::Path;

use serde_json::Value;

use crate::common::{git, json, output, refusal, rigger};

/// A project with one line closed two days ago and a theme of two lines still
/// to do, the first of which names a wish. The ids: of the line before, and of
/// the two.
fn worked(data: &Path) -> (String, String, String) {
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet"]);
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    let wish = json(data, &["wish", "sample", "A search that finds half a word"])["event"]["id"].to_string();
    note(data, "Decided while the first was in hand", "decision");
    let first = ids(&json(data, &["version", "add", "sample", "v0.1.0", "--task", "Start"]))[0].clone();
    rigger(data).args(["task", "status", &first, "done"]).assert().success();
    let half = format!("Search by half a word (wish {wish})");
    let both = ids(&json(
        data,
        &[
            "version",
            "add",
            "sample",
            "v0.1.0",
            "--theme",
            "Search",
            "--task",
            &half,
            "--task",
            "Say why it matched",
        ],
    ));
    // The first line and what was decided on it are two days old.
    record(data)
        .execute_batch(
            "UPDATE tasks SET closed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-2 days') WHERE status = 'done';
             UPDATE events SET created_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-3 days');",
        )
        .unwrap();
    (first, both[1].clone(), both[2].clone())
}

fn record(data: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap()
}

fn note(data: &Path, text: &str, kind: &str) {
    rigger(data).args(["note", "sample", text, "--kind", kind]).assert().success();
}

fn ids(shown: &Value) -> Vec<String> {
    shown["tasks"].as_array().unwrap().iter().map(|t| t["id"].to_string()).collect()
}

fn bodies(events: &Value) -> Vec<&str> {
    events.as_array().unwrap().iter().map(|e| e["body"].as_str().unwrap()).collect()
}

#[test]
fn a_task_is_answered_by_its_words_by_what_is_about_it_and_by_its_days() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let (first, search, says) = worked(data);
    let said = output(data, &["task", "note", &says, "The words around the match are enough", "--kind", "decision"]);
    assert!(said.contains(&format!("for sample about [{says}] Say why it matched")), "{said}");
    note(data, "A wide window hides what was dropped", "pitfall");

    // Nothing of the theme is closed: its days cannot be told yet.
    let open = json(data, &["why", &search]);
    assert_eq!(bodies(&open["meanwhile"]), Vec::<&str>::new());
    assert_eq!(open["after"], Value::Null);

    rigger(data).args(["task", "status", &search, "done"]).assert().success();
    let why = json(data, &["why", &search]);
    assert_eq!(why["task"]["theme"]["title"], "Search");
    assert_eq!(why["beside"][0]["title"], "Say why it matched");
    assert_eq!(bodies(&why["named"]), ["A search that finds half a word"]);
    // What is about the line beside it is about the theme.
    assert_eq!(bodies(&why["about"]), ["The words around the match are enough"]);
    // Neither what is about a task nor what was there before the theme began.
    assert_eq!(why["after"]["id"].to_string(), first);
    assert_eq!(bodies(&why["meanwhile"]), ["A wide window hides what was dropped"]);

    let shown = output(data, &["why", &search]);
    for part in ["What its words name", "Written about it", "Written while it was being done, after ["] {
        assert!(shown.contains(part), "no {part:?} in:\n{shown}");
    }
    // Asked for as a card is, a line of a plan is still answered.
    for typed in [["task", "show", &search], ["task", "context", &search]] {
        assert_eq!(output(data, &typed), shown, "{typed:?}");
        assert_eq!(json(data, &typed), why, "{typed:?}");
    }
    let quiet = output(data, &["why", &first]);
    assert!(quiet.contains("The record says nothing more of it"), "{quiet}");
    assert!(refusal(data, &["why", "nobody"]).contains("neither a project nor a task"));
    // What is done to a card alone is refused, and says where the line is read.
    assert!(refusal(data, &["task", "link", &first, "sample"]).contains(&format!("`rigger why {first}`")));
}

#[test]
fn what_is_recorded_while_one_theme_is_active_is_about_it() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let (_, search, says) = worked(data);
    note(data, "Nothing is in hand", "finding");
    rigger(data).args(["task", "status", &says, "active"]).assert().success();
    rigger(data).args(["task", "status", &search, "active"]).assert().success();
    let written = json(data, &["note", "sample", "One theme is in hand", "--kind", "finding"]);
    assert_eq!(written["event"]["task"].to_string(), search);
    assert_eq!(written["event"]["card"], Value::Null);
    // The line the next session starts from is the project's whatever is in hand.
    assert_eq!(json(data, &["note", "sample", "Go on", "--kind", "next"])["event"]["task"], Value::Null);

    // Two themes in hand, and nobody can tell which one it is about.
    let other = ids(&json(data, &["version", "add", "sample", "v0.1.0", "--task", "Something else"]));
    rigger(data).args(["task", "status", other.last().unwrap(), "active"]).assert().success();
    assert_eq!(
        json(data, &["note", "sample", "Two are in hand", "--kind", "finding"])["event"]["task"],
        Value::Null
    );
    assert_eq!(bodies(&json(data, &["why", &search])["about"]), ["One theme is in hand"]);
}

#[test]
fn a_line_of_a_plan_takes_what_says_why_and_nothing_else() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let (_, search, _) = worked(data);
    for kind in ["next", "plan", "blocker", "state", "shipped"] {
        refusal(data, &["task", "note", &search, "A line", "--kind", kind]);
    }
    rigger(data)
        .args(["task", "note", &search, "One index", "--kind", "decision", "--principle", "one truth per thing"])
        .assert()
        .success();
    let on = json(data, &["why", "--principle", "one truth per thing"]);
    assert_eq!(bodies(&on), ["One index"]);
}

#[test]
fn the_decisions_of_a_project_stand_by_version_and_theme() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let (_, search, _) = worked(data);
    record(data)
        .execute_batch(
            "INSERT INTO versions (project_id, name, status, shipped_at, shipped_ts)
             SELECT id, 'v0.0.1', 'shipped', date('now', '-2 days'), strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-2 days') FROM projects WHERE name = 'sample'",
        )
        .unwrap();
    rigger(data)
        .args(["task", "note", &search, "One index", "--kind", "decision"])
        .assert()
        .success();
    note(data, "Built from scratch", "decision");
    note(data, "Not a decision", "finding");

    let journal = json(data, &["why", "sample"]);
    let mut told = Vec::new();
    for version in journal["versions"].as_array().unwrap() {
        for decided in version["themes"].as_array().unwrap() {
            let of = (version["version"]["name"].as_str().unwrap(), decided["theme"].as_str());
            told.push((of, bodies(&decided["decisions"])));
        }
    }
    assert_eq!(
        told,
        [
            (("v0.1.0", None), vec!["Built from scratch"]),
            (("v0.1.0", Some("Search")), vec!["One index"]),
            (("v0.0.1", None), vec!["Decided while the first was in hand"]),
        ]
    );
}

/// What is asked of a project is how it came to be as it is; a year of
/// decisions scrolls that off the screen.
#[test]
fn a_long_journal_stops_at_the_latest_versions_and_says_so() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    worked(data);
    record(data)
        .execute_batch(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 9)
             INSERT INTO versions (project_id, name, status, shipped_at, shipped_ts)
             SELECT p.id, 'v0.0.' || n.i, 'shipped', '2020-01-0' || n.i, '2020-01-0' || n.i || 'T12:00:00Z' FROM projects p, n WHERE p.name = 'sample';
             WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 89)
             INSERT INTO events (project_id, kind, body, author, created_at)
             SELECT p.id, 'decision', 'Settled ' || n.i, 'assistant', '2020-01-0' || (1 + n.i / 10) || 'T11:00:' || printf('%02d', n.i % 10) || 'Z'
               FROM projects p, n WHERE p.name = 'sample';",
        )
        .unwrap();
    let whole = output(data, &["why", "sample", "--all"]);
    assert!(whole.contains("Settled 0\n") && !whole.contains("before that"), "{whole}");

    let latest = output(data, &["why", "sample"]);
    // The version the thirtieth is in is told to its end.
    assert!(latest.contains("v0.0.7") && latest.contains("Settled 60\n"), "{latest}");
    assert!(!latest.contains("v0.0.6"), "{latest}");
    assert!(latest.contains("6 versions before that: `rigger why sample --all`"), "{latest}");
    assert_eq!(json(data, &["why", "sample"])["versions"].as_array().unwrap().len(), 10);
}
