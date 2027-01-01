//! `rigger note`, `wish`, `resolve` and `event`: an event written into the record, and one read back whole.

use anyhow::{Result, bail};

use crate::blocker::{LOOK_AGAIN_AFTER, WaitsFor};
use crate::card::Card;
use crate::commands::ask::due_day;
use crate::commands::place::{self, Place};
use crate::commands::session::{at_work, opened_line};
use crate::commands::{plural, print_event_json, print_json, working_project};
use crate::context;
use crate::db;
use crate::db::{Asking, Db, Writer};
use crate::delivery;
use crate::fit;
use crate::lessons::{self, Known, Read, known_already, known_lines};
use crate::show::trim_to;
use crate::why::REASONS;

/// What an event is written about when it is not a project: a card, which the
/// desk holds, or a line of a project's plan.
pub(crate) struct About {
    /// The card, or the project whose plan the line is in.
    pub(crate) place: Place,
    pub(crate) id: i64,
    /// A card's key, or a line's id and title: an id is copied, and the wrong
    /// one has to be seen.
    pub(crate) name: String,
}

impl About {
    fn of_card(place: Place, card: &Card) -> About {
        About {
            id: card.id,
            name: card.key.clone(),
            place,
        }
    }

    pub(crate) fn is_card(&self) -> bool {
        self.place.card.is_some()
    }

    pub(crate) fn project(&self) -> &db::Project {
        &self.place.project
    }
}

pub(crate) fn about(db: &Db, task: &str) -> Result<About> {
    if let Some(card) = db.card_by_ref(task)? {
        return Ok(About::of_card(place::on_the_desk(db, card.clone())?, &card));
    }
    let line = task.trim().trim_matches(['[', ']']).parse::<i64>();
    let Some(line) = line.ok().map(|id| db.task_facts(id)).transpose()?.flatten() else {
        bail!("no task named '{task}'; a card's key, or the id `rigger version show` lists");
    };
    Ok(About {
        place: db.project_of_task(line.id)?.into(),
        id: line.id,
        name: format!("[{}] {}", line.id, trim_to(&line.title, 80)),
    })
}

/// Writes an event about a card or a line of a plan, and says what was
/// written.
pub(crate) fn write_about(db: &Db, about: &About, kind: &str, text: &str) -> Result<(db::Change, String)> {
    match kind {
        "state" => bail!("a state line belongs to a project's README, not to a task"),
        "blocker" => bail!("a blocker stops a project's tag, not a task; write `rigger note <project> --kind blocker`"),
        "shipped" => bail!("a release belongs to a project's versions, not to a task; write `rigger note <project> --kind shipped`"),
        "next" | "plan" if about.is_card() => {}
        reason if REASONS.contains(&reason) => {}
        _ if about.is_card() => {
            bail!("a card takes a decision, a finding, a pitfall, a change, a step of its plan or a next step; `{kind}` is not one of them")
        }
        _ => bail!("a line of a plan takes a decision, a finding, a pitfall or a change; `{kind}` is not one of them"),
    }
    about.project().ensure_working()?;
    let change = db.record_task_event(about.project().id, about.id, kind, text, &db::now(), "assistant")?;
    // Something is known of it now that was not: it is begun.
    if about.place.card.as_ref().is_some_and(|card| card.status == "new") && REASONS.contains(&kind) {
        db.set_task_status(about.project().id, about.id, "active")?;
    }
    let said = match kind {
        "next" => format!("Set the next step for {}", about.name),
        "plan" => format!("Recorded a step of the plan on {}", about.name),
        _ if about.is_card() => format!("Recorded a {kind} on {}", about.name),
        _ => format!("Recorded a {kind} for {} about {}", about.project().name, about.name),
    };
    Ok((change, said))
}

