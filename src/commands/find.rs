//! `rigger find`: searching the record.

use anyhow::{Context, Result};

use crate::commands::open_project;
use crate::db::{self, Db, Narrow};
use crate::paths;
use crate::search;

/// Searches every project's events at once; with no word, lists the newest.
pub(crate) fn find(query: Option<&str>, project: Option<&str>, kinds: &[String], since: Option<&str>, limit: u32, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    // A project that does not exist is a typo, not an empty result: saying
    // "nothing found" would send someone looking for the wrong thing.
    if let Some(name) = project {
        open_project(&db, name)?;
    }
    // Read before the record is asked, so that a day that is not one is
    // refused rather than answered with everything.
    let since = since.map(|s| db::parse_since(s, &db::today())).transpose()?;
    let narrow = Narrow {
        project,
        kinds,
        since: since.as_deref(),
    };
    // A word of blanks is no word: FTS5 cannot parse an empty query, and
    // what was asked is the newest events.
    let query = query.map(str::trim).filter(|q| !q.is_empty());
    let hits = match query {
        Some(query) => {
            use search::Provider as _;
            let provider = search::Fts(&db);
            search::look(&provider, query, &narrow, limit).with_context(|| format!("{query:?} is not a search {} understands", provider.name()))?
        }
        None => search::latest(&db, &narrow, limit)?,
    };

    if json {
        println!("{}", serde_json::to_string_pretty(&hits)?);
        return Ok(());
    }
    if let Some(phrase) = &hits.read_as {
        println!("(read as the phrase {phrase}: FTS5 could not parse the query as it was written)");
    }
    if hits.is_empty() {
        println!("{}", search::nothing_found(query, &narrow));
        if hits.undated > 0 {
            println!("{}", search::left_out(hits.undated));
        }
        return Ok(());
    }
    // Each list is cut at the limit by itself, so each says so where it ends.
    let cut = |shown: usize| {
        if shown as u32 == limit {
            println!("({limit} shown; --limit for more)");
        }
    };
    // The project column is dead weight when the search was for one project.
    let show_project = project.is_none();
    for event in &hits.events {
        print!("{}", search::render_event(event, show_project));
    }
    cut(hits.events.len());
    // Documents under the events, and named: a vision and a decision are
    // different kinds of answer, and one that has to be opened with a
    // second command should say so rather than look like a line of the
    // list above it. The prose of a plan is a third: it is a place in a
    // file and not a document, though the same command opens it.
    let (documents, prose) = hits.texts();
    let mut above = !hits.events.is_empty();
    for (name, docs) in [("Documents", documents), ("Prose in the hubs' own files", prose)] {
        if docs.is_empty() {
            continue;
        }
        if above {
            println!();
        }
        println!("{name}");
        for doc in &docs {
            print!("{}", search::render_document(doc, show_project));
            println!("             {}", search::open_command(doc));
        }
        cut(docs.len());
        above = true;
    }
    if hits.undated > 0 {
        println!("{}", search::left_out(hits.undated));
    }
    if !hits.events.is_empty() {
        println!("{}", search::read_whole());
    }

    Ok(())
}
