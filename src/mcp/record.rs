//! What happened, and what the record says of it: the packet, one event, and
//! the tools that write a new one.

use anyhow::{Context, Result, bail};

use super::call::Call;
use super::plan::card_packet;
use crate::asked::{asked_already, asked_already_lines, place_line};
use crate::commands::ask::due_day;
use crate::commands::note::{in_brackets, what_follows, write_about};
use crate::commands::place::Place;
use crate::commands::session::{at_work, opened_line};
use crate::context;
use crate::db::{AskKind, Asking, Change, Db, Writer};
use crate::lessons::{self, known_already, known_lines};
use crate::why::REASONS;

pub(super) fn context(call: &Call) -> Result<String> {
    if let Some(task) = call.on_task()?.filter(|task| task.is_card()) {
        return card_packet(call, &task.name);
    }
    Ok(context::render(&context::build(call.db, &call.project()?, call.budget())?))
}

pub(super) fn event(call: &Call) -> Result<String> {
    let db = call.db;
    let Some(id) = call.number("id") else {
        bail!("this tool needs an `id`; the packet lists them in brackets");
    };
    let read = lessons::with_the_same(db, vec![context::read(db, id)?])?;
    Ok(read.iter().map(lessons::Read::whole).collect())
}

pub(super) fn record_blocker(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.working()?;
    let Some(whom) = call.said("waits_for").and_then(crate::blocker::WaitsFor::parse) else {
        bail!("say whom it waits for: `waits_for` is `owner` when only the owner can put it right, `service` for a pipeline or a service outside");
    };
    let text = call.text()?;
    let opened = at_work(db, &project.clone().into(), "blocker", Writer::Assistant)?;
    db.record_blocker(project.id, text, whom, "assistant")?;
    let said = format!("Recorded a blocker for {}: {}.\n", project.name, what_follows(whom));
    Ok((said + &opened_line(opened, &project.name)).trim_end().to_string())
}

pub(super) fn record_shipped(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.working()?;
    let Some(tag) = call.said("tag") else {
        bail!("a release is recorded by its tag: give `tag` as v0.23.0");
    };
    let release = call.flag("release");
    let registries: Vec<String> = call.words("registries");
    let opened = at_work(db, &project.clone().into(), "shipped", Writer::Assistant)?;
    let recorded = crate::delivery::record(
        db,
        &project,
        &crate::delivery::Word {
            tag,
            release,
            registries: &registries,
            installed: call.flag("installed"),
            deployed: call.flag("deployed"),
            text: call.said("text"),
        },
    )?;
    let said = format!("{}.\n{}", recorded.sentence(&project.name), opened_line(opened, &project.name));
    Ok(said.trim_end().to_string())
}

pub(super) fn correct(call: &Call) -> Result<String> {
    let Some(id) = call.number("id") else {
        bail!("this tool needs an `id`; the packet lists them in brackets");
    };
    let (options, opens) = (call.words("options"), call.words("opens"));
    let shape = asking(call, &options, &opens)?;
    let text = match call.word("text") {
        None if !shape.is_empty() => None,
        _ => Some(call.text()?),
    };
    let change = crate::commands::note::put_right(call.db, id, text, shape, "assistant")?;
    Ok(format!("{}.", crate::commands::note::corrected_line(call.db, id, change)?))
}

