//! Sittings: when work on a project began and ended, and what was done in
//! between.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Change, Db, RecentEvent};

/// One sitting, and the events written while it was open.
#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub id: i64,
    pub project_id: i64,
    pub started_at: String,
    /// `None` while it is still open.
    pub ended_at: Option<String>,
}

fn row_to_session(row: &rusqlite::Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        project_id: row.get(1)?,
        started_at: row.get(2)?,
        ended_at: row.get(3)?,
    })
}

impl Db {
    /// The session currently open on a project, if there is one.
    pub fn open_session(&self, project_id: i64) -> Result<Option<Session>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, project_id, started_at, ended_at FROM sessions                  WHERE project_id = ?1 AND ended_at IS NULL ORDER BY id DESC LIMIT 1",
                [project_id],
                row_to_session,
            )
            .optional()?)
    }

    /// The most recently ended session, which is what "since last time"
    /// means to the packet.
    pub fn last_ended_session(&self, project_id: i64) -> Result<Option<Session>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, project_id, started_at, ended_at FROM sessions                  WHERE project_id = ?1 AND ended_at IS NOT NULL ORDER BY ended_at DESC, id DESC LIMIT 1",
                [project_id],
                row_to_session,
            )
            .optional()?)
    }

    /// Opens a session, or returns the one already open.
    ///
    /// Starting twice is not an error: an assistant that lost its place, or
    /// a hook that fired again, should join the sitting rather than split
    /// it in two and orphan half its events.
    pub fn start_session(&self, project_id: i64, at: &str) -> Result<(Session, Change)> {
        if let Some(open) = self.open_session(project_id)? {
            return Ok((open, Change::Unchanged));
        }
        self.conn
            .execute("INSERT INTO sessions (project_id, started_at) VALUES (?1, ?2)", params![project_id, at])?;
        let id = self.conn.last_insert_rowid();
        Ok((
            Session {
                id,
                project_id,
                started_at: at.to_string(),
                ended_at: None,
            },
            Change::Added,
        ))
    }

    /// Opens a session already held: `hold` runs before anyone else can see it.
    ///
    /// An assistant's server in the same directory looks for a sitting nobody
    /// holds and takes it. One opened first and held a moment later lost that
    /// race whenever the moment grew. Here there is no moment, and a hold that
    /// is refused leaves no session behind.
    pub fn start_session_held<T>(&self, project_id: i64, at: &str, hold: impl FnOnce(&Session) -> Result<T>) -> Result<(Session, Change, T)> {
        let opening = self.conn.unchecked_transaction()?;
        let (session, change) = self.start_session(project_id, at)?;
        let held = hold(&session)?;
        opening.commit()?;
        Ok((session, change, held))
    }

    /// Closes the open session.
    pub fn end_session(&self, session_id: i64, at: &str) -> Result<()> {
        self.conn
            .execute("UPDATE sessions SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL", params![session_id, at])?;
        Ok(())
    }

    /// The sitting a commit read now belongs to, and the moment from which a
    /// commit is its work.
    ///
    /// A commit is git's, not the record's, so it carries no sitting of its
    /// own, and a window of time placed it badly: one made between two
    /// sittings of a day belonged to neither, though it is nearly always the
    /// work the second one went on with. So a commit read while a sitting is
    /// open belongs to it - if it was made after the sitting before it ended,
    /// or, with none before it, after this one began. Older ones are history
    /// a first read of the repository brings in, not this sitting's work -
    /// and so is everything the very first read finds, whenever it was made.
    ///
    /// Asked before a read writes anything: it is the read's own question.
    pub fn commit_sitting(&self, project_id: i64) -> Result<Option<(i64, String)>> {
        let Some(open) = self.open_session(project_id)? else {
            return Ok(None);
        };
        if self.activity(project_id)?.is_none() {
            return Ok(None);
        }
        let previous: Option<String> = self
            .conn
            .query_row(
                "SELECT MAX(ended_at) FROM sessions WHERE project_id = ?1 AND ended_at IS NOT NULL AND id <> ?2",
                params![project_id, open.id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(Some((open.id, previous.unwrap_or(open.started_at))))
    }

    /// The events written while one session was open, oldest first.
    pub fn session_events(&self, session_id: i64) -> Result<Vec<RecentEvent>> {
        let mut stmt = self
            .conn
            .prepare("SELECT kind, day(created_at), body, commit_hash IS NOT NULL, id              FROM events WHERE session_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map([session_id], |r| {
            Ok(RecentEvent {
                id: r.get(4)?,
                kind: r.get(0)?,
                date: r.get(1)?,
                body: r.get(2)?,
                from_git: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The subject lines of a sitting's commits, oldest first, as `sync` read
    /// them: those read while it was open (see `commit_sitting`), and those
    /// read with no sitting open that were made inside its window, the first
    /// second included. Dated by the commit rather than by the sync, so a
    /// sitting's commits are its own even when read a day later.
    ///
    /// The window only stands in where the record has no sitting for a
    /// commit; one given to another sitting is that sitting's, whatever its
    /// time.
    pub fn sitting_commits(&self, session: &Session, until: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT body FROM events
             WHERE project_id = ?1 AND commit_hash IS NOT NULL
               AND (session_id = ?2 OR (session_id IS NULL AND created_at >= ?3 AND created_at <= ?4))
             ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map(params![session.project_id, session.id, session.started_at, until], |r| r.get::<_, String>(0))?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<String>>>()?
            .into_iter()
            .map(|body| body.lines().next().unwrap_or_default().trim().to_string())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use crate::db::tests::scratch;

    /// A commit read while a sitting is open is the sitting's work if it was
    /// made after the sitting before it ended - and the very first read of a
    /// repository is its history, whenever its commits were made.
    #[test]
    fn a_commit_belongs_to_the_sitting_that_read_it_when_it_is_its_work() {
        let (_dir, db, project) = scratch();
        // A diary entry read from a hub: a sitting that ended long ago.
        let (old, _) = db.start_session(project, "2026-08-01T00:00:00Z").unwrap();
        db.end_session(old.id, "2026-08-01T00:00:00Z").unwrap();
        let (open, _) = db.start_session(project, "2026-11-02T10:00:00Z").unwrap();
        assert_eq!(db.commit_sitting(project).unwrap(), None, "a first read claimed history for a sitting");

        db.record_activity(project, 0, None).unwrap();
        assert_eq!(db.commit_sitting(project).unwrap(), Some((open.id, "2026-08-01T00:00:00Z".to_string())));
        db.end_session(open.id, "2026-11-02T12:00:00Z").unwrap();
        assert_eq!(db.commit_sitting(project).unwrap(), None, "no sitting is open");

        let (next, _) = db.start_session(project, "2026-11-02T15:00:00Z").unwrap();
        assert_eq!(db.commit_sitting(project).unwrap(), Some((next.id, "2026-11-02T12:00:00Z".to_string())));
        // Made between the two sittings and read in the second: its work.
        db.record_commit_event(project, "a1", "feat: between", "2026-11-02T13:00:00Z", "2026-11-02T13:00:00Z", Some(next.id))
            .unwrap();
        // Read with no sitting open, made in the first second of this one: the
        // window stands in, and its first second is the sitting's.
        db.record_commit_event(project, "b2", "fix: at the start", "2026-11-02T15:00:00Z", "2026-11-02T15:00:00Z", None)
            .unwrap();
        // Read with no sitting open, made before it: not its work.
        db.record_commit_event(project, "c3", "feat: before", "2026-11-02T14:59:59Z", "2026-11-02T14:59:59Z", None)
            .unwrap();
        assert_eq!(
            db.sitting_commits(&next, "2026-11-02T16:00:00Z").unwrap(),
            vec!["feat: between", "fix: at the start"]
        );
    }
}
