//! Sittings: when work on a project began and ended, and what was done in
//! between.

use std::sync::Mutex;

use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Change, Db, RecentEvent};

/// What a sitting is about: a project, or a card. Cards live on one desk, and
/// each has sittings of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct On {
    pub project: i64,
    pub card: Option<i64>,
}

impl From<i64> for On {
    fn from(project: i64) -> On {
        On { project, card: None }
    }
}

/// One sitting, and the events written while it was open.
#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub id: i64,
    pub project_id: i64,
    pub started_at: String,
    /// `None` while it is still open.
    pub ended_at: Option<String>,
    /// The assistant's conversation that is at it, where one said so.
    #[serde(skip)]
    pub conversation: Option<String>,
    /// The card it is about, when it is about one.
    #[serde(skip)]
    pub card: Option<i64>,
}

impl Session {
    /// Whether this command is a part of the conversation that is at it.
    pub fn is_ours(&self) -> bool {
        self.conversation.is_some() && self.conversation == conversation()
    }
}

/// Something a sitting wrote about another project than its own.
#[derive(Debug, Clone, Serialize)]
pub struct ToNeighbour {
    pub id: i64,
    pub project: String,
    pub kind: String,
    pub body: String,
}

/// A sitting nothing was written in for this long is over: a night has passed,
/// or whoever opened it has gone and left it open.
const QUIET_FOR: jiff::SignedDuration = jiff::SignedDuration::from_hours(12);

/// What an assistant names its conversation by, to every command it runs.
/// Codex first: started from Claude Code it hands on the other's name too, and
/// the other way round is not met with.
const CONVERSATIONS: [&str; 3] = ["CODEX_THREAD_ID", "CLAUDE_CODE_SESSION_ID", HANDED_CONVERSATION];

/// How a server hands the conversation it holds to the newer program it has a
/// request answered by, where the assistant named none to either.
pub const HANDED_CONVERSATION: &str = "RIGGER_CONVERSATION";

/// The conversation of the sitting this process holds, for a server an
/// assistant told nothing about whose it is.
static HELD: Mutex<Option<String>> = Mutex::new(None);

/// The conversation this command is a part of, as the assistant that runs it
/// says: the same in its terminal and in the server it keeps running. Gemini
/// CLI names none.
pub fn conversation() -> Option<String> {
    let said = CONVERSATIONS.iter().find_map(|name| std::env::var(name).ok().filter(|id| !id.is_empty()));
    said.or_else(|| HELD.lock().ok()?.clone())
}

/// Says whose the sitting is that this process holds.
pub fn hold_conversation(of: Option<String>) {
    if let Ok(mut held) = HELD.lock() {
        *held = of;
    }
}

/// The columns `row_to_session` reads.
pub(super) const SESSION: &str = "id, project_id, started_at, ended_at, conversation, task_id";

pub(super) fn row_to_session(row: &rusqlite::Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        project_id: row.get(1)?,
        started_at: row.get(2)?,
        ended_at: row.get(3)?,
        conversation: row.get(4)?,
        card: row.get(5)?,
    })
}

