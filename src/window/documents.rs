//! The handwritten texts of a project, and its decisions, as the window reads
//! and edits them.

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::{named, open};
use crate::db::{Db, Document, Found, NewText, Writer};
use crate::history::{self, Edit, Whole};
use crate::why::{self, Journal};

/// How many of the newest decisions are named beside the texts.
const LATEST: usize = 3;

/// What a project has written down.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Shelf {
    /// Grouped by kind, the newest first in each.
    pub documents: Vec<Paper>,
    /// The newest decisions, newest first.
    pub latest: Vec<Found>,
    /// How many there are in all.
    pub decisions: usize,
}

/// A document as a list names it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Paper {
    pub slug: String,
    pub kind: String,
    pub title: String,
    pub updated_at: String,
}

/// A document opened.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Reading {
    pub slug: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
    /// Nobody knows of a text written before the record kept it.
    pub written_by: Option<Writer>,
    /// The number of the edit this text is by.
    pub edit: usize,
}

/// What came of keeping an edit.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "is", rename_all = "kebab-case")]
pub enum Kept {
    Written {
        edit: usize,
    },
    /// Somebody wrote the document after the text this one began from: nothing
    /// was changed, and this is the newest edit.
    Overtaken {
        by: Edit,
    },
}

pub fn documents(project: &str) -> Result<Shelf> {
    let db = open()?;
    let project = named(&db, project)?;
    let mut latest: Vec<Found> = db.decisions(project.id)?.into_iter().map(|(_, _, found)| found).collect();
    let decisions = latest.len();
    latest.reverse();
    latest.truncate(LATEST);
    let paper = |document: Document| Paper {
        slug: document.slug,
        kind: document.kind,
        title: document.title,
        updated_at: document.updated_at,
    };
    Ok(Shelf {
        documents: db.documents(project.id, None)?.into_iter().map(paper).collect(),
        latest,
        decisions,
    })
}

pub fn document(project: &str, slug: &str) -> Result<Reading> {
    let db = open()?;
    reading(&db, find(&db, project, slug)?)
}

/// The edits of a document, the newest first.
pub fn edits(project: &str, slug: &str) -> Result<Vec<Edit>> {
    let db = open()?;
    history::edits(&db, &find(&db, project, slug)?)
}

/// One edit, with what it changed and the text it left.
pub fn edit(project: &str, slug: &str, number: usize) -> Result<Whole> {
    let db = open()?;
    let document = find(&db, project, slug)?;
    history::edit(&db, &document, number)?.with_context(|| format!("{slug} has no edit {number}"))
}

/// Keeps what the owner wrote, unless the document was written again since the
/// edit theirs began from.
pub fn write_document(project: &str, slug: &str, body: &str, over: usize) -> Result<Kept> {
    let db = open()?;
    keep(&db, find(&db, project, slug)?, body, over)
}

fn keep(db: &Db, document: Document, body: &str, over: usize) -> Result<Kept> {
    if body.trim().is_empty() {
        bail!("the document was left empty; nothing was written");
    }
    if let Some(newest) = history::edits(db, &document)?.into_iter().next()
        && newest.number != over
    {
        return Ok(Kept::Overtaken { by: newest });
    }
    let written = db.write_document(
        document.project_id,
        &NewText {
            kind: &document.kind,
            slug: &document.slug,
            title: &document.title,
            body,
            source: None,
            by: Writer::Person,
        },
    )?;
    Ok(Kept::Written {
        edit: db.texts(written.id)?.len(),
    })
}

/// Every decision of a project, by the version it led to.
pub fn journal(project: &str) -> Result<Journal> {
    let db = open()?;
    why::journal(&db, &named(&db, project)?)
}

fn find(db: &Db, project: &str, slug: &str) -> Result<Document> {
    let project = named(db, project)?;
    db.document(project.id, slug)?
        .with_context(|| format!("{} has no document at '{slug}'", project.name))
}

fn reading(db: &Db, document: Document) -> Result<Reading> {
    Ok(Reading {
        edit: db.texts(document.id)?.len(),
        slug: document.slug,
        kind: document.kind,
        title: document.title,
        body: document.body,
        created_at: document.created_at,
        updated_at: document.updated_at,
        written_by: document.written_by,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Kind;

    #[test]
    fn an_edit_begun_from_an_older_text_is_not_written_over_a_newer_one() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::create(&dir.path().join("rigger.db")).unwrap();
        let project = db.add_project("sample", "C:/sample", None, Kind::Repo).unwrap();
        let text = |body, by| NewText {
            kind: "vision",
            slug: "vision",
            title: "Vision",
            body,
            source: None,
            by,
        };
        db.write_document(project.id, &text("A light.", Writer::Person)).unwrap();
        let begun = reading(&db, find(&db, "sample", "vision").unwrap()).unwrap();
        db.write_document(project.id, &text("A beam.", Writer::Assistant)).unwrap();

        let kept = |over| keep(&db, find(&db, "sample", "vision").unwrap(), "A lamp.", over).unwrap();
        let Kept::Overtaken { by } = kept(begun.edit) else {
            panic!("the assistant's text was written over");
        };
        assert_eq!((by.number, by.by), (2, Some(Writer::Assistant)));
        assert_eq!(find(&db, "sample", "vision").unwrap().body, "A beam.");

        assert!(matches!(kept(2), Kept::Written { edit: 3 }));
        assert_eq!(find(&db, "sample", "vision").unwrap().body, "A lamp.");
    }
}
