//! A record copied to try something on is not the record it was copied from.
//!
//! The copy holds all the original does: where the hubs lie, what a project runs
//! at the end of a sitting, and - when the settings were copied with it - the
//! second place of its copies. A rehearsal that ended a sitting on a copy wrote
//! the hub in the owner's notes, and the record that owns it took that for an
//! edit by hand. So a record notes where it lives; one that finds itself under
//! `RIGGER_DATA_DIR` with the original still in its place leaves the original's
//! things alone.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};

use super::Db;
use super::backups::identity_of;
use crate::hub::canonical;

/// Under what a record keeps the path of its own file.
const HOME: &str = "record.home";

impl Db {
    /// Notes where this record lives, unless it is a copy of one that lives on.
    /// One that was moved, or put back on another machine, lives where it is.
    pub(super) fn settle(&self) -> Result<()> {
        let here = canonical(&self.path).to_string_lossy().into_owned();
        if self.setting(HOME)?.as_deref() == Some(here.as_str()) || self.copied_from()?.is_some() {
            return Ok(());
        }
        self.set_setting(HOME, Some(&here))
    }

    /// The record this one was copied from, while that one is where it lived.
    /// The one in the platform's own place is nobody's copy.
    pub fn copied_from(&self) -> Result<Option<PathBuf>> {
        if !crate::paths::scratch() {
            return Ok(None);
        }
        let Some(home) = self.setting(HOME)?.map(PathBuf::from) else {
            return Ok(None);
        };
        if canonical(&home) == canonical(&self.path) || !home.is_file() {
            return Ok(None);
        }
        Ok((identity_of(&home) == Some(self.identity()?)).then_some(home))
    }

    /// The record this one was copied from, when a directory is that one's hub
    /// or holds one.
    pub fn whose_hub(&self, dir: &Path) -> Result<Option<PathBuf>> {
        let Some(home) = self.copied_from()? else { return Ok(None) };
        let original =
            Connection::open_with_flags(&home, OpenFlags::SQLITE_OPEN_READ_WRITE).with_context(|| format!("cannot ask {} for its hubs", home.display()))?;
        let mut asked = original.prepare("SELECT hub_path FROM projects WHERE hub_path IS NOT NULL")?;
        let hubs = asked.query_map([], |row| row.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let dir = canonical(dir);
        Ok(hubs.iter().any(|hub| canonical(Path::new(hub)).starts_with(&dir)).then_some(home))
    }
}
