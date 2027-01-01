//! The record: one SQLite file, migrated forward by version.
//!
//! Every fact rigger shows is a query over these tables. The schema version
//! lives in SQLite's `user_version` pragma; migrations are applied in order
//! and never edited once released - a change is a new migration.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::migrations::{LOCKING, MIGRATIONS};

mod asks;
mod backups;
mod blockers;
mod cards;
mod checks;
mod commits;
mod copied;
mod corrections;
mod diary;
mod documents;
mod events;
mod health;
mod later;
mod leftovers;
mod links;
#[cfg(test)]
mod lived;
mod milestone;
mod mockups;
mod numbers;
mod plan;
mod projects;
mod prose;
mod releases;
mod salvage;
mod search;
mod sessions;
mod stretch;
mod tasks;
mod theme;
mod time;
mod turns;
mod versions;
mod why;

pub use asks::{Ask, AskKind, Asking};
pub use backups::{Tally, carry, copies_in, glance_into, identity_of, lay_aside, look_into, newest_first, stamp_of, tally_of, thin_out};
pub use blockers::{Blocking, HeldTag};
pub use cards::{Attachment, CardRead};
pub use corrections::Correction;
pub use documents::{DOC_KINDS, DocLine, Document, NewText, RULES_KIND, SINGULAR_DOC_KINDS, Text, Writer, foremost, more_documents, slugify};
pub use events::{Asked, AskedOf, DigestFacts, EventText, EventWritten, NextStep, RecentEvent, Resolved, Waiting};
pub use health::{ENOUGH, Health, NoRecord, health_of, is_there, stops_writing, tells_of_damage, tells_of_no_writing};
pub use later::{Later, LaterCount, LaterKind};
pub use leftovers::Leftovers;
pub use links::NewLink;
pub use milestone::{Condition, Milestone, is_milestone};
pub use mockups::{Mockup, names as theme_names};
pub use numbers::Renumbered;
pub use plan::{CurrentStage, PlanNow};
pub use projects::{DESK, Kind, Mark, Project};
pub use prose::{ProseFrom, written_heading};
pub use releases::{Delivered, EarlyBuild, VersionFacts, is_early, leads_to, named_order};
pub use salvage::Salvaged;
pub use search::{ComposedTexts, Found, FoundDoc, Narrow};
pub use sessions::{HANDED_CONVERSATION, On, Session, ToNeighbour, conversation, hold_conversation};
pub use stretch::{Stretch, WorkedOn};
pub use tasks::{Claims, LineRule, TASK_STATUSES, Task, is_open_status};
pub use theme::{Theme, by_theme};
pub use time::{asleep_until, day_before, day_of, is_past, now, parse_day, parse_since, today, woke_on};
pub use turns::{Breaking, Queued};
pub use versions::{SetAside, Upserted, VersionCard, VersionLine, version_order};
pub use why::TaskFacts;

/// Columns that migration 7 gained after a database had already recorded it
/// as applied.
///
/// An applied migration is frozen: editing one is invisible to every
/// database that has passed it, and the record then runs against a schema
/// it believes it has. This one was edited during the stage that built the
/// export, and the owner's database came out of it without `after_prose` -
/// every query naming that column failed on a live run, though a database
/// created from scratch was fine.
///
/// Applied on open rather than as a migration of its own, because the
/// databases that need it and the ones that do not are both at the same
/// schema version, and only the table can say which is which.
const REPAIRS: [(&str, &str, &str); 1] = [("versions", "after_prose", "ALTER TABLE versions ADD COLUMN after_prose INTEGER")];

pub const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32;

/// Refuses a record that a newer rigger has changed past what this one can
/// work on. One it has only added to is worked on as it is: what was added is
/// left alone, and the newer rigger reads what is written here as it reads what
/// was there before the addition.
fn understood(conn: &Connection, schema: u32, path: &Path) -> Result<()> {
    if schema <= SCHEMA_VERSION {
        return Ok(());
    }
    // A record from before the first of `LOCKING` has no such table, and no
    // schema newer than this one.
    let open_to: u32 = conn.query_row("SELECT schema FROM open_to", [], |row| row.get(0)).unwrap_or(schema);
    if open_to <= SCHEMA_VERSION {
        return Ok(());
    }
    bail!(
        "{} is at schema version {schema}, newer than this rigger understands ({SCHEMA_VERSION}); update rigger",
        path.display()
    )
}

