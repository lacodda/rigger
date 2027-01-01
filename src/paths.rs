//! Where rigger keeps its data.
//!
//! One directory per platform, resolved through `directories`; the
//! `RIGGER_DATA_DIR` environment variable overrides it for tests and scripts.
//! The config lives at its root; each profile keeps its database under
//! `profiles/<name>/`.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use directories::ProjectDirs;

use crate::nearest::nearest;

pub const DATA_DIR_ENV: &str = "RIGGER_DATA_DIR";

pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV) {
        return Ok(PathBuf::from(dir));
    }
    let dirs = ProjectDirs::from("", "lacodda", "rigger").context("cannot determine the data directory for this platform")?;
    Ok(dirs.data_local_dir().to_path_buf())
}

/// Whether this record is a scratch one: kept where `RIGGER_DATA_DIR` says,
/// for a test or a script, rather than where the owner's lives.
///
/// Whatever rigger does outside its own files - a toast on the desktop, a
/// question to GitHub, an interval in kasl - is done for the owner's record
/// only. A scratch record's projects are made up, and a test that popped a
/// toast or started a kasl interval on the machine running it would be a
/// test writing past its sandbox. A scratch record reaches those only
/// through a program it names itself, which is also how the tests see them.
pub fn scratch() -> bool {
    std::env::var_os(DATA_DIR_ENV).is_some()
}

/// Every environment variable rigger, its installers and its npm package read,
/// without the word they all begin with.
const VARIABLES: [&str; 17] = [
    "ASSISTANT",
    "CONVERSATION",
    "DATA_DIR",
    "EDITOR",
    "FFMPEG",
    "GH",
    "INSTALL_DIR",
    "INTAKE_DIRS",
    "KASL",
    "NOOMA",
    "NO_ALIAS",
    "NO_PATH",
    "NO_REGISTER",
    "PROFILE",
    "RELEASES",
    "SKILLS_DIR",
    "VERSION",
];

/// Refuses to work under a variable that is a slip of the pen away from one
/// rigger reads.
///
/// A rehearsal meant for a copy was run with `RIGGER_DATA` in place of
/// `RIGGER_DATA_DIR`, and every command of it went into the owner's record: a
/// name nobody reads is silent. One that resembles no other is somebody else's,
/// or a newer rigger's, and is left alone.
pub fn refuse_misnamed() -> Result<()> {
    match misnamed(std::env::vars_os().filter_map(|(name, _)| name.into_string().ok())) {
        Some((set, meant)) => {
            bail!("{set} is set, and rigger reads no such variable; did you mean {meant}? Nothing was done: name it as meant, or unset it")
        }
        None => Ok(()),
    }
}

/// The first variable that is none of rigger's, with the ones it is near to.
fn misnamed(set: impl Iterator<Item = String>) -> Option<(String, String)> {
    set.filter_map(|name| {
        let called = name.to_uppercase().strip_prefix("RIGGER_")?.to_string();
        if VARIABLES.contains(&called.as_str()) {
            return None;
        }
        let near: Vec<String> = nearest(&called, &VARIABLES).into_iter().map(|near| format!("RIGGER_{near}")).collect();
        (!near.is_empty()).then(|| (name, near.join(" or ")))
    })
    .min()
}

/// The database of the profile in use.
pub fn db_path() -> Result<PathBuf> {
    crate::profile::current_db_path()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(set: &[&str]) -> Option<(String, String)> {
        misnamed(set.iter().map(|name| name.to_string()))
    }

    #[test]
    fn a_variable_a_slip_away_is_told_from_another() {
        let meant = |set: &str| said(&[set]).map(|(_, meant)| meant);
        assert_eq!(meant("RIGGER_DATA").as_deref(), Some("RIGGER_DATA_DIR"));
        assert_eq!(meant("RIGGER_PROFIL").as_deref(), Some("RIGGER_PROFILE"));
        assert_eq!(meant("RIGGER_SKILL_DIR").as_deref(), Some("RIGGER_SKILLS_DIR"));
        for fine in [
            "RIGGER_DATA_DIR",
            "rigger_data_dir",
            "RIGGER_BLESS",
            "RIGGER_RECORD",
            "RIGGER",
            "RIGGERS_DATA",
            "PATH",
        ] {
            assert_eq!(meant(fine), None, "{fine}");
        }
    }

    /// A variable read somewhere and not listed would stop its own user.
    #[test]
    fn every_variable_read_is_listed() {
        let mut waiting = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut read = 0;
        while let Some(dir) = waiting.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    waiting.push(path);
                    continue;
                }
                // The slips this file tells of are not read by anyone.
                if path.ends_with("paths.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                for named in text.split("\"RIGGER_").skip(1) {
                    let Some((name, _)) = named.split_once('"') else { continue };
                    if name.is_empty() || !name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                        continue;
                    }
                    read += 1;
                    let is_near = nearest(name, &VARIABLES);
                    assert!(
                        VARIABLES.contains(&name) || is_near.is_empty(),
                        "{} reads RIGGER_{name}, taken for {is_near:?}",
                        path.display()
                    );
                }
            }
        }
        assert!(read > 10, "the sources name {read} variables: the reading has gone blind");
    }
}
