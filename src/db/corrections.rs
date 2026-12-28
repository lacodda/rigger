//! Records put right: what an event says now, and what it said before.

use anyhow::{Context, Result, bail};
use rusqlite::params;
use serde::Serialize;

use super::{Change, Db, lf, now};
use crate::context::short_hash;

/// What an event said until it was corrected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Correction {
    pub said: String,
    /// Who put it right.
    pub by: String,
    /// When, in RFC 3339 UTC.
    pub at: String,
}

impl Db {
    /// Gives an event the words that are true, and keeps the ones it had. Its
    /// id, its day and what it is about stay.
    pub fn correct_event(&self, id: i64, body: &str, author: &str) -> Result<Change> {
        let body = &*lf(body);
        let event = self
            .event_written(id)?
            .with_context(|| format!("there is no [{id}] in the record; `rigger find` looks one up"))?;
        if let Some(hash) = &event.commit_hash {
            bail!(
                "[{id}] was read from the commit {}, which goes on saying it; what you know of it is a record of its own: \
                 `rigger note {} <text>`",
                short_hash(hash),
                event.project
            );
        }
        if event.body == body {
            return Ok(Change::Unchanged);
        }
        self.at_once(|| {
            self.keep_what_was_said(id, &event.body, author)?;
            self.conn.execute("UPDATE events SET body = ?1 WHERE id = ?2", params![body, id])?;
            Ok(Change::Updated)
        })
    }

    pub(super) fn keep_what_was_said(&self, id: i64, said: &str, author: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO corrections (event_id, said, author, corrected_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, said, author, now()],
        )?;
        Ok(())
    }

    /// What an event said before, oldest first.
    pub(super) fn corrections_of(&self, id: i64) -> Result<Vec<Correction>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT said, author, corrected_at FROM corrections WHERE event_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map([id], |r| {
            Ok(Correction {
                said: r.get(0)?,
                by: r.get(1)?,
                at: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The event of a project that said these words before it was corrected. A
    /// hub goes on saying them, and read again it must not bring them back.
    pub(super) fn said_before(&self, project_id: i64, kinds: &[&str], body: &str) -> Result<Option<i64>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT e.id, e.kind FROM corrections c JOIN events e ON e.id = c.event_id WHERE c.said = ?1 AND e.project_id = ?2")?;
        let mut rows = stmt.query(params![body, project_id])?;
        while let Some(row) = rows.next()? {
            if kinds.contains(&row.get::<_, String>(1)?.as_str()) {
                return Ok(Some(row.get(0)?));
            }
        }
        Ok(None)
    }
}
