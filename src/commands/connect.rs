//! `rigger connect`: everything an assistant needs to work from the record, in
//! one step, for each assistant this machine has.
//!
//! The installers used to do this, each in the language of its shell, and the
//! two had drifted: one wrote over a settings file it could not read, and
//! neither could write the skill on a first install, when there was no record.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::print_json;
use super::profile::make_record;
use super::skill::{install_skill, taken_away};
use crate::assistant::Assistant;
use crate::db::Db;
use crate::{open, paths, profile, settings};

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

/// One assistant, and what was done for it.
#[derive(Debug, Serialize)]
struct Connected {
    assistant: Assistant,
    name: &'static str,
    command: String,
    server: Part,
    skill: Part,
    hooks: Part,
    /// What the person has to do before the hooks run.
    hooks_wait_for: Option<&'static str>,
}

/// Connects the assistants named, or every one this machine has.
pub(crate) fn connect(named: &[Assistant], json: bool) -> Result<()> {
    if let Some(one) = named.iter().find(|one| !one.is_here()) {
        bail!("`{}` is not on the PATH, and {} is connected through it", one.program(), one.name());
    }
    let made = make_record()?;
    let db = Db::current()?;
    // Nothing is written into the home of a program that is not there.
    let wanted = |one: &Assistant| if named.is_empty() { one.is_here() } else { named.contains(one) };
    let here: Vec<Assistant> = Assistant::ALL.into_iter().filter(wanted).collect();
    // Each is told by a program of its own, and one takes seconds to start: all
    // at once. The hooks come after, because one keeps both in the same file.
    let servers: Vec<Part> = std::thread::scope(|scope| {
        let asked: Vec<_> = here.iter().map(|one| scope.spawn(|| Part::or_refused(register(*one), None))).collect();
        asked
            .into_iter()
            .map(|one| {
                one.join()
                    .unwrap_or_else(|_| Part::or_refused(Err(anyhow::anyhow!("rigger failed over it")), None))
            })
            .collect()
    });
    let mut removed = Vec::new();
    let mut connected = Vec::new();
    for (one, server) in here.into_iter().zip(servers) {
        connected.push(Connected {
            assistant: one,
            name: one.name(),
            command: one.program(),
            server,
            skill: Part::or_refused(write_skill(&db, one, &mut removed), None),
            hooks: Part::or_refused(add_hooks(one), one.hooks_file().ok()),
            hooks_wait_for: one.hooks_wait_for(),
        });
    }
    if json {
        return print_json(&serde_json::json!({
            "database": db.path(), "created": made.created, "assistants": connected, "removed": removed,
        }));
    }

    let created = if made.created { ", new" } else { "" };
    println!("record     {}{created}", db.path().display());
    if connected.is_empty() {
        println!(
            "\nNo assistant was found on the PATH ({}), so nothing was connected. Run `rigger connect` again once one is installed.",
            Assistant::known()
        );
        if db.projects()?.is_empty() {
            println!("Next: rigger project add <path>");
        }
        return Ok(());
    }
    for one in &connected {
        println!("\n{}", one.name);
        say("server", &one.server, "registered, for every project");
        say("skill", &one.skill, "");
        say("hooks", &one.hooks, "");
        if let Some(wait) = one.hooks_wait_for.filter(|_| one.hooks.state != "refused") {
            println!("  {:<8} {wait}", "");
        }
    }
    if let Some(gone) = taken_away(&removed) {
        println!("\n{gone}");
    }
    println!("\nAn assistant reads these when a session starts, so begin a new one.");
    if db.projects()?.is_empty() {
        println!("Next: rigger project add <path>, or ask the assistant to do it.");
    }
    Ok(())
}

fn say(name: &str, part: &Part, words: &str) {
    let path = part.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    match &part.why {
        Some(why) if path.is_empty() => println!("  {name:<8} left alone: {why}"),
        Some(why) => println!("  {name:<8} left alone: {path}: {why}"),
        None => {
            let what = if words.is_empty() { &path } else { words };
            println!("  {name:<8} {what}{}", if part.state == "unchanged" { ", already there" } else { "" });
        }
    }
}

/// Registers this program as an MCP server of an assistant, for every project
/// rather than the directory it is run in.
fn register(one: Assistant) -> Result<Part> {
    let program = open::resolve(&one.program());
    let ourselves = ourselves()?;
    let ask = |args: &[&str]| {
        let mut command = Command::new(&program);
        command.arg("mcp").args(args).stdin(Stdio::null());
        command
    };
    let does = |args: &[&str]| ask(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let mut was = one.server().is_some();
    let mut add = match one {
        Assistant::Claude => {
            // Taken away first: `add` refuses a name that is there, and a
            // registration follows the install that is asking.
            was = does(&["remove", "--scope", "user", "rigger"]);
            ask(&["add", "--scope", "user", "rigger", "--"])
        }
        Assistant::Codex => {
            let mut add = ask(&["add"]);
            for (name, value) in elsewhere() {
                add.arg("--env").arg(format!("{name}={value}"));
            }
            add.args(["rigger", "--"]);
            add
        }
        Assistant::Gemini => ask(&["add", "--scope", "user", "rigger"]),
    };
    let out = add
        .arg(&ourselves)
        .arg("mcp")
        .output()
        .with_context(|| format!("cannot run `{}`", one.program()))?;
    if !out.status.success() {
        let said = [out.stderr, out.stdout].concat();
        let said = String::from_utf8_lossy(&said);
        let line = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("it said nothing");
        bail!("`{} mcp add` failed: {line}", one.program());
    }
    Ok(Part::done(if was { "updated" } else { "added" }, ourselves))
}

/// What says that the record is not where it is kept by default. Codex starts a
/// server with none of its own environment, and one connected from a profile
/// would serve the record of another.
fn elsewhere() -> Vec<(&'static str, String)> {
    [paths::DATA_DIR_ENV, profile::PROFILE_ENV, "XDG_DATA_HOME"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()).map(|value| (name, value)))
        .collect()
}

/// This program by the name it is installed under: `rgr` is a second name for
/// it that an install can leave out.
pub(crate) fn ourselves() -> Result<PathBuf> {
    let path = std::env::current_exe().context("cannot tell where this program is")?;
    if path.file_stem().is_some_and(|name| name == "rgr") {
        let named = path.with_file_name(format!("rigger{}", std::env::consts::EXE_SUFFIX));
        if named.is_file() {
            return Ok(named);
        }
    }
    Ok(path)
}

fn write_skill(db: &Db, one: Assistant, removed: &mut Vec<PathBuf>) -> Result<Part> {
    let written = install_skill(db, &one.skills_dir()?)?;
    removed.extend(written.removed);
    let state = match written.action {
        "wrote" => "added",
        "rewrote" => "updated",
        _ => "unchanged",
    };
    Ok(Part::done(state, written.path))
}

fn add_hooks(one: Assistant) -> Result<Part> {
    let path = one.hooks_file()?;
    let before = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(why) => return Err(why).context("it cannot be read"),
    };
    let mut after = before.clone();
    for hook in one.hooks() {
        if let Some(with) = settings::with_hook(&after, hook)? {
            after = with;
        }
    }
    if after == before {
        return Ok(Part::done("unchanged", path));
    }
    write_beside(&path, after).context("it cannot be written")?;
    Ok(Part::done(if before.is_empty() { "added" } else { "updated" }, path))
}

/// Beside it and then in its place, so that a file half written is never the
/// one the assistant reads.
fn write_beside(path: &Path, text: String) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let beside = path.with_extension("json.rigger");
    std::fs::write(&beside, text)?;
    std::fs::rename(&beside, path)
}