pub(crate) fn note_on_task(task: &str, kind: &str, text: &str, principle: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    if principle.is_some() && kind != "decision" {
        bail!("a principle belongs to a decision; this is a {kind}");
    }
    let about = about(&db, task)?;
    let opened = at_work(&db, &about.place, kind, Writer::of_command())?;
    let (change, said) = write_about(&db, &about, kind, text)?;
    let id = db.event_id_by_body(about.project().id, Some(about.id), kind, text)?;
    if let (Some(id), Some(principle)) = (id, principle) {
        db.name_principle(id, principle)?;
    }
    let known = known_already(&db, id)?;
    if json {
        return print_note_json(&db, id, change, &known);
    }
    println!("{said}{}", in_brackets(id));
    if let Some(principle) = principle {
        println!("  on the principle {principle:?}");
    }
    print!("{}", opened_line(opened, about.place.name()));
    print!("{}", known_lines(&known));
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
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let opened = at_work(&db, &project.clone().into(), "blocker", Writer::of_command())?;
    let change = db.record_blocker(project.id, text, whom, "assistant")?;
    if json {
        let id = db.event_id_by_body(project.id, None, "blocker", text)?;
        return print_event_json(&db, id, change != db::Change::Unchanged);
    }
    println!("Recorded a blocker for {}: {}", project.name, what_follows(whom));
    print!("{}", opened_line(opened, &project.name));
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
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let opened = at_work(&db, &project.clone().into(), "shipped", Writer::of_command())?;
    let recorded = delivery::record(&db, &project, word)?;
    if json {
        return print_json(&serde_json::json!({ "project": project.name, "shipped": recorded }));
    }
    println!("{}", recorded.sentence(&project.name));
    print!("{}", opened_line(opened, &project.name));
    if !recorded.registries.is_empty() {
        println!("  reached {}", recorded.registries.join(", "));
    }
    Ok(())
}

pub(crate) fn note(project: &str, kind: &str, text: &str, principle: Option<&str>, asked_by: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let place = place::named(&db, project)?;
    if let Some(card) = &place.card {
        return note_on_task(&card.key, kind, text, principle, json);
    }
    place.project.ensure_working()?;
    let project = &place.project;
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
    let opened = at_work(&db, &place, kind, Writer::of_command())?;
    let change = db.record_event(project.id, kind, text, &db::now(), "assistant")?;
    if let Some(id) = db.event_id_by_body(project.id, None, kind, text)? {
        if let Some(principle) = principle {
            db.name_principle(id, principle)?;
        }
        if let Some(asker) = &asker {
            db.name_asker(id, asker.id)?;
        }
    }
    let id = db.event_id_by_body(project.id, None, kind, text)?;
    let known = known_already(&db, id)?;
    if json {
        return print_note_json(&db, id, change, &known);
    }
    match (kind, &asker) {
        ("wish", Some(asker)) => println!("Recorded a wish for {} from {}{}", project.name, asker.name, in_brackets(id)),
        ("next", _) => println!("Set the next step for {}; the next session starts from it", project.name),
        _ => println!("Recorded a {kind} for {}{}", project.name, in_brackets(id)),
    }
    if let Some(principle) = principle {
        println!("  on the principle {principle:?}");
    }
    if change == db::Change::Unchanged {
        println!("  the record already held it");
    }
    print!("{}", opened_line(opened, &project.name));
    print!("{}", known_lines(&known));
    Ok(())
}

/// The id a thing was recorded under, after what says that it was.
pub(crate) fn in_brackets(id: Option<i64>) -> String {
    id.map(|id| format!(" [{id}]")).unwrap_or_default()
}

/// A note as `--json` prints it: the event, and what the record had already
/// that says the same.
fn print_note_json(db: &Db, id: Option<i64>, change: db::Change, known: &[Known]) -> Result<()> {
    let event = id.map(|id| context::read(db, id)).transpose()?;
    print_json(&serde_json::json!({ "event": event, "changed": change != db::Change::Unchanged, "known": known }))
}

/// One event whole, by the id the packet printed. Under `--json` it is the
/// event in the form a write prints it, so `note` and this are a pair.
pub(crate) fn show_events(ids: &[i64], json: bool) -> Result<()> {
    let db = Db::current()?;
    let events = ids.iter().map(|id| context::read(&db, *id)).collect::<Result<Vec<_>>>()?;
    let events = lessons::with_the_same(&db, events)?;
    if json {
        return print_json(&match events.as_slice() {
            [event] => serde_json::json!({ "event": event }),
            several => serde_json::json!({ "events": several }),
        });
    }
    let events: Vec<String> = events.iter().map(Read::whole).collect();
    let rest = |shown: usize| format!("rigger event {}", ids[shown..].iter().map(i64::to_string).collect::<Vec<_>>().join(" "));
    print!("{}", fit::several(&events, "\n", rest));
    Ok(())
}

/// Gives an event the words that are true.
pub(crate) fn correct(id: i64, text: Option<&str>, shape: Asking, json: bool) -> Result<()> {
    let db = Db::current()?;
    let change = put_right(&db, id, text, shape, "owner")?;
    if json {
        return print_event_json(&db, Some(id), change != db::Change::Unchanged);
    }
    println!("{}.", corrected_line(&db, id, change)?);
    Ok(())
}

