//! The handwritten texts of a project, and every text one of them had before.
//!
//! The hubs they came from were never under version control, so what an edit
//! replaced was gone. The record keeps it: a trigger puts the text away before
//! another takes its place, so that no writer has to remember to.

use std::fmt;

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params, types};
use serde::Serialize;

use super::{Db, lf, now};

/// The kinds a document can be.
///
/// `vision` and `rituals` are one per project and `decisions` is the prose
/// preamble of its journal - the entries themselves are events, not a
/// document. `research` is many, and `other` is the escape hatch for a text
/// that is none of these rather than a reason to invent a kind.
pub const DOC_KINDS: [&str; 6] = ["vision", "decisions", "research", "rituals", "other", "template"];

/// The kinds a project has at most one of, so that `doc add` can say so
/// rather than quietly making a second vision nobody reads.
pub const SINGULAR_DOC_KINDS: [&str; 3] = ["vision", "decisions", "rituals"];

/// A handwritten text of a project: its vision, its rituals, a research
/// note. What a hub kept as a file, the record keeps as a row.
#[derive(Debug, Clone, Serialize)]
pub struct Document {
    pub id: i64,
    pub project_id: i64,
    pub kind: String,
    /// What addresses it: `vision`, `rituals`, `2026-09-04-the-tool`.
    pub slug: String,
    pub title: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
    /// The file in a hub this was read from, when it came from one, so an
    /// export can write it back to the same name rather than composing one.
    pub source_file: Option<String>,
    /// Whose hand the text is by; nobody knows of one written before the
    /// record kept it.
    pub written_by: Option<Writer>,
}

/// What `Document::from_row` reads.
const COLUMNS: &str = "id, project_id, kind, slug, title, body, created_at, updated_at, source_file, written_by";

impl Document {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            project_id: row.get(1)?,
            kind: row.get(2)?,
            slug: row.get(3)?,
            title: row.get(4)?,
            body: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            source_file: row.get(8)?,
            written_by: row.get(9)?,
        })
    }
}

/// A document as the packet names it: kind, title, when it last changed.
#[derive(Debug, Clone, Serialize)]
pub struct DocLine {
    pub kind: String,
    pub slug: String,
    pub title: String,
    pub updated_at: String,
}

/// Whose hand a text was written by, as far as the record can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Writer {
    Person,
    Assistant,
    /// Read out of a hub, where either may have written it.
    Hub,
}

/// What the programs assistants run their commands from put in the environment.
const ASSISTANTS: [&str; 6] = ["AI_AGENT", "CLAUDECODE", "CODEX_SANDBOX", "CODEX_THREAD_ID", "CURSOR_AGENT", "GEMINI_CLI"];

impl Writer {
    pub const ALL: [Writer; 3] = [Writer::Person, Writer::Assistant, Writer::Hub];

    pub fn word(self) -> &'static str {
        match self {
            Writer::Person => "person",
            Writer::Assistant => "assistant",
            Writer::Hub => "hub",
        }
    }

    /// Who runs this command: an assistant's terminal says that it is one.
    pub fn of_command() -> Writer {
        match ASSISTANTS.iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty())) {
            true => Writer::Assistant,
            false => Writer::Person,
        }
    }
}

impl fmt::Display for Writer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.word())
    }
}

impl types::FromSql for Writer {
    fn column_result(value: types::ValueRef<'_>) -> types::FromSqlResult<Self> {
        let word = value.as_str()?;
        Writer::ALL
            .into_iter()
            .find(|writer| writer.word() == word)
            .ok_or_else(|| types::FromSqlError::Other(format!("'{word}' is nobody who writes documents").into()))
    }
}

/// A document to write.
pub struct NewText<'a> {
    pub kind: &'a str,
    pub slug: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    /// The hub file it was read from. Left out, a document keeps the one it
    /// has: an edit does not make it forget where it is exported to.
    pub source: Option<&'a str>,
    pub by: Writer,
}

/// A text a document has, or had until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub title: String,
    pub body: String,
    /// The moment it was written, in RFC 3339 UTC.
    pub at: String,
    /// Nobody knows of a text written before the record kept it.
    pub by: Option<Writer>,
}

