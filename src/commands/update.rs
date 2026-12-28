//! `rigger update`: this program brought up to the newest release.
//!
//! The installers know how it is done - where the file goes, that a running one
//! is moved aside, the short name, the assistant connected again - so an update
//! is the installer run once more, from inside the program it came with.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::assistant::Assistant;
use crate::commands::print_json;
use crate::paths;
use crate::releases::{self, Channel};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Who put this program where it is, for the same hand has to replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum By {
    Installer,
    Npm,
    Cargo,
    /// Built from the sources, and run from where it was built.
    Nobody,
}

impl By {
    fn of(program: &Path) -> By {
        let dirs: Vec<&str> = program.parent().into_iter().flat_map(Path::iter).filter_map(|part| part.to_str()).collect();
        if dirs.contains(&"node_modules") {
            By::Npm
        } else if dirs.ends_with(&[".cargo", "bin"]) {
            By::Cargo
        } else if dirs.contains(&"target") && matches!(dirs.last(), Some(&("debug" | "release"))) {
            By::Nobody
        } else {
            By::Installer
        }
    }

    /// The command that brings `version` in, when it is not this one.
    fn command(self, version: &str) -> Option<String> {
        const SCRIPTS: &str = "https://raw.githubusercontent.com/lacodda/rigger/main/tools";
        match self {
            // No registry has an early build.
            By::Npm | By::Cargo if releases::is_early(version) => Some(if cfg!(windows) {
                format!("$env:RIGGER_VERSION = 'v{version}'; irm {SCRIPTS}/install.ps1 | iex")
            } else {
                format!("curl -fsSL {SCRIPTS}/install.sh | RIGGER_VERSION=v{version} sh")
            }),
            By::Installer => None,
            By::Npm => Some(format!("npm install -g @lacodda/rigger@{version}")),
            By::Cargo => Some(format!("cargo install rigger --version {version}")),
            By::Nobody => Some("git pull".to_string()),
        }
    }
}

/// The archive a release has for this machine, when one is made for it.
fn archive(version: &str) -> Option<String> {
    let (target, kind) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => ("x86_64-pc-windows-msvc", "zip"),
        ("linux", "x86_64") => ("x86_64-unknown-linux-musl", "tar.gz"),
        ("macos", "aarch64") => ("aarch64-apple-darwin", "tar.gz"),
        _ => return None,
    };
    Some(format!("rigger-v{version}-{target}.{kind}"))
}

/// What to go over to from `current`, when the channel gives `newest`.
///
/// Something newer; and back to the stable line for whoever left the alpha,
/// though its number is the lower one.
fn wanted(channel: Channel, newest: Option<String>, current: &str) -> Option<String> {
    newest.filter(|newest| releases::is_newer(newest, current) || (channel == Channel::Stable && releases::is_early(current)))
}

pub(crate) fn update(check: bool, channel: Option<Channel>, json: bool) -> Result<()> {
    let dir = paths::data_dir()?;
    if let Some(channel) = channel {
        releases::follow(&dir, channel).with_context(|| format!("cannot keep the channel in {}", dir.display()))?;
    }
    let channel = releases::followed(&dir, VERSION);
    let carries = |version: &str, file: &str| archive(version).as_deref() == Some(file);
    let newest = releases::newest_of(channel, &carries).map_err(|why| anyhow::anyhow!("{why}"))?;
    let program = std::env::current_exe().context("cannot tell where this program is")?;
    let program = dunce::canonicalize(&program).unwrap_or(program);
    let by = By::of(&program);
    let wanted = wanted(channel, newest, VERSION);
    let answer = |updated: bool| {
        print_json(&serde_json::json!({
            "version": VERSION,
            "channel": channel,
            "newest": wanted,
            "page": wanted.as_deref().map(releases::page_of),
            "installed_by": by,
            "command": wanted.as_deref().and_then(|version| by.command(version)),
            "updated": updated,
        }))
    };
    let Some(version) = &wanted else {
        if json {
            return answer(false);
        }
        println!("rigger {VERSION} is the newest of the {} channel.", channel.word());
        return Ok(());
    };
    let command = by.command(version);
    if check {
        if json {
            return answer(false);
        }
        println!("rigger {version} is out; this is {VERSION}: {}", releases::page_of(version));
        println!("`{}` brings it in", command.as_deref().unwrap_or("rigger update"));
        return Ok(());
    }
    if let Some(command) = command {
        let hand = match by {
            By::Npm => "npm put this rigger here",
            By::Cargo => "cargo put this rigger here",
            _ => "this rigger was built from its sources",
        };
        bail!("rigger {version} is out, and {hand}: `{command}` brings it in");
    }
    install(version, &program, json)?;
    connect_again(&program, json);
    if json {
        return answer(true);
    }
    println!("Updated rigger from {VERSION} to {version}. A session begun before works with the old one until it is started again.");
    Ok(())
}

