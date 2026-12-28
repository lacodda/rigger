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

use std::cell::OnceCell;

use anyhow::Result;
use serde::Serialize;

use crate::db::{Db, Found, FoundDoc, Narrow};
use crate::prose;
use crate::words::Word;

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
///
/// What narrows the search is the provider's from the start: one question can
/// turn into several queries, and all of them are asked of the same.
pub trait Provider {
    /// What the provider is called, for saying which one answered.
    fn name(&self) -> &'static str;
    fn events(&self, query: &str, limit: u32) -> Result<Vec<Found>>;
    fn documents(&self, query: &str, limit: u32) -> Result<Vec<FoundDoc>>;
    /// The prose of the files a hub is written from.
    fn prose(&self, query: &str, limit: u32) -> Result<prose::Matches>;
}

/// The provider that ships: SQLite's own full-text index.
pub struct Fts<'a> {
    db: &'a Db,
    narrow: Narrow<'a>,
    prose: OnceCell<prose::Index>,
}

impl<'a> Fts<'a> {
    pub fn new(db: &'a Db, narrow: Narrow<'a>) -> Fts<'a> {
        Fts {
            db,
            narrow,
            prose: OnceCell::new(),
        }
    }
}

/// Documents and prose are asked for only when no kind was named: `--kind
/// pitfall` is a question about events, and a vision matching the word would
/// be an answer to a question nobody asked.
impl Provider for Fts<'_> {
    fn name(&self) -> &'static str {
        "fts5"
    }

    fn events(&self, query: &str, limit: u32) -> Result<Vec<Found>> {
        self.db.find_events(&as_fts_query(query), &self.narrow, limit)
    }

    fn documents(&self, query: &str, limit: u32) -> Result<Vec<FoundDoc>> {
        if !self.narrow.kinds.is_empty() {
            return Ok(Vec::new());
        }
        self.db.find_documents(&as_fts_query(query), self.narrow.project, self.narrow.since, limit)
    }

    fn prose(&self, query: &str, limit: u32) -> Result<prose::Matches> {
        if !self.narrow.kinds.is_empty() {
            return Ok(prose::Matches::default());
        }
        let index = match self.prose.get() {
            Some(index) => index,
            None => {
                let index = prose::Index::of(self.db, &self.narrow)?;
                self.prose.get_or_init(|| index)
            }
        };
        index.search(&as_fts_query(query), limit)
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
    /// How near these are, when nothing says every word that was asked for;
    /// absent when something does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nearest: Option<Nearest>,
    /// What has the number that was looked for as its own; absent when the
    /// query is no number, or nothing has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbered: Option<Numbered>,
}

/// An event and a task of one number: the two are counted apart.
#[derive(Debug, Serialize)]
pub struct Numbered {
    pub event: Option<NumberedEvent>,
    pub task: Option<NumberedTask>,
}

/// An event by its number: enough to say whether it is the one meant.
#[derive(Debug, Serialize)]
pub struct NumberedEvent {
    pub id: i64,
    pub project: String,
    pub kind: String,
}

/// A task by its number.
#[derive(Debug, Serialize)]
pub struct NumberedTask {
    pub id: i64,
    pub project: String,
    pub status: String,
    pub title: String,
}

impl Numbered {
    /// What has this number. Whichever project was asked about: a number names
    /// one event of the whole record, and whose it is is half of the answer.
    pub fn read(db: &Db, query: &str) -> Result<Option<Numbered>> {
        let number = query.trim().trim_start_matches('[').trim_end_matches(']');
        let Ok(number) = number.parse::<i64>() else { return Ok(None) };
        let event = db.event_written(number)?.map(|event| NumberedEvent {
            id: event.id,
            project: event.project,
            kind: event.kind,
        });
        let task = db.task_written(number)?.map(|task| NumberedTask {
            id: task.id,
            project: task.project,
            status: task.status,
            title: task.title,
        });
        Ok((event.is_some() || task.is_some()).then_some(Numbered { event, task }))
    }
}

/// What an answer that is not the whole of it lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Nearest {
    /// How many of the words each of the answers says; 0 when there is none.
    pub said: usize,
    /// How many were asked for.
    pub of: usize,
    /// The words that nothing says at all.
    pub unknown: Vec<String>,
}