pub(super) fn resolve(call: &Call) -> Result<String> {
    let db = call.db;
    let Some(id) = call.number("id") else {
        bail!("this tool needs an `id`; the packet lists them");
    };
    if call.flag("still") {
        let (stands, whom) = db.still_blocked(id)?;
        let head = crate::context::headline(&stands.body);
        return Ok(format!("Still blocked [{id}]: {head}\n{}.", crate::commands::note::what_follows(whom)));
    }
    if let Some(other) = call.number("into") {
        let question = db.ask_within(id, other)?;
        return Ok(crate::commands::note::said_of_one_within(id, other, &question.body));
    }
    if let Some(day) = call.word("later") {
        let day = crate::db::parse_day(day, &crate::db::today())?;
        let question = db.put_off(id, &day)?;
        return Ok(crate::commands::note::said_of_a_day(id, &day, &question.body));
    }
    let words = call.said("answer");
    let built = call.flag("built");
    let approve = call.flag("approve");
    let option = call.number("option").map(usize::try_from).transpose().context("options are numbered from 1")?;
    let (crate::db::Resolved { kind, body, .. }, answer) = crate::commands::note::settle(db, id, words, option, approve, built)?;
    let first_line = body.lines().next().unwrap_or(&body);
    Ok(match (kind.as_str(), answer) {
        ("question", _) if approve => format!("Approved [{id}]: {first_line}\nIts themes may go into code."),
        ("question", Some(_)) => format!("Answered [{id}]: {first_line}\nThe answer is recorded as a decision."),
        ("question", None) => format!("Closed question [{id}]: {first_line}"),
        ("blocker", _) => format!("Cleared [{id}]: {first_line}"),
        (_, Some(_)) if built => format!("Built [{id}]: {first_line}\nWhat was built is recorded as a change."),
        _ if built => format!("Built [{id}]: {first_line}"),
        _ => format!("Sorted [{id}]: {first_line}"),
    })
}

pub(super) fn principles(call: &Call) -> Result<String> {
    let db = call.db;
    let principles = db.principles()?;
    if principles.is_empty() {
        return Ok("No decision names a principle yet. Name one on the next decision that is an instance of something this line already believes.".to_string());
    }
    let mut out = String::new();
    for (principle, count) in &principles {
        out.push_str(&format!("{principle} ({count})\n"));
    }
    Ok(out)
}

pub(super) fn why_principle(call: &Call) -> Result<String> {
    let db = call.db;
    let Some(principle) = call.said("principle") else {
        bail!("this tool needs a `principle`; `principles` lists them");
    };
    let events = db.on_principle(principle)?;
    if events.is_empty() {
        let known = db.principles()?.into_iter().map(|(n, _)| n).collect::<Vec<_>>().join(", ");
        // Far likelier a synonym than a new principle: the names
        // are typed by hand, months apart, in two languages.
        bail!("nothing stands on '{principle}'; the record knows {known}");
    }
    let mut out = format!("{principle}\n\n");
    for event in &events {
        let day = crate::db::day_of(&event.at);
        out.push_str(&format!("{day} · {} · {}\n{}\n\n", event.project, event.kind, event.body));
    }
    Ok(out)
}

