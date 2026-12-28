//! Changes read from commits, and the commits that carry a card's name.
//!
//! A commit is known by its hash, and a rewritten history gives every commit
//! another one: see `rewritten`.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{Transaction, params};

use super::{Change, Db};
use crate::activity::CommitSeen;
use crate::rewritten::{OneCommit, Told};

impl Db {
    /// Records a change read from a commit, unless that commit is already
    /// recorded.
    ///
    /// The hash is the key, not the text: `sync` reads the same history on
    /// every run, and two commits may well say the same. A unique index
    /// enforces it, so two syncs racing cannot both insert.
    ///
    /// `session` is the sitting the commit belongs to, if any - see
    /// `commit_sitting`. Given only to the first read: a commit read again
    /// later, by a sitting that did not make it, keeps what it was given.
    pub fn record_commit_event(&self, project_id: i64, hash: &str, body: &str, created_at: &str, authored_at: &str, session: Option<i64>) -> Result<Change> {
        let changed = self.conn.execute(
            "INSERT OR IGNORE INTO events (project_id, session_id, kind, body, author, created_at, commit_hash, authored_at)
             VALUES (?1, ?2, 'change', ?3, 'git', ?4, ?5, ?6)",
            params![project_id, session, body, created_at, hash, authored_at],
        )?;
        if changed > 0 {
            return Ok(Change::Added);
        }

        // Already recorded - but perhaps by a rigger that kept only the day,
        // which placed every change of a day at midnight, before any tag
        // made that day. `why` bounds a version's work by tag moments, so a
        // midnight stamp files a change under the wrong release. Correcting
        // it is not a rewrite of history: it is the same commit, dated by
        // itself rather than by what the reader could store at the time.
        self.conn.execute(
            "UPDATE events SET created_at = ?1
             WHERE project_id = ?2 AND commit_hash = ?3 AND created_at <> ?1
               AND substr(created_at, 1, 10) = substr(?1, 1, 10)",
            params![created_at, project_id, hash],
        )?;
        Ok(Change::Unchanged)
    }

    /// The id of the event recorded last.
    pub fn newest_event(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |r| r.get(0))?)
    }

    /// The changes read from a project's commits whose author's moment is not
    /// known: by id, with the hash.
    pub fn undated_commits(&self, project_id: i64) -> Result<Vec<(i64, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, commit_hash FROM events WHERE project_id = ?1 AND commit_hash IS NOT NULL AND authored_at IS NULL")?;
        let rows = stmt.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Gives them that moment, as their commits say it. One whose commit is
    /// gone has it from the change that says the same and was committed when it
    /// was, since a filter leaves both moments alone; without such a one, its
    /// commit's own moment is when it was authored, as far as anybody knows.
    pub fn date_commits(&self, project_id: i64, dated: &[(i64, String)]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (id, authored_at) in dated {
            tx.execute("UPDATE events SET authored_at = ?2 WHERE id = ?1", params![id, authored_at])?;
        }
        tx.execute(
            "UPDATE events SET authored_at = COALESCE(
                 (SELECT twin.authored_at FROM events twin
                   WHERE twin.project_id = events.project_id AND twin.commit_hash IS NOT NULL AND twin.authored_at IS NOT NULL
                     AND twin.created_at = events.created_at AND twin.body = events.body
                   ORDER BY twin.id DESC LIMIT 1),
                 created_at)
              WHERE project_id = ?1 AND commit_hash IS NOT NULL AND authored_at IS NULL",
            [project_id],
        )?;
        Ok(tx.commit()?)
    }

    /// The changes of a project whose commits were authored at one moment, a
    /// moment at a time, each in the order they were recorded.
    pub fn authored_together(&self, project_id: i64) -> Result<Vec<Vec<Told>>> {
        let mut stmt = self.conn.prepare(
            "SELECT authored_at, id, commit_hash, body FROM events
              WHERE project_id = ?1 AND commit_hash IS NOT NULL AND authored_at IN
                    (SELECT authored_at FROM events WHERE project_id = ?1 AND commit_hash IS NOT NULL
                      GROUP BY authored_at HAVING COUNT(*) > 1)
              ORDER BY authored_at, id",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Told {
                    id: r.get(1)?,
                    hash: r.get(2)?,
                    body: r.get(3)?,
                },
            ))
        })?;
        let mut out: Vec<(String, Vec<Told>)> = Vec::new();
        for row in rows {
            let (moment, told) = row?;
            match out.last_mut() {
                Some((at, together)) if *at == moment => together.push(told),
                _ => out.push((moment, vec![told])),
            }
        }
        Ok(out.into_iter().map(|(_, together)| together).collect())
    }

    /// The paths the commit behind a recorded change touched, if they were ever
    /// read. A commit never changes them, so once is enough.
    pub fn commit_paths(&self, event_id: i64) -> Result<Option<Vec<String>>> {
        let kept: Option<String> = self.conn.query_row("SELECT commit_paths FROM events WHERE id = ?1", [event_id], |r| r.get(0))?;
        Ok(kept.map(|paths| serde_json::from_str(&paths)).transpose()?)
    }

    pub fn set_commit_paths(&self, event_id: i64, paths: &[String]) -> Result<()> {
        self.conn.execute(
            "UPDATE events SET commit_paths = ?2 WHERE id = ?1",
            params![event_id, serde_json::to_string(paths)?],
        )?;
        Ok(())
    }

    /// Makes one change of the several a rewritten commit was recorded as. The
    /// first of them stays, since that is the one notes and sittings know, and
    /// says what the commit says now.
    pub fn make_one(&self, commits: &[OneCommit]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for one in commits {
            let (hash, body, created_at): (String, String, String) =
                tx.query_row("SELECT commit_hash, body, created_at FROM events WHERE id = ?1", [one.now], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?;
            for id in &one.given_up {
                tx.execute("DELETE FROM events WHERE id = ?1", [id])?;
            }
            tx.execute(
                "UPDATE events SET commit_hash = ?2, body = ?3, created_at = ?4, commit_paths = NULL WHERE id = ?1",
                params![one.kept, hash, body, created_at],
            )?;
        }
        Ok(tx.commit()?)
    }
}