/// Puts right the words of an event, or what an open question says beside
/// them, or both.
pub(crate) fn put_right(db: &Db, id: i64, text: Option<&str>, shape: Asking, author: &str) -> Result<db::Change> {
    let due = due_day(shape.due)?;
    let shape = Asking { due: due.as_deref(), ..shape };
    let parts = match shape.is_empty() {
        true => db::Change::Unchanged,
        false => db.correct_question(id, &shape, author)?,
    };
    let words = match text {
        Some(text) => db.correct_event(id, text, author)?,
        None => db::Change::Unchanged,
    };
    Ok(if words == db::Change::Unchanged { parts } else { words })
}

/// Closes a question that is asked in another one now.
pub(crate) fn ask_within(id: i64, other: i64, json: bool) -> Result<()> {
    let db = Db::current()?;
    let db::Resolved { project, kind, body } = db.ask_within(id, other)?;
    if json {
        return print_json(&serde_json::json!({
            "resolved": { "id": id, "project": project, "was": kind, "body": body, "answer": null, "still": false, "put_off_until": null, "asked_in": other }
        }));
    }
    println!("{}", said_of_one_within(id, other, &body));
    Ok(())
}

pub(crate) fn said_of_one_within(id: i64, other: i64, body: &str) -> String {
    format!(
        "Asked in [{other}] now: [{id}] {}\n  the answer to that one is its answer too",
        context::headline(body)
    )
}

/// What is said of an event put right.
pub(crate) fn corrected_line(db: &Db, id: i64, change: db::Change) -> Result<String> {
    let event = context::read(db, id)?;
    Ok(match change {
        db::Change::Unchanged => format!("[{id}] of {} says that already", event.project),
        _ => format!("Corrected [{id}] of {}; what it said before is kept under it", event.project),
    })
}

/// Records a wish, and says when the neighbour's stage is waiting for it.
pub(crate) fn wish(project: &str, text: &str, from: Option<&str>, waits: bool, json: bool) -> Result<()> {
    note(project, "wish", text, None, from, json)?;
    if waits {
        let db = Db::current()?;
        let project = working_project(&db, project)?;
        if let Some(id) = db.event_id_by_body(project.id, None, "wish", text)? {
            db.mark_waiting(id)?;
        }
    }
    Ok(())
}

pub(crate) fn resolve(id: i64, answer: Option<&str>, option: Option<usize>, approve: bool, built: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let (db::Resolved { project, kind, body }, answer) = settle(&db, id, answer, option, approve, built)?;
    if json {
        return print_json(&serde_json::json!({
            "resolved": { "id": id, "project": project, "was": kind, "body": body, "answer": answer, "still": false, "put_off_until": null, "asked_in": null }
        }));
    }
    let head = context::headline(&body);
    match kind.as_str() {
        "question" if approve => println!("Approved [{id}]: {head}"),
        "question" => println!("Answered [{id}]: {head}"),
        "blocker" => println!("Cleared [{id}]: {head}"),
        "answer" => println!("Taken up [{id}]: {head}"),
        _ if built => println!("Built [{id}]: {head}"),
        _ => println!("Sorted [{id}]: {head}"),
    }
    match answer {
        Some(_) if kind == "answer" => println!("  what was done is recorded as a change"),
        Some(_) if built => println!("  what was built is recorded as a change"),
        Some(_) => println!("  the answer is recorded as a decision"),
        None => {}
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
    let db = Db::current()?;
    let day = db::parse_day(day, &db::today())?;
    let db::Resolved { project, kind, body } = db.put_off(id, &day)?;
    if json {
        return print_json(&serde_json::json!({
            "resolved": { "id": id, "project": project, "was": kind, "body": body, "answer": null, "still": false, "put_off_until": day, "asked_in": null }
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
    let db = Db::current()?;
    let (db::Resolved { project, kind, body }, whom) = db.still_blocked(id)?;
    if json {
        return print_json(&serde_json::json!({
            "resolved": { "id": id, "project": project, "was": kind, "body": body, "answer": null, "still": true, "put_off_until": null, "asked_in": null }
        }));
    }
    println!("Still blocked [{id}]: {}", context::headline(&body));
    println!("  {}", what_follows(whom));
    Ok(())
}
