//! Profiles: one binary, several ways of working.
//!
//! At home a project is a repository with a plan, and the unit of work is a
//! version that ends in a tag. At work the unit is a ticket - one id, a
//! branch in each of several repositories, an inbox the tickets arrive in -
//! and none of it belongs in the same record as the line. A profile is what
//! tells the two apart: its own database, its own roots, its own way of
//! naming work. The profile is configuration, not a branch of the code, so
//! every command reads the current one and needs to be told nothing.
//!
//! The config is a TOML file a person edits, in the data directory. The
//! database of a profile lives under `profiles/<name>/`; the one database
//! rigger kept before profiles existed is moved into the default profile the
//! first time a profile-aware rigger opens it, and the old file is kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::paths;

/// Names the profile to use, over the one the config points at.
pub const PROFILE_ENV: &str = "RIGGER_PROFILE";
pub const CONFIG_FILE: &str = "config.toml";
pub const DEFAULT: &str = "line";
pub const DB_FILE: &str = "rigger.db";
/// What the database rigger kept before profiles is renamed to, once moved.
pub const LEGACY_KEPT_AS: &str = "rigger.db.before-profiles";

/// What the unit of work is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A version that ends in a tag; projects are the products of a line.
    #[default]
    Line,
    /// A ticket with an id, worked on branches across several repositories.
    Tickets,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Line => "line",
            Kind::Tickets => "tickets",
        }
    }
}

/// A key the file holds that is not one of these is an error, not a line
/// quietly passed over: a person edits this file, and a misspelt key read as
/// nothing would leave them sure of a setting that does not exist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(default)]
    pub kind: Kind,
    /// Directories whose children are repositories; what `adopt` walks
    /// when it is not told where.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roots: Vec<PathBuf>,
    /// The directory whose children are hubs, one per project name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hubs: Option<PathBuf>,
    /// Where the trays of the cards are: the material that arrives for a
    /// task. `trays/` in the profile's directory when it is not said.
    ///
    /// Read under its first name, `inbox`, too, and written back under this
    /// one: in rigger the inbox is the queue of questions for the owner.
    #[serde(default, alias = "inbox", skip_serializing_if = "Option::is_none")]
    pub trays: Option<PathBuf>,
    /// The second place a copy of the record goes to, besides the one beside
    /// it: on another disk, or a folder a cloud takes away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copies: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The profile every command uses unless `RIGGER_PROFILE` says otherwise.
    pub current: String,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

impl Default for Config {
    fn default() -> Config {
        let mut profiles = BTreeMap::new();
        profiles.insert(DEFAULT.to_string(), Profile::default());
        Config {
            current: DEFAULT.to_string(),
            profiles,
        }
    }
}

impl Config {
    pub fn path() -> Result<PathBuf> {
        Ok(paths::data_dir()?.join(CONFIG_FILE))
    }

    /// The config on disk, or the default when there is none yet: a rigger
    /// that has never been told about profiles behaves as it always did.
    pub fn load() -> Result<Config> {
        if let Some(config) = STAND_IN.get() {
            return Ok(config.clone());
        }
        let path = Config::path()?;
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("cannot read {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    /// The config as far as it reads, and what is wrong with each line that
    /// does not. From then on this process goes by what was read: in a file
    /// with one word misspelt, everything else is still so.
    ///
    /// For `doctor` alone. A command that went on without a line of its
    /// settings would work on another record, or with no hubs, and not say so.
    pub fn as_far_as_it_reads() -> Result<Vec<Misread>> {
        let path = Config::path()?;
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        let begun = |name: &str| paths::data_dir().is_ok_and(|data| data.join("profiles").join(name).join(DB_FILE).exists());
        let (config, misread) = read_past(&bytes, begun);
        if !misread.is_empty() {
            let _ = STAND_IN.set(config);
        }
        Ok(misread)
    }

    pub fn save(&self) -> Result<()> {
        let path = Config::path()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        let text = toml::to_string_pretty(self).context("cannot write the config")?;
        std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
        Ok(())
    }

    /// The name of the profile in use: the environment first, then the file.
    pub fn current_name(&self) -> String {
        std::env::var(PROFILE_ENV)
            .ok()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| self.current.clone())
    }

    pub fn current(&self) -> Result<(String, &Profile)> {
        let name = self.current_name();
        let Some(profile) = self.profiles.get(&name) else {
            bail!("no profile named '{name}'; see `rigger profile list`");
        };
        Ok((name, profile))
    }
}

/// What this process goes by when the file does not read.
static STAND_IN: OnceLock<Config> = OnceLock::new();

/// What is wrong with the config, and in which line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Misread {
    /// Counted from one; nothing when it is of a line that is not there.
    pub line: Option<usize>,
    pub why: String,
}

impl Misread {
    /// The sentence, with no full stop.
    pub fn told(&self) -> String {
        match self.line {
            Some(line) => format!("line {line}: {}", self.why),
            None => self.why.clone(),
        }
    }
}

