//! A question being asked, and the ones of its project that wait already.
//!
//! A question the owner has not answered is easily asked again, in other words
//! and after the next version: the list grows, and none of them is answered
//! sooner for it. So whoever asks is told what waits already in the place
//! it is answered in.

use anyhow::Result;

use crate::db::Db;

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
