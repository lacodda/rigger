//! Copies of the record: taking one, proving it, telling its age, thinning them
//! out, and putting one back.
//!
//! A copy is an ordinary SQLite database, packed with gzip: `gunzip` and any
//! SQLite open it, with no rigger at hand.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use jiff::civil::Date;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

use super::health::tells_of_damage;
use super::salvage::{Salvaged, put_over};
use super::{Db, SCHEMA_VERSION, now};

/// How the name of a copy ends. Before v0.64.0 a copy was not packed.
const PACKED: &str = ".bak.gz";
const PLAIN: &str = ".bak";

/// How many of the days past keep a copy each, and how many of the weeks.
const DAYS: i64 = 7;
const WEEKS: i64 = 8;

/// The name of a copy without its ending; nothing for a file that is no copy.
fn bare(name: &str) -> Option<&str> {
    name.strip_suffix(PACKED).or_else(|| name.strip_suffix(PLAIN))
}

/// The moment a backup name carries, back as an RFC 3339 timestamp.
///
/// `rigger.v23-20260915-080501.bak` was taken at `2026-09-15T08:05:01Z`.
/// A name that does not hold a stamp gives nothing rather than a guess: a
/// wrong date here would be reported to the owner as the age of their
/// insurance.
pub fn stamp_of(name: &str) -> Option<String> {
    let rest = bare(name)?;
    // `<stem>.v<schema>-<date>-<time>[-<n>]`: take the two fields after the
    // schema, so the collision suffix is ignored rather than parsed.
    let after_version = rest.rsplit_once(".v")?.1;
    let mut parts = after_version.split('-');
    let _schema = parts.next()?;
    let date = parts.next()?;
    let time = parts.next()?;
    if date.len() != 8 || time.len() != 6 || !date.bytes().chain(time.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let stamp = format!(
        "{}-{}-{}T{}:{}:{}Z",
        &date[0..4],
        &date[4..6],
        &date[6..8],
        &time[0..2],
        &time[2..4],
        &time[4..6]
    );
    // Parsed, not just shaped: 20261345 has the right length and is not a day.
    stamp.parse::<jiff::Timestamp>().ok().map(|_| stamp)
}

/// The collision suffix a backup name carries, as the number it is.
///
/// `rigger.v23-20260915-080501-2.bak.gz` is the second copy taken in that
/// second; the unsuffixed name is the first. Within one second this is the
/// only thing that says which copy is newer, and `2` must not sort before
/// `10` the way its text does.
fn sequence_of(name: &str) -> u32 {
    let Some((_, after_version)) = bare(name).and_then(|rest| rest.rsplit_once(".v")) else {
        return 0;
    };
    // `<schema>-<date>-<time>[-<n>]`: a fourth field, if there is one.
    match after_version.split('-').nth(3) {
        Some(n) => n.parse().unwrap_or(0),
        None => 1,
    }
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default()
}

/// The copies in a folder of the database called `stem`, newest first.
///
/// The moment comes from the name rather than from the filesystem, which
/// spells times differently per platform - but the name itself cannot be the
/// sort key: the suffix that keeps two copies inside one second apart
/// (`...-2`) sorts BEFORE the unsuffixed name it was taken after. So copies
/// sort by the moment they carry, then by that suffix as the number it is.
pub fn copies_in(dir: &Path, stem: &str) -> Vec<PathBuf> {
    let prefix = format!("{stem}.v");
    // A missing directory is not a failure to report here: it means no
    // copies, which is what the caller is asking about.
    let entries = std::fs::read_dir(dir).into_iter().flatten().filter_map(|entry| entry.ok());
    let mut found: Vec<PathBuf> = entries
        .map(|entry| entry.path())
        .filter(|path| {
            let name = name_of(path);
            name.starts_with(&prefix) && bare(&name).is_some()
        })
        .collect();
    newest_first(&mut found);
    found
}

/// Puts copies in the order they are read in, whichever folders they are of.
pub fn newest_first(copies: &mut [PathBuf]) {
    copies.sort_by_cached_key(|path| {
        let name = name_of(path);
        std::cmp::Reverse((stamp_of(&name), sequence_of(&name), name))
    });
}

/// Which of the copies, given newest first, have had their time.
///
/// The newest `keep` stay, and of the older ones the last of each day for a
/// week and the last of each week for two months: a mistake is noticed the
/// next day or the next month, and by count alone a day of ten sittings used
/// to push out everything before it. A name that carries no moment is older
/// than any.
fn outlived(copies: &[PathBuf], keep: usize, today: Date) -> Vec<PathBuf> {
    let mut days = std::collections::HashSet::new();
    let mut weeks = std::collections::HashSet::new();
    let mut gone = Vec::new();
    for (at, copy) in copies.iter().enumerate() {
        let day = stamp_of(&name_of(copy)).and_then(|stamp| super::day_of(&stamp).parse::<Date>().ok());
        let Some(day) = day else {
            if at >= keep.max(1) {
                gone.push(copy.clone());
            }
            continue;
        };
        let age = (today - day).get_days() as i64;
        let of_day = days.insert(day) && age < DAYS;
        let week = day.iso_week_date();
        let of_week = weeks.insert((week.year(), week.week())) && age < WEEKS * 7;
        if at >= keep.max(1) && !of_day && !of_week {
            gone.push(copy.clone());
        }
    }
    gone
}

/// Deletes the copies in a folder that have had their time, and says which.
///
/// One copy that will not delete is not a reason to leave the rest: thinning
/// is housekeeping, not the point of the command.
pub fn thin_out(dir: &Path, stem: &str, keep: usize) -> Vec<PathBuf> {
    sweep(dir, stem);
    let today = super::day_of(&now()).parse::<Date>().unwrap_or(Date::MAX);
    outlived(&copies_in(dir, stem), keep, today)
        .into_iter()
        .filter(|path| std::fs::remove_file(path).is_ok())
        .collect()
}

/// How the names end of what is on its way to be a copy, or the record.
const UNFINISHED: [&str; 3] = [".part", ".plain", ".restoring"];

/// What SQLite keeps beside a database while it is written.
const BESIDE: [&str; 3] = ["-journal", "-wal", "-shm"];

/// Takes away what a copy cut short left behind: a program that was killed
/// could not. An hour old, it is nobody's work in progress.
fn sweep(dir: &Path, stem: &str) {
    let hour = std::time::Duration::from_secs(3600);
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let ours = name.starts_with(&format!("{stem}."))
            && UNFINISHED
                .iter()
                .any(|end| name.ends_with(end) || BESIDE.iter().any(|beside| name.ends_with(&format!("{end}{beside}"))));
        let age = entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
        if ours && age.is_some_and(|age| age > hour) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether a database is one: every page of it read, by SQLite itself.
fn sound(conn: &Connection, path: &Path) -> Result<()> {
    let said: String = conn
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .with_context(|| format!("{} is not a database rigger can read", path.display()))?;
    if said != "ok" {
        // SQLite may put a heading of its own over what it found.
        let what = said.lines().find(|line| !line.starts_with("***")).unwrap_or(&said);
        bail!("{} is damaged: {what}", path.display());
    }
    Ok(())
}

/// Unpacks a copy to `target`, or copies it there when it was never packed.
/// What gzip promises about its contents is checked on the way.
fn unpack(copy: &Path, target: &Path) -> Result<()> {
    let from = std::fs::File::open(copy).with_context(|| format!("cannot open {}", copy.display()))?;
    let mut into = std::fs::File::create(target).with_context(|| format!("cannot create {}", target.display()))?;
    let mut from: Box<dyn Read> = match name_of(copy).ends_with(PACKED) {
        true => Box::new(GzDecoder::new(std::io::BufReader::new(from))),
        false => Box::new(from),
    };
    std::io::copy(&mut from, &mut into).with_context(|| format!("{} is damaged", copy.display()))?;
    Ok(())
}

/// A file being made, taken away again unless it was finished: what is left of
/// a copy cut short must not look like one, nor fill a disk that was full.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        for beside in BESIDE {
            let _ = std::fs::remove_file(with(&self.0, beside));
        }
    }
}