/// How long a command waits while others write. A sync of the whole line or a
/// copy of the record holds it for a second or two, and there may be several in
/// a row: an answer half a minute late is better than a word that was lost.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);

pub struct Db {
    conn: Connection,
    path: PathBuf,
}

/// What writing a record did. An import reports the three apart, so that
/// running it twice on an unchanged hub visibly does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Updated,
    Unchanged,
}

/// Text as the record keeps it: with LF line endings, whatever it came in
/// with.
///
/// A file written on Windows, an editor's scratch file, a body piped in
/// from a shell - each may carry CRLF, and the record kept it. The export
/// then converted the endings of the file it was writing and turned every
/// kept `\r\n` into `\r\r\n`. The ending is the file's, not the text's.
pub fn lf(text: &str) -> std::borrow::Cow<'_, str> {
    match text.contains('\r') {
        true => std::borrow::Cow::Owned(text.replace("\r\n", "\n")),
        false => std::borrow::Cow::Borrowed(text),
    }
}

impl Db {
    /// Writes several things as one: all of them are kept or none is, and a
    /// thousand of them cost one write to the disk and not a thousand.
    ///
    /// A write that is checked by looking at what it made can take itself back
    /// so. Nothing slow belongs in it, for nobody else writes meanwhile.
    pub(crate) fn at_once<T>(&self, write: impl FnOnce() -> Result<T>) -> Result<T> {
        let tx = self.writing()?;
        let written = write()?;
        tx.commit()?;
        Ok(written)
    }

