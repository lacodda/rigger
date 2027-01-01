//! What there is to go on with when the record cannot be worked on: which
//! copies of it are left, which of them is whole, and the words that say so.
//!
//! Damage is met in the middle of something else - a search, a note, a session
//! that begins - and SQLite's own words for it name neither the record nor the
//! copies lying beside it. Whatever command met it, this is what it says.

use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use serde::Serialize;

use crate::commands::plural;
use crate::copies;
use crate::db::{self, Health, NoRecord};
use crate::paths;
use crate::profile::Config;

/// A folder the copies of a record are in, newest first.
#[derive(Debug)]
pub struct Place {
    pub folder: PathBuf,
    pub copies: Vec<PathBuf>,
}

/// Where the copies of a record are, whether it can be read or not.
#[derive(Debug)]
pub struct Places {
    pub beside: Place,
    /// Its folder in the second place. More than one when neither the record
    /// nor a copy beside it says which is its own: another computer keeps the
    /// copies of its record there too.
    pub elsewhere: Vec<Place>,
}

impl Places {
    pub fn of(record: &Path) -> Places {
        let stem = record.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let place = |folder: PathBuf| Place {
            copies: db::copies_in(&folder, &stem),
            folder,
        };
        let beside = place(record.parent().unwrap_or(Path::new(".")).to_path_buf());
        // A config that cannot be read names no second place, and says so
        // itself wherever it is asked.
        let named = Config::load().ok().and_then(|config| {
            let (name, profile) = config.current().ok()?;
            Some((name, profile.copies.clone()?))
        });
        let mut elsewhere = Vec::new();
        if let Some((profile, root)) = named {
            let identity = db::identity_of(record).or_else(|| beside.copies.iter().find_map(|copy| db::glance_into(copy).ok()?.identity));
            let folders = match identity {
                Some(identity) => vec![root.join(format!("{profile}-{identity}"))],
                None => folders_of(&root, &profile),
            };
            elsewhere = folders.into_iter().map(place).filter(|place| !place.copies.is_empty()).collect();
        }
        Places { beside, elsewhere }
    }

    pub fn count(&self) -> usize {
        self.beside.copies.len() + self.elsewhere.iter().map(|place| place.copies.len()).sum::<usize>()
    }

    /// The newest copy that is whole: every page of it is read before it is
    /// named. Of folders no one can tell apart none is searched, for the
    /// newest in them may well be of another record.
    pub fn newest_whole(&self) -> Option<PathBuf> {
        let mut copies = self.beside.copies.clone();
        if let [only] = self.elsewhere.as_slice() {
            copies.extend(only.copies.iter().cloned());
        }
        db::newest_first(&mut copies);
        copies.into_iter().find(|copy| db::look_into(copy).is_ok())
    }

    /// The file a name is of, wherever it is.
    pub fn named(&self, name: &str) -> Option<PathBuf> {
        let folders = std::iter::once(&self.beside).chain(&self.elsewhere).map(|place| place.folder.join(name));
        folders.into_iter().find(|path| path.is_file())
    }

    /// What `restore` is told to put a copy back: its name when it is beside
    /// the record, and its whole path from anywhere else.
    pub fn word_for(&self, copy: &Path) -> String {
        if copy.parent() == Some(&self.beside.folder) {
            return copy.file_name().unwrap_or_default().to_string_lossy().into_owned();
        }
        let path = copy.display().to_string();
        match path.contains(' ') {
            true => format!("\"{path}\""),
            false => path,
        }
    }
}

/// The folders in the second place that a profile of this name keeps copies in.
fn folders_of(root: &Path, profile: &str) -> Vec<PathBuf> {
    let prefix = format!("{profile}-");
    let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// What a record is found to be when all of it is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Sound,
    /// A page of it, a link in it or its search index is not what was written.
    Damaged,
    /// The file is there and nothing is in it.
    Empty,
    Missing,
}

/// A record looked at whole, and what there is to put in its place.
#[derive(Debug, Serialize)]
pub struct Found {
    pub state: State,
    pub faults: Vec<String>,
    /// The newest copy every page of which reads; not looked for while the
    /// record itself is sound.
    pub newest_whole_copy: Option<PathBuf>,
    /// It can be read, and nothing can be written into it.
    pub read_only: bool,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    pub places: Option<Places>,
}

