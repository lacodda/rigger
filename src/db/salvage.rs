//! What a damaged record still says: every row that can be read out of it, put
//! over what a copy has.
//!
//! A damaged page takes the rows on it and no others, so of a record with
//! forty of ten thousand pages gone all but a hundred rows are there to read.
//! They are newer than the copy. A table that is whole is taken as it is, with
//! what was deleted from it; of one that is not, each row is asked for by its
//! number, and what cannot be read stays as the copy has it.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use rusqlite::config::DbConfig;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params_from_iter};
use serde::Serialize;

use super::backups::{Tally, name_in};
use super::health::{indexes_of, is_damage};

/// Which record it is, and what may open it: the copy's to say.
const ITS_OWN: [&str; 2] = ["identity", "open_to"];

/// How far past the last row the copy has of a table its rows are asked for,
/// when neither its end nor any index of it can be read: the end is where a
/// table is written.
const BEYOND: i64 = 50_000;

/// What was taken out of a damaged record.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Salvaged {
    /// What the copy had not, by what it is.
    pub written: Tally,
    /// The same of everything else a record keeps: documents, links, settings.
    pub others: u64,
    /// What the copy had, changed or deleted since.
    pub changed: u64,
    /// What is in no page that can be read, and the copy has not either: as far
    /// as the numbers of the rows tell.
    pub gone: u64,
    /// The tables whose end is not there to read, nor any index of it: how much
    /// was written there last, nobody can tell.
    pub cut_short: Vec<String>,
}

impl Salvaged {
    fn count(&mut self, table: &str) -> &mut u64 {
        match table {
            "projects" => &mut self.written.projects,
            "versions" => &mut self.written.versions,
            "tasks" => &mut self.written.tasks,
            "sessions" => &mut self.written.sessions,
            "events" => &mut self.written.events,
            _ => &mut self.others,
        }
    }
}

/// Puts over what `conn` holds whatever is newer in the damaged file.
pub(super) fn put_over(conn: &Connection, damaged: &Path) -> Result<Salvaged> {
    let from = Connection::open(damaged).with_context(|| format!("cannot open {}", damaged.display()))?;
    // Without this SQLite reads nothing of a file cut short, and half of a
    // record is worth having.
    from.set_db_config(DbConfig::SQLITE_DBCONFIG_WRITABLE_SCHEMA, true)?;
    if !the_same_record(conn, &from) {
        bail!("it is not the record the copy was taken of");
    }
    // What a trigger adds to a row being written was added when it was: the
    // rows it wrote are among those taken.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    let taken = take_all(conn, &from);
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, true)?;
    taken
}

/// By the name of the record; and where one of the two does not say it, by a
/// project both know under one number since one moment.
fn the_same_record(copy: &Connection, damaged: &Connection) -> bool {
    if let (Some(one), Some(other)) = (name_in(copy), name_in(damaged)) {
        return one == other;
    }
    let projects = |conn: &Connection| -> HashSet<(i64, String)> {
        let Ok(mut stmt) = conn.prepare("SELECT id, created_at FROM projects") else {
            return HashSet::new();
        };
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        rows.map(|rows| rows.flatten().collect()).unwrap_or_default()
    };
    !projects(copy).is_disjoint(&projects(damaged))
}

fn take_all(conn: &Connection, from: &Connection) -> Result<Salvaged> {
    let write = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let mut salvaged = Salvaged::default();
    let mut new = HashSet::new();
    for table in tables_of(conn)? {
        let Some(table) = Table::shared(conn, from, &table)? else { continue };
        take(conn, from, &table, &mut salvaged, &mut new)?;
    }
    settle(conn, &mut salvaged, &new)?;
    for index in indexes_of(conn)? {
        conn.execute(&format!("INSERT INTO {index} ({index}) VALUES ('rebuild')"), [])?;
    }
    write.commit()?;
    Ok(salvaged)
}

