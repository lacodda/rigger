//! How the checks of a project's main branch stood when GitHub was last asked.

use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::{Db, now};
use crate::checks::{Checks, End, Failed, Seen, Standing};

impl Db {
    pub fn checks(&self, project: i64) -> Result<Option<Checks>> {
        let mut stmt = self
            .conn
            .prepare("SELECT workflow, job, how, url FROM failed_checks WHERE project_id = ?1 ORDER BY position")?;
        let rows = stmt.query_map([project], |r| {
            Ok(Failed {
                workflow: r.get(0)?,
                job: r.get(1)?,
                how: End::parse(&r.get::<_, String>(2)?).unwrap_or(End::Failed),
                url: r.get(3)?,
            })
        })?;
        let failed: Vec<Failed> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(self
            .conn
            .query_row(
                "SELECT branch, commit_hash, subject, done, total, red_since, read_at FROM checks WHERE project_id = ?1",
                [project],
                |r| {
                    let (done, total) = (r.get::<_, i64>(3)? as usize, r.get::<_, i64>(4)? as usize);
                    Ok(Checks {
                        standing: Checks::standing_of(failed.len(), done, total),
                        branch: r.get(0)?,
                        commit: r.get(1)?,
                        subject: r.get(2)?,
                        done,
                        total,
                        failed,
                        red_since: r.get(5)?,
                        read_at: r.get(6)?,
                    })
                },
            )
            .optional()?)
    }

    /// Records what GitHub said, and gives back what the record holds of it.
    ///
    /// Since when it is red is what the record adds: a commit pushed onto a red
    /// branch and red as well is one red, however many commits it lasts.
    pub fn set_checks(&self, project: i64, seen: &Seen) -> Result<Checks> {
        let read_at = now();
        let was_red = self.checks(project)?.and_then(|checks| checks.red_since);
        let red_since = match Checks::standing_of(seen.failed.len(), seen.done, seen.total) {
            Standing::Green | Standing::Unchecked => None,
            Standing::Running => was_red,
            Standing::Red => was_red.or_else(|| seen.failed_at.clone()).or_else(|| Some(read_at.clone())),
        };
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM checks WHERE project_id = ?1", [project])?;
        tx.execute(
            "INSERT INTO checks (project_id, branch, commit_hash, subject, done, total, red_since, read_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                project,
                seen.branch,
                seen.commit,
                seen.subject,
                seen.done as i64,
                seen.total as i64,
                red_since,
                read_at
            ],
        )?;
        for (position, failed) in seen.failed.iter().enumerate() {
            tx.execute(
                "INSERT INTO failed_checks (project_id, position, workflow, job, how, url) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![project, position as i64, failed.workflow, failed.job, failed.how.word(), failed.url],
            )?;
        }
        tx.commit()?;
        Ok(Checks {
            standing: Checks::standing_of(seen.failed.len(), seen.done, seen.total),
            branch: seen.branch.clone(),
            commit: seen.commit.clone(),
            subject: seen.subject.clone(),
            done: seen.done,
            total: seen.total,
            failed: seen.failed.clone(),
            red_since,
            read_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Kind;

    #[test]
    fn a_branch_is_red_since_it_first_was_until_it_is_green() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::create(&dir.path().join("rigger.db")).unwrap();
        let project = db.add_project("sample", &dir.path().display().to_string(), None, Kind::Repo).unwrap().id;
        assert_eq!(db.checks(project).unwrap(), None);

        let seen = |commit: &str, failed_at: Option<&str>, done: usize| Seen {
            branch: "main".into(),
            commit: commit.into(),
            subject: "feat: draw the header".into(),
            done,
            total: 2,
            failed: failed_at
                .map(|_| Failed {
                    workflow: Some("CI".into()),
                    job: "linux".into(),
                    how: End::TimedOut,
                    url: None,
                })
                .into_iter()
                .collect(),
            failed_at: failed_at.map(str::to_string),
        };
        let steps = [
            (seen("a", None, 2), Standing::Green, None),
            (seen("b", Some("2026-12-22T03:00:00Z"), 2), Standing::Red, Some("2026-12-22T03:00:00Z")),
            // Another commit on top, red as well: the same red.
            (seen("c", Some("2026-12-23T03:00:00Z"), 1), Standing::Red, Some("2026-12-22T03:00:00Z")),
            // A mending on its way has mended nothing yet.
            (seen("d", None, 1), Standing::Running, Some("2026-12-22T03:00:00Z")),
            (seen("d", None, 2), Standing::Green, None),
            (seen("e", None, 0), Standing::Running, None),
        ];
        for (seen, standing, red_since) in steps {
            let set = db.set_checks(project, &seen).unwrap();
            assert_eq!((set.standing, set.red_since.as_deref()), (standing, red_since), "{}", seen.commit);
            // What was given back is what the record holds.
            assert_eq!(db.checks(project).unwrap(), Some(set));
        }
    }
}