impl Found {
    pub fn at(path: &Path) -> Result<Found> {
        let health = path.exists().then(|| db::health_of(path)).transpose()?;
        let read_only = health.as_ref().is_some_and(|health| health.read_only);
        let (state, faults) = match health {
            None => (State::Missing, Vec::new()),
            Some(Health { empty: true, .. }) => (State::Empty, Vec::new()),
            Some(Health { faults, .. }) if faults.is_empty() => (State::Sound, faults),
            Some(Health { faults, .. }) => (State::Damaged, faults),
        };
        let places = (state != State::Sound).then(|| Places::of(path));
        Ok(Found {
            state,
            faults,
            newest_whole_copy: places.as_ref().and_then(Places::newest_whole),
            read_only,
            path: path.to_path_buf(),
            places,
        })
    }

    /// How many copies of it there are.
    pub fn copies(&self) -> usize {
        self.places.as_ref().map_or(0, Places::count)
    }

    /// How many faults were found, in words: past a hundred nobody counted.
    pub fn how_many(&self) -> String {
        let counted = plural(self.faults.len(), "fault", "faults");
        match self.faults.len() {
            db::ENOUGH.. => format!("{counted} or more"),
            _ => counted,
        }
    }

    /// What is wrong, and how to go on from there.
    pub fn trouble(&self) -> String {
        let path = self.path.display();
        match self.state {
            State::Sound => "the record is sound".to_string(),
            State::Damaged => {
                let first = self.faults.first().map(String::as_str).unwrap_or_default();
                let more = match self.faults.len() {
                    0 | 1 => String::new(),
                    _ => format!(", the first of {}", self.how_many()),
                };
                let way = self.way_back().unwrap_or_else(|| "there is no copy of it to put back".to_string());
                format!("the record is damaged ({first}{more}); {way}")
            }
            State::Empty => match self.way_back() {
                Some(way) => format!("{path} is empty: there is no record in it; {way}"),
                None => NoRecord::Empty(self.path.clone()).to_string(),
            },
            State::Missing => match self.way_back() {
                Some(way) => format!("no database at {path}; {way}"),
                None => NoRecord::Missing(self.path.clone()).to_string(),
            },
        }
    }

    fn way_back(&self) -> Option<String> {
        let places = self.places.as_ref()?;
        if let Some(copy) = &self.newest_whole_copy {
            let after = match self.state {
                State::Damaged => ", and takes from the damaged file what was written after it",
                _ => "",
            };
            return Some(format!(
                "`rigger restore {}` puts back its newest whole copy, taken {}{after}",
                places.word_for(copy),
                copies::when(copy)
            ));
        }
        match places.count() {
            0 => None,
            n if places.elsewhere.len() > 1 => Some(format!(
                "`rigger restore` lists the {} in the second place, of more than one record",
                plural(n, "copy", "copies")
            )),
            1 => Some("the one copy of it is damaged too".to_string()),
            n => Some(format!("all {n} copies of it are damaged too")),
        }
    }
}

/// An error as it should be read by whoever met it. One that came of the state
/// the record is in says what that is and how to go on; any other is said as it
/// is, for a copy or a neighbour's file may be damaged and the record whole.
pub fn explained(err: anyhow::Error) -> anyhow::Error {
    // Tried on the record itself, for it may have been a copy or a neighbour's
    // file that took nothing.
    if db::tells_of_no_writing(&err)
        && let Ok(path) = paths::db_path()
        && let Some(why) = db::stops_writing(&path)
    {
        return anyhow!(
            "nothing can be written into the record at {} ({why}): the file, its folder or its disk does not take it. What it holds reads as before",
            path.display()
        );
    }
    let none = err.chain().find_map(|cause| cause.downcast_ref::<NoRecord>());
    let path = match none {
        Some(NoRecord::Missing(path) | NoRecord::Empty(path)) => Ok(path.clone()),
        None if db::tells_of_damage(&err) => paths::db_path(),
        None => return err,
    };
    match path.and_then(|path| Found::at(&path)) {
        Ok(found) if found.state != State::Sound => anyhow!(found.trouble()),
        _ => err,
    }
}
