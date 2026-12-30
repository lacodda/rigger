//! A record that lived through every schema there has been.
//!
//! What a rigger of any version wrote opens in this one with everything in it
//! (docs/adr/0018). The migrations are walked one at a time, and at each of
//! them the record takes in what a rigger of that schema could have written:
//! then a copy of it as it stood there is opened by the program as it is now.

use std::collections::BTreeSet;
use std::path::Path;

use rusqlite::types::ValueRef;

use super::{Db, MIGRATIONS, SCHEMA_VERSION};

/// What was written at each schema, in the SQL of that schema; it never
/// changes, as the schema never does. A migration that brings a table or a
/// column adds a line here: `everything_there_is_has_been_written` asks for it.
///
/// A word that begins with `kept-` is looked for in the record afterwards.
const LIVED: &[(u32, &str)] = &[
    (
        1,
        "INSERT INTO projects (id, name, path, remote, tier, created_at) VALUES
             (1, 'sample', 'C:\\dev\\kept-path', 'https://example.com/kept-remote', 'A', '2026-01-02T08:00:00Z'),
             (2, 'widget', '/srv/widget', NULL, NULL, '2026-01-02T08:00:00Z');
         INSERT INTO versions (id, project_id, name, title, status, planned_week, shipped_at) VALUES
             (1, 1, 'v0.1.0', 'kept-first-version', 'shipped', '2026-W02', '2026-01-09'),
             (2, 1, 'v0.2.0', 'kept-second-version', 'planned', '2026-W04', NULL),
             (3, 2, 'v0.1.0', 'kept-widget-version', 'planned', NULL, NULL);
         INSERT INTO tasks (id, project_id, version_id, title, status, created_at, closed_at) VALUES
             (1, 1, 1, 'kept-task-done', 'done', '2026-01-02T08:00:00Z', '2026-01-08T08:00:00Z'),
             (2, 1, 2, 'kept-task-open', 'open', '2026-01-02T08:00:00Z', NULL),
             (3, 2, 3, 'kept-task-of-widget', 'dropped', '2026-01-02T08:00:00Z', '2026-01-08T08:00:00Z');
         INSERT INTO sessions (id, project_id, started_at, ended_at) VALUES (1, 1, '2026-01-02T08:00:00Z', '2026-01-02T09:00:00Z');
         INSERT INTO events (id, project_id, session_id, version_id, task_id, kind, body, author, created_at) VALUES
             (1, 1, 1, 1, 1, 'finding', 'kept-finding', 'assistant', '2026-01-02T08:10:00Z'),
             (2, 1, 1, NULL, NULL, 'question', 'kept-question', 'assistant', '2026-01-02T08:20:00Z'),
             (3, 1, NULL, NULL, NULL, 'wish', 'kept-wish', 'owner', '2026-01-02T08:30:00Z');",
    ),
    (
        2,
        "UPDATE projects SET commits_since_tag = 4, last_commit_at = '2026-01-03T08:00:00Z', synced_at = '2026-01-03T09:00:00Z' WHERE id = 1;
         UPDATE versions SET shipped_source = 'tag' WHERE id = 1;",
    ),
    (
        3,
        "UPDATE tasks SET position = 1 WHERE id = 2;
         INSERT INTO events (id, project_id, kind, body, author, created_at, commit_hash) VALUES
             (4, 1, 'change', 'kept-change', 'git', '2026-01-04T08:00:00Z', 'kept-hash');",
    ),
    (4, "UPDATE versions SET shipped_ts = 1767945600 WHERE id = 1;"),
    (5, "UPDATE projects SET rhythm_weeks = 3 WHERE id = 1;"),
    (
        6,
        "INSERT INTO projects (id, name, path, created_at, kind) VALUES (3, 'gadget', 'C:\\work\\gadget', '2026-01-05T08:00:00Z', 'folder');",
    ),
    (
        7,
        "UPDATE versions SET notes = 'kept-notes', heading_depth = 3, notes_first = 1, heading = 'kept-heading', after_prose = 0 WHERE id = 2;
         UPDATE sessions SET heading = 'kept-day', notes = 'kept-diary', followed_by_rule = 1 WHERE id = 1;
         INSERT INTO hub_prose (id, project_id, file, position, heading, body) VALUES (1, 1, 'Plan.md', 0, 'kept-prose-heading', 'kept-prose');",
    ),
    (8, "UPDATE versions SET notes_after = 'kept-notes-after' WHERE id = 2;"),
    (9, "UPDATE versions SET rank = 5 WHERE id = 2;"),
    (10, "UPDATE sessions SET gap_after = 1 WHERE id = 1;"),
    (11, "UPDATE hub_prose SET gap_after = 1 WHERE id = 1;"),
    (12, "UPDATE versions SET gap_after = 1 WHERE id = 2;"),
    (13, "UPDATE sessions SET rank = 2 WHERE id = 1;"),
    (14, "UPDATE projects SET hub_path = 'C:\\notes\\kept-hub' WHERE id = 1;"),
    (
        15,
        "INSERT INTO state_lines (id, project_id, position, stamp, body, gap_after) VALUES (1, 1, 0, '2026-01-06', 'kept-state', 0);",
    ),
    (16, "UPDATE sessions SET day = '2026-01-02' WHERE id = 1;"),
    (
        18,
        "INSERT INTO tasks (id, project_id, title, status, created_at, key, aliases, summary, updated_at) VALUES
             (4, 1, 'kept-card', 'active', '2026-01-07T08:00:00Z', 'ACME-7310', 'kept-alias', 'kept-summary', '2026-01-07T09:00:00Z');
         INSERT INTO task_projects (task_id, project_id, branch, role) VALUES (4, 2, 'kept-branch', 'kept-role');
         INSERT INTO settings (key, value) VALUES ('kept-key', 'kept-value');",
    ),
    (
        19,
        "INSERT INTO documents (id, project_id, kind, slug, title, body, created_at, updated_at) VALUES
             (1, 1, 'vision', 'vision', 'kept-title', 'kept-vision', '2026-01-08T08:00:00Z', '2026-01-08T08:00:00Z');",
    ),
    (20, "UPDATE documents SET source_file = 'kept-file.md' WHERE id = 1;"),
    (21, "UPDATE projects SET gate = 'kept-gate' WHERE id = 1;"),
    (22, "UPDATE projects SET on_session_end = 'kept-closing' WHERE id = 1;"),
    (
        23,
        "UPDATE projects SET mark_code = 'kept-mark', accent = '#101010', accent2 = '#202020', form = 'cli', docs_url = 'kept-docs' WHERE id = 1;",
    ),
    (
        24,
        "INSERT INTO events (id, project_id, kind, body, author, created_at, principle, asked_by) VALUES
             (5, 1, 'decision', 'kept-decision', 'assistant', '2026-01-09T08:00:00Z', 'kept-principle', NULL),
             (6, 1, 'wish', 'kept-order', 'assistant', '2026-01-09T09:00:00Z', NULL, 2);
         INSERT INTO links (id, kind, from_project, from_version, to_project, to_version, note, created_at) VALUES
             (1, 'donor', 1, 1, 2, NULL, 'kept-tie', '2026-01-09T08:00:00Z'),
             (2, 'pair', 3, NULL, 1, NULL, 'kept-pair', '2026-01-09T08:00:00Z'),
             (3, 'consumer', 2, 3, 1, 1, 'kept-consumer', '2026-01-09T08:00:00Z');",
    ),
    (
        25,
        "UPDATE versions SET delivery = 'published', registries = 'kept-registry', delivered_by = 'engine' WHERE id = 1;
         UPDATE events SET due = '2026-02-01' WHERE id = 2;",
    ),
    (
        26,
        "INSERT INTO task_branches (task_id, project_id, name, remote, tip, tip_at, subject) VALUES
             (4, 2, 'kept-its-branch', 'origin', 'kept-tip', '2026-01-10T08:00:00Z', 'kept-tip-subject');
         INSERT INTO task_commits (task_id, project_id, hash, at, subject) VALUES (4, 2, 'kept-commit', '2026-01-10T08:00:00Z', 'kept-commit-subject');",
    ),
    (27, "UPDATE tasks SET snoozed_until = '2026-03-01' WHERE id = 2;"),
    (28, "UPDATE projects SET retired_at = '2026-01-11T08:00:00Z', retired_by = 1 WHERE id = 3;"),
    (29, "UPDATE projects SET about = 'kept-about' WHERE id = 1;"),
    (
        30,
        "INSERT INTO hub_files (project_id, file, digest, at) VALUES (1, 'kept-hub-file.md', 'kept-digest', '2026-01-12T08:00:00Z');",
    ),
    (
        31,
        "INSERT INTO attachments (id, project_id, path, bytes, digest, created_at, updated_at) VALUES
             (1, 1, 'kept-picture.png', x'00ff', 'kept-picture-digest', '2026-01-12T08:00:00Z', '2026-01-12T08:00:00Z');",
    ),
    (32, "UPDATE projects SET weight = 5 WHERE id = 2;"),
    (
        33,
        "UPDATE events SET waits = 1 WHERE id = 6;
         UPDATE events SET kind = 'answered', resolved_at = '2026-01-13T08:00:00Z' WHERE id = 2;
         INSERT INTO events (id, project_id, kind, body, author, created_at) VALUES
             (7, 1, 'decision', 'kept-question' || char(10) || char(10) || 'kept-answer', 'owner', '2026-01-13T08:00:00Z');",
    ),
    (34, "INSERT INTO project_settings (project_id, key, value) VALUES (1, 'kept-setting', 7);"),
    (
        35,
        "UPDATE versions SET installed_at = '2026-01-14T08:00:00Z', deployed_at = '2026-01-14T09:00:00Z' WHERE id = 1;",
    ),
    (36, "UPDATE state_lines SET session_id = 1 WHERE id = 1;"),
    (37, "UPDATE versions SET went_out_at = '2026-01-09T10:00:00Z' WHERE id = 1;"),
    (
        39,
        "INSERT INTO links (id, kind, from_project, to_project, note, created_at) VALUES (9, 'consumer', 1, 2, 'kept-reader', '2026-01-15T08:00:00Z');
         UPDATE links SET waits = 1 WHERE id = 9;
         INSERT INTO link_reads (link_id, area) VALUES (9, 'kept-area');",
    ),
    (
        40,
        "INSERT INTO early_builds (id, project_id, name, shipped_at, shipped_ts, source) VALUES
             (1, 1, 'v1.0.0-alpha.1', '2026-01-16', 1768521600, 'tag');",
    ),
    (
        41,
        "INSERT INTO events (id, project_id, kind, body, author, created_at, waits_for, looked_at) VALUES
             (8, 2, 'blocker', 'kept-blocker', 'assistant', '2026-01-17T08:00:00Z', 'service', '2026-01-17T09:00:00Z');",
    ),
    (
        42,
        "INSERT INTO themes (id, project_id, title) VALUES (1, 1, 'kept-theme');
         UPDATE tasks SET theme_id = 1 WHERE id = 2;",
    ),
    (
        43,
        "INSERT INTO versions (id, project_id, name, title, status, promise) VALUES (4, 1, 'v1.0.0', 'kept-milestone', 'planned', 'kept-promise');
         UPDATE projects SET alpha_id = 4 WHERE id = 1;
         INSERT INTO later (id, project_id, kind, title, notes, promise, position, done_at) VALUES
             (1, 1, 'event', 'kept-event', 'kept-event-notes', 'kept-event-promise', 0, '2026-01-18');
         INSERT INTO tasks (id, project_id, title, status, created_at, later_id) VALUES (5, 1, 'kept-task-outside', 'new', '2026-01-18T08:00:00Z', 1);
         INSERT INTO conditions (id, version_id, later_id, body, position, met_at) VALUES
             (1, 4, NULL, 'kept-condition', 0, '2026-01-18T08:00:00Z'), (2, NULL, 1, 'kept-condition-outside', 0, NULL);",
    ),
    (
        44,
        "INSERT INTO versions (id, project_id, name, title, status, shipped_at, shipped_in) VALUES (5, 1, 'v0.1.1', 'kept-folded', 'shipped', '2026-01-19', 1);",
    ),
    (45, "UPDATE hub_prose SET updated_at = '2026-01-20T08:00:00Z' WHERE id = 1;"),
    (
        46,
        "INSERT INTO events (id, project_id, kind, body, author, created_at) VALUES (9, 1, 'question', 'kept-asked', 'assistant', '2026-01-21T08:00:00Z');
         INSERT INTO asks (event_id, kind, advice, put_off_until) VALUES (9, 'decide', 'kept-advice', '2026-02-02');
         INSERT INTO ask_lines (event_id, what, position, body) VALUES (9, 'option', 0, 'kept-option'), (9, 'opens', 0, 'kept-opens');
         INSERT INTO mockups (theme_id, url, asked, approved_at) VALUES (1, 'https://example.com/kept-mockup', 9, '2026-01-21T09:00:00Z');",
    ),
    (
        48,
        "INSERT INTO checks (project_id, branch, commit_hash, subject, done, total, red_since, read_at) VALUES
             (1, 'kept-main', 'kept-checked', 'kept-checked-subject', 1, 2, '2026-01-22T08:00:00Z', '2026-01-22T09:00:00Z');
         INSERT INTO failed_checks (project_id, position, workflow, job, how, url) VALUES (1, 0, 'kept-workflow', 'kept-job', 'failed', 'kept-job-url');",
    ),
    (
        49,
        "UPDATE events SET authored_at = '2026-01-04T07:00:00Z' WHERE id = 4;
         UPDATE task_commits SET authored_at = '2026-01-10T07:00:00Z' WHERE hash = 'kept-commit';",
    ),
    (
        50,
        "UPDATE documents SET written_by = 'person' WHERE id = 1;
         INSERT INTO earlier_texts (id, document_id, title, body, written_at, written_by) VALUES
             (1, 1, 'kept-earlier-title', 'kept-earlier', '2026-01-08T07:00:00Z', 'assistant');",
    ),
    (
        53,
        "UPDATE projects SET git_read = 'kept-git-read' WHERE id = 1;
         UPDATE events SET commit_paths = 'kept-paths' WHERE id = 4;",
    ),
    (
        54,
        "INSERT INTO corrections (id, event_id, said, author, corrected_at) VALUES (1, 1, 'kept-said-before', 'assistant', '2026-01-23T08:00:00Z');",
    ),
    (55, "UPDATE identity SET settings = 'kept-profile';"),
    (56, "UPDATE sessions SET conversation = 'kept-conversation' WHERE id = 1;"),
    (57, "UPDATE asks SET place = 'kept-place', within = 2 WHERE event_id = 9;"),
    (58, "UPDATE versions SET tag = 'kept-tag' WHERE id = 1;"),
    (60, "UPDATE sessions SET task_id = 4 WHERE id = 1; UPDATE task_branches SET empty = 1;"),
];