/// The name of what SQLite keeps beside a database.
fn with(path: &Path, beside: &str) -> PathBuf {
    path.with_file_name(format!("{}{beside}", name_of(path)))
}

/// Another name beside `path`, for what is not yet it.
fn beside(path: &Path, ending: &str) -> Unfinished {
    Unfinished(path.with_file_name(format!("{}.{ending}", name_of(path))))
}

/// Takes the first name nothing has yet for a copy called `named`: the name,
/// and the unfinished file that holds it until the copy is there.
///
/// The stamp is second-resolution, so two copies inside one second would land
/// on one name and the second would overwrite the first. A suffix is cheaper
/// than a finer stamp and keeps the name readable. The two may be taken at the
/// same moment by two programs, so a name is held and not only looked at.
fn claim(folder: &Path, named: &str, ending: &str) -> Result<(PathBuf, Unfinished)> {
    for n in 1.. {
        let target = folder.join(match n {
            1 => format!("{named}{ending}"),
            n => format!("{named}-{n}{ending}"),
        });
        if target.exists() {
            continue;
        }
        let part = target.with_file_name(format!("{}.part", name_of(&target)));
        match std::fs::File::create_new(&part) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("cannot write into {}", folder.display())),
        }
        let part = Unfinished(part);
        // Finished by another between the look and the hold.
        if !target.exists() {
            return Ok((target, part));
        }
    }
    unreachable!("the numbers do not end")
}

