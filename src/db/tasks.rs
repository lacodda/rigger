//! Tasks: the lines of a plan, and what becomes of them.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::mockups::{MOCKUP_COLUMNS, MOCKUP_JOIN, mockup_from};
use super::theme::PLAN_ORDER;
use super::{Change, Db, Theme, asleep_until, now, today, version_order, woke_on};

/// The words a task's status can be. Everything before `done` is work
/// still to do; `dropped` is a line struck: from a hub by `import`, or in the
/// record, such as the copy a renumbered plan left in a second stage.
pub const TASK_STATUSES: [&str; 6] = ["new", "active", "waiting-handoff", "frozen", "done", "dropped"];

/// Whether a status counts as work still to do.
pub fn is_open_status(status: &str) -> bool {
    !matches!(status, "done" | "dropped")
}

/// A task as the plan holds it. The id travels with the title because an
/// assistant that is shown the stage is the one that closes its lines, and
/// a title is not a name: two stages can spell the same step.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Task {
    pub id: i64,
    pub title: String,
    /// One of `TASK_STATUSES`; `new` is the one a plan's box means.
    pub status: String,
    /// The day it sleeps until, while that day has not come.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<String>,
    /// The day it came back from sleep, while that is today or yesterday.
    pub woke: Option<String>,
    /// The theme it is a line of; a line with none is a theme of its own.
    pub theme: Option<Theme>,
}

impl Task {
    /// Whether the task is out of the way: frozen on purpose, asleep, or
    /// waiting for the owner to look at its mockup.
    pub fn is_put_down(&self) -> bool {
        self.status == "frozen" || self.snoozed_until.is_some() || self.theme.as_ref().is_some_and(Theme::waits_for_a_look)
    }
}

/// A task as a write that changed it reports it: a card (with its key) or
/// a task of a plan (without one).
#[derive(Debug, Clone, Serialize)]
pub struct TaskWritten {
    pub id: i64,
    pub card: Option<String>,
    pub project: String,
    pub title: String,
    pub status: String,
    /// The day it sleeps until, while that day has not come.
    pub snoozed_until: Option<String>,
}

/// One text standing in more than one open stage of a project.
#[derive(Debug, Clone, Serialize)]
pub struct Doubled {
    /// The text, as the tasks share it.
    pub title: String,
    /// Every task with that text in an open stage, in version order.
    pub tasks: Vec<DoubledTask>,
}

/// One of the tasks a text stands as.
#[derive(Debug, Clone, Serialize)]
pub struct DoubledTask {
    pub id: i64,
    /// The stage it stands in.
    pub version: String,
    pub status: String,
}

/// How a reading of a stage may match its lines to tasks the record holds.
#[derive(Debug, Clone, Copy)]
pub struct LineRule {
    /// An empty box may reopen a task that is done.
    pub may_reopen: bool,
    /// A line may take a task from another stage still to come. Only a line
    /// of a stage still to come: what shipped says what went out under its
    /// number, and takes nothing.
    pub may_move: bool,
    /// A line may take the task at its position, as a line reworded in
    /// place. Only while the stage is the stage it was.
    pub by_position: bool,
}

/// The tasks a reading of a hub has already given to a line.
///
/// Matching one line at a time let an early line take what a later line
/// was going to name: a task inserted at the top of a stage reworded the
/// task below it, and a stage added further down the plan stole a line its
/// neighbour still listed. So every line that names a task of its own stage
/// claims it before any line is matched by anything weaker.
#[derive(Debug, Default)]
pub struct Claims {
    /// Across the whole reading: no line takes these from another stage.
    pub taken: std::collections::HashSet<i64>,
    /// In the stage being read: no line takes these by position. Held apart
    /// because a stage is read from two files, and what the changelog's copy
    /// of it claimed is not out of reach of the plan's copy.
    pub here: std::collections::HashSet<i64>,
}

/// What became of one line of a plan.
#[derive(Debug)]
pub struct WrittenLine {
    pub id: i64,
    pub change: Change,
    /// The stage the task stood in, when this line took it from another.
    pub moved_from: Option<i64>,
}

/// A task from `id, title, status, snoozed_until`, its sleep read against
/// `today`.
/// What `row_to_task` reads, in the order it reads it.
pub(super) fn task_columns() -> String {
    format!("t.id, t.title, t.status, t.snoozed_until, h.id, h.title, {MOCKUP_COLUMNS} FROM tasks t LEFT JOIN themes h ON h.id = t.theme_id {MOCKUP_JOIN}")
}

