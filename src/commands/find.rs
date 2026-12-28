//! `rigger find`: searching the record.

use std::fmt::Write as _;

use anyhow::{Context, Result};

use crate::commands::doc::text_at;
use crate::commands::{open_project, print_json};
use crate::context;
use crate::db::{self, Db, Narrow};
use crate::fit;
use crate::lessons::Lessons;
use crate::search::{self, Hits, Numbered, Provider as _};

/// Searches every project's events at once; with no word, lists the newest.
pub(crate) fn find(query: Option<&str>, project: Option<&str>, kinds: &[String], since: Option<&str>, limit: u32, whole: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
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
    let mut hits = match query {
        Some(query) => answer(&db, query, narrow, limit)?,
        None => search::latest(&db, &narrow, limit)?,
    };
    // The words the texts are read for: none of a query in the syntax of
    // FTS5, and there the words around the match have to do.
    let words = query.and_then(search::plain_words).unwrap_or_default();
    if whole {
        read_whole(&db, &mut hits, &words)?;
    }
    if json {
        return print_json(&hits);
    }
    print(&db, &hits, query, &narrow, limit, whole)
}

/// The lessons the record was taught more than once: findings and pitfalls met
/// on more than one day, in any project.
pub(crate) fn met_again(project: Option<&str>, kinds: &[String], since: Option<&str>, limit: u32, json: bool) -> Result<()> {
    let db = Db::current()?;
    if let Some(name) = project {
        open_project(&db, name)?;
    }
    let since = since.map(|s| db::parse_since(s, &db::today())).transpose()?;
    let mut lessons = Lessons::of(&db)?.met_again();
    lessons.retain(|lesson| {
        project.is_none_or(|name| lesson.projects.iter().any(|met| met == name))
            && (kinds.is_empty() || kinds.contains(&lesson.last.kind))
            && since.as_deref().is_none_or(|day| lesson.last.day.as_str() >= day)
    });
    let omitted = lessons.len().saturating_sub(limit as usize);
    lessons.truncate(limit as usize);
    if json {
        return print_json(&serde_json::json!({ "lessons": lessons, "omitted": omitted }));
    }
    if lessons.is_empty() {
        println!("No lesson was written down on more than one day.");
        return Ok(());
    }
    let mut out = String::new();
    for lesson in &lessons {
        writeln!(out, "{} times, in {}", lesson.times, lesson.projects.join(", "))?;
        writeln!(out, "  {}", lesson.last.line())?;
        let before: Vec<String> = lesson.before.iter().map(|id| format!("[{id}]")).collect();
        writeln!(out, "  before that {}", before.join(" "))?;
    }
    if omitted > 0 {
        writeln!(out, "({omitted} more; `--limit` shows them)")?;
    }
    print!("{}", fit::list(&out));
    Ok(())
}

/// What answers a query: what says all of it, or else the nearest there is.
fn answer(db: &Db, query: &str, narrow: Narrow, limit: u32) -> Result<Hits> {
    let provider = search::Fts::new(db, narrow);
    let hits = all_of(db, &provider, query, limit)?;
    if hits.says_something() {
        return Ok(hits);
    }
    // Every other command takes the project first, and here it is one more word
    // that its own events do not say.
    let named = match narrow.project {
        None => named_project(db, query)?,
        Some(_) => None,
    };
    let Some((project, rest)) = named else {
        return Ok(search::nearest(&provider, query, limit)?.unwrap_or(hits));
    };
    let provider = search::Fts::new(
        db,
        Narrow {
            project: Some(&project),
            ..narrow
        },
    );
    let mut hits = all_of(db, &provider, &rest, limit)?;
    if !hits.says_something() {
        hits = search::nearest(&provider, &rest, limit)?.unwrap_or(hits);
    }
    hits.read_as = Some(format!("{rest} --project {project}"));
    Ok(hits)
}

/// What says all of a query, and what has the number it is.
fn all_of(db: &Db, provider: &search::Fts, query: &str, limit: u32) -> Result<Hits> {
    let hits = search::look(provider, query, limit).with_context(|| format!("{query:?} is not a search {} understands", provider.name()))?;
    Ok(Hits {
        numbered: Numbered::read(db, query)?,
        ..hits
    })
}

/// The project whose name is among the words, and the words beside it.
fn named_project(db: &Db, query: &str) -> Result<Option<(String, String)>> {
    let Some(words) = search::plain_words(query).filter(|words| words.len() > 1) else {
        return Ok(None);
    };
    for (at, word) in words.iter().enumerate() {
        if let Some(project) = db.project_by_name(word)? {
            let rest: Vec<&str> = words.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, word)| *word).collect();
            return Ok(Some((project.name, rest.join(" "))));
        }
    }
    Ok(None)
}

