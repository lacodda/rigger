//! The two places the copies of a record are kept, and what they say of it.
//!
//! One is beside the record, and is always there. It is against a mistake: a
//! migration that went wrong, a week of notes written into the wrong project.
//! Against the loss of the disk it is nothing, for it is on that disk. So a
//! profile can name a second one - another disk, or a folder a cloud takes
//! away - and a copy a day goes there too.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::db::{self, Db};
use crate::profile::{Config, Profile};
use crate::templates;

/// How many of the newest copies stay whatever their day; see `thin_out`.
pub const KEEP: usize = 3;

/// The folder of this record in the second place its profile names.
///
/// Its own folder, for a cloud holds the copies of more than one computer, and
/// what thins out the copies of one record must not touch another's. It is
/// named by the record and not by the machine: put back on a new machine, the
/// record goes on with the copies it had.
pub fn second_place(db: &Db) -> Result<Option<PathBuf>> {
    let config = Config::load()?;
    let (name, profile) = config.current()?;
    Ok(match &profile.copies {
        Some(folder) => Some(folder.join(format!("{name}-{}", db.identity()?))),
        None => None,
    })
}

/// What came of taking a copy.
#[derive(Debug, Serialize)]
pub struct Taken {
    pub backup: PathBuf,
    /// Older copies that had their time, in both places.
    pub removed: Vec<PathBuf>,
    /// The second place, when the profile names one.
    pub elsewhere: Option<Carried>,
}

/// What came of putting a copy into the second place.
#[derive(Debug, Serialize)]
pub struct Carried {
    pub folder: PathBuf,
    pub path: Option<PathBuf>,
    /// Why it is not there: a disk not plugged in, a full one.
    pub error: Option<String>,
}

/// Takes a copy, puts it into the second place too, and thins both out.
pub fn take(db: &Db, keep: usize) -> Result<Taken> {
    templates::take_in(db)?;
    // What the profile is told lies in a file of its own; a copy without it
    // would come back to a new computer not knowing where anything is.
    db.note_settings(&serde_json::to_string(Config::load()?.current()?.1)?)?;
    let backup = db.backup()?;
    let mut removed = db.prune_backups(keep)?;
    let elsewhere = carry(db, &backup, keep, &mut removed)?;
    Ok(Taken { backup, removed, elsewhere })
}

/// A second place out of reach is said and is no failure: the copy beside the
/// record is taken by then.
fn carry(db: &Db, copy: &Path, keep: usize, removed: &mut Vec<PathBuf>) -> Result<Option<Carried>> {
    let Some(folder) = second_place(db)? else { return Ok(None) };
    let carried = match db::carry(copy, &folder) {
        Ok(path) => {
            removed.extend(db::thin_out(&folder, &db.stem(), keep));
            Carried {
                folder,
                path: Some(path),
                error: None,
            }
        }
        Err(e) => Carried {
            folder,
            path: None,
            error: Some(format!("{e:#}")),
        },
    };
    Ok(Some(carried))
}

/// What the end of a day's work asks for: a copy of today beside the record,
/// and one in the second place. Nothing when both are there.
pub fn of_the_day(db: &Db) -> Result<Option<Taken>> {
    let newest = db.backups()?.into_iter().next().filter(|copy| is_todays(copy));
    let Some(backup) = newest else { return take(db, KEEP).map(Some) };
    let Some(folder) = second_place(db)? else { return Ok(None) };
    if db::copies_in(&folder, &db.stem()).first().is_some_and(|copy| is_todays(copy)) {
        return Ok(None);
    }
    let mut removed = Vec::new();
    let elsewhere = carry(db, &backup, KEEP, &mut removed)?;
    Ok(Some(Taken { backup, removed, elsewhere }))
}

/// Gives a profile that says nothing of its own the settings a copy came with.
/// One that has settings keeps them: they are of this machine.
pub fn take_settings(db: &Db) -> Result<Option<Profile>> {
    let mut config = Config::load()?;
    let (name, profile) = config.current()?;
    let Some(text) = db.settings()?.filter(|_| *profile == Profile::default()) else {
        return Ok(None);
    };
    let settings: Profile = serde_json::from_str(&text).context("the settings that came with the copy cannot be read")?;
    if settings == Profile::default() {
        return Ok(None);
    }
    config.profiles.insert(name, settings.clone());
    config.save()?;
    Ok(Some(settings))
}

/// How the second place stands.
#[derive(Debug, Serialize)]
pub struct Elsewhere {
    pub folder: PathBuf,
    /// False for a disk not plugged in, and before the first copy goes there.
    pub reachable: bool,
    pub newest_at: Option<String>,
    pub age_days: Option<i64>,
    pub copies: usize,
}

/// How the second place stands, when the profile names one.
pub fn elsewhere(db: &Db) -> Result<Option<Elsewhere>> {
    let Some(folder) = second_place(db)? else { return Ok(None) };
    let copies = db::copies_in(&folder, &db.stem());
    let newest_at = copies.first().and_then(|copy| taken_at(copy));
    Ok(Some(Elsewhere {
        reachable: folder.is_dir(),
        age_days: newest_at.as_deref().and_then(crate::commands::days_since_utc),
        newest_at,
        copies: copies.len(),
        folder,
    }))
}

/// The moment a copy was taken, by its name.
pub fn taken_at(copy: &Path) -> Option<String> {
    copy.file_name().and_then(|name| db::stamp_of(&name.to_string_lossy()))
}

/// How long ago a copy was taken, in words.
pub fn age_of(copy: &Path) -> String {
    match taken_at(copy).and_then(|at| crate::commands::days_since_utc(&at)) {
        None => "unknown".to_string(),
        Some(0) => "today".to_string(),
        Some(1) => "yesterday".to_string(),
        Some(days) => format!("{days} days ago"),
    }
}

/// The moment a copy was taken, as a sentence says it.
pub fn when(copy: &Path) -> String {
    match taken_at(copy) {
        Some(at) => format!("on {} at {} UTC, {}", &at[..10], &at[11..16], age_of(copy)),
        None => "when that copy was taken".to_string(),
    }
}

/// Whether a copy was taken less than a day ago.
fn is_todays(copy: &Path) -> bool {
    taken_at(copy).and_then(|at| crate::commands::days_since_utc(&at)).is_some_and(|days| days < 1)
}
