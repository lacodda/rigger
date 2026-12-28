//! Full-text search over what the record holds, and over texts it composes.

use anyhow::Result;
use rusqlite::{Connection, params};
use serde::Serialize;

use super::{Db, day_of};

/// An event as a search returns it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Found {
    /// The id `rigger event` reads it whole by.
    pub id: i64,
    pub project: String,
    /// The card it is about, by its key.
    pub card: Option<String>,
    pub kind: String,
    pub date: String,
    pub body: String,
    pub from_git: bool,
    pub commit_hash: Option<String>,
}

impl Found {
    /// What it is about: its card, or the project.
    pub fn whose(&self) -> &str {
        self.card.as_deref().unwrap_or(&self.project)
    }
}

/// What narrows a reading of the events, with a word or without one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Narrow<'a> {
    /// Only this project's events.
    pub project: Option<&'a str>,
    /// Only events of these kinds; every kind when empty.
    pub kinds: &'a [String],
    /// Only events recorded on this day or after it, `YYYY-MM-DD`.
    pub since: Option<&'a str>,
}

impl Narrow<'_> {
    /// Appends the conditions, each with `AND` and an anonymous `?`, and
    /// their values in the same order.
    fn push_where(&self, sql: &mut String, params: &mut Vec<Box<dyn rusqlite::ToSql>>) {
        if let Some(project) = self.project {
            sql.push_str(" AND p.name = ?");
            params.push(Box::new(project.to_string()));
        }
        if !self.kinds.is_empty() {
            let marks = vec!["?"; self.kinds.len()].join(", ");
            sql.push_str(&format!(" AND e.kind IN ({marks})"));
            for kind in self.kinds {
                params.push(Box::new(kind.clone()));
            }
        }
        if let Some(since) = self.since {
            sql.push_str(" AND day(e.created_at) >= ?");
            params.push(Box::new(since.to_string()));
        }
    }
}

/// A text a search matched: a document, or a piece of the prose in a hub's
/// own files, which is addressed and read the same way.
#[derive(Debug, Clone, Serialize)]
pub struct FoundDoc {
    pub project: String,
    pub kind: String,
    pub slug: String,
    pub title: String,
    /// Nothing for a piece of prose whose day the record does not know.
    pub updated_at: Option<String>,
    /// The text around the match, so a result says why it is one.
    pub snippet: String,
}

/// Texts that are composed when they are read, and so have no table an index
/// could follow, indexed for one question and forgotten.
///
/// In memory, and by the same FTS5 with the same columns as the documents
/// have, so that a query means one thing whatever it is asked of.
pub struct ComposedTexts(Connection);

impl ComposedTexts {
    /// Takes the texts in, each a title and a body; the place of a text among
    /// them is what the answers name it by.
    pub fn index<'t>(texts: impl IntoIterator<Item = (&'t str, &'t str)>) -> Result<ComposedTexts> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("CREATE VIRTUAL TABLE texts USING fts5(title, body); BEGIN;")?;
        let mut insert = conn.prepare("INSERT INTO texts (rowid, title, body) VALUES (?1, ?2, ?3)")?;
        for (at, (title, body)) in texts.into_iter().enumerate() {
            insert.execute(params![at as i64, title, body])?;
        }
        drop(insert);
        conn.execute_batch("COMMIT;")?;
        Ok(ComposedTexts(conn))
    }

    /// The texts that match, best first: weighed as the documents are, and in
    /// the order they were given where two match alike, so that a question
    /// asked twice is answered the same.
    pub fn matching(&self, query: &str) -> Result<Vec<usize>> {
        let mut stmt = self
            .0
            .prepare("SELECT rowid FROM texts WHERE texts MATCH ?1 ORDER BY bm25(texts, 2.0, 1.0), rowid")?;
        let rows = stmt.query_map([query], |r| Ok(r.get::<_, i64>(0)? as usize))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The words around the match in one of them. Asked apart from the match
    /// itself: it reads the whole text again, and a common word matches many
    /// times what is shown.
    pub fn around(&self, query: &str, at: usize) -> Result<String> {
        Ok(self.0.query_row(
            "SELECT snippet(texts, 1, '', '', '…', 12) FROM texts WHERE texts MATCH ?1 AND rowid = ?2",
            params![query, at as i64],
            |r| r.get(0),
        )?)
    }
}

