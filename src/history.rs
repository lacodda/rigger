//! What each edit of a document changed.
//!
//! The record keeps the texts a document had; what an edit did is the
//! difference between two of them, and is worked out when it is asked for. It
//! is told by section, because "the boundaries of the vision" is what a reader
//! remembers of an edit, and a line number is not.

use anyhow::Result;
use serde::Serialize;
use similar::{ChangeTag, TextDiff};

use crate::db::{Db, Document, Text, Writer};

/// One edit of a document. The first is the text the record began with.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Edit {
    /// Counted from one, and never changed by an edit made after.
    pub number: usize,
    /// In RFC 3339 UTC.
    pub at: String,
    /// Nobody knows of a text written before the record kept it.
    pub by: Option<Writer>,
    /// The title the document had from then on.
    pub title: String,
    /// Whether it had another before.
    pub renamed: bool,
    /// The headings of the sections it touched, in the order of the text;
    /// null stands for what is above the first of them. Empty for the first
    /// edit, and for one that changed the title alone.
    pub sections: Vec<Option<String>>,
    /// How many lines with anything in them it brought.
    pub added: usize,
    /// How many of them it took away.
    pub removed: usize,
}

/// What an edit changed in one section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Section {
    /// Null above the first heading.
    pub heading: Option<String>,
    pub lines: Vec<Line>,
}

/// A line that is in only one of the two texts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Line {
    pub how: How,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum How {
    Added,
    Removed,
}

/// An edit with everything it changed, and the text it left.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Whole {
    #[serde(flatten)]
    pub edit: Edit,
    pub changes: Vec<Section>,
    /// The document as it was from then on.
    pub body: String,
}

/// Every edit of a document, the newest first.
pub fn edits(db: &Db, document: &Document) -> Result<Vec<Edit>> {
    let texts = db.texts(document.id)?;
    let mut edits: Vec<Edit> = (0..texts.len()).map(|at| whole(&texts, at).edit).collect();
    edits.reverse();
    Ok(edits)
}

/// One edit by its number; none when the document has had fewer.
pub fn edit(db: &Db, document: &Document, number: usize) -> Result<Option<Whole>> {
    let texts = db.texts(document.id)?;
    Ok((1..=texts.len()).contains(&number).then(|| whole(&texts, number - 1)))
}

fn whole(texts: &[Text], at: usize) -> Whole {
    let text = &texts[at];
    let changes = match at {
        0 => Vec::new(),
        _ => changes(&texts[at - 1].body, &text.body),
    };
    let lines = |how| changes.iter().flat_map(|section| &section.lines).filter(|line| line.how == how).count();
    let mut sections: Vec<Option<String>> = Vec::new();
    for section in &changes {
        if !sections.contains(&section.heading) {
            sections.push(section.heading.clone());
        }
    }
    Whole {
        edit: Edit {
            number: at + 1,
            at: text.at.clone(),
            by: text.by,
            title: text.title.clone(),
            renamed: at > 0 && texts[at - 1].title != text.title,
            sections,
            added: lines(How::Added),
            removed: lines(How::Removed),
        },
        changes,
        body: text.body.clone(),
    }
}

/// The lines that are in one text and not in the other, by section. A blank
/// line says nothing, and a change of one is not told.
fn changes(before: &str, after: &str) -> Vec<Section> {
    let (above_before, above_after) = (headings(before), headings(after));
    // Lines without their ends: the last one of a text has none, and would be
    // told as changed whenever another is written below it.
    let (before, after): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let mut sections: Vec<Section> = Vec::new();
    for change in TextDiff::from_slices(&before, &after).iter_all_changes() {
        let (how, heading) = match (change.tag(), change.old_index(), change.new_index()) {
            (ChangeTag::Delete, Some(line), _) => (How::Removed, &above_before[line]),
            (ChangeTag::Insert, _, Some(line)) => (How::Added, &above_after[line]),
            _ => continue,
        };
        let text = change.value().trim_end();
        if text.is_empty() {
            continue;
        }
        let line = Line { how, text: text.to_string() };
        match sections.last_mut().filter(|section| section.heading == *heading) {
            Some(section) => section.lines.push(line),
            None => sections.push(Section {
                heading: heading.clone(),
                lines: vec![line],
            }),
        }
    }
    sections
}

/// The heading every line of a text stands under. A heading stands under
/// itself, and what is in a fence is code whatever it begins with.
fn headings(text: &str) -> Vec<Option<String>> {
    let mut fence: Option<&str> = None;
    let mut heading = None;
    text.lines()
        .map(|line| {
            let start = line.trim_start();
            match fence {
                Some(mark) if start.starts_with(mark) => fence = None,
                Some(_) => {}
                None => {
                    fence = ["```", "~~~"].into_iter().find(|mark| start.starts_with(mark));
                    let marks = line.bytes().take_while(|byte| *byte == b'#').count();
                    if (1..=6).contains(&marks) && line[marks..].starts_with(' ') {
                        heading = Some(line[marks..].trim().to_string());
                    }
                }
            }
            heading.clone()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: &str = "# Vision\n\nWhy it is.\n\n## Boundaries\n\nNot a wiki.\nNot a tracker.\n\n```\n# not a heading\n```\n\n## Success\n\nA week in it.\n";

    fn section(heading: &str, lines: &[(How, &str)]) -> Section {
        Section {
            heading: Some(heading.to_string()),
            lines: lines
                .iter()
                .map(|(how, text)| Line {
                    how: *how,
                    text: (*text).to_string(),
                })
                .collect(),
        }
    }

    #[test]
    fn an_edit_is_told_by_the_sections_it_touched() {
        let after = BEFORE
            .replace("Not a tracker.", "Not a tracker of time.")
            .replace("A week in it.", "A week in it.\nAnd a month.");
        assert_eq!(
            changes(BEFORE, &after),
            [
                section("Boundaries", &[(How::Removed, "Not a tracker."), (How::Added, "Not a tracker of time.")]),
                section("Success", &[(How::Added, "And a month.")]),
            ]
        );
    }

    #[test]
    fn a_hash_in_a_fence_begins_no_section() {
        let after = BEFORE.replace("# not a heading", "# still not one");
        let told = changes(BEFORE, &after);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].heading.as_deref(), Some("Boundaries"));
    }

    #[test]
    fn what_stands_above_every_heading_has_none() {
        let told = changes("One.\n", "Two.\n\n\n");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].heading, None);
        assert_eq!(told[0].lines.len(), 2, "a blank line is not told");
    }
}