/// The tables that hold what was written, and not an index of it.
fn tables_of(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM pragma_table_list WHERE schema = 'main' AND type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?;
    let names = stmt.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(names.into_iter().filter(|name| !ITS_OWN.contains(&name.as_str())).collect())
}

struct Column {
    name: String,
    holds: String,
    /// Its place in the key, from one; 0 for one that is not in it.
    key: i64,
}

/// A table as both records have it: the columns only one of them knows are left
/// to what the schema says of them.
struct Table {
    name: String,
    columns: Vec<Column>,
    /// Its rows are known by the number SQLite keeps them under.
    numbered: bool,
}

type Row = Vec<Value>;

impl Table {
    fn shared(conn: &Connection, from: &Connection, name: &str) -> Result<Option<Table>> {
        let theirs: Vec<String> = columns_of(from, name)?.into_iter().map(|column| column.name).collect();
        let columns: Vec<Column> = columns_of(conn, name)?.into_iter().filter(|column| theirs.contains(&column.name)).collect();
        if columns.is_empty() {
            return Ok(None);
        }
        let mut key = columns.iter().filter(|column| column.key > 0);
        let numbered = key.next().is_some_and(|column| column.holds == "INTEGER") && key.next().is_none();
        Ok(Some(Table {
            name: name.to_string(),
            columns,
            numbered,
        }))
    }

    fn names(&self) -> String {
        self.columns.iter().map(|column| format!("\"{}\"", column.name)).collect::<Vec<_>>().join(", ")
    }

    /// What tells one row from another, in words of its own.
    fn key(&self, row: &Row) -> String {
        let key: Vec<&Value> = self
            .columns
            .iter()
            .zip(row)
            .filter(|(column, _)| column.key > 0)
            .map(|(_, value)| value)
            .collect();
        format!("{key:?}")
    }

    fn number(&self, row: &Row) -> Option<i64> {
        let at = self.columns.iter().position(|column| column.key > 0).filter(|_| self.numbered)?;
        match row[at] {
            Value::Integer(number) => Some(number),
            _ => None,
        }
    }

    fn row(&self, row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
        (0..self.columns.len()).map(|at| row.get(at)).collect()
    }

    /// Whether a row read out of a damaged file is one that was written: what a
    /// page of something else says is seldom of the kinds its columns are.
    fn believed(&self, row: &Row) -> bool {
        let kinds = self.columns.iter().zip(row).all(|(column, value)| match (column.holds.as_str(), value) {
            (_, Value::Null) => true,
            ("INTEGER", value) => matches!(value, Value::Integer(_)),
            ("TEXT", value) => matches!(value, Value::Text(text) if !text.contains('\0')),
            ("BLOB", value) => matches!(value, Value::Blob(_)),
            _ => true,
        });
        let at = |name: &str| self.columns.iter().position(|column| column.name == name).map(|at| &row[at]);
        // Bytes say nothing of whether they are the ones; what was noted of them does.
        let same = match (at("bytes"), at("digest")) {
            (Some(Value::Blob(bytes)), Some(Value::Text(digest))) => crate::export::digest_bytes(bytes) == *digest,
            _ => true,
        };
        kinds && same
    }
}

fn columns_of(conn: &Connection, table: &str) -> Result<Vec<Column>> {
    let mut stmt = conn.prepare("SELECT name, upper(type), pk FROM pragma_table_info(?1)")?;
    let columns = stmt.query_map([table], |row| {
        Ok(Column {
            name: row.get(0)?,
            holds: row.get(1)?,
            key: row.get(2)?,
        })
    })?;
    Ok(columns.collect::<rusqlite::Result<_>>()?)
}

/// What was read of a table of the damaged file.
struct Read {
    rows: Vec<Row>,
    /// Every row there was is among them.
    whole: bool,
    /// The numbers that could not be read, up to the last that is known.
    unread: Vec<i64>,
    /// Nothing says which number was the last.
    cut_short: bool,
}

