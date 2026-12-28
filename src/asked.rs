//! A question being asked, and the ones of its project that wait already.
//!
//! A question the owner has not answered is easily asked again, in other words
//! and after the next version: the list grows, and none of them is answered
//! sooner for it. So whoever asks is told what waits already, by the words the
//! questions share and by the place they are answered in.

use anyhow::Result;

use crate::alike::{ABOUT, Texts};
use crate::context::headline;
use crate::db::{Db, day_of};
use crate::lessons::Known;

/// What tells which words are rare: everything asked and decided.
const KINDS: [&str; 3] = ["question", "answered", "decision"];

/// How many open questions are named beside a new one.
const NAMED: usize = 3;

/// The open questions of the same project that are about the same thing, the
/// nearest first.
pub fn asked_already(db: &Db, id: i64) -> Result<Vec<Known>> {
    let said = db.events_said(&KINDS)?;
    let Some(this) = said.iter().find(|event| event.id == id) else {
        return Ok(Vec::new());
    };
    let texts = Texts::new(said.iter().enumerate().map(|(at, event)| (at, event.body.as_str())));
    let near = texts.nearest(&this.body, ABOUT).into_iter().map(|(at, _)| &said[at]);
    let open = near.filter(|event| event.id != id && event.project == this.project && event.kind == "question");
    let known = |event: &crate::db::EventText| Known {
        id: event.id,
        project: event.project.clone(),
        kind: event.kind.clone(),
        day: day_of(&event.created_at),
        says: headline(&event.body),
    };
    Ok(open.take(NAMED).map(known).collect())
}

/// Says that what was just asked waits already, and how two become one.
pub fn asked_already_lines(id: i64, known: &[Known]) -> String {
    let Some(first) = known.first() else {
        return String::new();
    };
    let lines: String = known.iter().map(|one| format!("  {}\n", one.line())).collect();
    format!(
        "  asked already, and waiting still:\n{lines}  one question is answered sooner than two: `rigger correct {} -` \
         puts it all into one, and `rigger resolve {id} --into {}` closes the other\n",
        first.id, first.id
    )
}

/// Where a question can be answered, and what else of its project waits there;
/// for a place nothing waits in yet, the ones there are.
pub fn place_line(db: &Db, project: &str, id: i64) -> Result<String> {
    let Some(place) = db.ask_of(id)?.place else {
        return Ok(String::new());
    };
    let places = db.places()?;
    let here = places.iter().find(|known| known.name == place);
    let all = here.map(|known| known.waiting.as_slice()).unwrap_or_default();
    let beside: Vec<String> = all
        .iter()
        .filter(|(name, other)| name == project && *other != id)
        .map(|(_, other)| format!("[{other}]"))
        .collect();
    let others: Vec<&str> = places.iter().map(|known| known.name.as_str()).filter(|name| *name != place).collect();
    Ok(match (beside.is_empty(), all.len() > 1, others.is_empty()) {
        (false, ..) => format!("  at {place}, where {project} waits already with {}\n", beside.join(", ")),
        (true, true, _) | (true, false, true) => format!("  at {place}\n"),
        (true, false, false) => format!("  at {place}, where nothing waited; the other places are {}\n", others.join(", ")),
    })
}
