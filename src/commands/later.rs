//! `rigger later`: what a project will do one day, with no version of its own.

use anyhow::{Result, bail};

use crate::commands::milestone::condition_state;
use crate::commands::version::names_a_version;
use crate::commands::{open_project, plural, print_json, working_project};
use crate::context;
use crate::db::{self, Change, Db, Later, LaterKind};
use crate::paths;

/// What waits outside the plan, for one project or for all.
pub(crate) fn later_list(project: Option<&str>, kind: Option<LaterKind>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let projects = match project {
        Some(name) => vec![open_project(&db, name)?],
        None => db.projects()?,
    };
    let mut found = Vec::new();
    for project in projects {
        let mut later = db.later(project.id)?;
        later.retain(|one| kind.is_none_or(|kind| one.kind == kind));
        if !later.is_empty() {
            found.push((project.name, later));
        }
    }
    if json {
        let projects: Vec<_> = found
            .iter()
            .map(|(project, later)| serde_json::json!({ "project": project, "later": later }))
            .collect();
        return print_json(&serde_json::json!({ "projects": projects }));
    }
    if found.is_empty() {
        println!("Nothing waits outside the plan.");
        return Ok(());
    }
    for (at, (project, later)) in found.iter().enumerate() {
        if at > 0 {
            println!();
        }
        println!("{project}");
        for one in later {
            print!("{}", block(one));
        }
    }
    Ok(())
}

/// Adds a thing for later, or tasks to one that waits already.
pub(crate) fn later_add(project: &str, title: &str, kind: LaterKind, notes: Option<&str>, tasks: &[String], json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    let (id, change) = db.add_later(project.id, kind, title)?;
    if let Some(notes) = notes {
        db.later_as_written(id, notes, None)?;
    }
    let mut added = 0;
    for task in tasks.iter().map(|task| task.trim()).filter(|task| !task.is_empty()) {
        added += usize::from(db.add_later_task(id, task)?.1 == Change::Added);
    }
    if json {
        return later_json(&db, &project.name, id);
    }
    let title = title.trim();
    let tasks = plural(added, "task", "tasks");
    match change {
        Change::Added => println!("'{title}' waits as {} of {} [{id}], with {tasks}", a(kind), project.name),
        Change::Updated => println!("'{title}' is {} now [{id}]; {tasks} added", a(kind)),
        Change::Unchanged => println!("'{title}' waited already [{id}]; {tasks} added"),
    }
    Ok(())
}

/// Takes a version out of the plan, to wait.
pub(crate) fn later_put(project: &str, version: &str, kind: LaterKind, title: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    let (id, moved) = db.set_aside(project.id, version, kind, title)?;
    if json {
        return later_json(&db, &project.name, id);
    }
    let one = db.later_by_id(id)?;
    println!(
        "{version} of {} waits as {} [{id}]: {}, {} open",
        project.name,
        a(kind),
        one.title,
        plural(one.open(), "task", "tasks")
    );
    for step in &moved {
        println!("{} is now {}", step.from, step.to);
    }
    Ok(())
}

/// Gives a thing that waits its place in the plan.
pub(crate) fn later_plan(id: i64, into: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let one = db.later_by_id(id)?;
    if one.done_at.is_some() {
        bail!("'{}' happened already", one.title);
    }
    let version = match into {
        Some(version) if !names_a_version(version) => bail!("'{version}' is not a version; write it as a tag would be, such as v0.3.0"),
        Some(version) => version.to_string(),
        None => db.free_number(one.project_id, one.kind == LaterKind::Candidate)?,
    };
    let (name, change) = db.bring_in(&one, &version)?;
    if json {
        return print_json(&serde_json::json!({ "id": id, "title": one.title, "version": name, "added": change == Change::Added }));
    }
    match change {
        Change::Added => println!("'{}' is {name} of the plan now, with {}", one.title, plural(one.tasks.len(), "task", "tasks")),
        _ => println!("'{}' went into {name}, with {}", one.title, plural(one.tasks.len(), "task", "tasks")),
    }
    Ok(())
}

/// Puts it at another place among its kind.
pub(crate) fn later_move(id: i64, place: usize, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let one = db.later_by_id(id)?;
    db.move_later(&one, place)?;
    let order: Vec<Later> = db.later(one.project_id)?.into_iter().filter(|other| other.kind == one.kind).collect();
    if json {
        let order: Vec<_> = order.iter().map(|one| serde_json::json!({ "id": one.id, "title": one.title })).collect();
        return print_json(&serde_json::json!({ "kind": one.kind, "order": order }));
    }
    for (at, one) in order.iter().enumerate() {
        println!("{}. {} [{}]", at + 1, one.title, one.id);
    }
    Ok(())
}

/// Says that an event happened, or strikes what nobody will do.
pub(crate) fn later_end(id: i64, happened: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let one = db.later_by_id(id)?;
    let tasks = match happened {
        true => db.later_happened(&one)?,
        false => db.drop_later(&one)?,
    };
    if json {
        return print_json(&serde_json::json!({ "id": id, "title": one.title, "tasks": tasks }));
    }
    let tasks = plural(tasks, "task", "tasks");
    match happened {
        true => println!("Happened: {}, {tasks} closed", one.title),
        false => println!("Struck: {}, with {tasks}", one.title),
    }
    Ok(())
}

/// One of them as a screen shows it: what it is, and its tasks beneath.
fn block(one: &Later) -> String {
    let mut out = format!("  {:<9} {} [{}]\n", one.kind, one.title, one.id);
    if let Some(promise) = &one.promise {
        out.push_str(&format!("            > {promise}\n"));
    }
    for condition in &one.conditions {
        out.push_str(&format!("            {}\n", condition_state(condition)));
    }
    for line in one.notes.iter().flat_map(|notes| notes.lines()).filter(|line| !line.trim().is_empty()) {
        out.push_str(&format!("            {line}\n"));
    }
    for task in one.tasks.iter().filter(|task| db::is_open_status(&task.status)) {
        out.push_str(&format!("            [{}] {}\n", task.id, context::headline(&task.title)));
    }
    out
}

fn later_json(db: &Db, project: &str, id: i64) -> Result<()> {
    print_json(&serde_json::json!({ "project": project, "later": db.later_by_id(id)? }))
}

fn a(kind: LaterKind) -> &'static str {
    match kind {
        LaterKind::Candidate => "a candidate",
        LaterKind::Event => "an event",
        LaterKind::Reserve => "reserve",
    }
}