impl Db {
    /// The session currently open on a project or a card, if there is one.
    pub fn open_session(&self, on: impl Into<On>) -> Result<Option<Session>> {
        let on = on.into();
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {SESSION} FROM sessions WHERE project_id = ?1 AND task_id IS ?2 AND ended_at IS NULL ORDER BY id DESC LIMIT 1"),
                params![on.project, on.card],
                row_to_session,
            )
            .optional()?)
    }

    /// The session open in a repository: on the project itself, or on a card
    /// worked in it. Of several this conversation's own comes first.
    pub fn open_session_in(&self, project_id: i64) -> Result<Option<Session>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {SESSION} FROM sessions
                     WHERE ended_at IS NULL
                       AND ((project_id = ?1 AND task_id IS NULL) OR task_id IN (SELECT task_id FROM task_projects WHERE project_id = ?1))
                     ORDER BY conversation IS NOT NULL AND conversation IS ?2 DESC, task_id IS NULL DESC, id DESC LIMIT 1"
                ),
                params![project_id, conversation()],
                row_to_session,
            )
            .optional()?)
    }

    /// A session, while it is open.
    pub fn still_open(&self, id: i64) -> Result<Option<Session>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {SESSION} FROM sessions WHERE id = ?1 AND ended_at IS NULL"),
                [id],
                row_to_session,
            )
            .optional()?)
    }

    /// The session on a card this conversation has open, wherever it runs.
    pub fn open_card_session(&self) -> Result<Option<Session>> {
        let Some(conversation) = conversation() else { return Ok(None) };
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {SESSION} FROM sessions WHERE ended_at IS NULL AND task_id IS NOT NULL AND conversation = ?1 ORDER BY id DESC LIMIT 1"),
                [conversation],
                row_to_session,
            )
            .optional()?)
    }

    /// The most recently ended session, which is what "since last time"
    /// means to the packet.
    pub fn last_ended_session(&self, on: impl Into<On>) -> Result<Option<Session>> {
        let on = on.into();
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {SESSION} FROM sessions WHERE project_id = ?1 AND task_id IS ?2 AND ended_at IS NOT NULL ORDER BY ended_at DESC, id DESC LIMIT 1"
                ),
                params![on.project, on.card],
                row_to_session,
            )
            .optional()?)
    }

    /// Opens a session, or returns the one already open.
    ///
    /// Starting twice is not an error: an assistant that lost its place, or
    /// a hook that fired again, should join the sitting rather than split
    /// it in two and orphan half its events.
    pub fn start_session(&self, on: impl Into<On>, at: &str) -> Result<(Session, Change)> {
        let on = on.into();
        let conversation = conversation();
        if let Some(open) = self.open_session(on)? {
            // `go` opens it and the assistant it starts joins, or one goes on
            // with what another left: it is the sitting of who is at it now.
            self.conn.execute(
                "UPDATE sessions SET conversation = coalesce(?2, conversation) WHERE id = ?1",
                params![open.id, conversation],
            )?;
            return Ok((open, Change::Unchanged));
        }
        self.conn.execute(
            "INSERT INTO sessions (project_id, started_at, conversation, task_id) VALUES (?1, ?2, ?3, ?4)",
            params![on.project, at, &conversation, on.card],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok((
            Session {
                id,
                project_id: on.project,
                started_at: at.to_string(),
                ended_at: None,
                conversation,
                card: on.card,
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
    pub fn start_session_held<T>(&self, on: impl Into<On>, at: &str, hold: impl FnOnce(&Session) -> Result<T>) -> Result<(Session, Change, T)> {
        let opening = self.writing()?;
        let (session, change) = self.start_session(on, at)?;
        let held = hold(&session)?;
        opening.commit()?;
        Ok((session, change, held))
    }

    /// The sitting something written about a project or a card now belongs to:
    /// that of whoever writes it. It is its own, unless that one is
    /// another conversation's and this one has a sitting of its own - what a
    /// sitting on one project decides, finds or asks for about its neighbour is
    /// that sitting's work, and used to be nobody's.
    pub fn sitting(&self, on: impl Into<On>) -> Result<Option<i64>> {
        let on = on.into();
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM sessions
                 WHERE ended_at IS NULL AND ((project_id = ?1 AND task_id IS ?3) OR conversation = ?2)
                 ORDER BY project_id = ?1 AND task_id IS ?3 AND (conversation IS NULL OR ?2 IS NULL OR conversation = ?2) DESC,
                          conversation IS ?2 DESC, id DESC
                 LIMIT 1",
                params![on.project, conversation(), on.card],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The moment an open sitting really ended, when it has been quiet for so
    /// long that nobody can still be at it: that of the last thing written in it.
    pub fn quiet_since(&self, session: &Session) -> Result<Option<String>> {
        let last: String = self.conn.query_row(
            "SELECT max(?2, coalesce((SELECT max(created_at) FROM events WHERE session_id = ?1 AND commit_hash IS NULL), ''))",
            params![session.id, session.started_at],
            |r| r.get(0),
        )?;
        let quiet = last
            .parse::<jiff::Timestamp>()
            .is_ok_and(|at| jiff::Timestamp::now().duration_since(at) >= QUIET_FOR);
        Ok(quiet.then_some(last))
    }

    /// When the last sitting that ended did, whatever project it was on.
    pub fn last_sitting_ended(&self) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT MAX(ended_at) FROM sessions", [], |row| row.get(0))?)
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

    /// What a sitting wrote about other projects than its own, and one on a card
    /// about anything but that card, by name and in the order it was written.
    pub fn to_neighbours(&self, session: &Session) -> Result<Vec<ToNeighbour>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id, coalesce(t.key, p.name) AS whose, e.kind, e.body
             FROM events e JOIN projects p ON p.id = e.project_id LEFT JOIN tasks t ON t.id = e.task_id
             WHERE e.session_id = ?1 AND (e.project_id <> ?2 OR (?3 IS NOT NULL AND e.task_id IS NOT ?3)) AND e.commit_hash IS NULL AND e.kind <> 'gate'
             ORDER BY whose, e.id",
        )?;
        let rows = stmt.query_map(params![session.id, session.project_id, session.card], |r| {
            Ok(ToNeighbour {
                id: r.get(0)?,
                project: r.get(1)?,
                kind: r.get(2)?,
                body: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The events written about its own project or card while one session was
    /// open, oldest first.
    pub fn session_events(&self, session_id: i64) -> Result<Vec<RecentEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.kind, day(e.created_at), e.body, e.commit_hash IS NOT NULL, e.id
                 FROM events e JOIN sessions s ON s.id = e.session_id
                 WHERE s.id = ?1 AND e.project_id = s.project_id AND (s.task_id IS NULL OR e.task_id IS s.task_id) ORDER BY e.id",
        )?;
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
    ///
    /// Those of a card are the ones that name it, in any repository.
    pub fn sitting_commits(&self, session: &Session, until: &str) -> Result<Vec<String>> {
        if let Some(card) = session.card {
            return self.commits_of_card(card, &session.started_at, until);
        }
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