/// Reads a config past each line that stops it, and names those lines. Whether
/// a profile has a record says which of two answers about its name is right.
fn read_past(bytes: &[u8], begun: impl Fn(&str) -> bool) -> (Config, Vec<Misread>) {
    /// What is left when nothing says which profile is in use.
    #[derive(Deserialize)]
    struct Profiles {
        #[serde(default)]
        profiles: BTreeMap<String, Profile>,
    }

    let mut misread = Vec::new();
    if let Err(at) = std::str::from_utf8(bytes) {
        misread.push(Misread {
            line: Some(1 + bytes[..at.valid_up_to()].iter().filter(|byte| **byte == b'\n').count()),
            why: "it is not written in UTF-8".to_string(),
        });
    }
    let text = String::from_utf8_lossy(bytes);
    let mut lines: Vec<&str> = text.lines().collect();
    let (current, mut profiles) = loop {
        let whole = lines.join("\n");
        let said = match toml::from_str::<Config>(&whole) {
            Ok(config) => break (Some(config.current), config.profiles),
            Err(said) => said,
        };
        let why = said.message().lines().next().unwrap_or("it does not read").to_string();
        // What is missing is of no line, whatever span it is given.
        let at = said.span().filter(|_| !why.starts_with("missing field"));
        let at = at.map(|span| whole[..span.start.min(whole.len())].matches('\n').count());
        let at = at.filter(|at| lines.get(*at).is_some_and(|line| !line.trim().is_empty()));
        misread.push(Misread {
            line: at.map(|at| at + 1),
            why,
        });
        let Some(at) = at else {
            break (None, toml::from_str::<Profiles>(&whole).map(|left| left.profiles).unwrap_or_default());
        };
        lines[at] = "";
    };
    misread.sort_by_key(|one| one.line);
    let only = match profiles.len() {
        1 => profiles.keys().next().cloned(),
        _ => None,
    };
    let current = match current {
        Some(current) if profiles.contains_key(&current) => current,
        named => {
            if let Some(named) = &named
                && misread.is_empty()
            {
                let there: Vec<&str> = profiles.keys().map(String::as_str).collect();
                misread.push(Misread {
                    line: text.lines().position(|line| line.trim_start().starts_with("current")).map(|at| at + 1),
                    why: match there.is_empty() {
                        true => format!("there is no profile named '{named}', nor any other"),
                        false => format!("there is no profile named '{named}'; there is {}", there.join(", ")),
                    },
                });
            }
            // One that has a record is the one meant, though its own lines are
            // gone; or else the one there is, or the one every record begins with.
            named.filter(|name| begun(name)).or(only).unwrap_or_else(|| DEFAULT.to_string())
        }
    };
    profiles.entry(current.clone()).or_default();
    (Config { current, profiles }, misread)
}

/// Whether the work is told by tickets rather than by versions.
pub fn at_a_desk() -> Result<bool> {
    Ok(Config::load()?.current()?.1.kind == Kind::Tickets)
}

/// Where a profile keeps what is its own.
pub fn dir(name: &str) -> Result<PathBuf> {
    Ok(paths::data_dir()?.join("profiles").join(name))
}

pub fn db_path_for(name: &str) -> Result<PathBuf> {
    Ok(dir(name)?.join(DB_FILE))
}

/// The directory of the profile in use.
pub fn current_dir() -> Result<PathBuf> {
    let config = Config::load()?;
    let (name, _) = config.current()?;
    dir(&name)
}

/// The database of the profile in use.
///
/// The default profile inherits the database rigger kept before profiles
/// existed: it is moved into place the first time, and the old file is
/// kept beside the config under another name, so nothing is lost if the
/// move has to be undone.
pub fn current_db_path() -> Result<PathBuf> {
    let config = Config::load()?;
    let (name, _) = config.current()?;
    let path = db_path_for(&name)?;
    if name == DEFAULT {
        move_legacy_database(&path)?;
    }
    Ok(path)
}

