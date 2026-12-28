//! What the queue is reckoned from: whose turn has been, and what moves the
//! next one up.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::{Asked, Db, RecentEvent};

/// Every turn of the projects in the work: see [`Db::turns`].
pub(super) const TURNS: &str = "WITH done AS (
         SELECT project_id, closed_at AS at FROM tasks
          WHERE status = 'done' AND version_id IS NOT NULL AND closed_at IS NOT NULL
         UNION
         SELECT project_id, COALESCE(shipped_ts, shipped_at) FROM versions WHERE shipped_at IS NOT NULL AND shipped_in IS NULL
     )
     SELECT d.project_id, COALESCE((SELECT MAX(s.ended_at) FROM sessions s
                                     WHERE s.project_id = d.project_id AND s.started_at <= d.at AND s.ended_at >= d.at), d.at)
       FROM done d JOIN projects p ON p.id = d.project_id
      WHERE p.retired_at IS NULL AND p.kind <> 'folder'
     UNION
     SELECT s.project_id, s.ended_at FROM sessions s JOIN projects p ON p.id = s.project_id
      WHERE p.retired_at IS NULL AND p.kind = 'folder' AND s.ended_at IS NOT NULL";

/// Up to when a project's changes belong to a closed task: see
/// [`Db::last_task_moment`].
///
/// Only the task closed last is looked at: a sitting that held an earlier one
/// and ended later than this one was closed held this one too.
pub(super) const LAST_TASK: &str = "SELECT COALESCE((SELECT MAX(s.ended_at) FROM sessions s
                       WHERE s.project_id = ?1 AND s.started_at <= t.closed_at AND s.ended_at >= t.closed_at), t.closed_at)
       FROM (SELECT MAX(closed_at) AS closed_at FROM tasks
              WHERE project_id = ?1 AND status = 'done' AND version_id IS NOT NULL) t";

/// A question or a wish still open.
#[derive(Debug, Clone)]
pub struct Queued {
    pub id: i64,
    /// `question` or `wish`.
    pub kind: String,
    pub body: String,
    /// The day it was recorded, `YYYY-MM-DD`.
    pub date: String,
    /// The day a question needs its answer by.
    pub due: Option<String>,
    /// The neighbour who placed a wish.
    pub asked_by: Option<String>,
    /// That neighbour's stage is waiting for it.
    pub waits: bool,
}

/// A breaking change a project released, with the commit that made it.
#[derive(Debug, Clone)]
pub struct Breaking {
    pub id: i64,
    pub body: String,
    /// The day it was committed, `YYYY-MM-DD`.
    pub date: String,
    pub commit: String,
}

/// The columns `row_to_project` reads, in the order it reads them.
///
/// One constant rather than the same list spelt at each query: the column
/// added in migration 21 had to reach four places, and a list spelt four
/// times is a list that reaches three.
fn row_to_note(r: &rusqlite::Row) -> rusqlite::Result<Queued> {
    Ok(Queued {
        id: r.get(0)?,
        kind: r.get(1)?,
        body: r.get(2)?,
        date: r.get(3)?,
        due: r.get(4)?,
        asked_by: None,
        waits: false,
    })
}

