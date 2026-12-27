//! `rigger note`, `wish`, `resolve` and `event`: an event written into the record, and one read back whole.

use anyhow::{Result, bail};

use crate::blocker::{LOOK_AGAIN_AFTER, WaitsFor};
use crate::commands::task::find_card;
use crate::commands::{plural, print_event_json, print_json, working_project};
use crate::context;
use crate::db;
use crate::db::Db;
use crate::delivery;
use crate::paths;

/// An event written against a card, under the desk.
pub(crate) fn note_on_card(task: &str, kind: &str, text: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    match kind {
        "state" => bail!("a state line belongs to a project's README, not to a card"),
        "blocker" => bail!("a blocker stops a project's tag, and a card has none; write `rigger note <project> --kind blocker`"),
        "shipped" => bail!("a release belongs to a project's versions, not to a card; write `rigger note <project> --kind shipped`"),
        _ => {}
    }
    let card = find_card(&db, task)?;
    let desk = db.desk_project()?;
    let change = db.record_task_event(desk.id, card.id, kind, text, &db::now(), "assistant")?;
    if json {
        let id = db.event_id_by_body(desk.id, Some(card.id), kind, text)?;
        return print_event_json(&db, id, change != db::Change::Unchanged);
    }
    match kind {
        "next" => println!("Set the next step for {}", card.key),
        "plan" => println!("Recorded a step of the plan on {}", card.key),
        _ => println!("Recorded a {kind} on {}", card.key),
    }
    Ok(())
}

/// Records what stops a project's tag and is out of reach.
pub(crate) fn note_blocker(project: &str, text: &str, waits_for: Option<WaitsFor>, json: bool) -> Result<()> {
    let Some(whom) = waits_for else {
        bail!(
            "say whom it waits for: `--waits-for owner` when only the owner can put it right, `--waits-for service` for a pipeline or a service outside, which is looked at again in {}",
            plural(LOOK_AGAIN_AFTER as usize, "day", "days")
        );
    };
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    let change = db.record_blocker(project.id, text, whom, "assistant")?;
    if json {
        let id = db.event_id_by_body(project.id, None, "blocker", text)?;
        return print_event_json(&db, id, change != db::Change::Unchanged);
    }
    println!("Recorded a blocker for {}: {}", project.name, what_follows(whom));
    if change == db::Change::Unchanged {
        println!("  the record already held it");
    }
    Ok(())
}

/// What a blocker does to its project, by whom it waits for.
pub(crate) fn what_follows(whom: WaitsFor) -> String {
    match whom {
        WaitsFor::Owner => "it stands in the owner's inbox, and the project stays out of the queue until it is cleared".to_string(),
        WaitsFor::Service => format!(
            "the project stays out of the queue for {}, then comes back to look again",
            plural(LOOK_AGAIN_AFTER as usize, "day", "days")
        ),
    }
}

/// Records a release as the release engine reports it.
pub(crate) fn note_shipped(project: &str, word: &delivery::Word, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    let recorded = delivery::record(&db, &project, word)?;
    if json {
        return print_json(&serde_json::json!({ "project": project.name, "shipped": recorded }));
    }
    println!("{}", recorded.sentence(&project.name));
    if !recorded.registries.is_empty() {
        println!("  reached {}", recorded.registries.join(", "));
    }
    Ok(())
}

pub(crate) fn note(project: &str, kind: &str, text: &str, principle: Option<&str>, asked_by: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    // A state line is not an event: it is the top of the README's state
    // block, which an export writes from the record.
    if kind == "state" {
        db.add_state_line(project.id, &db::today(), text)?;
        if json {
            return print_json(&serde_json::json!({ "state": { "project": project.name, "day": db::today(), "body": text } }));
        }
        println!("Added a state line for {}; `rigger export` writes it into the README", project.name);
        return Ok(());
    }
    // A principle names what a decision stands on, and only a decision
    // stands on one: a change or a gate run is something that happened, not
    // something believed. Said rather than ignored, because a principle
    // silently dropped is a principle the owner thinks is recorded.
    if principle.is_some() && kind != "decision" {
        bail!("a principle belongs to a decision; this is a {kind}");
    }
    // The neighbour has to exist before the wish is written, so that a
    // typo in the name is a refusal rather than a wish nobody asked for.
    let asker = match asked_by {
        Some(name) => Some(working_project(&db, name)?),
        None => None,
    };
    if let Some(asker) = &asker
        && asker.id == project.id
    {
        bail!("{} cannot be the neighbour asking {} for something", asker.name, project.name);
    }
    let change = db.record_event(project.id, kind, text, &db::now(), "assistant")?;
    if let Some(id) = db.latest_event_id(project.id, kind)? {
        if let Some(principle) = principle {
            db.name_principle(id, principle)?;
        }
        if let Some(asker) = &asker {
            db.name_asker(id, asker.id)?;
        }
    }
    if json {
        let id = db.event_id_by_body(project.id, None, kind, text)?;
        return print_event_json(&db, id, change != db::Change::Unchanged);
    }
    match (kind, &asker) {
        ("wish", Some(asker)) => println!("Recorded a wish for {} from {}", project.name, asker.name),
        ("next", _) => println!("Set the next step for {}; the next session starts from it", project.name),
        _ => println!("Recorded a {kind} for {}", project.name),
    }
    if let Some(principle) = principle {
        println!("  on the principle {principle:?}");
    }
    if change == db::Change::Unchanged {
        println!("  the record already held it");
    }
    Ok(())
}