fn move_legacy_database(target: &Path) -> Result<()> {
    let data = paths::data_dir()?;
    let legacy = data.join(DB_FILE);
    if !legacy.is_file() || target.exists() {
        return Ok(());
    }
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    std::fs::copy(&legacy, target).with_context(|| format!("cannot copy {} to {}", legacy.display(), target.display()))?;
    let kept = data.join(LEGACY_KEPT_AS);
    std::fs::rename(&legacy, &kept).with_context(|| format!("cannot rename {}", legacy.display()))?;
    eprintln!(
        "Moved the database into the '{DEFAULT}' profile: {}\nThe file it was is kept as {}",
        target.display(),
        kept.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_config_has_the_line_profile_and_round_trips_through_toml() {
        let config = Config::default();
        assert_eq!(config.current, "line");
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.profiles["line"], Profile::default());
        assert_eq!(back.profiles["line"].kind, Kind::Line);
    }

    #[test]
    fn a_ticket_profile_keeps_its_fields() {
        let text = "current = \"work\"\n\n[profiles.work]\nkind = \"tickets\"\nroots = [\"C:\\\\work\"]\ntrays = \"C:\\\\work\\\\trays\"\n";
        let config: Config = toml::from_str(text).unwrap();
        let work = &config.profiles["work"];
        assert_eq!(work.kind, Kind::Tickets);
        assert_eq!(work.roots, vec![PathBuf::from("C:\\work")]);
        assert_eq!(work.trays, Some(PathBuf::from("C:\\work\\trays")));
        assert!(work.hubs.is_none());
    }

    /// `id_pattern` was stored and read by nothing until v0.48.0; a file that
    /// still says it is told so, by the key and its line, rather than kept
    /// believing a ticket id is checked against it.
    #[test]
    fn a_key_the_config_does_not_read_is_refused_by_its_name() {
        let gone = "current = \"work\"\n\n[profiles.work]\nkind = \"tickets\"\nid_pattern = \"[A-Z]+-\\\\d+\"\n";
        let error = toml::from_str::<Config>(gone).unwrap_err().to_string();
        assert!(error.contains("id_pattern"), "{error}");
        let misspelt = "current = \"line\"\n\n[profiles.line]\nroot = [\"C:\\\\work\"]\n";
        let error = toml::from_str::<Config>(misspelt).unwrap_err().to_string();
        assert!(error.contains("root"), "{error}");
        let beside = "current = \"line\"\nprofile = \"work\"\n";
        assert!(toml::from_str::<Config>(beside).is_err(), "a key beside the profiles passed");
    }

    #[test]
    fn a_config_is_read_past_what_stops_it() {
        let text =
            "current = \"work\"\r\n\r\n[profiles.work]\r\nkind = \"tickets\"\r\nroot = [\"C:\\\\work\"]\r\nhubs = \"C:\\\\hubs\"\r\ntrays = C:\\trays\r\n";
        let (config, misread) = read_past(text.as_bytes(), |_| false);
        assert_eq!(config.current, "work");
        let work = &config.profiles["work"];
        assert_eq!((work.kind, work.hubs.clone()), (Kind::Tickets, Some(PathBuf::from("C:\\hubs"))));
        assert_eq!(misread.iter().map(|one| one.line).collect::<Vec<_>>(), [Some(5), Some(7)], "{misread:?}");
        assert!(misread[0].told().starts_with("line 5: unknown field `root`"), "{misread:?}");
    }

    #[test]
    fn a_config_that_names_no_profile_it_has_goes_by_the_one_meant() {
        let of = |text: &str, begun: &[&str]| {
            let (config, misread) = read_past(text.as_bytes(), |name| begun.contains(&name));
            assert!(config.profiles.contains_key(&config.current), "{config:?}");
            (config.current, misread.iter().map(Misread::told).collect::<Vec<_>>())
        };
        let (current, told) = of("[profiles.work]\nkind = \"tickets\"\n", &["line", "work"]);
        assert_eq!(current, "work");
        assert_eq!(told, ["missing field `current`"]);

        let two = "[profiles.line]\n\n[profiles.work]\n";
        let (current, told) = of(&format!("current = \"wrok\"\n\n{two}"), &["line", "work"]);
        assert_eq!(current, DEFAULT);
        assert_eq!(told, ["line 1: there is no profile named 'wrok'; there is line, work"]);

        // Its heading does not read, and it is still the one with a record.
        let (current, told) = of(
            "current = \"work\"\n\n[profiles.line]\n\n[profiles.work\nkind = \"tickets\"\n",
            &["line", "work"],
        );
        assert_eq!(current, "work");
        assert!(told[0].starts_with("line 5: "), "{told:?}");

        assert_eq!(of(&format!("current = \"work\"\n\n{two}"), &[]), ("work".to_string(), Vec::new()));
        for junk in ["", "\u{0}\u{0}\u{0}", "= = =\n[[[\n\"\n"] {
            let (current, told) = of(junk, &[]);
            assert!(current == DEFAULT && !told.is_empty(), "{junk:?}: {told:?}");
        }
        let (config, misread) = read_past(b"current = \"line\"\n\n[profiles.line]\nhubs = \"C:\\\\\xd5\xe0\xe1\"\n", |_| false);
        assert_eq!((config.current.as_str(), misread[0].line), ("line", Some(4)));
    }

    #[test]
    fn the_first_name_of_the_trays_is_read_and_written_back_as_trays() {
        let text = "current = \"work\"\n\n[profiles.work]\nkind = \"tickets\"\ninbox = \"C:\\\\work\\\\inbox\"\n";
        let config: Config = toml::from_str(text).unwrap();
        assert_eq!(config.profiles["work"].trays, Some(PathBuf::from("C:\\work\\inbox")));
        let written = toml::to_string_pretty(&config).unwrap();
        assert!(written.contains("trays = "), "{written}");
        assert!(!written.contains("inbox ="), "{written}");
    }
}