/// Puts a copy into another folder as well, and proves it arrived: read back
/// from there, it is the same bytes. The folder is made when it is not there,
/// but not what it is in: a disk that is not plugged in must not become a
/// folder of that name on this one.
pub fn carry(copy: &Path, folder: &Path) -> Result<PathBuf> {
    if !folder.is_dir() {
        std::fs::create_dir(folder).with_context(|| format!("cannot reach {}", folder.display()))?;
    }
    let bytes = std::fs::read(copy).with_context(|| format!("cannot read {}", copy.display()))?;
    let name = name_of(copy);
    let Some(named) = bare(&name) else {
        bail!("{name} is not the name of a copy")
    };
    let (target, part) = claim(folder, named, &name[named.len()..])?;
    std::fs::write(&part.0, &bytes).with_context(|| format!("cannot write into {}", folder.display()))?;
    if std::fs::read(&part.0)? != bytes {
        bail!("{} does not read back as it was written", part.0.display());
    }
    std::fs::rename(&part.0, &target).with_context(|| format!("cannot write into {}", folder.display()))?;
    Ok(target)
}

/// How much of each thing a record holds.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Tally {
    pub projects: u64,
    pub versions: u64,
    pub tasks: u64,
    pub sessions: u64,
    pub events: u64,
}

/// Counts what is there of what a record holds: an old copy is of a schema
/// that had not all of it yet.
fn tally(conn: &Connection) -> Result<Tally> {
    let count = |table: &str| -> Result<u64> {
        let there: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table],
            |row| row.get(0),
        )?;
        let count: i64 = match there {
            true => conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0))?,
            false => 0,
        };
        Ok(count.unsigned_abs())
    };
    Ok(Tally {
        projects: count("projects")?,
        versions: count("versions")?,
        tasks: count("tasks")?,
        sessions: count("sessions")?,
        events: count("events")?,
    })
}