/// Runs the installer this program came with, over the program itself.
fn install(version: &str, program: &Path, quiet: bool) -> Result<()> {
    let dir = program.parent().context("this program is in no directory")?;
    let script = std::env::temp_dir().join(format!("rigger-update-{}.{}", std::process::id(), if cfg!(windows) { "ps1" } else { "sh" }));
    let text = if cfg!(windows) {
        include_str!("../../tools/install.ps1")
    } else {
        include_str!("../../tools/install.sh")
    };
    std::fs::write(&script, text).with_context(|| format!("cannot write {}", script.display()))?;
    let mut command = if cfg!(windows) {
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
        // Begun from a newer PowerShell it would be handed that one's modules,
        // which it cannot run.
        command.env_remove("PSModulePath");
        command
    } else {
        Command::new("sh")
    };
    command
        .arg(&script)
        .env("RIGGER_VERSION", format!("v{version}"))
        .env("RIGGER_INSTALL_DIR", dir)
        // The program is replaced where it is: whether that is on the PATH was
        // settled when it was put there.
        .env("RIGGER_NO_PATH", "1")
        .stdin(Stdio::null());
    // What it says is news to a person, and in the way of a program.
    if quiet {
        command.stdout(std::io::stderr());
    }
    let ran = command.status();
    let _ = std::fs::remove_file(&script);
    let ran = ran.context("cannot run the installer")?;
    if !ran.success() {
        bail!("the installer did not bring in rigger {version}; this one is where it was");
    }
    Ok(())
}

/// Has the new program connect the assistants that were connected before: a
/// skill and hooks go with a release. One a person kept apart stays apart.
///
/// Never fatal: the update is done, and `doctor` says what is behind.
fn connect_again(program: &Path, quiet: bool) {
    let connected: Vec<&str> = Assistant::ALL
        .into_iter()
        .filter(|one| one.is_connected() && one.is_here())
        .map(Assistant::command)
        .collect();
    if connected.is_empty() {
        return;
    }
    let mut command = Command::new(program);
    command.arg("connect").args(&connected).stdin(Stdio::null());
    if quiet {
        command.stdout(std::io::stderr());
    }
    if !command.status().is_ok_and(|ran| ran.success()) {
        eprintln!("The assistants were not connected again: run `rigger connect {}`", connected.join(" "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_that_put_it_there_replaces_it() {
        for (dirs, by) in [
            (&["home", "me", ".local", "bin"][..], By::Installer),
            (&["Users", "me", "AppData", "Local", "Programs", "rigger"], By::Installer),
            (&["home", "me", ".cargo", "bin"], By::Cargo),
            (&["usr", "lib", "node_modules", "@lacodda", "rigger", "bin"], By::Npm),
            (&["home", "me", "rigger", "target", "debug"], By::Nobody),
            (&["home", "me", "rigger", "target", "x86_64-unknown-linux-gnu", "release"], By::Nobody),
        ] {
            let program: std::path::PathBuf = dirs.iter().chain(&["rigger"]).collect();
            assert_eq!(By::of(&program), by, "{}", program.display());
        }
    }

    #[test]
    fn leaving_the_alpha_goes_back_to_the_stable_line() {
        let wanted = |channel, newest: &str, current| wanted(channel, Some(newest.to_string()), current);
        assert_eq!(wanted(Channel::Stable, "1.4.0", "2.0.0-alpha.3").as_deref(), Some("1.4.0"));
        assert_eq!(wanted(Channel::Alpha, "2.0.0-alpha.4", "2.0.0-alpha.3").as_deref(), Some("2.0.0-alpha.4"));
        assert_eq!(wanted(Channel::Alpha, "2.0.0-alpha.3", "1.4.0").as_deref(), Some("2.0.0-alpha.3"));
        for (channel, newest, current) in [
            (Channel::Stable, "1.4.0", "1.4.0"),
            // One built ahead of its release.
            (Channel::Stable, "1.4.0", "1.5.0"),
            (Channel::Alpha, "2.0.0-alpha.3", "2.0.0-alpha.3"),
        ] {
            assert_eq!(wanted(channel, newest, current), None, "{newest} over {current}");
        }
    }
}
