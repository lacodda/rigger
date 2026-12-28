//! The installers of the command line, run by a program that has them inside.
//!
//! They know how it is done - where the file goes, that a running one is moved
//! aside, the short name, the PATH, the assistant connected again - so nobody
//! does it a second way: `rigger update` runs one over itself, and the window
//! puts the command line it carries in place with one.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::commands::connect::connected;

/// Who put this program where it is, for the same hand has to replace it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum By {
    Installer,
    Npm,
    Cargo,
    /// Built from the sources, and run from where it was built.
    Nobody,
}

impl By {
    pub(crate) fn of(program: &Path) -> By {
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
}

/// What is put in place.
#[derive(Debug, Clone, Copy)]
pub(crate) enum What<'a> {
    /// A release, by its version: brought down from its page.
    Release(&'a str),
    /// A program that is on this machine already, and its version.
    Program(&'a Path, &'a str),
}

/// Where the installer's own words go.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Says {
    /// To the person who asked.
    Aloud,
    /// Out of the way of a program that reads the answer.
    ToStderr,
    /// Nowhere, and into the reason when it fails: a window has no console.
    WhenItFails,
}

/// Installs over the rigger in `dir`, leaving the rest of the machine as it is:
/// kept out of the PATH once, or not connected to an assistant, it stays so.
pub(crate) fn over(what: What, dir: &Path, says: Says) -> Result<()> {
    let on_path =
        std::env::var_os("PATH").is_some_and(|path| std::env::split_paths(&path).any(|entry| dunce::canonicalize(entry).is_ok_and(|entry| entry == dir)));
    let mut command = Command::new(if cfg!(windows) { "powershell" } else { "sh" });
    command.env("RIGGER_INSTALL_DIR", dir);
    if !on_path {
        command.env("RIGGER_NO_PATH", "1");
    }
    if !connected() {
        command.env("RIGGER_NO_REGISTER", "1");
    }
    run(command, what, says)
}

/// Installs where there is no rigger yet, as a person's first install does.
pub(crate) fn first(what: What, says: Says) -> Result<()> {
    run(Command::new(if cfg!(windows) { "powershell" } else { "sh" }), what, says)
}

/// Started by a window, which has no console, a program would open one of its
/// own: this keeps it from that.
pub(crate) fn without_a_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn run(mut command: Command, what: What, says: Says) -> Result<()> {
    let script = std::env::temp_dir().join(format!("rigger-install-{}.{}", std::process::id(), if cfg!(windows) { "ps1" } else { "sh" }));
    let text = if cfg!(windows) {
        include_str!("../tools/install.ps1")
    } else {
        include_str!("../tools/install.sh")
    };
    std::fs::write(&script, text).with_context(|| format!("cannot write {}", script.display()))?;
    if cfg!(windows) {
        command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
        // Begun from a newer PowerShell it would be handed that one's modules,
        // which it cannot run.
        command.env_remove("PSModulePath");
    }
    if says == Says::WhenItFails {
        without_a_console(&mut command);
    }
    let (What::Release(version) | What::Program(_, version)) = what;
    command.arg(&script).env("RIGGER_VERSION", format!("v{version}")).stdin(Stdio::null());
    match what {
        What::Release(_) => command.env_remove("RIGGER_FROM"),
        What::Program(program, _) => command.env("RIGGER_FROM", program),
    };
    let ran = match says {
        Says::Aloud => command.status().map(|status| (status, String::new())),
        Says::ToStderr => command.stdout(std::io::stderr()).status().map(|status| (status, String::new())),
        Says::WhenItFails => command
            .output()
            .map(|out| (out.status, String::from_utf8_lossy(&out.stderr).trim().to_string())),
    };
    let _ = std::fs::remove_file(&script);
    let (status, why) = ran.context("cannot run the installer")?;
    if !status.success() {
        match why.lines().next() {
            Some(why) => bail!("the installer stopped: {why}"),
            None => bail!("the installer stopped"),
        }
    }
    Ok(())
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
}
