//! `rigger find` and `rigger why`: searching the record, and the events behind a version or a principle.

use anyhow::{Context, Result, bail};

use crate::commands::{open_project, plural, print_json};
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

/// The work that went into one version.
pub(crate) fn why(project: Option<&str>, version: Option<&str>, principle: Option<&str>, principles: bool, json: bool) -> Result<()> {
    if principles {
        return list_principles(json);
    }
    if let Some(principle) = principle {
        return why_principle(principle, project, json);
    }
    let (Some(project), Some(version)) = (project, version) else {
        bail!("`why` wants a project and a version, or `--principle <name>`; `rigger why --principles` lists the names")
    };
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    let why = search::why(&db, &project, version)?;

    if json {
        println!("{}", serde_json::to_string_pretty(&why)?);
        return Ok(());
    }

    let mut heading = why.version.name.clone();
    if let Some(title) = &why.version.title {
        heading.push_str(&format!(" · {title}"));
    }
    match &why.version.shipped_at {
        Some(on) => println!("{heading} — shipped {on}"),
        None => println!("{heading} — being built"),
    }
    match &why.after {
        Some(before) => println!("the work after {} ({})", before.name, before.shipped_at.as_deref().unwrap_or("undated")),
        None => println!("the work from the start of the record"),
    }
    println!();

    if why.events.is_empty() {
        println!("Nothing was recorded in that window.");
        // Two releases can share a moment - a tag points at a commit, and
        // this line sometimes tags two of them in the same second. Saying so
        // is better than an empty answer that looks like a missing record.
        if let Some(before) = &why.after
            && before.shipped_ts.is_some()
            && before.shipped_ts == why.version.shipped_ts
        {
            println!(
                "{} and {} were tagged in the same second, so no work falls between them.",
                before.name, why.version.name
            );
        }
        return Ok(());
    }
    for event in &why.events {
        print!("{}", search::render_event(event, false));
    }
    println!("{}", search::read_whole());
    Ok(())
}

/// The names the record has used for principles, and how often.
///
/// A vocabulary, not a list to maintain: what makes a name a principle of
/// this profile is that a decision was recorded on it. A list kept beside
/// the decisions would be a second truth, and the one that went stale.
fn list_principles(json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let principles = db.principles()?;
    if json {
        let rows: Vec<serde_json::Value> = principles
            .iter()
            .map(|(name, count)| serde_json::json!({ "principle": name, "decisions": count }))
            .collect();
        return print_json(&rows);
    }
    if principles.is_empty() {
        println!("No decision names a principle yet.");
        println!("`rigger note <project> <text> --kind decision --principle <name>` starts one.");
        return Ok(());
    }
    for (name, count) in &principles {
        println!("{name}  —  {}", plural(*count as usize, "decision", "decisions"));
    }
    Ok(())
}

/// One principle read across the whole line.
///
/// A principle is believed because of what happened, and what happened is
/// spread over eighteen projects: "no users, no compatibility" was arrived
/// at in one product and applied in six. Read one project at a time it
/// looks like six opinions; read as one thread it is something the line
/// learnt, and the thread is what makes it arguable.
fn why_principle(principle: &str, project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    if let Some(name) = project {
        open_project(&db, name)?;
    }
    let mut events = db.on_principle(principle)?;
    if let Some(name) = project {
        events.retain(|e| e.project == name);
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&events)?);
        return Ok(());
    }
    if events.is_empty() {
        println!("Nothing stands on {principle:?} in the record.");
        // A principle nobody has used is far likelier a misspelling than a
        // new one: the names are written by hand, twice, months apart.
        let known = db.principles()?;
        if !known.is_empty() {
            println!();
            println!("The record knows these:");
            for (name, count) in known.iter().take(12) {
                println!("  {name} ({count})");
            }
        }
        return Ok(());
    }
    let projects: std::collections::BTreeSet<&str> = events.iter().map(|e| e.project.as_str()).collect();
    println!("{principle}");
    println!(
        "{} across {}",
        plural(events.len(), "decision", "decisions"),
        plural(projects.len(), "project", "projects")
    );
    println!();
    for event in &events {
        let day = event.at.split('T').next().unwrap_or(&event.at);
        let version = event.version.as_deref().map(|v| format!(" · {v}")).unwrap_or_default();
        println!("{day} · {}{version}", event.project);
        for line in event.body.lines() {
            println!("  {line}");
        }
        println!();
    }
    Ok(())
}
