//! `rigger connect`: everything an assistant needs to work from the record, in
//! one step.
//!
//! The installers used to do this, each in the language of its shell, and the
//! two had drifted: one wrote over a settings file it could not read, and
//! neither could write the skill on a first install, when there was no record.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use serde::Serialize;

use super::print_json;
use super::profile::make_record;
use super::skill::{install_skill, taken_away};
use crate::db::Db;
use crate::settings::Hook;
use crate::{open, settings, skill};

/// What such a hook is known by, whichever rigger wrote it.
const HOOKED: &str = "rigger session end";

/// What the assistant runs by itself.
const HOOKS: [Hook; 2] = [
    // A sitting is closed when the assistant stops: the form for a hook, which
    // says nothing unless a sitting was open and lacks something.
    Hook {
        event: "Stop",
        of: None,
        command: "rigger session end --remind",
        known_by: HOOKED,
    },
    // A conversation cut down to a summary is told what it is in the middle of.
    Hook {
        event: "SessionStart",
        of: Some("compact|resume"),
        command: "rigger session recall",
        known_by: "rigger session recall",
    },
];

/// What was done with one part, and why not when it was not.
#[derive(Debug, Serialize)]
struct Part {
    /// `added`, `updated`, `unchanged`, or `refused`.
    state: &'static str,
    path: Option<PathBuf>,
    why: Option<String>,
}

impl Part {
    fn done(state: &'static str, path: PathBuf) -> Part {
        Part {
            state,
            path: Some(path),
            why: None,
        }
    }

    fn or_refused(done: Result<Part>, path: Option<PathBuf>) -> Part {
        done.unwrap_or_else(|why| Part {
            state: "refused",
            path,
            why: Some(format!("{why:#}")),
        })
    }
}

pub(crate) fn connect(json: bool) -> Result<()> {
    let made = make_record()?;
    let db = Db::current()?;
    let (assistant, _) = open::assistant();
    let found = answers(&assistant);
    // Nothing is written into the home of a program that is not there.
    let mut removed = Vec::new();
    let parts = found.then(|| {
        let settings = skill::assistant_dir().map(|dir| dir.join("settings.json"));
        (
            Part::or_refused(register(&assistant), None),
            Part::or_refused(write_skill(&db, &mut removed), None),
            match settings {
                Ok(path) => Part::or_refused(add_hooks(&path), Some(path)),
                Err(why) => Part::or_refused(Err(why), None),
            },
        )
    });
    if json {
        let (server, skill, hook) = match parts {
            Some((server, skill, hook)) => (Some(server), Some(skill), Some(hook)),
            None => (None, None, None),
        };
        return print_json(&serde_json::json!({
            "database": db.path(), "created": made.created,
            "assistant": assistant, "found": found, "server": server, "skill": skill, "removed": removed, "hook": hook,
        }));
    }

    let created = if made.created { ", new" } else { "" };
    println!("record     {}{created}", db.path().display());
    let Some((server, skill, hook)) = parts else {
        println!("\n`{assistant}` was not found, so nothing was connected to it. Run `rigger connect` again once it is installed.");
        return Ok(());
    };
    say("server", &server, "registered with the assistant, for every project");
    say("skill", &skill, "");
    if let Some(gone) = taken_away(&removed) {
        println!("{:<10} {gone}", "");
    }
    say("hooks", &hook, "");
    println!("\nThe assistant reads these when a session starts, so begin a new one.");
    if db.projects()?.is_empty() {
        println!("Next: rigger project add <path>, or ask the assistant to do it.");
    }
    Ok(())
}

fn say(name: &str, part: &Part, words: &str) {
    let path = part.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    match &part.why {
        Some(why) if path.is_empty() => println!("{name:<10} left alone: {why}"),
        Some(why) => println!("{name:<10} left alone: {path}: {why}"),
        None => {
            let what = if words.is_empty() { &path } else { words };
            println!("{name:<10} {what}{}", if part.state == "unchanged" { ", already there" } else { "" });
        }
    }
}

/// Whether the assistant is there to be asked.
fn answers(assistant: &str) -> bool {
    let mut command = Command::new(open::resolve(assistant));
    command.arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.status().is_ok_and(|status| status.success())
}

/// Registers this program as an MCP server of the assistant, for every project
/// rather than the directory it is run in.
fn register(assistant: &str) -> Result<Part> {
    let program = open::resolve(assistant);
    let ourselves = ourselves()?;
    let mcp = |args: &[&str]| {
        let mut command = Command::new(&program);
        command.args(["mcp", args[0], "--scope", "user", "rigger"]).stdin(Stdio::null());
        command
    };
    // Taken away first: `add` refuses a name that is there, and a registration
    // follows the install that is asking.
    let was = mcp(&["remove"]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let out = mcp(&["add"])
        .arg("--")
        .arg(&ourselves)
        .arg("mcp")
        .output()
        .with_context(|| format!("cannot run `{assistant}`"))?;
    if !out.status.success() {
        let said = [out.stderr, out.stdout].concat();
        let said = String::from_utf8_lossy(&said);
        let line = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("it said nothing");
        anyhow::bail!("`{assistant} mcp add` failed: {line}");
    }
    Ok(Part::done(if was { "updated" } else { "added" }, ourselves))
}

/// Whether an assistant was connected to the record before: what is done anew
/// with every install that follows, and never for whoever kept it apart.
pub(crate) fn connected() -> bool {
    let settings = skill::assistant_dir().map(|dir| dir.join("settings.json"));
    settings.is_ok_and(|path| std::fs::read_to_string(path).is_ok_and(|text| text.contains(HOOKED)))
}

/// This program by the name it is installed under: `rgr` is a second name for
/// it that an install can leave out.
fn ourselves() -> Result<PathBuf> {
    let path = std::env::current_exe().context("cannot tell where this program is")?;
    if path.file_stem().is_some_and(|name| name == "rgr") {
        let named = path.with_file_name(format!("rigger{}", std::env::consts::EXE_SUFFIX));
        if named.is_file() {
            return Ok(named);
        }
    }
    Ok(path)
}

fn write_skill(db: &Db, removed: &mut Vec<PathBuf>) -> Result<Part> {
    let written = install_skill(db, None, None, false)?;
    *removed = written.removed;
    let state = match written.action {
        "wrote" => "added",
        "rewrote" => "updated",
        _ => "unchanged",
    };
    Ok(Part::done(state, written.path))
}

fn add_hooks(path: &Path) -> Result<Part> {
    let before = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(why) => return Err(why).context("it cannot be read"),
    };
    let mut after = before.clone();
    for hook in &HOOKS {
        if let Some(with) = settings::with_hook(&after, hook)? {
            after = with;
        }
    }
    if after == before {
        return Ok(Part::done("unchanged", path.to_path_buf()));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Beside it and then in its place, so that a file half written is never
    // the one the assistant reads.
    let beside = path.with_extension("json.rigger");
    std::fs::write(&beside, after)
        .and_then(|()| std::fs::rename(&beside, path))
        .context("it cannot be written")?;
    Ok(Part::done(if before.is_empty() { "added" } else { "updated" }, path.to_path_buf()))
}
