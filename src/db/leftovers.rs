//! What a release left open: the lines of a version that went out and that
//! nobody has closed.
//!
//! A line forgotten in a version that shipped is in no plan and in no queue,
//! and is still counted as work: across a dozen projects they come to hundreds.

use anyhow::{Result, bail};
use rusqlite::params;
use serde::Serialize;

use super::tasks::{row_to_task, task_columns};
use super::theme::PLAN_ORDER;
use super::{Db, Task, today, version_order};

/// A version that went out, and its lines still open.
#[derive(Debug, Serialize)]
pub struct Leftovers {
    pub version: String,
    pub title: Option<String>,
    pub shipped_at: Option<String>,
    pub tasks: Vec<Task>,
}

impl Db {
    /// The versions of a project that went out with lines still open, the
    /// oldest first.
    pub fn leftovers(&self, project_id: i64) -> Result<Vec<Leftovers>> {
        let mut stmt = self.conn.prepare(
            "SELECT v.id, v.name, v.title, v.shipped_at FROM versions v
              WHERE v.project_id = ?1 AND v.status = 'shipped'
                AND EXISTS (SELECT 1 FROM tasks t WHERE t.version_id = v.id AND t.status NOT IN ('done', 'dropped'))",
        )?;
        let mut versions = stmt
            .query_map([project_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        versions.sort_by_key(|(_, name, ..)| version_order(name));
        let mut open = self.conn.prepare(&format!(
            "SELECT {} WHERE t.version_id = ?1 AND t.status NOT IN ('done', 'dropped') ORDER BY {PLAN_ORDER}",
            task_columns()
        ))?;
        let today = today();
        versions
            .into_iter()
            .map(|(id, version, title, shipped_at)| {
                let tasks = open.query_map([id], |r| row_to_task(r, &today))?.collect::<rusqlite::Result<_>>()?;
                Ok(Leftovers {
                    version,
                    title,
                    shipped_at,
                    tasks,
                })
            })
            .collect()
    }

    /// Settles lines a release left open: they were done in it, or nobody will
    /// do them.
    ///
    /// Done is dated by the release, not by today: the work went out then, and
    /// a day of sorting old lines is nobody's turn.
    pub fn settle_leftovers(&self, tasks: &[i64], done: bool) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for task in tasks {
            tx.execute(
                match done {
                    true => {
                        "UPDATE tasks SET status = 'done', closed_at = (SELECT COALESCE(shipped_ts, shipped_at) FROM versions WHERE id = tasks.version_id) WHERE id = ?1"
                    }
                    false => "UPDATE tasks SET status = 'dropped' WHERE id = ?1",
                },
                [task],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Carries lines over to a version still to come, after the ones it has.
    pub fn carry_over(&self, tasks: &[i64], to: i64) -> Result<()> {
        let (name, status): (String, String) = self
            .conn
            .query_row("SELECT name, status FROM versions WHERE id = ?1", [to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if status != "planned" {
            bail!("{name} has shipped; a line that is still to be done goes to a version still to come");
        }
        let tx = self.conn.unchecked_transaction()?;
        self.put_into(tasks, to)?;
        tx.commit()?;
        Ok(())
    }

    /// Gives a version tasks from anywhere in the project, after its own.
    pub(super) fn put_into(&self, tasks: &[i64], version: i64) -> Result<()> {
        for task in tasks {
            self.conn.execute(
                "UPDATE tasks SET later_id = NULL, version_id = ?2, position = (SELECT COALESCE(MAX(position), -1) + 1 FROM tasks WHERE version_id = ?2)
                  WHERE id = ?1",
                params![task, version],
            )?;
        }
        Ok(())
    }
}