pub(super) fn row_to_task(r: &rusqlite::Row, today: &str) -> rusqlite::Result<Task> {
    let until: Option<String> = r.get(3)?;
    Ok(Task {
        id: r.get(0)?,
        title: r.get(1)?,
        status: r.get(2)?,
        woke: woke_on(until.as_deref(), today),
        snoozed_until: asleep_until(until, today),
        theme: match r.get::<_, Option<i64>>(4)? {
            Some(id) => Some(Theme {
                id,
                title: r.get(5)?,
                mockup: mockup_from(r, 6)?,
            }),
            None => None,
        },
    })
}

impl Db {
    /// The tasks of one version, in the order the plan lists them.
    pub(super) fn tasks_of_version(&self, version_id: i64) -> Result<Vec<crate::hub::Task>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {} WHERE t.version_id = ?1 AND t.status <> 'dropped' ORDER BY {PLAN_ORDER}",
            task_columns()
        ))?;
        let rows = stmt.query_map([version_id], |r| {
            Ok(crate::hub::Task {
                title: r.get(1)?,
                done: r.get::<_, String>(2)? == "done",
                theme: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The task of a stage with this text: the line of a plan that names it.
    pub fn task_with_text(&self, version_id: i64, title: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM tasks WHERE version_id = ?1 AND title = ?2 ORDER BY id LIMIT 1",
                params![version_id, title],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Records a line of a plan as a task, or finds the task it already is.
    ///
    /// The hub has no ids, so a line is matched by what it says, most certain
    /// first. Its text in its own stage: a line that moved within its stage is
    /// the same line. Its text in another stage still to come, unless a line
    /// there still names it: a stage renumbered carries its tasks with it,
    /// with their history. Last its position, while the stage is the one it
    /// was: a line reworded in place is the same line, and without this an
    /// edit added a second task and left the first open for ever.
    ///
    /// Position used to come before any of this could say otherwise, and on a
    /// number that had changed hands it gave a stage's closed tasks the words
    /// of whatever stood there now. No match is better than that one: a line
    /// no rule can place is a new task, and what it left behind is struck.
    pub fn upsert_task(
        &self,
        project_id: i64,
        version_id: i64,
        position: usize,
        task: &crate::hub::Task,
        rule: LineRule,
        claims: &mut Claims,
    ) -> Result<WrittenLine> {
        type Held = (i64, String, String, Option<i64>);
        let status = if task.done { "done" } else { "new" };
        let position = position as i64;
        let row = |r: &rusqlite::Row| -> rusqlite::Result<Held> { Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)) };

        let mut moved_from = None;
        let mut existing: Option<Held> = match self.task_with_text(version_id, &task.title)? {
            Some(id) => Some(self.conn.query_row("SELECT id, status, title, position FROM tasks WHERE id = ?1", [id], row)?),
            None => None,
        };
        if existing.is_none() && rule.may_move {
            let mut stmt = self.conn.prepare(
                "SELECT t.id, t.status, t.title, t.position, t.version_id FROM tasks t JOIN versions v ON v.id = t.version_id \
                 WHERE t.project_id = ?1 AND t.title = ?2 AND t.version_id <> ?3 AND v.status = 'planned' AND t.status <> 'dropped' \
                 ORDER BY t.id",
            )?;
            let found = stmt
                .query_map(params![project_id, task.title, version_id], |r| Ok((row(r)?, r.get::<_, i64>(4)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter()
                .find(|(held, _)| !claims.taken.contains(&held.0));
            if let Some((held, from)) = found {
                existing = Some(held);
                moved_from = Some(from);
            }
        }
        if existing.is_none() && rule.by_position {
            let mut stmt = self
                .conn
                .prepare("SELECT id, status, title, position FROM tasks WHERE version_id = ?1 AND position = ?2 AND status <> 'dropped' ORDER BY id")?;
            existing = stmt
                .query_map(params![version_id, position], row)?
                .collect::<rusqlite::Result<Vec<Held>>>()?
                .into_iter()
                .find(|held| !claims.here.contains(&held.0));
        }

        let (id, change) = match existing {
            Some((id, was, title, at)) => {
                // A task the record closed is not reopened by a plan that
                // has not been told. The stage shipped, the task was closed
                // through the record, and the plan's empty box is stale
                // rather than a decision - found when adopting this
                // project's own hub reopened the three tasks of a version
                // tagged two days before.
                let status = if !rule.may_reopen && was == "done" { "done" } else { status };
                // An empty box says "not done", not "new": a task that is
                // active or frozen in the record keeps that through a
                // reading of its hub, or every export and import would
                // reset the desk to the start.
                let status = if !task.done && is_open_status(&was) { was.as_str() } else { status };
                if was == status && title == task.title && at == Some(position) && moved_from.is_none() {
                    (id, Change::Unchanged)
                } else {
                    let closed_at = (status == "done").then(now);
                    self.conn.execute(
                        "UPDATE tasks SET status = ?1, \
                         closed_at = CASE WHEN ?1 = 'done' AND status = 'done' THEN closed_at ELSE ?2 END, \
                         title = ?3, position = ?4, version_id = ?5 WHERE id = ?6",
                        params![status, closed_at, task.title, position, version_id, id],
                    )?;
                    (id, Change::Updated)
                }
            }
            None => {
                self.conn.execute(
                    "INSERT INTO tasks (project_id, version_id, title, status, created_at, closed_at, position)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![project_id, version_id, task.title, status, now(), task.done.then(now), position],
                )?;
                (self.conn.last_insert_rowid(), Change::Added)
            }
        };
        claims.taken.insert(id);
        claims.here.insert(id);
        Ok(WrittenLine { id, change, moved_from })
    }

    /// Marks the open tasks of a stage that its reading no longer lists.
    ///
    /// A hub kept by hand is the owner's pen, and a line struck from it is
    /// struck: the record used to keep every task ever read as open, so a
    /// hub that had lived a month by hand exported every rewording of
    /// every task beside the current one. Done tasks stay - they are
    /// history - and a dropped task listed again comes back as open.
    pub fn drop_tasks_not_in(&self, version_id: i64, keep: &[i64]) -> Result<u32> {
        let ids = keep.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",");
        let dropped = self.conn.execute(
            &format!("UPDATE tasks SET status = 'dropped' WHERE version_id = ?1 AND status NOT IN ('done', 'dropped') AND id NOT IN ({ids})"),
            [version_id],
        )?;
        Ok(dropped as u32)
    }

    /// Puts a task to sleep until a day, or wakes it with `None`. Returns
    /// the title, the status and the day it slept until before.
    pub fn set_snooze(&self, project_id: i64, task_id: i64, until: Option<&str>) -> Result<(String, String, Option<String>)> {
        let found: Option<(String, String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT title, status, snoozed_until FROM tasks WHERE id = ?1 AND project_id = ?2",
                params![task_id, project_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((title, status, was)) = found else {
            bail!("no task [{task_id}] in this project; `plan` lists the ids");
        };
        if until.is_some() && !is_open_status(&status) {
            bail!("task [{task_id}] is {status}; only work still to do can be put to sleep: {title}");
        }
        self.conn
            .execute("UPDATE tasks SET snoozed_until = ?1 WHERE id = ?2", params![until, task_id])?;
        if self.card(task_id)?.is_some() {
            self.touch_card(task_id)?;
        }
        Ok((title, status, asleep_until(was, &today())))
    }

    /// Gives a task a status from the vocabulary. The project is part of
    /// the lookup, as with `close_task`. Returns the title and the status
    /// it had.
    pub fn set_task_status(&self, project_id: i64, task_id: i64, status: &str) -> Result<(String, String)> {
        if !TASK_STATUSES.contains(&status) {
            bail!("'{status}' is not a status a task can be given; one of {}", TASK_STATUSES.join(", "));
        }
        let found: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT title, status FROM tasks WHERE id = ?1 AND project_id = ?2",
                params![task_id, project_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((title, was)) = found else {
            bail!("no task [{task_id}] in this project; `plan` lists the ids");
        };
        if matches!(status, "active" | "done") && was != "done" {
            self.ensure_drawn(task_id)?;
        }
        // Only a task done is closed at a moment: what was done in a week is
        // read from it, and a struck copy was never done.
        let closed_at = (status == "done").then(now);
        self.conn.execute(
            "UPDATE tasks SET status = ?1, closed_at = ?2 WHERE id = ?3",
            params![status, closed_at, task_id],
        )?;
        Ok((title, was))
    }

    /// Marks a task done. The project is part of the lookup so that an id
    /// from another project's plan is refused rather than silently closing
    /// someone else's line.
    pub fn close_task(&self, project_id: i64, task_id: i64) -> Result<(String, Change)> {
        let found: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT title, status FROM tasks WHERE id = ?1 AND project_id = ?2",
                params![task_id, project_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((title, status)) = found else {
            bail!("no task {task_id} in this project; the plan lists the ids");
        };
        if status == "done" {
            return Ok((title, Change::Unchanged));
        }
        self.ensure_drawn(task_id)?;
        self.conn
            .execute("UPDATE tasks SET status = 'done', closed_at = ?1 WHERE id = ?2", params![now(), task_id])?;
        Ok((title, Change::Updated))
    }

    /// Adds a task to a stage of the plan, last in its list, unless the
    /// stage already holds one with this text. A stage that shipped takes no
    /// new work: a task for it is a task for the next one.
    pub fn add_plan_task(&self, project_id: i64, version_id: i64, title: &str) -> Result<(i64, Change)> {
        let status: String = self.conn.query_row("SELECT status FROM versions WHERE id = ?1", [version_id], |r| r.get(0))?;
        let held: Option<i64> = self
            .conn
            .query_row("SELECT id FROM tasks WHERE version_id = ?1 AND title = ?2", params![version_id, title], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(id) = held {
            return Ok((id, Change::Unchanged));
        }
        if status == "shipped" {
            bail!("that version has shipped; a task for it is a task for the next stage");
        }
        let position: i64 = self
            .conn
            .query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM tasks WHERE version_id = ?1", [version_id], |r| {
                r.get(0)
            })?;
        self.conn.execute(
            "INSERT INTO tasks (project_id, version_id, title, status, created_at, position) VALUES (?1, ?2, ?3, 'new', ?4, ?5)",
            params![project_id, version_id, title, now(), position],
        )?;
        Ok((self.conn.last_insert_rowid(), Change::Added))
    }

    /// The tasks that stand in the words of one text in more than one open
    /// stage of a project: what a renumbered plan left behind when the copy
    /// was read in beside the original instead of moving it.
    ///
    /// A stage still to come is one of the plan, so a task in two of them is
    /// counted twice - in `tail`, in the queue, in what is still open - and
    /// the walk past frozen tasks reads the copy as work not yet done. Done
    /// tasks count too: a copy done in one stage and open in the next is the
    /// same text twice. Struck ones do not; striking is how a copy goes.
    /// Reported, never merged: which of the two is the meant one is for a
    /// person to say, and `task status <id> dropped` says it.
    pub fn doubled_tasks(&self, project_id: i64) -> Result<Vec<Doubled>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.id, t.title, v.name, t.status FROM tasks t JOIN versions v ON v.id = t.version_id \
             WHERE t.project_id = ?1 AND v.status = 'planned' AND t.status <> 'dropped' ORDER BY t.id",
        )?;
        let rows = stmt
            .query_map([project_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut by_text: BTreeMap<String, Vec<DoubledTask>> = BTreeMap::new();
        for (id, title, version, status) in rows {
            by_text.entry(title.trim().to_string()).or_default().push(DoubledTask { id, version, status });
        }
        let mut out = Vec::new();
        for (title, mut tasks) in by_text {
            let stages: BTreeSet<&str> = tasks.iter().map(|t| t.version.as_str()).collect();
            if stages.len() < 2 {
                continue;
            }
            tasks.sort_by(|a, b| version_order(&a.version).cmp(&version_order(&b.version)).then(a.id.cmp(&b.id)));
            out.push(Doubled { title, tasks });
        }
        out.sort_by(|a, b| {
            version_order(&a.tasks[0].version)
                .cmp(&version_order(&b.tasks[0].version))
                .then(a.title.cmp(&b.title))
        });
        Ok(out)
    }

    /// The project a task belongs to, by id.
    pub fn task_owner(&self, task_id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT project_id FROM tasks WHERE id = ?1", [task_id], |r| r.get(0))
            .optional()?)
    }

    pub fn count_open_tasks(&self, project_id: i64) -> Result<u64> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE project_id = ?1 AND later_id IS NULL AND status NOT IN ('done', 'dropped')",
            [project_id],
            |r| r.get(0),
        )?;
        Ok(n.unsigned_abs())
    }

    /// How many tasks of its versions a project has closed since a moment.
    pub fn tasks_closed_since(&self, project_id: i64, at: &str) -> Result<usize> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE project_id = ?1 AND status = 'done' AND version_id IS NOT NULL AND closed_at >= ?2",
            params![project_id, at],
            |r| r.get(0),
        )?;
        Ok(count as usize)
    }

    /// Tasks closed in a sitting, the second it began included, as for
    /// `shipped_between`.
    pub fn tasks_closed_between(&self, project_id: i64, from: &str, until: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT title FROM tasks              WHERE project_id = ?1 AND closed_at IS NOT NULL AND closed_at >= ?2 AND closed_at <= ?3 ORDER BY id",
        )?;
        let rows = stmt.query_map(params![project_id, from, until], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One task whole - a card or a task of a plan - as a write that changed
    /// it prints it under `--json`.
    pub fn task_written(&self, id: i64) -> Result<Option<TaskWritten>> {
        Ok(self
            .conn
            .query_row(
                "SELECT t.id, t.key, p.name, t.title, t.status, t.snoozed_until
                 FROM tasks t JOIN projects p ON p.id = t.project_id WHERE t.id = ?1",
                [id],
                |r| {
                    Ok(TaskWritten {
                        id: r.get(0)?,
                        card: r.get(1)?,
                        project: r.get(2)?,
                        title: r.get(3)?,
                        status: r.get(4)?,
                        snoozed_until: asleep_until(r.get(5)?, &today()),
                    })
                },
            )
            .optional()?)
    }
}
