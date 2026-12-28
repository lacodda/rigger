//! The command line the window carries: put in its place when the window
//! starts, and named where the window says what it is.
//!
//! Only an installed window has one, in the directory it lies in itself;
//! `tauri.bundle.conf.json` puts it there.

use std::path::PathBuf;

use rigger::window::{self, CommandLine};

use crate::problem::{Result, aside};
use crate::updates;

const NAME: &str = if cfg!(windows) { "rigger.exe" } else { "rigger" };

fn carried() -> Option<PathBuf> {
    if !updates::installs() {
        return None;
    }
    Some(std::env::current_exe().ok()?.parent()?.join(NAME)).filter(|program| program.is_file())
}

/// What a terminal and an assistant get when they say `rigger`.
#[tauri::command]
pub async fn command_line() -> Result<CommandLine> {
    aside(|| Ok(window::command_line(carried().as_deref()))).await
}

/// Puts the one the window carries in its place.
#[tauri::command]
pub async fn bring_command_line() -> Result<CommandLine> {
    aside(|| Ok(window::bring_command_line(carried().as_deref())?)).await
}

/// Does so without being asked, as the window starts: whoever installed the
/// window installed the command line with it. When it does not come about, the
/// page still offers it, and says why.
pub fn bring_at_start() {
    std::thread::spawn(|| {
        let _ = window::bring_command_line(carried().as_deref());
    });
}
