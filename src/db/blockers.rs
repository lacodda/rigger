//! Blockers: what a version waits for before it can go out.

use anyhow::{Result, bail};
use rusqlite::params;
use serde::Serialize;

use super::events::what_it_is;
use super::{Change, Db, Resolved, day_of, lf, now};
use crate::blocker::WaitsFor;
use crate::owner::Said;

/// A blocker as the record holds it.
#[derive(Debug, Clone)]
pub struct Blocking {
    pub id: i64,
    pub body: String,
    /// The moment it was recorded.
    pub created_at: String,
    /// The moment somebody last looked at it: recording it is the first look.
    pub looked_at: String,
    pub waits_for: WaitsFor,
}

/// A blocker that waits for the owner, as the inbox shows it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HeldTag {
    pub project: String,
    pub id: i64,
    /// The day it was recorded.
    pub date: String,
    /// How many days it has stood.
    pub days: i64,
    pub body: String,
    /// The version whose tag it holds: the stage the project is on.
    pub holds: Option<String>,
    #[serde(flatten)]
    pub said: Said,
}

/// Whom a blocker waits for, read from a row; the schema allows no third word.
pub(super) fn waits_for(row: &rusqlite::Row, column: usize) -> rusqlite::Result<Option<WaitsFor>> {
    let word: Option<String> = row.get(column)?;
    Ok(word.as_deref().and_then(WaitsFor::parse))
}

impl Db {
    /// What stops this project's tag and is out of reach, oldest first.
    ///
    /// A release after a blocker settles it, cleared or not: whatever stopped
    /// the tag did not stop this one. Otherwise a blocker nobody remembered to
    /// clear would keep a working project out of the queue for good.
    ///
    /// "After" is after the release went out, not after its commit: a blocker
    /// said while the release was on its way - its CI red, its tag not yet
    /// made - is what that release got past (see `last_out_moment`).
    ///
    /// One second holding both says nothing about which came first, and the
    /// record keeps seconds: it counts as still open, since what stops a tag
    /// said out loud is worse to lose than to clear by hand.
    pub fn blockers(&self, project_id: i64) -> Result<Vec<Blocking>> {
        let released = self.last_out_moment(project_id)?;
        let mut stmt = self.conn.prepare(
            "SELECT id, body, created_at, coalesce(looked_at, created_at), waits_for FROM events
              WHERE project_id = ?1 AND kind = 'blocker' AND created_at >= ?2
              ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map(params![project_id, released.unwrap_or_default()], |r| {
            Ok(Blocking {
                id: r.get(0)?,
                body: r.get(1)?,
                created_at: r.get(2)?,
                looked_at: r.get(3)?,
                waits_for: waits_for(r, 4)?.unwrap_or(WaitsFor::Service),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records what stops a project's tag, and whom it waits for.
    ///
    /// The same words again are the same blocker looked at again, as the same
    /// question asked again is a day given to the one already waiting.
    pub fn record_blocker(&self, project_id: i64, body: &str, waits_for: WaitsFor, author: &str) -> Result<Change> {
        let body = &*lf(body);
        let now = now();
        if let Some(open) = self.blockers(project_id)?.iter().find(|b| b.body == body) {
            self.conn.execute(
                "UPDATE events SET waits_for = ?1, looked_at = ?2 WHERE id = ?3",
                params![waits_for.as_str(), now, open.id],
            )?;
            return Ok(Change::Unchanged);
        }
        let session = self.open_session(project_id)?.map(|s| s.id);
        self.conn.execute(
            "INSERT INTO events (project_id, session_id, kind, body, author, created_at, waits_for) VALUES (?1, ?2, 'blocker', ?3, ?4, ?5, ?6)",
            params![project_id, session, body, author, now, waits_for.as_str()],
        )?;
        Ok(Change::Added)
    }

    /// Says a blocker was looked at and still stands: it stays open, as old as
    /// it was, and is not due another look for some days.
    pub fn still_blocked(&self, id: i64) -> Result<(Resolved, WaitsFor)> {
        let project = self.project_of_event(id)?;
        let (kind, body) = self.kind_and_body(id)?;
        if kind != "blocker" {
            bail!("[{id}] is {}, not a blocker; only a blocker still stands", what_it_is(&kind));
        }
        self.conn.execute("UPDATE events SET looked_at = ?1 WHERE id = ?2", params![now(), id])?;
        let whom = self
            .conn
            .query_row("SELECT waits_for FROM events WHERE id = ?1", [id], |r| waits_for(r, 0))?
            .unwrap_or(WaitsFor::Service);
        let project = project.name;
        Ok((Resolved { project, kind, body }, whom))
    }

    /// What waits for the owner and holds a tag meanwhile, across every
    /// project in the work, the longest standing first.
    pub fn blocked_on_owner(&self) -> Result<Vec<HeldTag>> {
        let mut out = Vec::new();
        for project in self.projects()? {
            for blocker in self.blockers(project.id)? {
                if blocker.waits_for != WaitsFor::Owner {
                    continue;
                }
                let day = day_of(&blocker.created_at);
                out.push((
                    blocker.created_at.clone(),
                    HeldTag {
                        project: project.name.clone(),
                        id: blocker.id,
                        date: day,
                        days: crate::commands::days_since_utc(&blocker.created_at).unwrap_or(0),
                        said: Said::of(&blocker.body),
                        body: blocker.body,
                        holds: self.current_stage(project.id)?.map(|stage| stage.version),
                    },
                ));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        Ok(out.into_iter().map(|(_, held)| held).collect())
    }
}