/// Takes one table over, and notes which numbered rows are new.
fn take(conn: &Connection, from: &Connection, table: &Table, salvaged: &mut Salvaged, new: &mut HashSet<(String, i64)>) -> Result<()> {
    let mut stmt = conn.prepare(&format!("SELECT {} FROM {}", table.names(), table.name))?;
    let before = stmt.query_map([], |row| table.row(row))?.collect::<rusqlite::Result<Vec<Row>>>()?;
    let mut before: HashMap<String, Row> = before.into_iter().map(|row| (table.key(&row), row)).collect();
    let last = before.values().filter_map(|row| table.number(row)).max().unwrap_or(0);
    let read = match all_of(from, table)? {
        Some(rows) => Read {
            rows,
            whole: true,
            unread: Vec::new(),
            cut_short: false,
        },
        None => one_by_one(from, table, last)?,
    };

    let mut fresh = Vec::new();
    for row in read.rows {
        match before.remove(&table.key(&row)) {
            Some(old) if old == row => {}
            Some(_) => fresh.push((row, false)),
            None => fresh.push((row, true)),
        }
    }
    let known: HashSet<i64> = before.values().filter_map(|row| table.number(row)).collect();
    salvaged.gone += read.unread.iter().filter(|number| !known.contains(number)).count() as u64;
    if read.cut_short {
        salvaged.cut_short.push(table.name.clone());
    }
    if read.whole {
        // What the copy has and a whole table has not was deleted since.
        let keys: Vec<&Column> = table.columns.iter().filter(|column| column.key > 0).collect();
        let is_it = keys.iter().map(|column| format!("\"{}\" IS ?", column.name)).collect::<Vec<_>>().join(" AND ");
        for row in before.values() {
            let key = table.columns.iter().zip(row).filter(|(column, _)| column.key > 0).map(|(_, value)| value);
            conn.execute(&format!("DELETE FROM {} WHERE {is_it}", table.name), params_from_iter(key))?;
            salvaged.changed += 1;
        }
    }
    let places = vec!["?"; table.columns.len()].join(", ");
    let mut write = conn.prepare(&format!("INSERT OR REPLACE INTO {} ({}) VALUES ({places})", table.name, table.names()))?;
    for (row, is_new) in fresh {
        match write.execute(params_from_iter(&row)) {
            Ok(_) => {}
            // What the schema would not have taken was never written.
            Err(said) if said.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) => continue,
            Err(said) => return Err(said.into()),
        }
        if !is_new {
            salvaged.changed += 1;
            continue;
        }
        *salvaged.count(&table.name) += 1;
        if let Some(number) = table.number(&row) {
            new.insert((table.name.clone(), number));
        }
    }
    Ok(())
}

/// Every row of a table that is whole; nothing for one that is not.
fn all_of(from: &Connection, table: &Table) -> Result<Option<Vec<Row>>> {
    let read = || -> rusqlite::Result<Option<Vec<Row>>> {
        let said: String = from.query_row(&format!("PRAGMA integrity_check({})", table.name), [], |row| row.get(0))?;
        if said != "ok" {
            return Ok(None);
        }
        let mut stmt = from.prepare(&format!("SELECT {} FROM {} NOT INDEXED", table.names(), table.name))?;
        let rows = stmt.query_map([], |row| table.row(row))?.collect::<rusqlite::Result<Vec<Row>>>()?;
        Ok(Some(rows).filter(|rows| rows.iter().all(|row| table.believed(row))))
    };
    match read() {
        Ok(rows) => Ok(rows),
        Err(said) if unreadable(&said) => Ok(None),
        Err(said) => Err(said.into()),
    }
}

