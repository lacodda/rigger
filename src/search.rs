//! Asking the record questions: where was this decided, and why is it so.
//!
//! The record has been accumulating for as long as the line has - by the
//! time this arrived, nine hundred events. That is past the point where
//! anyone remembers where a thing was settled, and re-deciding something the
//! line already argued through is the expensive kind of forgetting.
//!
//! Two questions, then. `find` answers "where did we say this?" across every
//! project at once. `why` answers "what led to this release?" - and it can,
//! without anyone having tagged events by version, because a version is
//! bounded by the release before it.

use anyhow::{Result, bail};
use serde::Serialize;

use crate::db::{Db, Found, FoundDoc, Narrow, VersionFacts};
use crate::prose;

/// Where a search gets its answers.
///
/// FTS5 matches words. The question a person actually asks the record,
/// "where did we settle this?", is about meaning: the decision that answers
/// it may not contain the word that was typed. nooma, the line's own
/// semantic index, is the answer to that, and it is built as a crate for
/// exactly this kind of consumer.
///
/// It is not written yet, so this is the seam and not the feature. The
/// same arrangement scheda uses: name the trait now, implement the one
/// provider that exists, and the second one drops in without every caller
/// learning about it. FTS5 stays whatever else arrives - it is exact where
/// meaning is fuzzy, and a search for an error message or a version number
/// wants exactly that.
pub trait Provider {
    /// What the provider is called, for saying which one answered.
    fn name(&self) -> &'static str;
    fn events(&self, query: &str, narrow: &Narrow, limit: u32) -> Result<Vec<Found>>;
    fn documents(&self, query: &str, narrow: &Narrow, limit: u32) -> Result<Vec<FoundDoc>>;
    /// The prose of the files a hub is written from.
    fn prose(&self, query: &str, narrow: &Narrow, limit: u32) -> Result<prose::Matches>;
}

/// The provider that ships: SQLite's own full-text index.
pub struct Fts<'a>(pub &'a Db);

impl Provider for Fts<'_> {
    fn name(&self) -> &'static str {
        "fts5"
    }

    fn events(&self, query: &str, narrow: &Narrow, limit: u32) -> Result<Vec<Found>> {
        self.0.find_events(&as_fts_query(query), narrow, limit)
    }

    fn documents(&self, query: &str, narrow: &Narrow, limit: u32) -> Result<Vec<FoundDoc>> {
        self.0.find_documents(&as_fts_query(query), narrow.project, narrow.since, limit)
    }

    fn prose(&self, query: &str, narrow: &Narrow, limit: u32) -> Result<prose::Matches> {
        prose::search(self.0, &as_fts_query(query), narrow, limit)
    }
}

/// Everything one search turned up.
#[derive(Debug, Serialize)]
pub struct Hits {
    pub events: Vec<Found>,
    /// The documents, best first, and after them the pieces of prose, best
    /// first: the order `doc list` has them in. The two are weighed over
    /// different texts, so a score of one says nothing beside a score of the
    /// other, and shuffling them together would be a ranking nobody made.
    pub documents: Vec<FoundDoc>,
    /// How many pieces of prose matched and are left out by the day asked
    /// for, because the record does not know theirs. An answer that kept
    /// quiet about them would read as "nothing there changed".
    pub undated: usize,
    /// The phrase the query was read as, when FTS5 could not parse it as
    /// it was written; absent when it could.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_as: Option<String>,
}

impl Hits {
    pub fn is_empty(&self) -> bool {
        self.events.is_empty() && self.documents.is_empty()
    }

    /// The documents and the pieces of prose, apart.
    pub fn texts(&self) -> (Vec<&FoundDoc>, Vec<&FoundDoc>) {
        self.documents.iter().partition(|doc| doc.kind != prose::KIND)
    }
}

