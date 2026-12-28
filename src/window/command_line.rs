//! The command line beside the window: what a terminal and an assistant get
//! when they say `rigger`, and the one the window brings with it
//! (docs/adr/0015-the-window-is-installed-and-updated-by-itself.md).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde::Serialize;

use crate::installer::{self, By, Says, What};
use crate::{paths, releases};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NAME: &str = if cfg!(windows) { "rigger.exe" } else { "rigger" };

/// The command line of this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CommandLine {
    /// The version there is; none when there is no command line at all.
    pub version: Option<String>,
    /// The version the window has for its place: something newer, or the first.
    pub brings: Option<String>,
}

/// A rigger found on this machine.
struct Found {
    program: PathBuf,
    version: String,
}

/// What there is, and whether the one in `carried` belongs in its place.
/// Changes nothing.
pub fn command_line(carried: Option<&Path>) -> CommandLine {
    let found = found(carried);
    CommandLine {
        brings: brings(found.as_ref(), carried).map(|_| VERSION.to_string()),
        version: found.map(|found| found.version),
    }
}

/// Puts the command line in `carried` in its place, when it belongs there, the
/// way the installers do. A first one is connected to the assistant too.
pub fn bring_command_line(carried: Option<&Path>) -> Result<CommandLine> {
    let found = found(carried);
    if let Some(program) = brings(found.as_ref(), carried) {
        let what = What::Program(program, VERSION);
        match found.as_ref().and_then(|found| found.program.parent()) {
            Some(dir) => installer::over(what, dir, Says::WhenItFails),
            None => installer::first(what, Says::WhenItFails),
        }
        .context("the command line was not put in place")?;
    }
    Ok(command_line(carried))
}

/// The one carried, when it belongs in the place of what was found. A
/// rehearsal on a copy of the record leaves the machine alone.
fn brings<'a>(found: Option<&Found>, carried: Option<&'a Path>) -> Option<&'a Path> {
    let there = found.map(|found| (found.version.as_str(), By::of(&found.program)));
    carried.filter(|_| !paths::scratch() && takes_over(VERSION, there))
}

/// Whether `carried` belongs where `there` is.
///
/// One that npm or cargo put there is theirs to replace. An early build does
/// not take the place of a release: the command line stands behind every
/// session of an assistant, and the alpha was agreed to for the window.
fn takes_over(carried: &str, there: Option<(&str, By)>) -> bool {
    match there {
        None => true,
        Some((version, by)) => by == By::Installer && releases::is_newer(carried, version) && (releases::is_early(version) || !releases::is_early(carried)),
    }
}

/// The rigger a terminal would run, or the one in the installers' own place:
/// the PATH of a window opened before the install does not have that yet.
fn found(carried: Option<&Path>) -> Option<Found> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mounted = std::env::var_os("APPDIR").map(PathBuf::from);
    let program = candidates(&path, place(), mounted.as_deref()).find(|program| program.is_file())?;
    let program = dunce::canonicalize(&program).unwrap_or(program);
    // The one carried itself, where a package put both into one directory.
    let version = match carried.is_some_and(|carried| dunce::canonicalize(carried).is_ok_and(|carried| carried == program)) {
        true => VERSION.to_string(),
        false => version_of(&program)?,
    };
    Some(Found { program, version })
}

/// Where a rigger may lie, in order. An AppImage puts its own mount, which is
/// gone with the window, into the PATH: nothing under `mounted` counts.
fn candidates<'a>(path: &'a OsStr, place: Option<PathBuf>, mounted: Option<&'a Path>) -> impl Iterator<Item = PathBuf> + 'a {
    std::env::split_paths(path)
        .filter(move |dir| mounted.is_none_or(|mounted| !dir.starts_with(mounted)))
        .chain(place)
        .map(|dir| dir.join(NAME))
}

/// Where the installers put it when they are not told otherwise.
fn place() -> Option<PathBuf> {
    match cfg!(windows) {
        true => std::env::var_os("LOCALAPPDATA").map(|local| Path::new(&local).join("Programs").join("rigger")),
        false => std::env::var_os("HOME").map(|home| Path::new(&home).join(".local").join("bin")),
    }
}

fn version_of(program: &Path) -> Option<String> {
    let mut command = Command::new(program);
    command.arg("--version");
    installer::without_a_console(&mut command);
    let out = command.output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout);
    said.trim().strip_prefix("rigger ").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_brings_a_command_line_where_one_is_due() {
        let by_installer = |version| Some((version, By::Installer));
        for (carried, there, due) in [
            ("2.0.0", None, true),
            ("2.0.0", by_installer("1.4.0"), true),
            ("2.0.0", by_installer("2.0.0-alpha.3"), true),
            ("2.0.0", by_installer("2.0.0"), false),
            ("2.0.0", by_installer("2.1.0"), false),
            // Whoever took the alpha took it for the window.
            ("2.0.0-alpha.3", by_installer("1.4.0"), false),
            ("2.0.0-alpha.3", None, true),
            ("2.0.0-alpha.3", by_installer("2.0.0-alpha.2"), true),
            // Another hand put these there.
            ("2.0.0", Some(("1.4.0", By::Npm)), false),
            ("2.0.0", Some(("1.4.0", By::Cargo)), false),
            ("2.0.0", Some(("1.4.0", By::Nobody)), false),
        ] {
            assert_eq!(takes_over(carried, there), due, "{carried} over {there:?}");
        }
    }

    #[test]
    fn what_is_mounted_with_the_window_is_no_command_line_of_the_machine() {
        let dirs = |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|name| std::env::temp_dir().join(name)).collect() };
        let path = std::env::join_paths(dirs(&["mount/usr/bin", "home/bin"])).unwrap();
        let mounted = std::env::temp_dir().join("mount");
        let place = std::env::temp_dir().join("place");
        let looked: Vec<PathBuf> = candidates(&path, Some(place), Some(&mounted))
            .map(|program| program.parent().unwrap().to_path_buf())
            .collect();
        assert_eq!(looked, dirs(&["home/bin", "place"]));
    }
}
