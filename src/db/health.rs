//! Whether a record is whole: every page, link and search index of it read.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, ErrorCode};

use super::PATIENCE;

/// Past so many faults the reading stops: the next hundred say no more.
pub const ENOUGH: usize = 100;

/// Why there is no record to work on where one should be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoRecord {
    Missing(PathBuf),
    /// The file is there and there is nothing in it.
    Empty(PathBuf),
}

impl std::fmt::Display for NoRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NoRecord::Missing(path) => write!(f, "no database at {} - run `rigger init` first", path.display()),
            NoRecord::Empty(path) => write!(f, "{} is empty: there is no record in it - run `rigger init` to begin one", path.display()),
        }
    }
}

impl std::error::Error for NoRecord {}

/// Whether there is a record at `path`, whatever state it is in.
pub fn is_there(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let conn = Connection::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    conn.busy_timeout(PATIENCE)?;
    Ok(!matches!(conn.query_row("PRAGMA user_version", [], |row| row.get(0)), Ok(0)))
}

/// Whether what SQLite says is that the file is damaged, and not that the
/// question was wrong or somebody else is writing.
pub(super) fn is_damage(said: &rusqlite::Error) -> bool {
    matches!(said.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase))
}

/// Whether anything an error came of was a damaged file.
pub fn tells_of_damage(err: &anyhow::Error) -> bool {
    err.chain().filter_map(|cause| cause.downcast_ref()).any(is_damage)
}

/// Whether SQLite says that nothing can be written: the file, the folder it is
/// in or the disk does not take it.
fn is_no_writing(said: &rusqlite::Error) -> bool {
    matches!(
        said.sqlite_error_code(),
        Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen | ErrorCode::DiskFull)
    )
}

/// Whether anything an error came of was a file that cannot be written.
pub fn tells_of_no_writing(err: &anyhow::Error) -> bool {
    err.chain().filter_map(|cause| cause.downcast_ref()).any(is_no_writing)
}

/// Why nothing can be written into the record at `path`, when it can be read:
/// it is tried, and taken back. Nothing for a record that takes writing.
pub fn stops_writing(path: &Path) -> Option<String> {
    let conn = Connection::open(path).ok()?;
    conn.busy_timeout(PATIENCE).ok()?;
    let version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0)).ok()?;
    let tried = conn.execute_batch(&format!("BEGIN IMMEDIATE; PRAGMA user_version = {version}; ROLLBACK;"));
    tried.err().filter(is_no_writing).map(|said| said.to_string())
}

/// The tables of a record that are indexes of its texts, and not texts.
pub(super) fn indexes_of(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND sql LIKE 'CREATE VIRTUAL TABLE%USING fts5%' ORDER BY name")?;
    let names = stmt.query_map([], |row| row.get(0))?;
    names.collect()
}

/// What a file is found to be, once all of it is read.
#[derive(Debug, Default)]
pub struct Health {
    /// There is no record in it.
    pub empty: bool,
    /// What is wrong with it: a hundred things at the most.
    pub faults: Vec<String>,
    /// It can be read, and nothing can be written into it.
    pub read_only: bool,
}

/// Reads the whole of the record at `path`.
///
/// As it is, before anything is migrated: a record that is damaged has to be
/// told of, and not worked on.
pub fn health_of(path: &Path) -> Result<Health> {
    let conn = Connection::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    conn.busy_timeout(PATIENCE)?;
    let read_only = stops_writing(path).is_some();
    let mut faults = Vec::new();
    match conn.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0)) {
        Ok(0) => {
            return Ok(Health {
                empty: true,
                faults,
                read_only,
            });
        }
        Ok(_) => {}
        Err(said) if is_damage(&said) => faults.push(said.to_string()),
        Err(said) => return Err(said).with_context(|| format!("cannot read {}", path.display())),
    }
    for look in [pages, links, indexes] {
        if let Err(said) = look(&conn, &mut faults) {
            if !is_damage(&said) {
                return Err(said).with_context(|| format!("cannot read {}", path.display()));
            }
            // A look that broke off says less than what it found before.
            if faults.is_empty() {
                faults.push(said.to_string());
            }
        }
        if faults.len() >= ENOUGH {
            faults.truncate(ENOUGH);
            break;
        }
    }
    Ok(Health {
        empty: false,
        faults,
        read_only,
    })
}

/// Every page, and that each index of a table says what the table does.
fn pages(conn: &Connection, faults: &mut Vec<String>) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA integrity_check({ENOUGH})"))?;
    let mut said = stmt.query([])?;
    while let Some(row) = said.next()? {
        let said: String = row.get(0)?;
        // One answer may be many lines, under a heading of its own.
        faults.extend(said.lines().filter(|line| *line != "ok" && !line.starts_with("***")).map(str::to_string));
    }
    Ok(())
}

/// Every row that names another names one that is there.
fn links(conn: &Connection, faults: &mut Vec<String>) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let mut said = stmt.query([])?;
    while let Some(row) = said.next()?
        && faults.len() < ENOUGH
    {
        let (table, id, named): (String, Option<i64>, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        faults.push(format!("row {} of {table} names one of {named} that is not there", id.unwrap_or_default()));
    }
    Ok(())
}

/// Every word of the texts is in the search index, and no other. The check
/// above reads an index only for what it says of itself.
fn indexes(conn: &Connection, faults: &mut Vec<String>) -> rusqlite::Result<()> {
    // SQLite asks for this as a write, though it writes nothing.
    if conn.is_readonly("main")? {
        return Ok(());
    }
    for index in indexes_of(conn)? {
        match conn.execute(&format!("INSERT INTO {index} ({index}, rank) VALUES ('integrity-check', 1)"), []) {
            Ok(_) => {}
            Err(said) if is_damage(&said) => faults.push(format!("the search index {index} does not say what the texts do")),
            Err(said) => return Err(said),
        }
    }
    Ok(())
}