/// Drops the commits of a card that a rebase made anew: authored at the same
/// moment as one just read, and on no branch any more. Returns the card of each
/// commit that only took the place of such a one: it is not a new one.
pub(super) fn forget_rewritten(tx: &Transaction, project_id: i64, seen: &[CommitSeen]) -> Result<Vec<i64>> {
    let read: HashSet<&str> = seen.iter().map(|c| c.hash.as_str()).collect();
    let mut same = tx.prepare(
        "SELECT hash FROM task_commits
          WHERE task_id = ?1 AND project_id = ?2 AND COALESCE(authored_at, at) = ?3 AND hash <> ?4",
    )?;
    let mut replaced = Vec::new();
    for c in seen {
        let old: Vec<String> = same
            .query_map(params![c.task_id, project_id, c.authored_at, c.hash], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut gone = 0;
        for hash in old.iter().filter(|hash| !read.contains(hash.as_str())) {
            gone += tx.execute(
                "DELETE FROM task_commits WHERE task_id = ?1 AND project_id = ?2 AND hash = ?3",
                params![c.task_id, project_id, hash],
            )?;
        }
        if gone > 0 {
            replaced.push(c.task_id);
        }
    }
    Ok(replaced)
}

#[cfg(test)]
mod tests {
    use crate::db::tests::scratch;
    use crate::rewritten::OneCommit;

    #[test]
    fn the_paths_of_a_commit_are_kept_until_it_is_made_anew() {
        let (_dir, db, project) = scratch();
        let at = "2026-01-01T10:00:00Z";
        db.record_commit_event(project, "aaaa", "breaking: feat!: drop it", at, at, None).unwrap();
        let old = db.newest_event().unwrap();
        assert_eq!(db.commit_paths(old).unwrap(), None);
        let paths = vec!["src/lib.rs".to_string(), "a name\nof two lines".to_string()];
        db.set_commit_paths(old, &paths).unwrap();
        assert_eq!(db.commit_paths(old).unwrap(), Some(paths));

        db.record_commit_event(project, "bbbb", "breaking: feat!: drop it", at, at, None).unwrap();
        let now = db.newest_event().unwrap();
        db.make_one(&[OneCommit {
            kept: old,
            now,
            given_up: vec![now],
        }])
        .unwrap();
        assert_eq!(db.commit_paths(old).unwrap(), None, "a filter may have dropped files from it");
    }
}
