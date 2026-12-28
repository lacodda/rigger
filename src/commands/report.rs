//! `rigger session report` and `rigger session recall`: what a conversation has
//! done, and what it is in the middle of.

use anyhow::Result;

use crate::commands::{place, print_json};
use crate::db::{self, Db, Stretch};
use crate::{fit, hook, report};

/// Says what a conversation has done, over all its sittings and projects.
///
/// Outside an assistant there is no conversation to ask about, so it is what
/// everybody has done, from today on unless another day is named.
pub(crate) fn session_report(project: Option<&str>, since: Option<&str>, all: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let only = project.map(|name| place::named(&db, name)).transpose()?;
    let conversation = db::conversation().filter(|_| !all);
    let from = match since {
        Some(day) => Some(db::parse_since(day, &db::today())?),
        None if conversation.is_none() => Some(db::today()),
        None => None,
    };
    let unknown = match &conversation {
        Some(id) => !db.knows_conversation(id)?,
        None => false,
    };
    let report = report::of(&db, &Stretch { conversation, from }, only.map(|place| place.on()))?;
    if json {
        return print_json(&report);
    }
    if unknown {
        println!("No session of this conversation is in the record. `--all` tells of everybody's work.");
        return Ok(());
    }
    print!("{}", fit::list(&report::render(&report)));
    Ok(())
}

/// Says what a conversation is in the middle of. A hook hands over whose it is;
/// by hand it is this one.
///
/// The hook fires in every conversation, and most are about something else: of
/// those nothing is said.
pub(crate) fn session_recall(input: Option<&str>, json: bool) -> Result<()> {
    let asked = input.and_then(hook::began);
    if asked.as_ref().is_some_and(|began| began.anew) {
        return Ok(());
    }
    let hooked = asked.is_some();
    let Some(conversation) = asked.map(|began| began.conversation).or_else(db::conversation) else {
        if json {
            return print_json(&serde_json::Value::Null);
        }
        println!("This is not a conversation of an assistant that says which one it is.");
        return Ok(());
    };
    let db = Db::current()?;
    let recall = report::recall(&db, &conversation)?;
    if json {
        return print_json(&recall);
    }
    match recall {
        Some(recall) => print!("{}", report::render_recall(&recall)),
        None if hooked => {}
        None => println!("No session of this conversation is in the record."),
    }
    Ok(())
}
