//! `rigger ask`: a question only the owner can settle.

use anyhow::Result;

use super::{print_event_json, working_project};
use crate::db::{self, Ask, Asking, Change, Db};
use crate::paths;

pub(crate) fn ask(project: &str, text: &str, shape: Asking, due: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    // Read before anything is written, so that a day that is not a day refuses
    // the question rather than leaving it recorded without one.
    let due = due.map(|d| db::parse_day(d, &db::today())).transpose()?;
    let shape = Asking { due: due.as_deref(), ..shape };
    let (id, change) = db.ask(project.id, text, &shape, "assistant")?;
    if json {
        return print_event_json(&db, Some(id), change != Change::Unchanged);
    }
    match change {
        Change::Added => println!("Asked the owner about {} [{id}]; it waits in the inbox until answered", project.name),
        Change::Updated => println!("[{id}] waits in the inbox already, and says more now"),
        _ => println!("[{id}] waits in the inbox already"),
    }
    if let Some(due) = &due {
        println!("  due {due}");
    }
    Ok(())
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
    out
}