/// Puts the whole of what was found in place of the words around the match:
/// of an event its text, of a document or a piece of prose the passages that
/// say it - a vision is a hundred lines, and three of them were asked for.
fn read_whole(db: &Db, hits: &mut Hits, words: &[&str]) -> Result<()> {
    for event in &mut hits.events {
        event.body = context::read(db, event.id)?.body;
    }
    let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    for doc in &mut hits.documents {
        if words.is_empty() {
            continue;
        }
        let said = crate::passage::about(&text_at(db, &doc.project, &doc.slug)?, &words);
        if !said.is_empty() {
            doc.snippet = said;
        }
    }
    Ok(())
}

fn print(db: &Db, hits: &Hits, query: Option<&str>, narrow: &Narrow, limit: u32, whole: bool) -> Result<()> {
    let text = printed(db, hits, query, narrow, limit, whole)?;
    // What is read whole has been fitted already, by its answers.
    print!("{}", if whole { text } else { fit::list(&text) });
    Ok(())
}

fn printed(db: &Db, hits: &Hits, query: Option<&str>, narrow: &Narrow, limit: u32, whole: bool) -> Result<String> {
    let mut out = String::new();
    match &hits.read_as {
        Some(phrase) if phrase.starts_with('"') => {
            writeln!(out, "(read as the phrase {phrase}: FTS5 could not parse the query as it was written)")?;
        }
        Some(command) => writeln!(out, "(read as `rigger find {command}`: nothing says the name beside the words)")?,
        None => {}
    }
    if let Some(numbered) = &hits.numbered {
        if let Some(event) = &numbered.event {
            writeln!(
                out,
                "Event {0} of {1} is {2}: `rigger event {0}` reads it whole.",
                event.id, event.project, event.kind
            )?;
        }
        if let Some(task) = &numbered.task {
            writeln!(out, "Task {} of {} is {}: {}", task.id, task.project, task.status, task.title)?;
        }
        if hits.is_empty() {
            return Ok(out);
        }
        writeln!(out)?;
    }
    if hits.is_empty() || hits.nearest.is_some() {
        writeln!(out, "{}", search::nothing_found(query, narrow))?;
        if let Some(nearest) = hits.nearest.as_ref().map(search::how_near).filter(|said| !said.is_empty()) {
            writeln!(out, "{nearest}")?;
        }
    }
    if hits.is_empty() {
        if query.is_some() {
            writeln!(out, "{}", search::try_other_words())?;
        }
        if hits.undated > 0 {
            writeln!(out, "{}", search::left_out(hits.undated))?;
        }
        return Ok(out);
    }
    // Each list is cut at the limit by itself, so each says so where it ends.
    let cut = |shown: usize| match shown as u32 == limit {
        true => format!("({limit} shown; --limit for more)\n"),
        false => String::new(),
    };
    // The project column is dead weight when the search was for one project.
    let show_project = narrow.project.is_none();
    if whole {
        out.push_str(&read_out(db, hits)?);
        out.push_str(&cut(hits.events.len().max(hits.documents.len())));
        if hits.undated > 0 {
            writeln!(out, "{}", search::left_out(hits.undated))?;
        }
        return Ok(out);
    }
    for event in &hits.events {
        write!(out, "{}", search::render_event(event, show_project))?;
    }
    out.push_str(&cut(hits.events.len()));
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
            writeln!(out)?;
        }
        writeln!(out, "{name}")?;
        for doc in &docs {
            write!(out, "{}", search::render_document(doc, show_project))?;
            writeln!(out, "             {}", search::open_command(doc))?;
        }
        out.push_str(&cut(docs.len()));
        above = true;
    }
    if hits.undated > 0 {
        writeln!(out, "{}", search::left_out(hits.undated))?;
    }
    if !hits.events.is_empty() {
        writeln!(out, "{}", search::read_whole())?;
    }

    Ok(out)
}

/// Everything found, read whole: the events, and under them the texts, each
/// with the command that opens it.
fn read_out(db: &Db, hits: &Hits) -> Result<String> {
    let events = hits.events.iter().map(|event| Ok(context::render_whole(&context::read(db, event.id)?)));
    let mut answers = events.collect::<Result<Vec<String>>>()?;
    let (documents, prose) = hits.texts();
    let texts = documents.iter().chain(&prose);
    let commands: Vec<String> = texts.clone().map(|doc| search::open_command(doc)).collect();
    answers.extend(
        texts
            .zip(&commands)
            .map(|(doc, open)| format!("{} · {open}\n\n{}\n", doc.project, doc.snippet.trim_end())),
    );
    let rest = |shown: usize| {
        let ids: Vec<String> = hits.events.iter().skip(shown).map(|event| event.id.to_string()).collect();
        let events = (!ids.is_empty()).then(|| format!("rigger event {}", ids.join(" ")));
        let texts = commands.iter().skip(shown.saturating_sub(hits.events.len())).cloned();
        events.into_iter().chain(texts).collect::<Vec<_>>().join("`, `")
    };
    Ok(fit::several(&answers, "\n", rest))
}