/// The rows of a damaged table, each asked for by its number: the way to one
/// goes past what is damaged beside it.
fn one_by_one(from: &Connection, table: &Table, last_of_copy: i64) -> Result<Read> {
    let nothing = Read {
        rows: Vec::new(),
        whole: false,
        unread: Vec::new(),
        cut_short: true,
    };
    let there = numbers_of(from, &table.name)?;
    let end = match &there {
        Some(numbers) => Some(numbers.iter().copied().max().unwrap_or(0)),
        None => from
            .query_row(&format!("SELECT max(rowid) FROM {} NOT INDEXED", table.name), [], |row| {
                row.get::<_, Option<i64>>(0)
            })
            .ok()
            .map(Option::unwrap_or_default),
    };
    let until = end.unwrap_or(last_of_copy + BEYOND);
    let mut stmt = match from.prepare(&format!("SELECT {} FROM {} NOT INDEXED WHERE rowid = ?1", table.names(), table.name)) {
        Ok(stmt) => stmt,
        Err(said) if unreadable(&said) => return Ok(nothing),
        Err(said) => return Err(said.into()),
    };
    let mut read = Read {
        cut_short: end.is_none(),
        ..nothing
    };
    let mut last = last_of_copy;
    for number in 1..=until {
        match stmt.query_row([number], |row| table.row(row)).optional() {
            Ok(None) => {}
            Ok(Some(row)) if table.believed(&row) => {
                last = number;
                read.rows.push(row);
            }
            Ok(Some(_)) => read.unread.push(number),
            Err(said) if unreadable(&said) => read.unread.push(number),
            Err(said) => return Err(said.into()),
        }
    }
    read.unread.retain(|number| match &there {
        _ if !table.numbered => false,
        Some(numbers) => numbers.contains(number),
        None => *number <= last,
    });
    Ok(read)
}

/// Under which numbers a table had its rows, by an index of it that reads
/// whole: the index is in pages of its own.
fn numbers_of(from: &Connection, table: &str) -> Result<Option<HashSet<i64>>> {
    let read = || -> rusqlite::Result<Option<HashSet<i64>>> {
        let mut stmt = from.prepare("SELECT name FROM pragma_index_list(?1) WHERE partial = 0")?;
        let indexes: Vec<String> = stmt.query_map([table], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        for index in indexes {
            let numbers = || -> rusqlite::Result<HashSet<i64>> {
                let mut stmt = from.prepare(&format!("SELECT rowid FROM {table} INDEXED BY \"{index}\""))?;
                stmt.query_map([], |row| row.get(0))?.collect()
            };
            match numbers() {
                Ok(numbers) => return Ok(Some(numbers)),
                Err(said) if unreadable(&said) => {}
                Err(said) => return Err(said),
            }
        }
        Ok(None)
    };
    match read() {
        Ok(numbers) => Ok(numbers),
        Err(said) if unreadable(&said) => Ok(None),
        Err(said) => Err(said.into()),
    }
}

/// Whether a row cannot be read for what became of it: SQLite says the page is
/// damaged, or it reads and what it says is no text.
fn unreadable(said: &rusqlite::Error) -> bool {
    is_damage(said) || matches!(said, rusqlite::Error::FromSqlConversionFailure(..) | rusqlite::Error::Utf8Error(..))
}

/// Leaves no row naming one that is not there: what the schema does when a row
/// is deleted is done for one that was lost.
fn settle(conn: &Connection, salvaged: &mut Salvaged, new: &HashSet<(String, i64)>) -> Result<()> {
    loop {
        let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
        let named = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(3)?)))?;
        let broken: Vec<(String, i64, i64)> = named.collect::<rusqlite::Result<_>>()?;
        if broken.is_empty() {
            return Ok(());
        }
        for (table, number, link) in broken {
            let mut stmt = conn.prepare("SELECT \"from\", on_delete FROM pragma_foreign_key_list(?1) WHERE id = ?2 ORDER BY seq")?;
            let (column, then): (String, String) = stmt.query_row((&table, link), |row| Ok((row.get(0)?, row.get(1)?)))?;
            if then == "SET NULL" {
                conn.execute(&format!("UPDATE {table} SET \"{column}\" = NULL WHERE rowid = ?1"), [number])?;
                continue;
            }
            let deleted = conn.execute(&format!("DELETE FROM {table} WHERE rowid = ?1"), [number])?;
            if deleted > 0 && new.contains(&(table.clone(), number)) {
                *salvaged.count(&table) -= 1;
                salvaged.gone += 1;
            }
        }
    }
}