/// What a record holds, as far as it can be counted: a damaged one may still
/// say how many of each thing there are.
pub fn tally_of(record: &Path) -> Option<Tally> {
    let conn = Connection::open_with_flags(record, OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?;
    tally(&conn).ok()
}

/// A copy unpacked to `plain`, proven whole and of a schema this rigger knows.
fn proven(copy: &Path, plain: &Path) -> Result<Connection> {
    unpack(copy, plain)?;
    let conn = Connection::open(plain).with_context(|| format!("cannot open {}", copy.display()))?;
    sound(&conn, copy)?;
    let version: u32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version == 0 {
        bail!("{} is not a record of rigger", copy.display());
    }
    super::understood(&conn, version, copy)?;
    Ok(conn)
}

/// What a copy holds, once it is proven whole. Nothing is written but a file
/// in the machine's own place for what does not last.
pub fn look_into(copy: &Path) -> Result<Tally> {
    let plain = passing(copy);
    let conn = proven(copy, &plain.0)?;
    let held = tally(&conn)?;
    conn.close().map_err(|(_, e)| e)?;
    Ok(held)
}

fn passing(copy: &Path) -> Unfinished {
    Unfinished(std::env::temp_dir().join(format!("rigger-{}-{}", std::process::id(), name_of(copy))))
}

/// What a copy says of itself.
#[derive(Debug, Clone)]
pub struct Held {
    pub holds: Tally,
    /// Which record it is of; one from before records had names does not say.
    pub identity: Option<String>,
}

/// The same for a list of copies, where reading every page of each is a minute.
/// A packed one was read whole before it was packed, and unpacks to the same
/// bytes or not at all.
pub fn glance_into(copy: &Path) -> Result<Held> {
    let plain = passing(copy);
    unpack(copy, &plain.0)?;
    let conn = Connection::open(&plain.0).with_context(|| format!("cannot open {}", copy.display()))?;
    if !name_of(copy).ends_with(PACKED) {
        sound(&conn, copy)?;
    }
    let holds = tally(&conn).with_context(|| format!("{} is not a database rigger can read", copy.display()))?;
    let identity = name_in(&conn);
    conn.close().map_err(|(_, e)| e)?;
    Ok(Held { holds, identity })
}

/// Which record a file is of, when there is a file and it can say.
pub fn identity_of(record: &Path) -> Option<String> {
    // Opening a file that is not there would make it.
    let conn = Connection::open_with_flags(record, OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?;
    name_in(&conn)
}

pub(super) fn name_in(conn: &Connection) -> Option<String> {
    conn.query_row("SELECT name FROM identity", [], |row| row.get(0)).ok()
}

/// Keeps a record that cannot be copied as it should be: its bytes as they
/// are, under a name of its own beside it.
pub fn lay_aside(record: &Path) -> Result<PathBuf> {
    let stamp = now().replace([':', '-'], "").replace('T', "-").replace('Z', "");
    let stem = record.file_stem().unwrap_or_default().to_string_lossy();
    let aside = (1..)
        .map(|n| match n {
            1 => format!("{stem}.damaged-{stamp}.db"),
            n => format!("{stem}.damaged-{stamp}-{n}.db"),
        })
        .map(|name| record.with_file_name(name))
        .find(|path| !path.exists())
        .expect("the numbers do not end");
    let unfinished = Unfinished(with(&aside, ".part"));
    std::fs::copy(record, &unfinished.0).with_context(|| format!("cannot keep {} aside", record.display()))?;
    std::fs::rename(&unfinished.0, &aside).with_context(|| format!("cannot create {}", aside.display()))?;
    // What was being written when it broke off: the file may need it to be read.
    let journal = with(record, BESIDE[0]);
    if journal.exists() {
        let _ = std::fs::copy(&journal, with(&aside, BESIDE[0]));
    }
    Ok(aside)
}

impl Db {
    /// What the database is called, without its ending.
    pub fn stem(&self) -> String {
        let stem = self.path.file_stem().map(|stem| stem.to_string_lossy().to_string());
        stem.unwrap_or_else(|| "rigger".into())
    }

    /// Which record this is, whatever machine and folder it is in.
    pub fn identity(&self) -> Result<String> {
        Ok(self.conn.query_row("SELECT name FROM identity", [], |row| row.get(0))?)
    }

    /// The settings of the profile, as the record last heard them.
    pub fn settings(&self) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT settings FROM identity", [], |row| row.get(0))?)
    }

    /// Notes the settings of the profile, so that a copy has them.
    pub fn note_settings(&self, settings: &str) -> Result<()> {
        self.conn.execute("UPDATE identity SET settings = ?1 WHERE settings IS NOT ?1", [settings])?;
        Ok(())
    }

    pub fn tally(&self) -> Result<Tally> {
        tally(&self.conn)
    }

    fn folder(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }

    /// Copies the database beside itself, stamped with the moment and the
    /// schema it holds. SQLite's own backup API is used rather than a file
    /// copy: it is consistent even while something else is connected.
    ///
    /// The copy is read back before it is called one - every page of it by
    /// SQLite, and the packed file by what gzip says of its contents - and
    /// until then it has a name no copy has.
    pub fn backup(&self) -> Result<PathBuf> {
        // The room a killed one took may be the room this one needs.
        sweep(self.folder(), &self.stem());
        let stamp = now().replace([':', '-'], "").replace('T', "-").replace('Z', "");
        let named = format!("{}.v{}-{stamp}", self.stem(), self.schema_version()?);
        let (target, packed) = claim(self.folder(), &named, PACKED)?;
        let plain = beside(&target, "plain");
        let mut out = Connection::open(&plain.0).with_context(|| format!("cannot create {}", plain.0.display()))?;
        {
            let backup = rusqlite::backup::Backup::new(&self.conn, &mut out).context("cannot start the backup")?;
            backup.step(-1).context("the backup did not finish")?;
        }
        // It is page for page the record: what is wrong with one is with both.
        if let Err(why) = sound(&out, &self.path) {
            bail!("{why:#}; `rigger doctor` names the copy to go back to");
        }
        out.close().map_err(|(_, e)| e)?;
        let bytes = std::fs::read(&plain.0).with_context(|| format!("cannot read {}", plain.0.display()))?;
        let file = std::fs::File::create(&packed.0).with_context(|| format!("cannot create {}", packed.0.display()))?;
        let mut packing = GzEncoder::new(file, Compression::default());
        packing.write_all(&bytes).context("the copy could not be packed")?;
        packing.finish()?.sync_all()?;
        let mut back = Vec::with_capacity(bytes.len());
        GzDecoder::new(std::fs::File::open(&packed.0)?).read_to_end(&mut back)?;
        if back != bytes {
            bail!("the copy does not read back as it was written; nothing was kept of it");
        }
        std::fs::rename(&packed.0, &target).with_context(|| format!("cannot create {}", target.display()))?;
        Ok(target)
    }

    /// Every copy taken of this database, newest first.
    pub fn backups(&self) -> Result<Vec<PathBuf>> {
        Ok(copies_in(self.folder(), &self.stem()))
    }

    /// Thins the copies out - see `outlived` - and gives back what was deleted.
    pub fn prune_backups(&self, keep: usize) -> Result<Vec<PathBuf>> {
        Ok(thin_out(self.folder(), &self.stem(), keep))
    }

    /// When the newest copy was taken, as an RFC 3339 timestamp.
    ///
    /// Read from the stamp in the name rather than the file's own mtime: a
    /// copied or restored file carries a mtime that says when it was moved,
    /// and the name says when the record inside it was true.
    pub fn newest_backup_at(&self) -> Result<Option<String>> {
        let Some(newest) = self.backups()?.into_iter().next() else {
            return Ok(None);
        };
        Ok(stamp_of(&name_of(&newest)))
    }

    /// Puts what a copy holds in place of what this database holds.
    ///
    /// Page by page through SQLite, not by swapping the file: a session or a
    /// window that has the record open goes on with what is in it now. The
    /// copy is unpacked and read whole first, so a damaged one changes
    /// nothing.
    pub fn take_from(&mut self, copy: &Path) -> Result<()> {
        self.put_in_place(copy)?;
        self.bring_up(self.schema_version()?, SCHEMA_VERSION)
    }

    fn put_in_place(&mut self, copy: &Path) -> Result<()> {
        let plain = beside(&self.path, "restoring");
        let from = proven(copy, &plain.0)?;
        {
            let restoring = rusqlite::backup::Backup::new(&from, &mut self.conn).context("cannot start the restore")?;
            restoring
                .run_to_completion(1000, std::time::Duration::from_millis(50), None)
                .context("the restore did not finish")?;
        }
        from.close().map_err(|(_, e)| e)?;
        Ok(())
    }

    /// Puts a copy in place of a record that is damaged, and over it what can
    /// still be read of the record, which is kept `aside` by then. What could
    /// not be taken out of it is said and is no failure: the copy is in place.
    pub fn over_the_damaged(path: &Path, copy: &Path, aside: &Path) -> Result<(Db, Result<Salvaged>)> {
        let mut db = Db::connect(path)?;
        if let Err(said) = db.put_in_place(copy) {
            if !tells_of_damage(&said) {
                return Err(said);
            }
            // Too damaged for SQLite to write over as it is: made empty first,
            // in place, for a server or a window may have the file open.
            db.conn.set_db_config(DbConfig::SQLITE_DBCONFIG_RESET_DATABASE, true)?;
            let emptied = db.conn.execute_batch("VACUUM");
            db.conn.set_db_config(DbConfig::SQLITE_DBCONFIG_RESET_DATABASE, false)?;
            emptied.with_context(|| format!("cannot put another in place of {}", path.display()))?;
            db.put_in_place(copy)?;
        }
        // Rows go between records of one shape: the copy is brought up to the
        // schema the damaged one had, and both from there.
        let theirs = Connection::open(aside).and_then(|conn| conn.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0)));
        let schema = db.schema_version()?;
        let between = theirs.unwrap_or(schema).clamp(schema.min(SCHEMA_VERSION), SCHEMA_VERSION);
        if schema < between {
            db.bring_up(schema, between)?;
        }
        let salvaged = put_over(&db.conn, aside);
        db.bring_up(db.schema_version()?, SCHEMA_VERSION)?;
        Ok((db, salvaged))
    }
}