pub(super) fn record(name: &str, call: &Call) -> Result<String> {
    let db = call.db;
    let kind = match name {
        "record_decision" => "decision",
        "record_finding" => "finding",
        "record_pitfall" => "pitfall",
        "record_change" => "change",
        "set_next_step" => "next",
        "ask_owner" => "question",
        "wish" => "wish",
        "record_state" => "state",
        "record_plan" => "plan",
        other => bail!("rigger serves no tool named `{other}`"),
    };
    let text = call.text()?;
    // A principle belongs to a decision and an asker to a wish;
    // both are read before the event is written so that a name
    // that does not resolve refuses the whole call rather than
    // leaving the event recorded and the tie silently missing.
    let principle = match kind {
        "decision" => call.word("principle"),
        _ => None,
    };
    let on_principle = principle.map(|principle| format!(", on the principle '{principle}'")).unwrap_or_default();
    if let Some(task) = call.on_task()? {
        // An id is one digit away from another project's, and the
        // project said beside it is what gives that away.
        if !task.is_card()
            && let Some(name) = call.said("project")
            && name != task.project().name
        {
            bail!("{} is a line of {}'s plan, not of {name}'s", task.name, task.project().name);
        }
        if kind == "question" && task.is_card() {
            return ask_owner(call, &task.place, text);
        }
        let opened = opened_line(at_work(db, &task.place, kind, Writer::Assistant)?, task.place.name());
        let (_, said) = write_about(db, &task, kind, text)?;
        let id = db.event_id_by_body(task.project().id, Some(task.id), kind, text)?;
        if let (Some(principle), Some(id)) = (principle, id) {
            db.name_principle(id, principle)?;
        }
        return recorded(db, id, &format!("{said}{}{on_principle}", in_brackets(id)), &opened);
    }
    if call.said("project").is_none() && (kind == "next" || kind == "plan" || REASONS.contains(&kind)) {
        bail!("this tool needs a `project`, or a `task` it is about");
    }
    let project = call.working()?;
    if kind == "state" {
        db.add_state_line(project.id, &crate::db::today(), text)?;
        return Ok(format!("Added a state line for {}; `rigger export` writes it into the README.", project.name));
    }
    let asker = match kind {
        "wish" => match call.word("from") {
            Some(name) => {
                let asker = db.project_named(name)?;
                asker.ensure_working()?;
                Some(asker)
            }
            None => None,
        },
        _ => None,
    };
    if let Some(asker) = &asker
        && asker.id == project.id
    {
        bail!("{} cannot be the neighbour asking itself for something", asker.name);
    }
    if kind == "question" {
        return ask_owner(call, &project.into(), text);
    }
    let opened = opened_line(at_work(db, &project.clone().into(), kind, Writer::Assistant)?, &project.name);
    db.record_event(project.id, kind, text, &crate::db::now(), "assistant")?;
    let id = db.event_id_by_body(project.id, None, kind, text)?;
    if let Some(id) = id {
        if let Some(principle) = principle {
            db.name_principle(id, principle)?;
        }
        if let Some(asker) = &asker {
            db.name_asker(id, asker.id)?;
            if call.flag("waits") {
                db.mark_waiting(id)?;
            }
        }
    }
    Ok(match (kind, &asker) {
        ("next", _) => format!("The next session for {} starts from this line.", project.name),
        ("wish", Some(asker)) => format!("Recorded a wish for {} from {}{}.", project.name, asker.name, in_brackets(id)),
        _ => recorded(
            db,
            id,
            &format!("Recorded a {kind} for {}{}{on_principle}", project.name, in_brackets(id)),
            &opened,
        )?,
    })
}

/// What a tool answers once something is written down, with what was written
/// about the same before.
fn recorded(db: &Db, id: Option<i64>, said: &str, opened: &str) -> Result<String> {
    let answer = format!("{said}.\n{opened}{}", known_lines(&known_already(db, id)?));
    Ok(answer.trim_end().to_string())
}

/// Asks the owner a question, with the parts of it a tool was given.
fn ask_owner(call: &Call, place: &Place, text: &str) -> Result<String> {
    let (options, opens) = (call.words("options"), call.words("opens"));
    let shape = asking(call, &options, &opens)?;
    let due = due_day(shape.due)?;
    let shape = Asking { due: due.as_deref(), ..shape };
    let (id, change) = call.db.ask(place.on(), text, &shape, "assistant")?;
    let due = due.map(|day| format!(", due {day}")).unwrap_or_default();
    let mut said = format!("Asked the owner [{id}]; it waits in {}'s packet until they answer{due}.\n", place.name());
    said += &place_line(call.db, place.name(), id)?;
    if change == Change::Added {
        said += &asked_already_lines(id, &asked_already(call.db, id)?);
    }
    Ok(said.trim_end().to_string())
}

/// What a call says of a question beside its text. A word that is no kind
/// refuses the whole call, before anything is written.
fn asking<'a>(call: &Call<'a>, options: &'a [String], opens: &'a [String]) -> Result<Asking<'a>> {
    let kind = match call.word("kind") {
        Some(word) => Some(AskKind::parse(word).with_context(|| format!("'{word}' is no kind of question: decide, look, give or check"))?),
        None => None,
    };
    Ok(Asking {
        kind,
        options,
        advice: call.word("advice"),
        opens,
        place: call.word("at"),
        due: call.word("due"),
    })
}