/// The words written up to a schema.
fn kept(schema: u32) -> BTreeSet<&'static str> {
    let written = LIVED.iter().filter(|(at, _)| *at <= schema);
    written
        .flat_map(|(_, sql)| sql.match_indices("kept-").map(|(at, _)| &sql[at..]))
        .map(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').next().unwrap())
        .collect()
}

/// The tables of a record, but for those SQLite keeps for the search.
fn tables(db: &Db) -> Vec<String> {
    let sql = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '%_fts%' ORDER BY name";
    let mut found = db.conn.prepare(sql).unwrap();
    found.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
}

/// Everything a table holds, as one text, and the columns with nothing in any
/// of its rows.
fn read(db: &Db, table: &str) -> (String, usize, Vec<String>) {
    let mut found = db.conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
    let mut empty: Vec<Option<String>> = found.column_names().map(|name| Some(format!("{table}.{name}"))).collect();
    let (mut text, mut count) = (String::new(), 0);
    let mut rows = found.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        count += 1;
        for (at, column) in empty.iter_mut().enumerate() {
            match row.get_ref(at).unwrap() {
                ValueRef::Null => continue,
                ValueRef::Text(said) => text.push_str(&format!("{}\n", String::from_utf8_lossy(said))),
                _ => {}
            }
            *column = None;
        }
    }
    (text, count, empty.into_iter().flatten().collect())
}