#[cfg(test)]
mod tests {
    use super::{copies_in, outlived, stamp_of};
    use jiff::civil::date;

    /// Copies by the moments they were taken, given newest first, that stay.
    fn stay(moments: &[&str], keep: usize) -> Vec<String> {
        let copies: Vec<std::path::PathBuf> = moments.iter().map(|at| format!("rigger.v1-{at}.bak.gz").into()).collect();
        let gone = outlived(&copies, keep, date(2026, 12, 28));
        let left = copies.iter().filter(|copy| !gone.contains(copy));
        left.map(|copy| super::name_of(copy)[10..25].to_string()).collect()
    }

    #[test]
    fn a_busy_day_does_not_push_out_the_days_before_it() {
        let taken = [
            "20261228-180000",
            "20261228-150000",
            "20261228-120000",
            "20261228-090000",
            "20261227-200000",
            "20261227-100000",
            "20261225-100000",
        ];
        assert_eq!(
            stay(&taken, 3),
            ["20261228-180000", "20261228-150000", "20261228-120000", "20261227-200000", "20261225-100000"]
        );
    }

    #[test]
    fn of_the_weeks_past_the_last_copy_of_each_stays_for_two_months() {
        let taken = [
            "20261228-180000",
            "20261216-120000", // Wednesday of a week, and Monday of the same one.
            "20261214-120000",
            "20261112-120000",
            "20261001-120000", // Twelve weeks ago.
        ];
        assert_eq!(stay(&taken, 1), ["20261228-180000", "20261216-120000", "20261112-120000"]);
        assert_eq!(stay(&["20250101-000000"], 0).len(), 1, "the only copy there is stays");
    }