impl Db {
    /// The last gate run recorded inside a sitting, if there was one.
    ///
    /// By session rather than by time. Timestamps here are stamped to the
    /// second, and a gate run and the next `session start` land in the same
    /// second often enough that "after this session began" answered yes to
    /// a run from the sitting before - which is how a reminder that should
    /// have been spent became one that fires for ever. The session id is
    /// exact where a second is not.
    ///
    /// Ordered by id as well as time for the same reason: two runs within
    /// one second would otherwise come back in whatever order the table
    /// felt like.
    pub fn last_gate_in_session(&self, session_id: i64) -> Result<Option<RecentEvent>> {
        Ok(self
            .conn
            .query_row(
                "SELECT kind, created_at, body, commit_hash IS NOT NULL, id FROM events
                 WHERE session_id = ?1 AND kind = 'gate' ORDER BY created_at DESC, id DESC LIMIT 1",
                params![session_id],
                |r| {
                    Ok(RecentEvent {
                        id: r.get(4)?,
                        kind: r.get(0)?,
                        date: r.get(1)?,
                        body: r.get(2)?,
                        from_git: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// The open questions and wishes of one project, oldest first: the
    /// packet's queue, with the day each was asked, the day a question is
    /// due and the neighbour who placed a wish.
    pub fn queue(&self, project_id: i64) -> Result<Vec<Queued>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id, e.kind, e.body, day(e.created_at), e.due, a.name, e.waits
               FROM events e LEFT JOIN projects a ON a.id = e.asked_by
              WHERE e.project_id = ?1 AND e.kind IN ('question', 'wish')
              ORDER BY e.created_at, e.id",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(Queued {
                id: r.get(0)?,
                kind: r.get(1)?,
                body: r.get(2)?,
                date: r.get(3)?,
                due: r.get(4)?,
                asked_by: r.get(5)?,
                waits: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every turn the line's working projects have had, in no order: whose it
    /// was, and when it ended. How the queue counts how long a project has
    /// waited.
    ///
    /// A turn closes a task of a version or makes a release; a folder, which
    /// makes none, has a sitting for a turn. What was done in one sitting is one
    /// turn and ends with it, however many tasks it closed: a long sitting must
    /// not make everyone else's wait look long.
    pub fn turns(&self) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare(TURNS)?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Up to when a project's changes belong to a closed task: the end of the
    /// last sitting a task of a version was closed in, or the moment it was
    /// closed where no sitting holds it. What is committed after the task was
    /// closed and before the sitting ended is still its work.
    pub fn last_task_moment(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self.conn.query_row(LAST_TASK, [project_id], |r| r.get(0))?)
    }

    /// What asked for this project to come first, oldest first. Its next turn
    /// settles it, so being moved up needs nobody to remember to undo it.
    pub fn moves(&self, project_id: i64, last_turn: Option<&str>) -> Result<Vec<Queued>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, body, day(created_at), due FROM events
              WHERE project_id = ?1 AND kind = 'moved' AND created_at >= ?2
              ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map(params![project_id, last_turn.unwrap_or_default()], |r| {
            Ok(Queued {
                id: r.get(0)?,
                kind: r.get(1)?,
                body: r.get(2)?,
                date: r.get(3)?,
                due: r.get(4)?,
                asked_by: None,
                waits: false,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The breaking changes a project released after a moment: its own moment
    /// is not enough, since what is not released has reached nobody.
    pub fn breaking_released(&self, project_id: i64, after: &str) -> Result<Vec<Breaking>> {
        let Some(released) = self.last_release_moment(project_id)? else {
            return Ok(Vec::new());
        };
        let mut stmt = self.conn.prepare(
            "SELECT id, body, day(created_at), commit_hash FROM events
              WHERE project_id = ?1 AND commit_hash IS NOT NULL AND body LIKE 'breaking:%'
                AND created_at > ?2 AND created_at <= ?3
              ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map(params![project_id, after, released], |r| {
            Ok(Breaking {
                id: r.get(0)?,
                body: r.get(1)?,
                date: r.get(2)?,
                commit: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What this project built that `asker` ordered, since a moment.
    pub fn built_orders(&self, project_id: i64, asker: i64, after: &str) -> Result<Vec<Queued>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, body, substr(resolved_at, 1, 10), due FROM events
              WHERE project_id = ?1 AND kind = 'built' AND asked_by = ?2 AND resolved_at > ?3
              ORDER BY resolved_at, id",
        )?;
        let rows = stmt.query_map(params![project_id, asker, after], row_to_note)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The open orders of this project that a neighbour's stage is waiting for.
    pub fn waited_on(&self, project_id: i64) -> Result<Vec<Asked>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id, e.body, p.name FROM events e JOIN projects p ON p.id = e.asked_by
              WHERE e.project_id = ?1 AND e.kind = 'wish' AND e.waits = 1
              ORDER BY e.created_at, e.id",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(Asked {
                id: r.get(0)?,
                body: r.get(1)?,
                asked_by: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Says that the neighbour who placed a wish has a stage waiting for it.
    pub fn mark_waiting(&self, event_id: i64) -> Result<()> {
        self.conn.execute("UPDATE events SET waits = 1 WHERE id = ?1", [event_id])?;
        Ok(())
    }

    /// When a project was last refactored, or looked at for it.
    pub fn last_refactor(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT MAX(created_at) FROM events WHERE project_id = ?1 AND kind = 'refactor'",
                [project_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// When someone last went through a project's plan.
    pub fn last_tail_pass(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT MAX(created_at) FROM events WHERE project_id = ?1 AND kind = 'tail'",
                [project_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::{LAST_TASK, TURNS};
    use crate::db::tests::scratch;

    /// Which sitting a task was closed in is asked of every closed task. A
    /// sitting's row holds its diary, so finding it by reading them all took
    /// eleven seconds on a record of a thousand sittings.
    #[test]
    fn a_sitting_is_found_without_reading_the_diaries() {
        let (_dir, db, _) = scratch();
        for sql in [TURNS, LAST_TASK] {
            let mut stmt = db.conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let bound: Vec<i64> = vec![1; stmt.parameter_count()];
            let plan: Vec<String> = stmt
                .query_map(rusqlite::params_from_iter(bound), |r| r.get(3))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            let sittings: Vec<&String> = plan.iter().filter(|step| step.contains(" s ")).collect();
            assert!(!sittings.is_empty(), "{plan:#?}");
            for step in sittings {
                assert!(step.contains("USING COVERING INDEX sessions_by_time"), "{step}\n{plan:#?}");
            }
        }
    }
}