/// The newest events, with no word to match: `find` asked only for a
/// project, a kind or a day.
///
/// Documents stay out. A document is not an event of a day but a text kept
/// up to date, and with no word there is nothing to say why one would be
/// an answer; `rigger doc list` lists them.
pub fn latest(db: &Db, narrow: &Narrow, limit: u32) -> Result<Hits> {
    Ok(Hits {
        events: db.latest_events(narrow, limit)?,
        documents: Vec::new(),
        undated: 0,
        read_as: None,
    })
}

/// Asks a provider for everything that answers.
///
/// Documents and prose are asked for only when no kind was named: `--kind
/// pitfall` is a question about events, and a vision matching the word would
/// be an answer to a question nobody asked.
///
/// A query FTS5 cannot parse as written - `budget AND`, a stray quote - is
/// asked again as one exact phrase, and the answer says so. The person was
/// looking for something they had seen written; an error about the query
/// language is an answer to a question they did not ask.
pub fn look(provider: &dyn Provider, query: &str, narrow: &Narrow, limit: u32) -> Result<Hits> {
    let ask = |query: &str| -> Result<Hits> {
        let mut hits = Hits {
            events: provider.events(query, narrow, limit)?,
            documents: Vec::new(),
            undated: 0,
            read_as: None,
        };
        if narrow.kinds.is_empty() {
            hits.documents = provider.documents(query, narrow, limit)?;
            let prose = provider.prose(query, narrow, limit)?;
            hits.documents.extend(prose.found);
            hits.undated = prose.undated;
        }
        Ok(hits)
    };
    match ask(query) {
        Ok(hits) => Ok(hits),
        Err(first) => {
            let phrase = format!("\"{}\"", query.trim().replace('"', "\"\""));
            match ask(&phrase) {
                Ok(hits) => Ok(Hits { read_as: Some(phrase), ..hits }),
                Err(_) => Err(first),
            }
        }
    }
}

/// One document or piece of prose, as `find` prints it: its day, its kind and
/// the words around the match, with what addresses it left to the command
/// printed below.
///
/// The words on one line whatever lines they stood on. A match a paragraph
/// below its heading is found with the heading in front of it, and the first
/// line alone would show the heading and not the reason.
pub fn render_document(doc: &FoundDoc, show_project: bool) -> String {
    let mut out = String::new();
    if show_project {
        out.push_str(&format!("{:<12} ", truncate(&doc.project, 12)));
    }
    let day = doc.updated_at.as_deref().map_or("unknown", |at| at.split('T').next().unwrap_or(at));
    out.push_str(&format!("{day:<10}  {:<9} ", truncate(&doc.kind, 9)));
    out.push_str(&truncate(&doc.snippet.split_whitespace().collect::<Vec<_>>().join(" "), 90));
    out.push('\n');
    out
}

/// The command that opens a document or a piece of prose a search found.
pub fn open_command(doc: &FoundDoc) -> String {
    format!("rigger doc show {} {}", doc.project, as_typed(&doc.slug))
}

/// An address the way it goes on a command line.
///
/// A piece of prose is addressed by its heading, and a heading has spaces in
/// it: printed bare, the command would open something else or nothing. In
/// double quotes, or in single ones where a shell would read something inside
/// the double.
fn as_typed(address: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "-_./#".contains(c);
    if !address.is_empty() && !address.starts_with('#') && address.chars().all(plain) {
        return address.to_string();
    }
    match address.contains(['"', '$', '`', '\\', '!']) && !address.contains('\'') {
        true => format!("'{address}'"),
        false => format!("\"{address}\""),
    }
}

/// Said under a search narrowed by a day, when prose with no known day
/// matched it.
pub fn left_out(undated: usize) -> String {
    let (pieces, unknown, shows) = match undated {
        1 => ("piece", "the day it last changed", "it shows"),
        _ => ("pieces", "the days they last changed", "they show"),
    };
    format!("(`--since` left out {undated} matching {pieces} of prose: the record does not know {unknown}. Without `--since` {shows}.)")
}

/// A version, the release it followed, and the work between them.
#[derive(Debug, Serialize)]
pub struct Why {
    pub project: String,
    pub version: VersionFacts,
    pub after: Option<VersionFacts>,
    pub events: Vec<Found>,
}

