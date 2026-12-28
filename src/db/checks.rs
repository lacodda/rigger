//! How the checks of a project's branches stood when GitHub was last asked.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::params;

use super::{Db, now};
use crate::checks::{Checks, End, Seen, Standing, Unpassed};

impl Db {
    /// The main branch first. Nothing where GitHub was never asked.
    pub fn checks(&self, project: i64) -> Result<Vec<Checks>> {
        let mut stmt = self
            .conn
            .prepare("SELECT branch, workflow, job, how, url FROM unpassed_checks WHERE project_id = ?1 ORDER BY branch, position")?;
        let mut unpassed: HashMap<String, Vec<Unpassed>> = HashMap::new();
        let rows = stmt.query_map([project], |r| {
            let check = Unpassed {
                workflow: r.get(1)?,
                job: r.get(2)?,
                how: End::parse(&r.get::<_, String>(3)?).unwrap_or(End::Failed),
                url: r.get(4)?,
            };
            Ok((r.get::<_, String>(0)?, check))
        })?;
        for row in rows {
            let (branch, check) = row?;
            unpassed.entry(branch).or_default().push(check);
        }
        let mut stmt = self.conn.prepare(
            "SELECT branch, main, commit_hash, subject, done, total, red_since, read_at FROM branch_checks
              WHERE project_id = ?1 ORDER BY main DESC, branch",
        )?;
        let rows = stmt.query_map([project], |r| {
            let branch: String = r.get(0)?;
            let (done, total) = (r.get::<_, i64>(4)? as usize, r.get::<_, i64>(5)? as usize);
            let unpassed = unpassed.remove(&branch).unwrap_or_default();
            Ok(Checks {
                standing: Checks::standing_of(&unpassed, done, total),
                branch,
                main: r.get(1)?,
                commit: r.get(2)?,
                subject: r.get(3)?,
                done,
                total,
                unpassed,
                red_since: r.get(6)?,
                read_at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records what GitHub said of the branches of a project, all of them, and
    /// gives back what the record holds of them.
    ///
    /// Since when one is red is what the record adds: a commit pushed onto a
    /// red branch and red as well is one red, however many commits it lasts.
    pub fn set_checks(&self, project: i64, seen: &[Seen]) -> Result<Vec<Checks>> {
        let read_at = now();
        let known = self.checks(project)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM branch_checks WHERE project_id = ?1", [project])?;
        for seen in seen {
            let was_red = known.iter().find(|known| known.branch == seen.branch).and_then(|known| known.red_since.clone());
            let red_since = match Checks::standing_of(&seen.unpassed, seen.done, seen.total) {
                Standing::Green | Standing::Unchecked => None,
                // Nothing has said yet that it is mended.
                Standing::Running | Standing::CutShort => was_red,
                Standing::Red => was_red.or_else(|| seen.failed_at.clone()).or_else(|| Some(read_at.clone())),
            };
            tx.execute(
                "INSERT INTO branch_checks (project_id, branch, main, commit_hash, subject, done, total, red_since, read_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    project,
                    seen.branch,
                    seen.main,
                    seen.commit,
                    seen.subject,
                    seen.done as i64,
                    seen.total as i64,
                    red_since,
                    read_at
                ],
            )?;
            for (position, check) in seen.unpassed.iter().enumerate() {
                tx.execute(
                    "INSERT INTO unpassed_checks (project_id, branch, position, workflow, job, how, url) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![project, seen.branch, position as i64, check.workflow, check.job, check.how.word(), check.url],
                )?;
            }
        }
        tx.commit()?;
        self.checks(project)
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
        assert_eq!(db.checks(project).unwrap(), []);

        let seen = |commit: &str, unpassed: Option<(End, &str)>, done: usize| Seen {
            branch: "main".into(),
            main: true,
            commit: commit.into(),
            subject: "feat: draw the header".into(),
            done,
            total: 2,
            unpassed: unpassed
                .map(|(how, _)| Unpassed {
                    workflow: Some("CI".into()),
                    job: "linux".into(),
                    how,
                    url: None,
                })
                .into_iter()
                .collect(),
            failed_at: unpassed.filter(|(how, _)| *how != End::Cancelled).map(|(_, at)| at.to_string()),
        };
        let (failed, cancelled) = (|at| Some((End::TimedOut, at)), |at| Some((End::Cancelled, at)));
        let first = "2026-12-22T03:00:00Z";
        let later = "2026-12-23T03:00:00Z";
        let steps = [
            (seen("a", None, 2), Standing::Green, None),
            // Stopped, it has said nothing of the branch.
            (seen("a", cancelled(first), 2), Standing::CutShort, None),
            (seen("b", failed(first), 2), Standing::Red, Some(first)),
            // Another commit on top, red as well: the same red.
            (seen("c", failed(later), 1), Standing::Red, Some(first)),
            // A mending on its way has mended nothing yet, nor one stopped.
            (seen("d", None, 1), Standing::Running, Some(first)),
            (seen("d", cancelled(later), 2), Standing::CutShort, Some(first)),
            (seen("d", None, 2), Standing::Green, None),
            (seen("e", None, 0), Standing::Running, None),
        ];
        for (seen, standing, red_since) in steps {
            let set = db.set_checks(project, std::slice::from_ref(&seen)).unwrap();
            assert_eq!((set[0].standing, set[0].red_since.as_deref()), (standing, red_since), "{}", seen.commit);
        }

        // The branch beside it is red by itself, and gone once it is merged.
        let next = Seen {
            branch: "next".into(),
            main: false,
            ..seen("f", failed(first), 2)
        };
        let both = db.set_checks(project, &[seen("e", None, 2), next]).unwrap();
        let stand = both.iter().map(|checks| (checks.branch.as_str(), checks.standing)).collect::<Vec<_>>();
        assert_eq!(stand, [("main", Standing::Green), ("next", Standing::Red)]);
        assert_eq!(db.set_checks(project, &[seen("g", None, 2)]).unwrap().len(), 1);
    }
}
