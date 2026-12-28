//! Which day a moment is told to be: the record keeps its moments in UTC, and
//! a person reads them by the clock on the wall.

use crate::common::*;
use std::path::Path;

/// What a command says three hours west of Greenwich.
fn in_the_west(data: &Path, args: &[&str]) -> String {
    let out = rigger(data).env("TZ", "Etc/GMT+3").args(args).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

fn record(data: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(data.join("profiles/line/rigger.db")).unwrap()
}

#[test]
fn an_evening_belongs_to_the_day_it_was() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let home = data.path().join("sample");
    std::fs::create_dir(&home).unwrap();
    output(data.path(), &["project", "add", home.to_str().unwrap()]);
    for (kind, text, at) in [
        ("finding", "Lanterns are lit late", "2026-03-11T01:30:00Z"),
        ("decision", "Lanterns stay lit", "2026-03-11T12:00:00Z"),
        // A day written down without an hour is that day anywhere.
        ("pitfall", "Lanterns smoke", "2026-03-11T00:00:00Z"),
    ] {
        output(data.path(), &["note", "sample", text, "--kind", kind]);
        record(data.path())
            .execute("UPDATE events SET created_at = ?1 WHERE body = ?2", [at, text])
            .unwrap();
    }
    let days = |args: &[&str]| -> Vec<(String, String)> {
        let found: serde_json::Value = serde_json::from_str(&in_the_west(data.path(), args)).unwrap();
        let mut days: Vec<_> = found["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| (event["kind"].as_str().unwrap().to_string(), event["date"].as_str().unwrap().to_string()))
            .collect();
        days.sort();
        days
    };
    let on = |kind: &str, day: &str| (kind.to_string(), day.to_string());
    assert_eq!(
        days(&["find", "lanterns", "--json"]),
        [on("decision", "2026-03-11"), on("finding", "2026-03-10"), on("pitfall", "2026-03-11")]
    );
    // And a day asked for is the same day as the one that is told.
    assert_eq!(
        days(&["find", "lanterns", "--since", "2026-03-11", "--json"]),
        [on("decision", "2026-03-11"), on("pitfall", "2026-03-11")]
    );
}

#[test]
fn a_release_is_of_the_day_its_commit_was_made() {
    let data = tempfile::tempdir().unwrap();
    let repo = data.path().join("sample");
    std::fs::create_dir(&repo).unwrap();
    init(data.path());
    git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
    commit_at(&repo, "a.txt", "feat: light the lanterns", "2026-03-10T21:51:44-03:00");
    git(&repo, &["tag", "v0.1.0"]);
    output(data.path(), &["project", "add", repo.to_str().unwrap()]);

    let release = || {
        let said = json(data.path(), &["sync", "sample"]);
        assert_eq!(said[0]["last_commit_at"], "2026-03-10");
        (said[0]["shipped"][0]["date"].clone(), said[0]["shipped"][0]["newly"].clone())
    };
    let kept = || -> String { record(data.path()).query_row("SELECT shipped_at FROM versions", [], |r| r.get(0)).unwrap() };
    assert_eq!(release(), ("2026-03-10".into(), true.into()));
    assert_eq!(kept(), "2026-03-10");

    // A record that dated it in UTC is put right, and nothing is announced.
    record(data.path()).execute("UPDATE versions SET shipped_at = '2026-03-11'", []).unwrap();
    assert_eq!(release(), ("2026-03-10".into(), false.into()));
    assert_eq!(kept(), "2026-03-10");
}