    /// Begins a write, and waits for its turn if somebody else is writing.
    ///
    /// The turn is asked for at the start and not at the first write. A
    /// transaction that has read already cannot wait for one: whoever writes
    /// waits for the readers, so SQLite refuses the second on the spot, and of
    /// 120 notes taken at the same moment one was lost to it.
    fn writing(&self) -> Result<Transaction<'_>> {
        Ok(Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?)
    }

    /// Creates the database (and its directory) if needed and migrates it
    /// to the current schema. Used by `rigger init`.
    pub fn create(path: &Path) -> Result<Db> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        let db = Db::connect(path)?;
        db.migrate()?;
        Ok(db)
    }

    /// The record of the profile in use: where every command begins.
    pub fn current() -> Result<Db> {
        let db = Db::open(&crate::paths::db_path()?)?;
        // A record nothing can be written into is read all the same.
        let _ = db.settle();
        Ok(db)
    }

    /// Opens an existing database; a missing file is the "run `rigger init`
    /// first" case, reported as such rather than as a fresh empty database.
    pub fn open(path: &Path) -> Result<Db> {
        if !path.exists() {
            return Err(NoRecord::Missing(path.to_path_buf()).into());
        }
        let db = Db::connect(path)?;
        if db.is_empty()? {
            return Err(NoRecord::Empty(path.to_path_buf()).into());
        }
        if db.conn.is_readonly("main")? && db.schema_version()? < SCHEMA_VERSION {
            // An older record that cannot be written is read as this rigger
            // would have it, and what is written into it is refused.
            let read = db.in_memory()?;
            read.bring_up(read.schema_version()?, SCHEMA_VERSION)?;
            read.conn.pragma_update(None, "query_only", "ON")?;
            return Ok(read);
        }
        db.migrate()?;
        Ok(db)
    }

    /// The schema a record is at and whether this program may work on it, read
    /// without opening it to work on: nothing is migrated and no file is made.
    /// None when there is no record.
    pub fn schema_at(path: &Path) -> Result<Option<(u32, bool)>> {
        if !path.exists() {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).with_context(|| format!("cannot open {}", path.display()))?;
        let schema = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        Ok(Some((schema, understood(&conn, schema, path).is_ok())))
    }

    /// The whole of it in memory: what is written there is forgotten with it.
    fn in_memory(&self) -> Result<Db> {
        let mut conn = Connection::open_in_memory()?;
        rusqlite::backup::Backup::new(&self.conn, &mut conn)?.run_to_completion(i32::MAX, PATIENCE, None)?;
        Db::over(conn, &self.path)
    }

    /// Answers a question that notes what it learns on the way: what git says
    /// now, what GitHub does. Where the record cannot be written - a file that
    /// is only to be read, a disk with no room - the answer is worth no less,
    /// and the notes are made in a copy in memory that goes with the question.
    pub fn read_through<T>(&self, answer: impl Fn(&Db) -> Result<T>) -> Result<T> {
        if !self.conn.is_readonly("main")? {
            match answer(self) {
                Err(why) if tells_of_no_writing(&why) => {}
                answered => return answered,
            }
        }
        eprintln!("note: the record cannot be written, so what git says now is shown and not kept");
        answer(&self.in_memory()?)
    }

    /// Whether the file is there and no record is in it: what is left of one
    /// when a disk was full, or a sync wrote the name and not yet the contents.
    fn is_empty(&self) -> Result<bool> {
        if self.schema_version()? > 0 {
            return Ok(false);
        }
        // One being founded this moment is empty until it is whole.
        if !self.conn.is_readonly("main")? {
            self.writing()?;
        }
        Ok(self.schema_version()? == 0)
    }

    fn connect(path: &Path) -> Result<Db> {
        let conn = Connection::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        Db::over(conn, path)
    }

    /// Makes a connection one the code here works through.
    fn over(conn: Connection, path: &Path) -> Result<Db> {
        conn.busy_timeout(PATIENCE)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // `day(moment)`, so that a query and the code beside it have one idea
        // of which day a moment fell on.
        conn.create_scalar_function("day", 1, FunctionFlags::SQLITE_UTF8, |given| {
            Ok(given.get::<Option<String>>(0)?.as_deref().map(day_of))
        })?;
        // `answer_to(answer, kind, id, body)`: the decision an answer is.
        conn.create_scalar_function("answer_to", 4, FunctionFlags::SQLITE_UTF8, |given| {
            let text = |n| given.get::<String>(n);
            Ok(crate::context::answer_to(&text(0)?, &text(1)?, given.get(2)?, &text(3)?))
        })?;
        Ok(Db {
            conn,
            path: path.to_path_buf(),
        })
    }

    fn migrate(&self) -> Result<()> {
        let current = self.schema_version()?;
        if current > SCHEMA_VERSION {
            return understood(&self.conn, current, &self.path);
        }
        // A migration rewrites the record, and the record is the truth here:
        // copy it aside first, so a migration that goes wrong costs nothing.
        // Copying a fresh empty database would only be noise.
        if current > 0 && current < SCHEMA_VERSION {
            let backup = self.backup()?;
            eprintln!(
                "Migrating schema {current} -> {SCHEMA_VERSION}; the previous database is saved as {}",
                backup.display()
            );
        }
        self.bring_up(current, SCHEMA_VERSION)
    }

    /// Runs every migration a record at schema `current` has not had, up to
    /// `target`. Copying it first is the caller's: a record read out of a copy
    /// needs none.
    fn bring_up(&self, current: u32, target: u32) -> Result<()> {
        if current == 0 {
            // A record that does not exist yet comes to be whole or not at all,
            // and in one write to the disk rather than one a migration.
            self.apply(MIGRATIONS, 0)?;
        } else {
            // One that holds something goes a version at a time: whatever stops
            // it, it stands at a version some rigger wrote.
            for next in current as usize + 1..=target as usize {
                self.apply(&MIGRATIONS[..next], next as u32 - 1)?;
            }
        }
        // Only a record at the last schema is asked for what the last has.
        if target == SCHEMA_VERSION {
            self.repair()?;
        }
        Ok(())
    }

    /// Brings a record at the version `from` to the last of `migrations`, in one
    /// transaction. Does nothing to a record another process has moved on in
    /// the meantime: two commands may well open it at once after an update.
    fn apply(&self, migrations: &[&str], from: u32) -> Result<()> {
        let write = self.writing()?;
        if self.schema_version()? != from {
            return Ok(());
        }
        for (i, sql) in migrations.iter().enumerate().skip(from as usize) {
            self.conn
                .execute_batch(sql)
                .with_context(|| format!("migration to schema version {} failed", i + 1))?;
        }
        let schema = migrations.len() as u32;
        if let Some(oldest) = LOCKING.iter().rev().find(|locking| **locking <= schema) {
            self.conn.execute("UPDATE open_to SET schema = ?1", params![oldest])?;
        }
        self.conn.pragma_update(None, "user_version", schema)?;
        write.commit()?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn schema_version(&self) -> Result<u32> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    /// Refuses a record that a newer rigger has changed past what this one can
    /// work on since it was opened: a server has it open for days.
    pub fn still_understood(&self) -> Result<()> {
        understood(&self.conn, self.schema_version()?, &self.path)
    }

    /// Puts back a column an edited migration left out.
    ///
    /// See `REPAIRS`: a database that passed migration 7 before it was
    /// edited is at the same schema version as one that passed it after,
    /// and only the table itself can tell them apart.
    fn repair(&self) -> Result<()> {
        for (table, column, sql) in REPAIRS {
            let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
            let mut has = false;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                if row.get::<_, String>(1)? == column {
                    has = true;
                    break;
                }
            }
            if !has {
                self.conn.execute_batch(sql)?;
            }
        }
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(value) => {
                self.conn.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                    params![key, value],
                )?;
            }
            None => {
                self.conn.execute("DELETE FROM settings WHERE key = ?1", [key])?;
            }
        }
        Ok(())
    }

    /// Runs `f` against the record and takes back everything it wrote:
    /// what a `--check` is made of. The same code path as the real run,
    /// so a check cannot say one thing and the run do another - which is
    /// how `import --check` came to write the whole import it was asked
    /// only to describe.
    pub fn rehearse<T>(&self, f: impl FnOnce(&Db) -> Result<T>) -> Result<T> {
        let write = self.writing()?;
        let out = f(self);
        write.rollback()?;
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{Db, Kind};

    /// A migration that fails takes the ones before it with it, so a record
    /// that could not be made is not there - rather than there by half, which
    /// the next command would open and take for whole.
    #[test]
    fn a_record_is_founded_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::connect(&dir.path().join("rigger.db")).unwrap();
        let broken = [
            "CREATE TABLE first (id INTEGER);",
            "CREATE TABLE second (id INTEGER); INSERT INTO nowhere VALUES (1);",
        ];
        let failed = format!("{:#}", db.apply(&broken, 0).unwrap_err());
        assert!(failed.contains("migration to schema version 2 failed"), "{failed}");
        let tables: i64 = db.conn.query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0)).unwrap();
        assert_eq!((tables, db.schema_version().unwrap()), (0, 0));

        // And the connection is fit to go on with.
        db.apply(&["CREATE TABLE first (id INTEGER);"], 0).unwrap();
        assert_eq!(db.schema_version().unwrap(), 1);
        // One that another process has moved on is left as it stands.
        db.apply(&["CREATE TABLE first (id INTEGER);"], 0).unwrap();
        assert_eq!(db.schema_version().unwrap(), 1);
    }

    /// Two sessions write at the same moment every day. The one that comes
    /// second waits, however much it has to read before it writes.
    #[test]
    fn a_write_waits_for_the_one_before_it() {
        let (dir, db, project) = scratch();
        let path = dir.path().join("rigger.db");
        let first = db.writing().unwrap();
        db.set_setting("first", Some("written")).unwrap();
        let second = std::thread::spawn(move || {
            let db = Db::open(&path).unwrap();
            db.retire(project, "Done with it")
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        first.commit().unwrap();
        assert_eq!(second.join().unwrap().unwrap(), super::Change::Updated);
    }

    /// A disk that fills up in the middle of a question does not cost the
    /// answer, only the notes that were made on the way to it.
    #[test]
    fn a_question_is_answered_with_no_room_to_note_what_it_learnt() {
        let (_dir, db, _) = scratch();
        let pages: i64 = db.conn.query_row("PRAGMA page_count", [], |row| row.get(0)).unwrap();
        db.conn.pragma_update_and_check(None, "max_page_count", pages, |_| Ok(())).unwrap();
        let noted = "a long note ".repeat(4096);
        let answer = |db: &Db| {
            db.set_setting("noted", Some(&noted))?;
            Ok(db.setting("noted")?.map(|noted| noted.len()))
        };
        let full = answer(&db).unwrap_err();
        assert!(super::tells_of_no_writing(&full), "{full:#}");
        assert_eq!(db.read_through(answer).unwrap(), Some(noted.len()));
        assert_eq!(db.setting("noted").unwrap(), None);
    }

    pub(super) fn scratch() -> (tempfile::TempDir, Db, i64) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::create(&dir.path().join("rigger.db")).unwrap();
        let project = db.add_project("alpha", &dir.path().join("alpha").to_string_lossy(), None, Kind::Repo).unwrap();
        (dir, db, project.id)
    }
}