impl Hits {
    /// The answer that found nothing.
    fn none() -> Hits {
        Hits {
            events: Vec::new(),
            documents: Vec::new(),
            undated: 0,
            read_as: None,
            nearest: None,
            numbered: None,
        }
    }

    /// Whether it is an answer at all: a number is one, whatever says it.
    pub fn says_something(&self) -> bool {
        !self.is_empty() || self.numbered.is_some()
    }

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
        ..Hits::none()
    })
}

/// The most answers of a kind asked for when only whether there are any
/// matters.
const ANY: u32 = 1;

/// The most ways to leave words out that one question is asked in.
const WAYS: usize = 200;

/// Asks again for what says most of the words, when nothing says them all: the
/// words nothing says are left out first, and then as few of the others as
/// leaves something. An answer that says less than half of what was asked is
/// about something else, so then there is none.
///
/// Nothing for a query of one word, or one written in the syntax of FTS5.
pub fn nearest(provider: &dyn Provider, query: &str, limit: u32) -> Result<Option<Hits>> {
    let Some(words) = plain_words(query).filter(|words| words.len() > 1) else {
        return Ok(None);
    };
    let (mut known, mut unknown) = (Vec::new(), Vec::new());
    for word in &words {
        match look(provider, &asked(word), ANY)?.is_empty() {
            true => unknown.push(word.to_string()),
            false => known.push(asked(word)),
        }
    }
    let near = |said| Nearest {
        said,
        of: words.len(),
        unknown: unknown.clone(),
    };
    let fewest = words.len().div_ceil(2);
    // All of them together were asked for already, unless one is left out.
    let most = known.len().min(words.len() - 1);
    for said in (fewest..=most).rev() {
        let Some(ways) = chosen(&known, said, WAYS) else { continue };
        let any = ways.iter().map(|way| format!("({})", way.join(" AND "))).collect::<Vec<_>>();
        let hits = look(provider, &any.join(" OR "), limit)?;
        if !hits.is_empty() {
            return Ok(Some(Hits {
                nearest: Some(near(said)),
                ..hits
            }));
        }
    }
    Ok(Some(Hits {
        nearest: Some(near(0)),
        ..Hits::none()
    }))
}

/// Every choice of so many words out of these, in their order; nothing when
/// there are more ways than that.
fn chosen(words: &[String], how_many: usize, at_most: usize) -> Option<Vec<Vec<&str>>> {
    let mut ways: Vec<(usize, Vec<&str>)> = vec![(0, Vec::new())];
    // Only as far on as leaves words enough for the rest of a choice.
    for left in (0..how_many).rev() {
        ways = ways
            .into_iter()
            .flat_map(|(from, way)| (from..words.len() - left).map(move |at| (at + 1, way.iter().copied().chain([words[at].as_str()]).collect::<Vec<_>>())))
            .collect();
        if ways.len() > at_most {
            return None;
        }
    }
    Some(ways.into_iter().map(|(_, way)| way).collect())
}

