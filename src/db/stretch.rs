//! What a stretch of work came to: the rows behind the report at its end, and
//! behind what a conversation is told when the beginning of it was cut off.

use anyhow::Result;
use rusqlite::{OptionalExtension, named_params};

use super::sessions::{SESSION, row_to_session};
use super::{Db, On, RecentEvent, Session, version_order};

/// Which work is asked about.
#[derive(Debug, Clone, Default)]
pub struct Stretch {
    /// The assistant's conversation it was done in; anybody's when there is none.
    pub conversation: Option<String>,
    /// The first day of it; from its beginning when there is none.
    pub from: Option<String>,
}

/// A version some of the work went into.
#[derive(Debug, Clone)]
pub struct WorkedOn {
    /// `None` for tasks that are in no version.
    pub version: Option<String>,
    pub title: Option<String>,
    /// The day it went out, when it has.
    pub shipped: Option<String>,
    /// Tasks still open in it.
    pub left: usize,
    pub done: Vec<String>,
}

/// Holds of an event `e` that belongs to the stretch. What git wrote is not
/// what anybody recorded.
const WRITTEN: &str = "e.commit_hash IS NULL
    AND (:conversation IS NULL OR e.session_id IN (SELECT id FROM sessions WHERE conversation = :conversation))
    AND (:from IS NULL OR day(e.created_at) >= :from)";

/// Holds of a moment of a project that belongs to the stretch: it is the work
/// of whoever opened the last sitting before it. A tag lands minutes after its
/// release was started, and the sitting may be closed by then.
fn happened(project: &str, moment: &str) -> String {
    format!(
        "{moment} IS NOT NULL AND (:from IS NULL OR day({moment}) >= :from)
         AND (:conversation IS NULL OR :conversation IS
              (SELECT o.conversation FROM sessions o WHERE o.project_id = {project} AND o.started_at <= {moment}
               ORDER BY o.started_at DESC, o.id DESC LIMIT 1))"
    )
}

impl Db {
    /// The sittings of a stretch, oldest first.
    pub fn stretch_sittings(&self, stretch: &Stretch) -> Result<Vec<Session>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {SESSION} FROM sessions
             WHERE (:conversation IS NULL OR conversation = :conversation)
               AND (:from IS NULL OR ended_at IS NULL OR day(ended_at) >= :from)
             ORDER BY started_at, id"
        ))?;
        let rows = stmt.query_map(named_params! { ":conversation": stretch.conversation, ":from": stretch.from }, row_to_session)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The cards of a stretch, in the order they were come to: those it had a
    /// sitting on, and those something was written about. Two come to within a
    /// second go by their sittings.
    pub fn stretch_cards(&self, stretch: &Stretch) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT card FROM (
                 SELECT s.task_id AS card, s.started_at AS at, s.id AS sitting FROM sessions s
                 WHERE (:conversation IS NULL OR s.conversation = :conversation)
                   AND (:from IS NULL OR s.ended_at IS NULL OR day(s.ended_at) >= :from)
                 UNION ALL
                 SELECT e.task_id, e.created_at, e.session_id FROM events e WHERE {WRITTEN})
             WHERE card IN (SELECT id FROM tasks WHERE key IS NOT NULL) GROUP BY card ORDER BY MIN(at), MIN(sitting), card"
        ))?;
        let rows = stmt.query_map(named_params! { ":conversation": stretch.conversation, ":from": stretch.from }, |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What was written about a project or a card in a stretch, oldest first.
    /// What is about a card is the card's, and not its project's.
    pub fn stretch_events(&self, stretch: &Stretch, on: impl Into<On>) -> Result<Vec<RecentEvent>> {
        let on = on.into();
        let mut stmt = self.conn.prepare(&format!(
            "SELECT e.id, e.kind, day(e.created_at), e.body FROM events e
             WHERE e.project_id = :project AND (SELECT id FROM tasks WHERE id = e.task_id AND key IS NOT NULL) IS :card AND {WRITTEN}
             ORDER BY e.created_at, e.id"
        ))?;
        let rows = stmt.query_map(
            named_params! { ":conversation": stretch.conversation, ":from": stretch.from, ":project": on.project, ":card": on.card },
            |r| {
                Ok(RecentEvent {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    date: r.get(2)?,
                    body: r.get(3)?,
                    from_git: false,
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The versions a stretch of work went into: those that went out in it,
    /// whole, and then those it closed tasks of, with the tasks it closed.
    pub fn stretch_versions(&self, stretch: &Stretch, project_id: i64) -> Result<Vec<WorkedOn>> {
        let shipped = happened("v.project_id", "coalesce(v.shipped_ts, v.shipped_at)");
        let closed = happened("t.project_id", "t.closed_at");
        let mut stmt = self.conn.prepare(&format!(
            "SELECT v.id, v.name, v.title, v.shipped_at, v.shipped_at IS NOT NULL FROM versions v
             WHERE v.project_id = :project AND v.shipped_in IS NULL
               AND (({shipped}) OR (v.shipped_at IS NULL AND EXISTS (SELECT 1 FROM tasks t WHERE t.version_id = v.id AND {closed})))"
        ))?;
        let params = named_params! { ":conversation": stretch.conversation, ":from": stretch.from, ":project": project_id };
        let mut found: Vec<(i64, WorkedOn)> = stmt
            .query_map(params, |r| {
                Ok((
                    r.get(0)?,
                    WorkedOn {
                        version: r.get(1)?,
                        title: r.get(2)?,
                        shipped: r.get(3)?,
                        left: 0,
                        done: Vec::new(),
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        found.sort_by_key(|(_, one)| (one.shipped.is_none(), one.version.as_deref().map(version_order)));

        let mut tasks = self.conn.prepare(&format!(
            "SELECT t.title, t.status, {closed} FROM tasks t WHERE t.project_id = :project AND t.version_id IS :version ORDER BY t.position, t.id"
        ))?;
        let mut fill = |version: Option<i64>, into: &mut WorkedOn| -> Result<()> {
            let mut rows =
                tasks.query(named_params! { ":conversation": stretch.conversation, ":from": stretch.from, ":project": project_id, ":version": version })?;
            while let Some(r) = rows.next()? {
                let (title, status, ours): (String, String, bool) = (r.get(0)?, r.get(1)?, r.get(2)?);
                match status.as_str() {
                    "done" if ours || into.shipped.is_some() => into.done.push(title),
                    "done" | "dropped" => {}
                    _ => into.left += 1,
                }
            }
            Ok(())
        };
        for (id, one) in &mut found {
            fill(Some(*id), one)?;
        }
        let mut out: Vec<WorkedOn> = found.into_iter().map(|(_, one)| one).collect();
        let mut loose = WorkedOn {
            version: None,
            title: None,
            shipped: None,
            left: 0,
            done: Vec::new(),
        };
        fill(None, &mut loose)?;
        loose.left = 0;
        if !loose.done.is_empty() {
            out.push(loose);
        }
        Ok(out)
    }

    /// Whether a conversation has a sitting of its own in the record.
    pub fn knows_conversation(&self, conversation: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM sessions WHERE conversation = ?1 LIMIT 1", [conversation], |_| Ok(()))
            .optional()?
            .is_some())
    }
}
