//! What the window on the record is given of rigger, by name, in one place
//! (docs/adr/0014-the-command-line-and-the-window-are-one-library.md).
//!
//! The window is a program of its own, `desktop/`, and works on the record
//! through the code the commands do. Nothing else of the library is public, so
//! the compiler goes on saying which code nobody calls.
//!
//! The one thing it does otherwise than a command is opening the record. A
//! command brings an older record up to its own schema and goes on: whoever
//! typed it sees that said. The window does it when it is asked to, because
//! the command line behind every session refuses the record from then on
//! until it is updated too.

mod calendar;
mod command_line;
mod documents;
mod plan;

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::checks;
pub use crate::commands::inbox::Inbox;
use crate::commands::{inbox, note};
use crate::db::{self, Db, SCHEMA_VERSION};
pub use crate::history::{Edit, Whole};
use crate::paths;
use crate::today;
pub use crate::today::{Row, Turn};
use crate::why::of_task;
pub use crate::why::{Journal, OfTask};
pub use calendar::{Lane, Went, calendar, went_out};
pub use command_line::{CommandLine, bring_command_line, command_line};
pub use documents::{Kept, Reading, Shelf, document, documents, edit, edits, journal, write_document};
pub use plan::{Plan, Stood, meet, move_later, move_theme, move_version, name_version, plan};

/// How many turns ahead the window names.
const TURNS: usize = 5;

/// How long an answer of GitHub's is good for, in minutes: a branch being
/// checked is watched, the rest is looked at now and then.
const LOOKED_AT: (i64, i64) = (1, 5);

/// How the record of this machine stands against this program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Standing {
    /// It can be worked on.
    Ready,
    /// There is none: nothing was recorded on this machine yet.
    Missing,
    /// An older rigger wrote it, and this one has to bring it up first.
    Older { record: u32, program: u32 },
    /// A newer rigger changed what was in it, and this one cannot read it.
    Newer { record: u32, program: u32 },
}

/// The record of the profile in use: where it is, and how it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RecordAt {
    pub path: String,
    #[serde(flatten)]
    pub standing: Standing,
}

/// Where the record is and whether it can be worked on. Changes nothing.
pub fn record() -> Result<RecordAt> {
    let path = paths::db_path()?;
    Ok(RecordAt {
        standing: standing_of(&path)?,
        path: path.display().to_string(),
    })
}

fn standing_of(path: &Path) -> Result<Standing> {
    let program = SCHEMA_VERSION;
    Ok(match Db::schema_at(path)? {
        // A file with nothing in it is a record somebody was stopped making.
        None | Some((0, _)) => Standing::Missing,
        Some((record, false)) => Standing::Newer { record, program },
        Some((record, true)) if record < program => Standing::Older { record, program },
        // One that a newer rigger has only added to is as good as its own.
        Some((_, true)) => Standing::Ready,
    })
}

/// Makes the record, or brings an older one up to this program: a copy of it
/// is put beside it first, as before any migration. One that is ready stays as
/// it is, and one of a newer rigger is refused.
pub fn prepare() -> Result<RecordAt> {
    Db::create(&paths::db_path()?)?;
    record()
}

/// Whether this program works on a record named by `RIGGER_DATA_DIR` rather
/// than on the owner's own.
pub fn on_a_scratch_record() -> bool {
    paths::scratch()
}

/// The record, opened for one question or one change of the window's.
fn open() -> Result<Db> {
    let path = paths::db_path()?;
    match standing_of(&path)? {
        Standing::Ready => Db::open(&path),
        standing => bail!("the record at {} cannot be worked on: {standing:?}", path.display()),
    }
}

fn named(db: &Db, project: &str) -> Result<db::Project> {
    db.project_by_name(project)?.with_context(|| format!("no project named '{project}'"))
}

/// What tells one state of the record from another without reading it: SQLite
/// counts every change of a file in its header, whoever made it. The window
/// looks at it to learn that a session or a command wrote something.
pub fn stamp() -> Option<u32> {
    stamp_of(&paths::db_path().ok()?)
}

fn stamp_of(path: &Path) -> Option<u32> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let mut count = [0; 4];
    file.seek(SeekFrom::Start(24)).ok()?;
    file.read_exact(&mut count).ok()?;
    Some(u32::from_be_bytes(count))
}

/// A project as a list draws it: its name and its mark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Face {
    pub name: String,
    /// Two letters.
    pub code: Option<String>,
    /// As `#RRGGBB`.
    pub accent: Option<String>,
    /// The second colour, of a mark drawn as a pair.
    pub accent2: Option<String>,
    /// The place the record keeps for the whole line: its rules, its research.
    pub line: bool,
}

/// Every project of the record, in the order the line stands in: a project is
/// at the same place of every list.
pub fn faces() -> Result<Vec<Face>> {
    let face = |p: db::Project| Face {
        line: p.kind == db::Kind::Service,
        name: p.name,
        code: p.mark_code,
        accent: p.accent,
        accent2: p.accent2,
    };
    let mut projects = open()?.projects()?;
    projects.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.name.cmp(&b.name)));
    Ok(projects.into_iter().map(face).collect())
}

/// What waits for the owner, across the line.
pub fn inbox() -> Result<Inbox> {
    inbox::gather(&open()?, None)
}

/// Where every project of the line stands. Reads the record alone.
pub fn line() -> Result<Vec<Row>> {
    today::rows(&open()?)
}

/// The turns ahead and why. Reads git across the line, which takes seconds.
pub fn next() -> Result<Vec<Turn>> {
    today::next(&open()?, TURNS)
}