/// Asks a provider for everything that answers.
///
/// A query FTS5 cannot parse as written - `budget AND`, a stray quote - is
/// asked again as one exact phrase, and the answer says so. The person was
/// looking for something they had seen written; an error about the query
/// language is an answer to a question they did not ask.
pub fn look(provider: &dyn Provider, query: &str, limit: u32) -> Result<Hits> {
    let ask = |query: &str| -> Result<Hits> {
        let mut hits = Hits {
            events: provider.events(query, limit)?,
            documents: provider.documents(query, limit)?,
            ..Hits::none()
        };
        let prose = provider.prose(query, limit)?;
        hits.documents.extend(prose.found);
        hits.undated = prose.undated;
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
    let day = doc.updated_at.as_deref().map_or_else(|| "unknown".to_string(), crate::db::day_of);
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
pub(crate) fn as_typed(address: &str) -> String {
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

/// The query as FTS5 should read it.
///
/// A bare word is looked for in any of its [forms](Word), and as the beginning
/// of a longer one: FTS5 has no stemmer for Russian, and searching a real
/// record for `миграция` found two events where thirty-four spoke of one.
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
    match plain_words(query) {
        // Several words: what says all of them, which is what a person typing
        // two means.
        Some(words) => words.iter().map(|word| asked(word)).collect::<Vec<_>>().join(" AND "),
        None => query.trim().to_string(),
    }
}

/// The words of a query that is nothing but words; none of one written in the
/// syntax of FTS5, which means what it says.
pub fn plain_words(query: &str) -> Option<Vec<&str>> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let has_syntax = query.contains(['"', '*', '(', ')', ':', '^']) || words.iter().any(|w| matches!(*w, "AND" | "OR" | "NOT" | "NEAR"));
    (!has_syntax && !words.is_empty()).then_some(words)
}

/// One word of a query, as FTS5 is asked for it.
fn asked(word: &str) -> String {
    match is_bareword(word) {
        true => Word::new(word).query(),
        false => format!("\"{word}\""),
    }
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
        out.push_str(&format!("{:<12} ", truncate(event.whose(), 12)));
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
    out
}

/// What to try when nothing was found: with no word there is no query to change.
///
/// A word is already looked for in its other forms and as the beginning of a
/// longer one, so neither is advice.
pub fn try_other_words() -> &'static str {
    "A word is found in any of its forms and as the beginning of a longer one: try another word, or FTS5 syntax - \"exact phrase\", `one OR two`."
}

/// What an answer that says only some of the words lacks.
pub fn how_near(nearest: &Nearest) -> String {
    let mut out = Vec::new();
    if !nearest.unknown.is_empty() {
        out.push(format!("Nothing at all says {}.", nearest.unknown.join(", ")));
    }
    if nearest.said > 0 {
        out.push(format!("The nearest say {} of the {} words:", nearest.said, nearest.of));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, body: &str) -> Found {
        Found {
            card: None,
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
    fn a_bare_word_is_looked_for_in_its_forms_and_as_a_beginning() {
        // Russian inflects and FTS5 has no stemmer for it: `миграция` found
        // two events in the real record where `миграц*` finds thirty-four.
        assert_eq!(as_fts_query("миграция"), "(миграция* OR миграци*)");
        assert_eq!(as_fts_query("budget"), "budget*");
        assert_eq!(as_fts_query("two words"), "two* AND (words* OR word*)");
        assert_eq!(as_fts_query("  budget  "), "budget*");
    }

    #[test]
    fn a_choice_of_words_is_every_way_to_leave_some_out() {
        let words = ["a", "b", "c", "d"].map(String::from);
        assert_eq!(
            chosen(&words, 3, 9).unwrap(),
            [["a", "b", "c"], ["a", "b", "d"], ["a", "c", "d"], ["b", "c", "d"]]
        );
        assert_eq!(chosen(&words, 1, 9).unwrap().len(), 4);
        assert_eq!(chosen(&words, 2, 5), None);
        // Many words and one of them left out are few ways, whatever the
        // choices on the way to them.
        let many: Vec<String> = (0..30).map(|n| n.to_string()).collect();
        assert_eq!(chosen(&many, 29, 30).unwrap().len(), 30);
    }

    #[test]
    fn a_word_with_punctuation_becomes_an_exact_phrase() {
        // The strings people copy out of the record: a version, a ticket,
        // a crate, a path, a date. Each was a syntax error.
        assert_eq!(as_fts_query("v0.27.0"), "\"v0.27.0\"");
        assert_eq!(as_fts_query("ACME-7310"), "\"ACME-7310\"");
        assert_eq!(as_fts_query("furca-core"), "\"furca-core\"");
        assert_eq!(as_fts_query("inbox/intake/video"), "\"inbox/intake/video\"");
        assert_eq!(as_fts_query("сверка 11.09"), "(сверка* OR свёрка* OR сверк* OR свёрк*) AND \"11.09\"");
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
            project: Some("sample"),
            kinds: &kinds,
            since: None,
        };
        let msg = nothing_found(Some("budget"), &narrow);
        assert!(msg.contains("sample") && msg.contains("decision"), "{msg}");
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
