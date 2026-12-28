//! A record as an older rigger left it.
//!
//! Built by running the product's own migrations up to the schema asked for,
//! on a file of its own. What a test then writes into it is SQL of that
//! schema, and a schema that has shipped never changes - so a new migration
//! asks nothing of the tests that build an old record. Taking every later
//! migration away from a current record by hand did: each new one had to be
//! undone in five places, and only CI saw the place that was missed.

// Each test file takes what it needs of this.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

#[path = "../../src/migrations.rs"]
pub mod migrations;

/// Where the record of the default profile lives under a data directory.
pub fn path(data: &Path) -> PathBuf {
    data.join("profiles").join("line").join("rigger.db")
}

/// The last schema before the migration whose SQL says `words`, for a test of
/// what that migration makes of a record: found by what it does, so that it
/// is the same migration whichever number it was given.
pub fn before(words: &str) -> usize {
    let mut found = migrations::MIGRATIONS.iter().enumerate().filter(|(_, sql)| sql.contains(words));
    match (found.next(), found.next()) {
        (Some((at, _)), None) => at,
        (None, _) => panic!("no migration says {words:?}"),
        (Some(_), Some(_)) => panic!("more than one migration says {words:?}"),
    }
}

/// Replaces the record at `db` with an empty one at `schema`, as a rigger
/// that stopped there made it, and opens it. The next command migrates it
/// the rest of the way.
pub fn at(db: &Path, schema: usize) -> rusqlite::Connection {
    assert!(
        (1..=migrations::MIGRATIONS.len()).contains(&schema),
        "schema {schema} is not one of the {} the record has had",
        migrations::MIGRATIONS.len()
    );
    if db.exists() {
        std::fs::remove_file(db).unwrap();
    }
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    // Migration 59 words the decisions it finds; an empty record has none.
    conn.create_scalar_function("answer_to", 4, rusqlite::functions::FunctionFlags::SQLITE_UTF8, |given| given.get::<String>(0))
        .unwrap();
    for (i, sql) in migrations::MIGRATIONS.iter().take(schema).enumerate() {
        let target = i + 1;
        conn.execute_batch(&format!("BEGIN; {sql} PRAGMA user_version = {target}; COMMIT;"))
            .unwrap_or_else(|e| panic!("migration to schema {target}: {e}"));
    }
    conn
}