/// Where a line of a plan came from, and what was said on the way.
pub fn why(task: i64) -> Result<OfTask> {
    let db = open()?;
    db.task_facts(task)?.with_context(|| format!("there is no [{task}] in the plan"))?;
    of_task(&db, &db.project_of_task(task)?, task)
}

/// Asks GitHub how the branches stand, where the last answer has grown
/// old, and keeps it in the record. Without `gh` or a network nothing changes.
pub fn look() -> Result<()> {
    let db = open()?;
    let projects = db.projects()?;
    let mut running = Vec::new();
    let mut resting = Vec::new();
    for project in projects {
        let checks = db.checks(project.id)?;
        match checks.iter().any(|checks| checks.standing == checks::Standing::Running) {
            true => running.push(project),
            false => resting.push(project),
        }
    }
    let (soon, later) = LOOKED_AT;
    checks::look(&db, &running, jiff::SignedDuration::from_mins(soon))?;
    checks::look(&db, &resting, jiff::SignedDuration::from_mins(later))
}

/// What the owner says to something that waits for them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "is", rename_all = "kebab-case")]
pub enum Answer {
    /// An answer to a question. An option comes in its own words and not by its
    /// number: the question may have been asked anew since it was drawn.
    Words { words: String },
    /// A yes to the mockup a question asks about, with what goes with it.
    Approve { words: Option<String> },
    /// What held a tag is out of the way.
    Cleared,
}

/// Records what the owner said to the question or the blocker of this id.
pub fn answer(id: i64, answer: &Answer) -> Result<()> {
    answer_in(&open()?, id, answer)
}

fn answer_in(db: &Db, id: i64, answer: &Answer) -> Result<()> {
    let (words, approve) = match answer {
        Answer::Words { words } if words.trim().is_empty() => bail!("an answer says something"),
        Answer::Words { words } => (Some(words.as_str()), false),
        Answer::Approve { words } => (words.as_deref(), true),
        Answer::Cleared if db.blocked_on_owner()?.iter().any(|held| held.id == id) => (None, false),
        Answer::Cleared => bail!("[{id}] holds no tag any more"),
    };
    note::settle(db, id, words, None, approve, false)?;
    Ok(())
}

/// Puts a question out of sight until a day, written as `rigger resolve
/// --later` takes it; `today` has it back. Returns the day.
pub fn put_off(id: i64, day: &str) -> Result<String> {
    let day = db::parse_day(day, &db::today())?;
    open()?.put_off(id, &day)?;
    Ok(day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_is_told_by_its_schema_and_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rigger.db");
        assert_eq!(standing_of(&path).unwrap(), Standing::Missing);
        assert!(!path.exists(), "looking at a record that is not there made one");

        drop(Db::create(&path).unwrap());
        assert_eq!(standing_of(&path).unwrap(), Standing::Ready);

        let program = SCHEMA_VERSION;
        for (record, open_to, standing) in [
            (program - 1, program, Standing::Older { record: program - 1, program }),
            (program + 1, program + 1, Standing::Newer { record: program + 1, program }),
            (program + 1, program, Standing::Ready),
            (0, program, Standing::Missing),
        ] {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", record).unwrap();
            conn.execute("UPDATE open_to SET schema = ?1", [open_to]).unwrap();
            assert_eq!(standing_of(&path).unwrap(), standing);
            // Looked at, and not brought up: that is asked for.
            assert_eq!(Db::schema_at(&path).unwrap().unwrap().0, record);
        }
    }

    /// A record with one project in it, and the project's id.
    fn one_project(dir: &Path) -> (Db, i64) {
        let db = Db::create(&dir.join("rigger.db")).unwrap();
        let id = db.add_project("sample", &dir.display().to_string(), None, db::Kind::Repo).unwrap().id;
        (db, id)
    }

    #[test]
    fn an_answer_closes_what_it_was_given_to_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let (db, project) = one_project(dir.path());
        let (question, _) = db.ask(project, "Which day?", &db::Asking::default(), "assistant").unwrap();
        db.record_blocker(project, "The key", crate::blocker::WaitsFor::Owner, "assistant").unwrap();
        let blocker = db.blocked_on_owner().unwrap()[0].id;
        let waits = || {
            let found = inbox::gather(&db, None).unwrap();
            (found.waiting.len(), found.blocked.len())
        };

        // Silence is no answer, and a question is not a thing to be cleared.
        assert!(answer_in(&db, question, &Answer::Words { words: "  ".into() }).is_err());
        assert!(answer_in(&db, question, &Answer::Cleared).is_err());
        assert_eq!(waits(), (1, 1));

        answer_in(&db, blocker, &Answer::Cleared).unwrap();
        assert_eq!(waits(), (1, 0));
        answer_in(&db, question, &Answer::Words { words: "Friday".into() }).unwrap();
        assert_eq!(waits(), (0, 0));
        // Answered elsewhere a moment ago, it says so.
        assert!(answer_in(&db, question, &Answer::Words { words: "Monday".into() }).is_err());
    }

    #[test]
    fn a_change_moves_the_stamp_and_a_look_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rigger.db");
        assert_eq!(stamp_of(&path), None);
        let (db, project) = one_project(dir.path());
        let before = stamp_of(&path);
        assert!(before.is_some());
        inbox::gather(&Db::open(&path).unwrap(), None).unwrap();
        assert_eq!(stamp_of(&path), before);
        db.ask(project, "Which day?", &db::Asking::default(), "assistant").unwrap();
        assert_ne!(stamp_of(&path), before);
    }
}
