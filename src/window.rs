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

use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::db::{Db, SCHEMA_VERSION};
use crate::paths;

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
    /// A newer rigger wrote it, and this one cannot read it.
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
        None | Some(0) => Standing::Missing,
        Some(record) if record < program => Standing::Older { record, program },
        Some(record) if record > program => Standing::Newer { record, program },
        Some(_) => Standing::Ready,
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
#[allow(dead_code)]
fn open() -> Result<Db> {
    let path = paths::db_path()?;
    match standing_of(&path)? {
        Standing::Ready => Db::open(&path),
        standing => bail!("the record at {} cannot be worked on: {standing:?}", path.display()),
    }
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
        for (record, standing) in [
            (program - 1, Standing::Older { record: program - 1, program }),
            (program + 1, Standing::Newer { record: program + 1, program }),
            (0, Standing::Missing),
        ] {
            rusqlite::Connection::open(&path).unwrap().pragma_update(None, "user_version", record).unwrap();
            assert_eq!(standing_of(&path).unwrap(), standing);
            // Looked at, and not brought up: that is asked for.
            assert_eq!(Db::schema_at(&path).unwrap(), Some(record));
        }
    }
}
