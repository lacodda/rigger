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
/// record goes on with the copies it had. A copy made to try something on is
/// called the same, and has no second place: the newest in it is what a lost
/// record comes back from.
pub fn second_place(db: &Db) -> Result<Option<PathBuf>> {
    if db.copied_from()?.is_some() {
        return Ok(None);
    }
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

/// One of the two places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Where {
    Beside,
    Elsewhere,
}

impl Where {
    /// Under what the record keeps why the last copy did not get there.
    fn failed(self) -> &'static str {
        match self {
            Where::Beside => "copy.beside.failed",
            Where::Elsewhere => "copy.elsewhere.failed",
        }
    }
}

/// Under what the record keeps when a copy last got to the second place: a disk
/// that is not there, or a share that takes a minute to say so, is not asked at
/// the start of every sitting.
const ARRIVED: &str = "copy.elsewhere.arrived";

/// A place the day's copy did not get to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Missed {
    pub place: Where,
    /// When the last one that got there was taken; nothing when none is known.
    pub since: Option<String>,
    /// What stopped the last that was tried. Nothing when nobody could write it
    /// down: a disk with no room for a copy has none for the reason either.
    pub why: Option<String>,
}

impl Missed {
    /// What is said of it after "no copy", with no full stop.
    pub fn line(&self) -> String {
        let place = match self.place {
            Where::Beside => "of the record",
            Where::Elsewhere => "in the second place",
        };
        let since = self.since.as_deref().map(|at| format!(" since {}", db::day_of(at))).unwrap_or_default();
        match &self.why {
            Some(why) => format!("{place}{since}: {why}"),
            None => format!("{place}{since}, though sittings ended: `rigger backup` takes one, or says why not"),
        }
    }
}

/// The places with no copy of today that should have one: it was tried and
/// failed, or a sitting ended a day and more after the last, when every sitting
/// that ends takes one if the last is as old.
///
/// A copy that failed is said once, at the end of a sitting, to whoever is
/// leaving. This is said to whoever comes, until there is one.
pub fn missed(db: &Db) -> Result<Vec<Missed>> {
    let ended = db.last_sitting_ended()?;
    let look = |place: Where, since: Option<String>| -> Result<Option<Missed>> {
        if since.as_deref().is_some_and(is_a_days) {
            return Ok(None);
        }
        let why = db.setting(place.failed())?;
        let second = |at: &str| at.parse::<jiff::Timestamp>().map_or(0, jiff::Timestamp::as_second);
        let passed_by = since
            .as_deref()
            .zip(ended.as_deref())
            .is_some_and(|(since, ended)| second(ended) - second(since) >= 86_400);
        Ok((why.is_some() || passed_by).then_some(Missed { place, since, why }))
    };
    let mut found: Vec<Missed> = look(Where::Beside, db.newest_backup_at()?)?.into_iter().collect();
    if second_place(db)?.is_some() {
        found.extend(look(Where::Elsewhere, db.setting(ARRIVED)?)?);
    }
    Ok(found)
}

/// Keeps something of the copies in the record, or forgets it.
fn note(db: &Db, key: &str, what: Option<&str>) {
    // The record may be on the very disk that has no room. Then the days are
    // what tells, and `missed` counts them.
    if db.setting(key).is_ok_and(|known| known.as_deref() != what) {
        let _ = db.set_setting(key, what);
    }
}

/// Forgets how the copies stood: put back with a copy, it is of the day that
/// one was taken.
pub fn forget(db: &Db) {
    for key in [Where::Beside.failed(), Where::Elsewhere.failed(), ARRIVED] {
        note(db, key, None);
    }
}

/// Takes a copy, puts it into the second place too, and thins both out.
pub fn take(db: &Db, keep: usize) -> Result<Taken> {
    let taken = take_now(db, keep);
    note(db, Where::Beside.failed(), taken.as_ref().err().map(|e| format!("{e:#}")).as_deref());
    taken
}

fn take_now(db: &Db, keep: usize) -> Result<Taken> {
    // What the profile is told lies in a file of its own; a copy without it
    // would come back to a new computer not knowing where anything is.
    let settings = serde_json::to_string(Config::load()?.current()?.1)?;
    match templates::take_in(db).and_then(|()| db.note_settings(&settings)) {
        // A record that takes no writing is the one to have a copy of.
        Err(why) if db::tells_of_no_writing(&why) => {}
        told => told?,
    }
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
    note(db, Where::Elsewhere.failed(), carried.error.as_deref());
    if let Some(at) = carried.path.as_deref().and_then(taken_at) {
        note(db, ARRIVED, Some(&at));
    }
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
    taken_at(copy).as_deref().is_some_and(is_a_days)
}

/// Whether a moment is less than a day ago.
fn is_a_days(at: &str) -> bool {
    crate::commands::days_since_utc(at).is_some_and(|days| days < 1)
}