impl Db {
    /// Events matching a query, best first.
    ///
    /// Ranked by FTS5's own relevance, but with what a person wrote lifted
    /// above what a commit message said. Both are searched - "when did we
    /// fix that?" is as real a question as "where did we decide that?" - and
    /// the answer to the second must not arrive under three commits that
    /// happen to share a word.
    pub fn find_events(&self, query: &str, narrow: &Narrow, limit: u32) -> Result<Vec<Found>> {
        // `snippet` returns the text around the match rather than the start
        // of the body. A decision here runs to fifteen hundred characters and
        // states its subject in a heading, so the first line often does not
        // contain the word that was searched for - and a result you cannot
        // see the reason for reads as a wrong result.
        let mut sql = String::from(
            "SELECT e.id, p.name, e.kind, e.created_at,
                    snippet(events_fts, 0, '', '', '…', 12), e.author, e.commit_hash, (SELECT key FROM tasks WHERE id = e.task_id)
             FROM events_fts f
             JOIN events e ON e.id = f.rowid
             JOIN projects p ON p.id = e.project_id
             WHERE events_fts MATCH ?",
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(query.to_string())];
        narrow.push_where(&mut sql, &mut params);
        // A hand-written event outranks a commit line of equal relevance:
        // the commit can be read again in git, the reasoning cannot.
        sql.push_str(" ORDER BY (e.author = 'git'), rank, e.created_at DESC LIMIT ?");
        params.push(Box::new(limit));
        self.found(&sql, &params)
    }

    /// The newest events, newest first: the record read without a word.
    ///
    /// "What has this project found this month?" names no word, and a
    /// search that insists on one sent that question to sqlite3, past the
    /// record. The whole body is returned rather than a snippet - there is
    /// no match to show the text around.
    pub fn latest_events(&self, narrow: &Narrow, limit: u32) -> Result<Vec<Found>> {
        let mut sql = String::from(
            "SELECT e.id, p.name, e.kind, e.created_at, e.body, e.author, e.commit_hash, (SELECT key FROM tasks WHERE id = e.task_id)
             FROM events e
             JOIN projects p ON p.id = e.project_id
             WHERE 1 = 1",
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        narrow.push_where(&mut sql, &mut params);
        // The id breaks a tie of one second: a gate run and the change it
        // passed are often recorded in the same one.
        sql.push_str(" ORDER BY e.created_at DESC, e.id DESC LIMIT ?");
        params.push(Box::new(limit));
        self.found(&sql, &params)
    }

    /// Runs a query whose columns are a `Found`'s, in its order.
    pub(super) fn found(&self, sql: &str, params: &[Box<dyn rusqlite::ToSql>]) -> Result<Vec<Found>> {
        let mut stmt = self.conn.prepare(sql)?;
        let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let rows = stmt.query_map(refs.as_slice(), |r| {
            let date: String = r.get(3)?;
            let author: String = r.get(5)?;
            Ok(Found {
                id: r.get(0)?,
                project: r.get(1)?,
                kind: r.get(2)?,
                date: day_of(&date),
                body: r.get(4)?,
                from_git: author == "git",
                commit_hash: r.get(6)?,
                card: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Documents matching a query, best first.
    ///
    /// The same shape as `find_events`, so that `find` can put the two
    /// together without knowing which table an answer came from. A title
    /// match outranks a body match of equal relevance: someone searching
    /// for `vision` means the document called that, not the sentence in
    /// the middle of a research note that uses the word.
    ///
    /// `--since` reaches a document by the day it last changed: a text
    /// rewritten this month is news this month, whenever it was begun.
    pub fn find_documents(&self, query: &str, project: Option<&str>, since: Option<&str>, limit: u32) -> Result<Vec<FoundDoc>> {
        let mut sql = String::from(
            "SELECT p.name, d.kind, d.slug, d.title, d.updated_at,
                    snippet(documents_fts, 1, '', '', '…', 12)
             FROM documents_fts f
             JOIN documents d ON d.id = f.rowid
             JOIN projects p ON p.id = d.project_id
             WHERE documents_fts MATCH ?",
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(query.to_string())];
        if let Some(project) = project {
            sql.push_str(" AND p.name = ?");
            params.push(Box::new(project.to_string()));
        }
        if let Some(since) = since {
            sql.push_str(" AND day(d.updated_at) >= ?");
            params.push(Box::new(since.to_string()));
        }
        sql.push_str(" ORDER BY bm25(documents_fts, 2.0, 1.0) LIMIT ?");
        params.push(Box::new(limit));

        let mut stmt = self.conn.prepare(&sql)?;
        let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let rows = stmt
            .query_map(refs.as_slice(), |row| {
                Ok(FoundDoc {
                    project: row.get(0)?,
                    kind: row.get(1)?,
                    slug: row.get(2)?,
                    title: row.get(3)?,
                    updated_at: row.get(4)?,
                    snippet: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
