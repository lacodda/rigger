//! What each command does: one module per family of commands, called by `run` in main.rs.

pub(crate) mod ask;
pub(crate) mod card;
pub(crate) mod connect;
pub(crate) mod copies;
pub(crate) mod desk;
pub(crate) mod doc;
pub(crate) mod doctor;
pub(crate) mod export;
pub(crate) mod find;
pub(crate) mod import;
pub(crate) mod inbox;
pub(crate) mod later;
pub(crate) mod link;
pub(crate) mod milestone;
pub(crate) mod moved;
pub(crate) mod note;
pub(crate) mod place;
pub(crate) mod plan;
pub(crate) mod profile;
pub(crate) mod project;
pub(crate) mod queue;
pub(crate) mod report;
pub(crate) mod session;
pub(crate) mod show;
pub(crate) mod skill;
pub(crate) mod sync;
pub(crate) mod task;
pub(crate) mod theme;
pub(crate) mod today;
pub(crate) mod tray;
pub(crate) mod update;
pub(crate) mod version;
pub(crate) mod why;

use anyhow::{Context, Result, bail};

use crate::db::Db;

pub(crate) fn open_project(db: &Db, name: &str) -> Result<crate::db::Project> {
    // The profile's own name is a place, not a typo: it is where facts
    // about every project go - the rituals of the line, a retro across all
    // of them. Made on demand rather than by a setup step nobody would know
    // to run, the way a desk makes itself the first time a card needs one.
    if db.project_by_name(name)?.is_none() && name == crate::profile::Config::load()?.current_name() {
        return db.profile_project();
    }
    db.project_named(name)
}

/// A project in the work, for the commands that add to its history.
///
/// A retired project refuses new history at the schema, but a trigger
/// cannot name the project it refused; these commands refuse first, and
/// say which project and since when.
pub(crate) fn working_project(db: &Db, name: &str) -> Result<crate::db::Project> {
    let project = open_project(db, name)?;
    project.ensure_working()?;
    Ok(project)
}

/// What a record with nothing in it says of itself, wherever it is asked.
pub(crate) const NO_PROJECT: &str =
    "No project is recorded yet: `rigger project add <path>` records one, `rigger adopt <root>` every repository under a folder";

/// The same where there may be projects, and none of them is worked on.
pub(crate) const ADD_ONE: &str = "`rigger project add <path>` records one.";

/// How a plan begins, said where there is none.
pub(crate) fn plan_one(project: &str) -> String {
    format!("Plan one: rigger version add {project} v0.1.0 --title \"<what it is>\" --task \"<a piece of it>\"")
}

/// A project named outright, or the one the working directory sits in.
///
/// A hook has no project name to pass: the Stop hook of an assistant is
/// handed a working directory and nothing else. But it runs *in* the
/// project, and the record already knows every project by its path - so the
/// directory is the name, and the hook needs to be told nothing.
///
/// Walks upwards, because a session ends wherever the last command left the
/// shell, which may be a subdirectory of the checkout.
pub(crate) fn project_here(db: &Db, name: Option<&str>) -> Result<crate::db::Project> {
    if let Some(name) = name {
        return open_project(db, name);
    }
    let here = std::env::current_dir().context("cannot read the working directory")?;
    let here = dunce::canonicalize(&here).unwrap_or(here);
    for dir in here.ancestors() {
        if let Some(project) = db.project_by_path(&dir.to_string_lossy())? {
            return Ok(project);
        }
    }
    bail!(
        "no project recorded at {} or above it; name one, or add this directory with `rigger project add`",
        here.display()
    )
}

/// Whole days between a recorded timestamp and now.
pub(crate) fn days_since_utc(timestamp: &str) -> Option<i64> {
    let then: jiff::Timestamp = timestamp.parse().ok()?;
    Some(((jiff::Timestamp::now().as_second() - then.as_second()) / 86_400).max(0))
}

/// A count and its noun, agreed: `1 task`, `2 tasks`. One for the whole
/// binary - three copies of it had drifted, and the project's screen said
/// "1 versions planned" while the packet said "1 version planned".
pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Prints one JSON document on stdout: what `--json` promises of every
/// command.
pub(crate) fn print_json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// A card after a write, as `--json` prints it: the card as it now stands,
/// and the repositories it is worked in.
pub(crate) fn print_card_json(db: &Db, card_id: i64) -> Result<()> {
    let card = db.card(card_id)?.context("the card just written is not in the record")?;
    print_json(&serde_json::json!({ "card": card, "links": db.card_links(card_id)? }))
}

/// A task after a write, as `--json` prints it: a card or a task of a plan.
pub(crate) fn print_task_json(db: &Db, task_id: i64) -> Result<()> {
    let task = db.task_written(task_id)?.context("the task just written is not in the record")?;
    print_json(&serde_json::json!({ "task": task }))
}

/// An event after a write, as `--json` prints it, with whether this write
/// is what put it there or the record already held it.
pub(crate) fn print_event_json(db: &Db, id: Option<i64>, changed: bool) -> Result<()> {
    let event = match id {
        Some(id) => db.event_written(id)?,
        None => None,
    }
    .context("the event just written is not in the record")?;
    print_json(&serde_json::json!({ "event": event, "changed": changed }))
}

/// A project as `project show --json` prints it, read again after a write.
pub(crate) fn print_project_json(db: &Db, name: &str) -> Result<()> {
    let project = db.project_by_name(name)?.context("the project just written is not in the record")?;
    print_json(&as_it_stands(project))
}

/// A project as a reader outside the record takes it: with the gate in force,
/// which is what a release engine compares its own against.
pub(crate) fn as_it_stands(mut project: crate::db::Project) -> crate::db::Project {
    project.gate = crate::gate::stated(&project).map(|gate| gate.command);
    project
}

/// The first line of a body, for a screen with room for one.
pub(crate) fn first_line(text: &str) -> &str {
    text.lines().find(|l| !l.trim().is_empty()).unwrap_or(text).trim()
}