/// One event whole, by the id the packet printed. Under `--json` it is the
/// event in the form a write prints it, so `note` and this are a pair.
pub(crate) fn show_event(id: i64, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let event = context::read(&db, id)?;
    if json {
        return print_json(&serde_json::json!({ "event": event }));
    }
    print!("{}", context::render_whole(&event));
    Ok(())
}

/// Records a wish, and says when the neighbour's stage is waiting for it.
pub(crate) fn wish(project: &str, text: &str, from: Option<&str>, waits: bool, json: bool) -> Result<()> {
    note(project, "wish", text, None, from, json)?;
    if waits {
        let db = Db::open(&paths::db_path()?)?;
        let project = working_project(&db, project)?;
        if let Some(id) = db.latest_event_id(project.id, "wish")? {
            db.mark_waiting(id)?;
        }
    }
    Ok(())
}

pub(crate) fn resolve(id: i64, answer: Option<&str>, option: Option<usize>, approve: bool, built: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let (db::Resolved { project, kind, body }, answer) = settle(&db, id, answer, option, approve, built)?;
    if json {
        return print_json(&serde_json::json!({
            "resolved": { "id": id, "project": project, "was": kind, "body": body, "answer": answer, "still": false, "put_off_until": null }
        }));
    }
    let head = context::headline(&body);
    match kind.as_str() {
        "question" if approve => println!("Approved [{id}]: {head}"),
        "question" => println!("Answered [{id}]: {head}"),
        "blocker" => println!("Cleared [{id}]: {head}"),
        _ if built => println!("Built [{id}]: {head}"),
        _ => println!("Sorted [{id}]: {head}"),
    }
    if answer.is_some() {
        println!("  the answer is recorded as a decision");
    }
    Ok(())
}

/// Settles what waits: in words, by an option of the question, or by a yes to
/// the mockup it asks about. Returns the answer as it was recorded.
pub(crate) fn settle(db: &Db, id: i64, words: Option<&str>, option: Option<usize>, approve: bool, built: bool) -> Result<(db::Resolved, Option<String>)> {
    let words = words.map(str::trim).filter(|w| !w.is_empty());
    if approve {
        let words = words.unwrap_or("Approved.");
        let (resolved, _) = db.approve_asked(id, words)?;
        return Ok((resolved, Some(words.to_string())));
    }
    let answer = match (option, words) {
        (Some(number), Some(words)) => Some(format!("{}\n\n{words}", db.option_of(id, number)?)),
        (Some(number), None) => Some(db.option_of(id, number)?),
        (None, words) => words.map(str::to_string),
    };
    Ok((db.resolve_event(id, answer.as_deref(), built)?, answer))
}

/// Puts a question out of the inbox until a day, or back into it with today.
pub(crate) fn put_off(id: i64, day: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let day = db::parse_day(day, &db::today())?;
    let db::Resolved { project, kind, body } = db.put_off(id, &day)?;
    if json {
        return print_json(&serde_json::json!({
            "resolved": { "id": id, "project": project, "was": kind, "body": body, "answer": null, "still": false, "put_off_until": day }
        }));
    }
    println!("{}", said_of_a_day(id, &day, &body));
    Ok(())
}

/// What putting a question off until `day` did.
pub(crate) fn said_of_a_day(id: i64, day: &str, body: &str) -> String {
    let head = context::headline(body);
    match day == db::today() {
        true => format!("[{id}] is back in the inbox: {head}"),
        false => format!("Put off [{id}] until {day}: {head}"),
    }
}

/// Says a blocker was looked at and still stands.
pub(crate) fn still_blocked(id: i64, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let (db::Resolved { project, kind, body }, whom) = db.still_blocked(id)?;
    if json {
        return print_json(&serde_json::json!({
            "resolved": { "id": id, "project": project, "was": kind, "body": body, "answer": null, "still": true, "put_off_until": null }
        }));
    }
    println!("Still blocked [{id}]: {}", context::headline(&body));
    println!("  {}", what_follows(whom));
    Ok(())
}