pub fn why(db: &Db, project: &crate::db::Project, version: &str) -> Result<Why> {
    let Some((version, after)) = db.version_and_predecessor(project.id, version)? else {
        bail!("no version '{version}' recorded for {}; `rigger context` lists what there is", project.name);
    };

    // The window: from the previous release to this one. The moment is used
    // where it is known, because this line ships several versions on one day
    // and a day-wide window would hand every one of them the whole day's
    // work. A version imported from a hub has only the day, which is still
    // better than nothing; an unshipped version has no upper bound at all,
    // so its window runs to now - exactly the work in progress.
    let from = after.as_ref().and_then(bound_after);
    let until = bound_until(&version);
    let events = db.events_between(project.id, from.as_deref(), until.as_deref())?;

    Ok(Why {
        project: project.name.clone(),
        version,
        after,
        events,
    })
}

/// The query as FTS5 should read it.
///
/// A bare word becomes a prefix search. Russian inflects, and FTS5 has no
/// stemmer for it: searching this record for `миграция` found two events
/// where `миграц*` finds thirty-four, because the word appears as
/// `миграции`, `миграцию`, `миграцией`. English loses nothing by the same
/// rule - `budget` and `budget*` match the same events here.
///
/// A word with punctuation in it - the `.` of `v0.27.0`, the `-` of
/// `ACME-7310` or `furca-core`, the `/` of a path - is not a word to FTS5
/// but syntax, and the search failed on exactly the strings people copy out
/// of the record to look for. Such a word becomes an exact phrase: FTS5
/// splits it into its pieces and wants them side by side.
///
/// Anything with FTS5 syntax in it - quotes, an operator, a column filter,
/// an explicit `*` - is passed through untouched, so the full language stays
/// available to whoever wants it.
pub fn as_fts_query(query: &str) -> String {
    let query = query.trim();
    let has_syntax = query.contains(['"', '*', '(', ')', ':', '^']) || query.split_whitespace().any(|w| matches!(w, "AND" | "OR" | "NOT" | "NEAR"));
    if has_syntax || query.is_empty() {
        return query.to_string();
    }
    // Several words: FTS5 requires all of them - which is what a person
    // typing two words means.
    query
        .split_whitespace()
        .map(|word| match is_bareword(word) {
            true => format!("{word}*"),
            false => format!("\"{word}\""),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether FTS5 reads a word as it is: ASCII letters and digits, `_`, and
/// anything outside ASCII. Every other character is its syntax.
fn is_bareword(word: &str) -> bool {
    word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii())
}

/// One event, as both commands print it.
///
/// Fixed columns rather than prose: these are read by scanning down the
/// project and kind, not by reading sentences. The id stands in front of
/// the text it reads whole, as it does in the packet.
pub fn render_event(event: &Found, show_project: bool) -> String {
    let mut out = String::new();
    if show_project {
        out.push_str(&format!("{:<12} ", truncate(&event.project, 12)));
    }
    out.push_str(&format!("{}  {:<9} [{}] ", event.date, event.kind, event.id));
    out.push_str(&one_line(&event.body));
    out.push('\n');
    out
}

/// Said once under a list of events: a line that names a text is only as
/// good as the way to read it.
pub fn read_whole() -> &'static str {
    "(Any [id] above reads whole with `rigger event <id>`.)"
}

/// The first line of an event, cut to fit a terminal.
///
/// A decision in this record runs to fifteen hundred characters. A list of
/// them at full length is not a list, so the search shows the line that
/// identifies each one and leaves reading it to `rigger event`.
fn one_line(body: &str) -> String {
    let first = body.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    truncate(first, 90)
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let cut: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// What `find` prints when nothing matched, which is a result, not an error.
pub fn nothing_found(query: Option<&str>, narrow: &Narrow) -> String {
    let mut out = match query {
        Some(query) => format!("Nothing matches {query:?}"),
        None => "Nothing is recorded".to_string(),
    };
    let mut place = Vec::new();
    if let Some(p) = narrow.project {
        place.push(format!("in {p}"));
    }
    if !narrow.kinds.is_empty() {
        place.push(format!("among {} events", narrow.kinds.join(" or ")));
    }
    if let Some(day) = narrow.since {
        place.push(format!("since {day}"));
    }
    if !place.is_empty() {
        out.push(' ');
        out.push_str(&place.join(", "));
    }
    out.push('.');
    // A bare word is already searched as a prefix, so "try a prefix" would
    // be advice the command has taken already; what is left is a shorter
    // stem, or the syntax. With no word there is no query to change.
    if query.is_some() {
        out.push_str("\nA bare word is searched as a prefix: try a shorter one, or FTS5 syntax - \"exact phrase\", `one OR two`.");
    }
    out
}

/// The lower bound of a window: everything after the previous release.
///
/// A day is padded to its end, so that a release dated only `2026-09-03`
/// does not claim the events of that whole day as its successor's work.
fn bound_after(v: &VersionFacts) -> Option<String> {
    match (&v.shipped_ts, &v.shipped_at) {
        (Some(ts), _) => Some(ts.clone()),
        (None, Some(day)) => Some(format!("{day}T23:59:59Z")),
        (None, None) => None,
    }
}

/// The upper bound: everything up to and including this release.
fn bound_until(v: &VersionFacts) -> Option<String> {
    match (&v.shipped_ts, &v.shipped_at) {
        (Some(ts), _) => Some(ts.clone()),
        (None, Some(day)) => Some(format!("{day}T23:59:59Z")),
        // Still being built: no upper bound, so the window runs to now.
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, body: &str) -> Found {
        Found {
            id: 4321,
            project: "sample".into(),
            kind: kind.into(),
            date: "2026-09-04".into(),
            body: body.into(),
            from_git: false,
            commit_hash: None,
        }
    }

    #[test]
    fn an_event_is_one_line_however_long_the_body() {
        // A decision here averages 1500 characters; a list of them at full
        // length is not a list.
        let long = event("decision", &"слово ".repeat(400));
        let line = render_event(&long, true);
        assert_eq!(line.lines().count(), 1, "{line}");
        assert!(line.chars().count() < 140, "{} chars: {line}", line.chars().count());
        assert!(line.contains('…'), "a cut line must say it was cut: {line}");
    }

    #[test]
    fn the_first_line_is_what_identifies_an_event() {
        let e = event("decision", "**The record is the database.**\n\nBecause prose cannot be filtered.");
        let line = render_event(&e, false);
        assert!(line.contains("The record is the database."), "{line}");
        assert!(!line.contains("Because prose"), "{line}");
    }

    #[test]
    fn a_leading_blank_line_does_not_produce_an_empty_result() {
        let e = event("finding", "\n\nThe thing that was learnt.");
        assert!(render_event(&e, false).contains("The thing that was learnt."));
    }

    #[test]
    fn truncation_counts_characters_not_bytes() {
        // Cyrillic is two bytes per character; counting bytes would cut
        // these lines to half the width and could split a character.
        let text = "я".repeat(200);
        let cut = truncate(&text, 96);
        assert_eq!(cut.chars().count(), 96);
    }

    #[test]
    fn a_bare_word_becomes_a_prefix_search() {
        // Russian inflects and FTS5 has no stemmer for it: `миграция` found
        // two events in the real record where `миграц*` finds thirty-four.
        assert_eq!(as_fts_query("миграция"), "миграция*");
        assert_eq!(as_fts_query("budget"), "budget*");
        assert_eq!(as_fts_query("two words"), "two* words*");
        assert_eq!(as_fts_query("  spaced  "), "spaced*");
    }

    #[test]
    fn a_word_with_punctuation_becomes_an_exact_phrase() {
        // The strings people copy out of the record: a version, a ticket,
        // a crate, a path, a date. Each was a syntax error.
        assert_eq!(as_fts_query("v0.27.0"), "\"v0.27.0\"");
        assert_eq!(as_fts_query("ACME-7310"), "\"ACME-7310\"");
        assert_eq!(as_fts_query("furca-core"), "\"furca-core\"");
        assert_eq!(as_fts_query("inbox/intake/video"), "\"inbox/intake/video\"");
        assert_eq!(as_fts_query("сверка 11.09"), "сверка* \"11.09\"");
    }

    #[test]
    fn a_query_that_uses_the_syntax_is_left_alone() {
        // The full FTS5 language stays available; guessing at it would turn
        // a deliberate search into a different one.
        for query in [
            "\"exact phrase\"",
            "budget AND packet",
            "миграц*",
            "packet NOT commit",
            "body:decision",
            "(budget OR packet)",
        ] {
            assert_eq!(as_fts_query(query), query, "{query} must pass through untouched");
        }
    }

    #[test]
    fn an_event_carries_the_id_that_reads_it_whole() {
        let line = render_event(&event("finding", "The thing that was learnt."), true);
        assert!(line.contains("[4321] The thing that was learnt."), "{line}");
        assert!(read_whole().contains("`rigger event <id>`"));
    }

    fn text(slug: &str, snippet: &str) -> FoundDoc {
        FoundDoc {
            project: "sample".into(),
            kind: "prose".into(),
            slug: slug.into(),
            title: "a title".into(),
            updated_at: None,
            snippet: snippet.into(),
        }
    }

    /// A match below a heading comes with the heading in front of it, on a
    /// line of its own: shown by its first line, the hit had no reason.
    #[test]
    fn the_words_around_a_match_are_shown_on_one_line() {
        let line = render_document(&text("План.md", "## The core\n\nSheets are read"), true);
        assert_eq!(line, "sample       unknown     prose     ## The core Sheets are read\n");
    }

    #[test]
    fn what_a_day_left_out_is_counted_in_words_that_agree() {
        assert_eq!(
            left_out(1),
            "(`--since` left out 1 matching piece of prose: the record does not know the day it last changed. Without `--since` it shows.)"
        );
        assert!(left_out(2).contains("2 matching pieces of prose") && left_out(2).contains("they show"));
    }

    #[test]
    fn the_command_that_opens_a_text_can_be_typed() {
        for (address, typed) in [
            ("vision", "vision"),
            ("2026-09-04-the-tool", "2026-09-04-the-tool"),
            ("План.md", "План.md"),
            ("План.md#Бэклог", "План.md#Бэклог"),
            ("План.md#Блок «Ядро»", "\"План.md#Блок «Ядро»\""),
            ("План.md#What's next", "\"План.md#What's next\""),
            ("План.md#The \"core\"", "'План.md#The \"core\"'"),
            ("План.md#Cost in $", "'План.md#Cost in $'"),
        ] {
            assert_eq!(open_command(&text(address, "")), format!("rigger doc show sample {typed}"));
        }
    }

    #[test]
    fn nothing_found_says_where_it_looked() {
        let kinds = vec!["decision".to_string()];
        let narrow = Narrow {
            project: Some("kasl"),
            kinds: &kinds,
            since: None,
        };
        let msg = nothing_found(Some("budget"), &narrow);
        assert!(msg.contains("kasl") && msg.contains("decision"), "{msg}");
        // And how to search further, since a bare word already searches
        // as a prefix - repeating that advice would be useless.
        assert!(msg.contains("prefix"), "{msg}");
        assert!(msg.contains("syntax"), "{msg}");
    }

    #[test]
    fn nothing_recorded_names_every_narrowing_and_no_query_advice() {
        let kinds = vec!["finding".to_string(), "pitfall".to_string()];
        let narrow = Narrow {
            project: Some("sample"),
            kinds: &kinds,
            since: Some("2026-11-06"),
        };
        let msg = nothing_found(None, &narrow);
        assert_eq!(msg, "Nothing is recorded in sample, among finding or pitfall events, since 2026-11-06.");
    }
}
