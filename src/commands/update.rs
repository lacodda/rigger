//! `rigger update`: this program brought up to the newest release.
//!
//! An update is the installer run once more: see `installer`.

use anyhow::{Context, Result, bail};

use crate::commands::print_json;
use crate::installer::{self, By, What};
use crate::paths;
use crate::releases::{self, Channel};

const VERSION: &str = env!("CARGO_PKG_VERSION");

impl By {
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
        ("linux", "x86_64") => ("x86_64-unknown-linux-gnu", "tar.gz"),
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
    let dir = program.parent().context("this program is in no directory")?;
    installer::over(
        What::Release(version),
        dir,
        if json { installer::Says::ToStderr } else { installer::Says::Aloud },
    )
    .with_context(|| format!("the installer did not bring in rigger {version}; this one is where it was"))?;
    if json {
        return answer(true);
    }
    println!("Updated rigger from {VERSION} to {version}. A session begun before works with the old one until it is started again.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
