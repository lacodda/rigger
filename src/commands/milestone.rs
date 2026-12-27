//! `rigger milestone`: what a major version promises, and when it is ready.

use anyhow::Result;

use super::version::version_show;
use super::{open_project, print_json, working_project};
use crate::db::Db;
use crate::paths;

pub(crate) fn milestone_set(project: &str, version: &str, promise: Option<&str>, conditions: &[String], json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    let id = db.version_id_of(project.id, version)?;
    if let Some(promise) = promise {
        db.set_promise(id, promise)?;
    }
    for condition in conditions {
        db.add_condition(id, condition)?;
    }
    if json {
        return print_json(&serde_json::json!({ "project": project.name, "version": version, "milestone": db.milestone(id)? }));
    }
    version_show(&project.name, Some(version), false)
}

pub(crate) fn milestone_met(id: i64, not: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let (condition, news) = db.meet_condition(id, !not)?;
    if json {
        return print_json(&serde_json::json!({ "condition": condition, "changed": news }));
    }
    println!("{}", met_line(&condition, news));
    Ok(())
}

/// A condition in a list: its id, whether it is met and since when, its words.
pub(crate) fn condition_state(condition: &crate::db::Condition) -> String {
    let day = condition.met_at.as_deref().and_then(|at| at.split('T').next());
    let met = day.map_or("not yet".to_string(), |day| format!("met on {day}"));
    format!("[{}] {met:<17} {}", condition.id, condition.text)
}

/// What saying a condition is met did, in the same words for a person and an
/// assistant.
pub(crate) fn met_line(condition: &crate::db::Condition, news: bool) -> String {
    let said = match (condition.met_at.is_some(), news) {
        (true, true) => "Met",
        (true, false) => "Met already",
        (false, true) => "Not met after all",
        (false, false) => "Not met yet, as it was",
    };
    format!("{said}: {}", condition.text)
}

pub(crate) fn milestone_drop(id: i64, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let text = db.drop_condition(id)?;
    if json {
        return print_json(&serde_json::json!({ "id": id, "text": text }));
    }
    println!("No longer a condition: {text}");
    Ok(())
}

pub(crate) fn milestone_alpha(project: &str, version: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = match version {
        Some(_) => working_project(&db, project)?,
        None => open_project(&db, project)?,
    };
    let id = version.map(|version| db.version_id_of(project.id, version)).transpose()?;
    let changed = db.set_alpha(project.id, id)?;
    let alpha = db.plan_now(project.id)?.alpha;
    if json {
        let alpha = alpha.map(|stage| serde_json::json!({ "version": stage.version, "title": stage.title }));
        return print_json(&serde_json::json!({ "project": project.name, "alpha": alpha, "changed": changed }));
    }
    match (alpha, changed) {
        (Some(stage), true) => println!("{} builds {} as its alpha, beside the stable line", project.name, stage.version),
        (Some(stage), false) => println!("{} is the alpha of {} already", stage.version, project.name),
        (None, true) => println!("{} has no alpha any more", project.name),
        (None, false) => println!("{} has no alpha", project.name),
    }
    Ok(())
}