impl Db {
    /// Every document of a project, newest first within each kind, in the
    /// order the kinds are declared: a vision before the research notes.
    pub fn documents(&self, project_id: i64, kind: Option<&str>) -> Result<Vec<Document>> {
        let mut sql = format!("SELECT {COLUMNS} FROM documents WHERE project_id = ?1");
        if kind.is_some() {
            sql.push_str(" AND kind = ?2");
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = match kind {
            Some(kind) => stmt.query_map(params![project_id, kind], Document::from_row)?.collect::<Result<Vec<_>, _>>()?,
            None => stmt.query_map(params![project_id], Document::from_row)?.collect::<Result<Vec<_>, _>>()?,
        };
        let mut rows = rows;
        // Ordered in Rust rather than SQL: "the order the kinds are
        // declared" is a fact about DOC_KINDS, and a CASE in the query
        // would be a second copy of it to keep in step.
        rows.sort_by_key(|d| {
            let kind = DOC_KINDS.iter().position(|k| *k == d.kind).unwrap_or(DOC_KINDS.len());
            (kind, std::cmp::Reverse(d.updated_at.clone()))
        });
        Ok(rows)
    }

    /// One document, by the slug that addresses it.
    pub fn document(&self, project_id: i64, slug: &str) -> Result<Option<Document>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM documents WHERE project_id = ?1 AND slug = ?2"),
                params![project_id, slug],
                Document::from_row,
            )
            .optional()?)
    }

    /// The document read from one file of the hub, by that file's path.
    ///
    /// A text that has no kind of its own is addressed by the file it came
    /// from, which is the one name it has: the slug is made from it, but a
    /// slug can collide and a path within one hub cannot.
    pub fn document_by_source(&self, project_id: i64, source_file: &str) -> Result<Option<Document>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM documents WHERE project_id = ?1 AND source_file = ?2 ORDER BY id LIMIT 1"),
                params![project_id, source_file],
                Document::from_row,
            )
            .optional()?)
    }

    /// The one document of a kind a project has at most one of.
    ///
    /// By kind rather than by slug: the slug comes from the title, and a
    /// title with no ASCII in it - every hub of this line is in Russian -
    /// slugs to nothing and gets a made-up address instead. The kind is the
    /// stable handle, and `SINGULAR_DOC_KINDS` is what makes "the one" true.
    pub fn singular_document(&self, project_id: i64, kind: &str) -> Result<Option<Document>> {
        debug_assert!(SINGULAR_DOC_KINDS.contains(&kind), "{kind} is not a kind a project has one of");
        Ok(self.documents(project_id, Some(kind))?.into_iter().next())
    }

    /// Writes a document, making it if the slug is new and replacing its
    /// title and body if it is not. `created_at` survives a rewrite: a
    /// document keeps the day it was started. The same words written again
    /// are no edit, and move neither the day nor the writer.
    pub fn write_document(&self, project_id: i64, text: &NewText<'_>) -> Result<Document> {
        let NewText {
            kind,
            slug,
            title,
            body,
            source,
            by,
        } = *text;
        if !DOC_KINDS.contains(&kind) {
            bail!("'{kind}' is not a kind of document; rigger knows {}", DOC_KINDS.join(", "));
        }
        // Without the blank lines a file ends with: the file is the body and
        // one newline, and a body that kept them read back as changed.
        let body = lf(body);
        let body = body.trim_end();
        self.conn.execute(
            "INSERT INTO documents (project_id, kind, slug, title, body, created_at, updated_at, source_file, written_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7, ?8)
             ON CONFLICT (project_id, slug) DO UPDATE SET
                 kind = excluded.kind, source_file = COALESCE(excluded.source_file, documents.source_file)",
            params![project_id, kind, slug, title, body, now(), source, by.word()],
        )?;
        self.conn.execute(
            "UPDATE documents SET title = ?3, body = ?4, updated_at = ?5, written_by = ?6
             WHERE project_id = ?1 AND slug = ?2 AND (title <> ?3 OR body <> ?4)",
            params![project_id, slug, title, body, now(), by.word()],
        )?;
        self.document(project_id, slug)?
            .with_context(|| format!("the document '{slug}' was written but cannot be read back"))
    }

    /// Every text a document had, the one it has among them, oldest first.
    pub fn texts(&self, document: i64) -> Result<Vec<Text>> {
        let mut stmt = self.conn.prepare(
            "SELECT title, body, written_at, written_by FROM (
                 SELECT id, title, body, written_at, written_by FROM earlier_texts WHERE document_id = ?1
                 UNION ALL
                 SELECT NULL, title, body, updated_at, written_by FROM documents WHERE id = ?1
             ) ORDER BY id IS NULL, id",
        )?;
        let rows = stmt.query_map([document], |r| {
            Ok(Text {
                title: r.get(0)?,
                body: r.get(1)?,
                at: r.get(2)?,
                by: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records which hub file a document came from, without touching what
    /// it says: a document read before the record kept that column learns
    /// it on the next import.
    pub fn set_document_source(&self, id: i64, source_file: &str) -> Result<()> {
        self.conn
            .execute("UPDATE documents SET source_file = ?1 WHERE id = ?2", params![source_file, id])?;
        Ok(())
    }

    pub fn delete_document(&self, project_id: i64, slug: &str) -> Result<bool> {
        Ok(self
            .conn
            .execute("DELETE FROM documents WHERE project_id = ?1 AND slug = ?2", params![project_id, slug])?
            > 0)
    }

    /// One line per document, for the packet: what a project has written
    /// down that a session can go and read.
    pub fn document_lines(&self, project_id: i64) -> Result<Vec<DocLine>> {
        let mut stmt = self.conn.prepare(
            "SELECT kind, slug, title, updated_at FROM documents
             WHERE project_id = ?1 ORDER BY kind, updated_at DESC",
        )?;
        let rows = stmt
            .query_map(params![project_id], |row| {
                Ok(DocLine {
                    kind: row.get(0)?,
                    slug: row.get(1)?,
                    title: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

/// The documents a first screen names: the ones a project has one of, and the
/// newest of its notes, in the order they were given; and how many notes that
/// leaves out. A project keeps notes for years, and a list of two hundred is
/// longer than all there is to say of its state.
pub fn foremost(mut documents: Vec<DocLine>) -> (Vec<DocLine>, usize) {
    const NOTES: usize = 8;
    let one_of = |doc: &DocLine| SINGULAR_DOC_KINDS.contains(&doc.kind.as_str());
    let mut days: Vec<String> = documents.iter().filter(|doc| !one_of(doc)).map(|doc| doc.updated_at.clone()).collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    let Some(oldest) = days.get(NOTES - 1).cloned() else { return (documents, 0) };
    let (all, mut kept) = (documents.len(), 0);
    documents.retain(|doc| {
        let keep = one_of(doc) || (doc.updated_at >= oldest && kept < NOTES);
        kept += usize::from(keep && !one_of(doc));
        keep
    });
    let left = all - documents.len();
    (documents, left)
}

/// What stands under a list of documents that is not all of them.
pub fn more_documents(omitted: usize, project: &str) -> String {
    let word = if omitted == 1 { "note" } else { "notes" };
    format!("({omitted} older {word}: `rigger doc list {project}`)")
}

/// The kind of document `rules` reads.
pub const RULES_KIND: &str = "rituals";

/// What addresses a document on a command line, from its title.
///
/// ASCII letters and digits survive, everything else becomes a hyphen, and
/// runs of hyphens collapse. A title with no ASCII in it at all - the
/// owner's hub is in Russian - would slug to nothing, and an empty address
/// is no address: those keep the kind and a number instead, chosen by the
/// caller, so this returns empty rather than inventing one.
pub fn slugify(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.extend(ch.to_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::slugify;

    #[test]
    fn a_title_becomes_an_address_that_can_be_typed() {
        assert_eq!(slugify("Vision"), "vision");
        assert_eq!(slugify("2026-09-04 - The tool for projects"), "2026-09-04-the-tool-for-projects");
        // Runs of punctuation collapse rather than leaving a row of hyphens.
        assert_eq!(slugify("What   now?!"), "what-now");
        // A title with no ASCII gives nothing rather than a row of hyphens
        // pretending to be an address.
        assert_eq!(slugify("Видение"), "");
        assert_eq!(slugify("2026-09-04 — Инструмент"), "2026-09-04");
    }
}