    #[test]
    fn copies_of_both_endings_are_one_row_and_unfinished_ones_are_none() {
        let dir = tempfile::tempdir().unwrap();
        let names = ["rigger.v1-20260915-080501.bak", "rigger.v2-20260916-080501.bak.gz"];
        for name in names.iter().chain(&["rigger.v2-20260917-080501.bak.gz.part", "other.v1-20260917-080501.bak"]) {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let found: Vec<String> = copies_in(dir.path(), "rigger").iter().map(|path| super::name_of(path)).collect();
        assert_eq!(found, [names[1], names[0]]);
    }

    /// Two sessions end in the same second, and each takes a copy.
    #[test]
    fn copies_taken_at_the_same_moment_are_all_kept() {
        let (dir, db, _) = crate::db::tests::scratch();
        let path = db.path().to_path_buf();
        let taking: Vec<_> = (0..6)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || crate::db::Db::open(&path).unwrap().backup())
            })
            .collect();
        let taken: std::collections::HashSet<_> = taking.into_iter().map(|one| one.join().unwrap().unwrap()).collect();
        assert_eq!(taken.len(), 6);
        assert_eq!(copies_in(dir.path(), "rigger").len(), 6);
    }

    #[test]
    fn what_a_copy_cut_short_left_is_taken_away_an_hour_later() {
        let dir = tempfile::tempdir().unwrap();
        let hours_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        let names = [
            "rigger.v1-20260915-080501.bak.gz.plain",
            "rigger.v1-20260915-080501.bak.gz.part",
            "rigger.db",
            "notes.part",
        ];
        for name in names {
            let file = std::fs::File::create(dir.path().join(name)).unwrap();
            file.set_modified(hours_ago).unwrap();
        }
        std::fs::write(dir.path().join("rigger.v1-20260915-080502.bak.gz.part"), "").unwrap();
        super::thin_out(dir.path(), "rigger", 3);
        let mut left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|one| super::name_of(&one.unwrap().path())).collect();
        left.sort();
        assert_eq!(left, ["notes.part", "rigger.db", "rigger.v1-20260915-080502.bak.gz.part"]);
    }

    #[test]
    fn a_backup_name_gives_back_the_moment_it_was_taken() {
        assert_eq!(stamp_of("rigger.v23-20260915-080501.bak").as_deref(), Some("2026-09-15T08:05:01Z"));
        // The suffix that keeps two copies inside one second apart is not
        // part of the moment.
        assert_eq!(stamp_of("rigger.v23-20260915-080501-2.bak").as_deref(), Some("2026-09-15T08:05:01Z"));
        // A stem with dots of its own still parses: the schema is found
        // from the right.
        assert_eq!(stamp_of("my.db.v1-20260101-000000.bak").as_deref(), Some("2026-01-01T00:00:00Z"));
    }

    /// A wrong date here would be reported to the owner as the age of their
    /// insurance, so a name that does not hold a real moment gives nothing.
    #[test]
    fn a_name_that_is_not_a_moment_gives_no_moment() {
        // Right shape, impossible month: shape alone must not be enough.
        assert_eq!(stamp_of("rigger.v1-20261345-080501.bak"), None);
        // Impossible hour, and a day that does not exist in that month.
        assert_eq!(stamp_of("rigger.v1-20260915-250000.bak"), None);
        assert_eq!(stamp_of("rigger.v1-20260231-080501.bak"), None);
        // Not stamped at all.
        assert_eq!(stamp_of("rigger.bak"), None);
        assert_eq!(stamp_of("rigger.v1-notadate-080501.bak"), None);
        // Not a copy.
        assert_eq!(stamp_of("rigger.v1-20260915-080501.db"), None);
    }
}
