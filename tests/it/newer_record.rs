//! A record that a newer rigger has brought further than this one knows.
//!
//! What the release promises (docs/adr/0017): where it was only added to, a
//! session or a window begun before the update goes on; where what was there
//! has changed, it is refused before anything is written. And a migration that
//! is not only an addition cannot be put in without saying so.

use std::path::Path;

use rusqlite::Connection;

use crate::common::{json, output, refusal, rigger};
use crate::old_record;
use crate::old_record::migrations::{LOCKING, MIGRATIONS};

/// A record with one project in it, and the migration of a newer rigger put
/// over it by hand: `sql`, open to programs of schema `open_to` and later.
fn ahead(data: &Path, sql: &str, open_to: usize) -> Connection {
    rigger(data).arg("init").assert().success();
    let sample = data.join("sample");
    std::fs::create_dir_all(&sample).unwrap();
    rigger(data).args(["project", "add"]).arg(&sample).assert().success();
    let conn = Connection::open(old_record::path(data)).unwrap();
    conn.execute_batch(sql).unwrap();
    conn.execute("UPDATE open_to SET schema = ?1", [open_to as i64]).unwrap();
    conn.pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1).unwrap();
    conn
}

const ADDS: &str = "ALTER TABLE events ADD COLUMN mood TEXT; CREATE TABLE moods (name TEXT NOT NULL);";

fn schema(conn: &Connection) -> usize {
    conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)).unwrap() as usize
}

#[test]
fn a_record_that_was_only_added_to_is_worked_on() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let conn = ahead(data, ADDS, MIGRATIONS.len());

    let noted = json(data, &["note", "sample", "The reader is quick", "--kind", "decision"]);
    output(data, &["version", "add", "sample", "v0.1.0", "--task", "Read a sheet"]);
    assert!(output(data, &["context", "sample"]).contains("The reader is quick"));
    assert!(output(data, &["today"]).contains("sample"));

    assert_eq!(schema(&conn), MIGRATIONS.len() + 1, "an older rigger brings no record back");
    let mood: Option<String> = conn
        .query_row("SELECT mood FROM events WHERE id = ?1", [noted["event"]["id"].as_i64()], |row| row.get(0))
        .unwrap();
    assert_eq!(mood, None, "what was added is left empty, and is there");
}

#[test]
fn one_that_was_changed_is_refused_before_anything_is_written() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let conn = ahead(data, "ALTER TABLE events RENAME COLUMN body TO words;", MIGRATIONS.len() + 1);
    assert!(refusal(data, &["note", "sample", "The reader is quick", "--kind", "decision"]).contains("update rigger"));
    assert!(refusal(data, &["context", "sample"]).contains("update rigger"));
    let events: i64 = conn.query_row("SELECT count(*) FROM events", [], |row| row.get(0)).unwrap();
    assert_eq!(events, 0);
}

#[test]
fn a_copy_that_a_newer_rigger_took_is_put_back() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    drop(ahead(data, ADDS, MIGRATIONS.len()));
    let copy = json(data, &["backup"])["backup"].as_str().unwrap().to_string();
    output(data, &["note", "sample", "Written after the copy", "--kind", "finding"]);
    output(data, &["restore", &copy]);
    assert!(!output(data, &["context", "sample"]).contains("Written after the copy"));
    let conn = Connection::open(old_record::path(data)).unwrap();
    assert_eq!(schema(&conn), MIGRATIONS.len() + 1);
}

#[test]
fn a_record_says_whose_programs_may_work_on_it() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let open_to = |conn: &Connection| conn.query_row("SELECT schema FROM open_to", [], |row| row.get::<_, u32>(0)).unwrap();
    rigger(data).arg("init").assert().success();
    let made = Connection::open(old_record::path(data)).unwrap();
    assert_eq!(open_to(&made), *LOCKING.last().unwrap());
    drop(made);
    // One brought up from before the rule says the same.
    drop(old_record::at(&old_record::path(data), LOCKING[0] as usize - 1));
    output(data, &["doctor"]);
    let brought = Connection::open(old_record::path(data)).unwrap();
    assert_eq!(schema(&brought), MIGRATIONS.len());
    assert_eq!(open_to(&brought), *LOCKING.last().unwrap());
}

/// Whether a migration leaves everything that was there as it was: tables,
/// indexes and columns are added, and nothing else is done.
fn only_adds(sql: &str) -> bool {
    let plain: String = sql
        .lines()
        .map(|line| line.split("--").next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join(" ");
    plain
        .split(';')
        .map(|one| one.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase())
        .filter(|one| !one.is_empty())
        .all(|one| {
            let column = one.starts_with("ALTER TABLE ") && one.contains(" ADD COLUMN ") && (!one.contains(" NOT NULL") || one.contains(" DEFAULT "));
            // A unique index refuses rows an older program may write.
            column || one.starts_with("CREATE TABLE ") || one.starts_with("CREATE INDEX ")
        })
}

#[test]
fn a_migration_that_locks_is_named_as_one() {
    for adds in [
        ADDS,
        "CREATE INDEX a ON b(c) WHERE c IS NOT NULL; -- DROP it later",
        "ALTER TABLE a ADD COLUMN b INTEGER NOT NULL DEFAULT 0;",
    ] {
        assert!(only_adds(adds), "{adds}");
    }
    for locks in [
        "DROP TABLE a;",
        "ALTER TABLE a RENAME COLUMN b TO c;",
        "ALTER TABLE a ADD COLUMN b TEXT NOT NULL;",
        "CREATE TABLE a (b TEXT); UPDATE c SET d = 1;",
        "CREATE TRIGGER a AFTER INSERT ON b BEGIN SELECT 1; END;",
        "CREATE UNIQUE INDEX a ON b(c);",
    ] {
        assert!(!only_adds(locks), "{locks}");
    }
    for (at, sql) in MIGRATIONS.iter().enumerate().skip(LOCKING[0] as usize - 1) {
        let brings_to = at as u32 + 1;
        assert!(
            only_adds(sql) || LOCKING.contains(&brings_to),
            "migration {brings_to} does more than add, so an older program cannot work past it: put it into LOCKING"
        );
    }
}