/// Keeps the journal in memory and waits for no disk: a migration is a
/// transaction, and the walk makes thousands of them.
fn quick(db: &Db) {
    db.conn.execute_batch("PRAGMA synchronous = OFF; PRAGMA journal_mode = MEMORY;").unwrap();
}

/// Walks a record through the migrations, and hands it over at each schema as
/// a rigger of that schema left it.
fn live(dir: &Path, mut at_each: impl FnMut(&Db, u32)) {
    let db = Db::connect(&dir.join("lived.db")).unwrap();
    quick(&db);
    for schema in 1..=SCHEMA_VERSION {
        db.apply(&MIGRATIONS[..schema as usize], schema - 1).unwrap();
        for (_, sql) in LIVED.iter().filter(|(at, _)| *at == schema) {
            db.conn
                .execute_batch(sql)
                .unwrap_or_else(|e| panic!("what was written at schema {schema}: {e}"));
        }
        at_each(&db, schema);
    }
}

#[test]
fn a_record_of_any_schema_opens_with_everything_in_it() {
    let dir = tempfile::tempdir().unwrap();
    live(dir.path(), |lived, schema| {
        let old = dir.path().join(format!("{schema}")).join("rigger.db");
        std::fs::create_dir(old.parent().unwrap()).unwrap();
        lived.conn.execute("VACUUM INTO ?1", [old.to_str().unwrap()]).unwrap();
        let rows: Vec<(String, usize)> = tables(lived).into_iter().map(|table| (table.clone(), read(lived, &table).1)).collect();

        // What `open` does, on a quick connection and without the copy it
        // takes first.
        let db = Db::connect(&old).unwrap();
        quick(&db);
        db.bring_up(schema, SCHEMA_VERSION)
            .unwrap_or_else(|e| panic!("a record of schema {schema}: {e:#}"));
        assert_eq!(db.schema_version().unwrap(), SCHEMA_VERSION);
        let now = tables(&db);
        let whole: String = now.iter().map(|table| read(&db, table).0).collect();
        let lost: Vec<&str> = kept(schema).into_iter().filter(|word| !whole.contains(word)).collect();
        assert!(lost.is_empty(), "a record of schema {schema} lost {lost:?}");
        for (table, before) in rows.iter().filter(|(table, _)| now.contains(table)) {
            assert!(read(&db, table).1 >= *before, "a record of schema {schema} lost rows of {table}");
        }
        let broken: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(broken, 0, "a record of schema {schema} points at what is not there");

        // And it is worked on: the packet and the search read all over it.
        let project = db.project_by_name("sample").unwrap().unwrap();
        let packet = crate::context::render(&crate::context::build(&db, &project, 4_000).unwrap());
        assert!(packet.contains("kept-task-open") || schema >= 27, "schema {schema}: {packet}");
        assert!(!db.find_events("finding", &Default::default(), 5).unwrap().is_empty(), "schema {schema}");
    });
}

/// A table or a column nobody wrote anything into is one the test above says
/// nothing of.
#[test]
fn everything_there_is_has_been_written() {
    let dir = tempfile::tempdir().unwrap();
    live(dir.path(), |lived, schema| {
        if schema == SCHEMA_VERSION {
            let empty: Vec<String> = tables(lived).iter().flat_map(|table| read(lived, table).2).collect();
            assert!(
                empty.is_empty(),
                "write something into these in `LIVED`, at the schema that brought them: {empty:?}"
            );
        }
    });
}
