//! `rigger ask`: a question only the owner can settle.

use anyhow::{Context, Result};

use super::{place, print_json};
use crate::asked::{asked_already, asked_already_lines, place_line};
use crate::db::{self, Ask, Asking, Change, Db};

pub(crate) fn ask(project: &str, text: &str, shape: Asking, json: bool) -> Result<()> {
    let db = Db::current()?;
    let place = place::named(&db, project)?;
    place.project.ensure_working()?;
    let due = due_day(shape.due)?;
    let shape = Asking { due: due.as_deref(), ..shape };
    let (id, change) = db.ask(place.on(), text, &shape, "assistant")?;
    let known = match change {
        Change::Added => asked_already(&db, id)?,
        _ => Vec::new(),
    };
    if json {
        let event = db.event_written(id)?.context("the question just asked is not in the record")?;
        return print_json(&serde_json::json!({ "event": event, "changed": change != Change::Unchanged, "known": known }));
    }
    match change {
        Change::Added => println!("Asked the owner about {} [{id}]; it waits in the inbox until answered", place.name()),
        Change::Updated => println!("[{id}] waits in the inbox already, and says more now"),
        _ => println!("[{id}] waits in the inbox already"),
    }
    if let Some(due) = due.filter(|day| !day.is_empty()) {
        println!("  due {due}");
    }
    print!("{}{}", place_line(&db, place.name(), id)?, asked_already_lines(id, &known));
    Ok(())
}

/// The day an answer is needed by, as it was typed; an empty one takes the day
/// off. Read before anything is written, so that a day that is not a day
/// refuses the whole.
pub(crate) fn due_day(typed: Option<&str>) -> Result<Option<String>> {
    match typed {
        Some(day) if day.trim().is_empty() => Ok(Some(String::new())),
        Some(day) => db::parse_day(day, &db::today()).map(Some),
        None => Ok(None),
    }
}

/// The parts of a question as lines under it: the options by their numbers,
/// then the advice, then what an answer opens.
pub(crate) fn ask_lines(ask: &Ask) -> Vec<String> {
    let mut out = Vec::new();
    if !ask.options.is_empty() {
        let numbered: Vec<String> = ask.options.iter().enumerate().map(|(at, option)| format!("{}. {option}", at + 1)).collect();
        out.push(numbered.join("  "));
    }
    if let Some(advice) = &ask.advice {
        out.push(format!("advice: {advice}"));
    }
    if !ask.opens.is_empty() {
        out.push(format!("opens: {}", ask.opens.join("; ")));
    }
    if !ask.also_asks.is_empty() {
        let ids: Vec<String> = ask.also_asks.iter().map(|id| format!("[{id}]")).collect();
        out.push(format!("asks what {} asked", ids.join(", ")));
    }
    out
}
