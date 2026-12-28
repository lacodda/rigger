//! What a project will do one day, and has given no version: milestones that
//! wait for their turn, events, and a reserve of small things.
//!
//! A version of the plan says what goes out next and after it. A thing with no
//! place in that order used to be given a number all the same, and the numbers
//! then promised an order nobody had decided on.

use std::fmt;

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use super::tasks::{row_to_task, task_columns};
use super::theme::PLAN_ORDER;
use super::{Change, Condition, Db, Renumbered, Task, now, today};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, clap::ValueEnum)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum LaterKind {
    /// A milestone waiting for its turn: large, and not begun
    Candidate,
    /// Something that happens when its day or its reason comes, whatever version is out by then
    Event,
    /// Small things for the versions to come to draw on
    Reserve,
}

impl LaterKind {
    pub const ALL: [LaterKind; 3] = [LaterKind::Candidate, LaterKind::Event, LaterKind::Reserve];

    /// The word the record keeps and a command takes.
    pub fn word(self) -> &'static str {
        match self {
            LaterKind::Candidate => "candidate",
            LaterKind::Event => "event",
            LaterKind::Reserve => "reserve",
        }
    }

    /// The word its heading opens with in a hub.
    pub fn heading(self) -> &'static str {
        match self {
            LaterKind::Candidate => "Candidate",
            LaterKind::Event => "Event",
            LaterKind::Reserve => "Reserve",
        }
    }

    pub fn parse(word: &str) -> Option<LaterKind> {
        LaterKind::ALL.into_iter().find(|kind| kind.word().eq_ignore_ascii_case(word))
    }
}

impl fmt::Display for LaterKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.word())
    }
}

/// One thing that waits outside the plan.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Later {
    pub id: i64,
    pub kind: LaterKind,
    pub title: String,
    /// What was written about it.
    pub notes: Option<String>,
    /// What it will be, in one line: said already of a milestone set aside.
    pub promise: Option<String>,
    pub conditions: Vec<Condition>,
    /// When an event happened, in RFC 3339 UTC.
    pub done_at: Option<String>,
    pub tasks: Vec<Task>,
    #[serde(skip)]
    pub project_id: i64,
}

impl Later {
    pub fn open(&self) -> usize {
        self.tasks.iter().filter(|task| super::is_open_status(&task.status)).count()
    }
}

/// How much waits, by what it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct LaterCount {
    pub candidates: usize,
    pub events: usize,
    /// The tasks in reserve still open.
    pub reserve: usize,
}

impl LaterCount {
    /// The same in words; nothing, when nothing waits.
    pub fn told(&self) -> Option<String> {
        use crate::commands::plural;
        let parts: Vec<String> = [
            (self.candidates, plural(self.candidates, "candidate", "candidates")),
            (self.events, plural(self.events, "event", "events")),
            (self.reserve, format!("{} in reserve", plural(self.reserve, "task", "tasks"))),
        ]
        .into_iter()
        .filter_map(|(count, told)| (count > 0).then_some(told))
        .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

const COLUMNS: &str = "id, kind, title, notes, promise, done_at, project_id";

fn row_to_later(row: &Row) -> rusqlite::Result<Later> {
    let kind: String = row.get(1)?;
    Ok(Later {
        id: row.get(0)?,
        kind: LaterKind::parse(&kind).unwrap_or(LaterKind::Reserve),
        title: row.get(2)?,
        notes: row.get(3)?,
        promise: row.get(4)?,
        done_at: row.get(5)?,
        project_id: row.get(6)?,
        conditions: Vec::new(),
        tasks: Vec::new(),
    })
}

impl Db {
    /// What a project keeps for later, in the order of its kinds and then its
    /// own; an event that happened is history and not among them.
    pub fn later(&self, project_id: i64) -> Result<Vec<Later>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM later WHERE project_id = ?1 AND done_at IS NULL ORDER BY kind, position, id"
        ))?;
        let found = stmt.query_map([project_id], row_to_later)?.collect::<rusqlite::Result<Vec<_>>>()?;
        found.into_iter().map(|one| self.with_its_work(one)).collect()
    }

    /// One of them by its id, whatever project it is of.
    pub fn later_by_id(&self, id: i64) -> Result<Later> {
        let found = self
            .conn
            .query_row(&format!("SELECT {COLUMNS} FROM later WHERE id = ?1"), [id], row_to_later)
            .optional()?;
        match found {
            Some(one) => self.with_its_work(one),
            None => bail!("nothing waits under [{id}]; `rigger later list` shows what does"),
        }
    }

    fn with_its_work(&self, mut one: Later) -> Result<Later> {
        one.conditions = self
            .conn
            .prepare("SELECT id, body, met_at FROM conditions WHERE later_id = ?1 ORDER BY position, id")?
            .query_map([one.id], |r| {
                Ok(Condition {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    met_at: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let today = today();
        one.tasks = self
            .conn
            .prepare(&format!(
                "SELECT {} WHERE t.later_id = ?1 AND t.status <> 'dropped' ORDER BY {PLAN_ORDER}",
                task_columns()
            ))?
            .query_map([one.id], |r| row_to_task(r, &today))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(one)
    }

    /// The same as an export writes them: each a stage with no number.
    pub fn later_stages(&self, project_id: i64) -> Result<Vec<crate::hub::Stage>> {
        let stage = |one: Later| crate::hub::Stage {
            later: Some(one.kind),
            title: Some(one.title),
            notes: one.notes.unwrap_or_default(),
            promise: one.promise,
            conditions: one
                .conditions
                .into_iter()
                .map(|condition| crate::hub::Condition {
                    met: condition.met_at.is_some(),
                    text: condition.text,
                })
                .collect(),
            tasks: one
                .tasks
                .into_iter()
                .map(|task| crate::hub::Task {
                    done: task.status == "done",
                    title: task.title,
                    theme: task.theme.map(|theme| theme.title),
                })
                .collect(),
            depth: 2,
            gap_after: 1,
            ..Default::default()
        };
        Ok(self.later(project_id)?.into_iter().map(stage).collect())
    }

    pub fn later_count(&self, project_id: i64) -> Result<LaterCount> {
        let count = |sql: &str| self.conn.query_row(sql, [project_id], |r| r.get::<_, i64>(0)).map(|n| n as usize);
        Ok(LaterCount {
            candidates: count("SELECT COUNT(*) FROM later WHERE project_id = ?1 AND kind = 'candidate' AND done_at IS NULL")?,
            events: count("SELECT COUNT(*) FROM later WHERE project_id = ?1 AND kind = 'event' AND done_at IS NULL")?,
            reserve: count(
                "SELECT COUNT(*) FROM tasks t JOIN later l ON l.id = t.later_id
                  WHERE l.project_id = ?1 AND l.kind = 'reserve' AND t.status NOT IN ('done', 'dropped')",
            )?,
        })
    }

    /// Adds a thing for later, last of its kind, or finds the one of this
    /// title. Said to be of another kind, it is that from now on.
    pub fn add_later(&self, project_id: i64, kind: LaterKind, title: &str) -> Result<(i64, Change)> {
        let title = title.trim();
        if title.is_empty() || title.contains(['\n', '\r']) {
            bail!("a thing for later is known by its title, which is one line");
        }
        let held: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id, kind FROM later WHERE project_id = ?1 AND title = ?2 AND done_at IS NULL",
                params![project_id, title],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        const LAST: &str = "(SELECT COALESCE(MAX(position) + 1, 0) FROM later WHERE project_id = ?1 AND kind = ?2)";
        match held {
            Some((id, was)) if was == kind.word() => Ok((id, Change::Unchanged)),
            Some((id, _)) => {
                self.conn.execute(
                    &format!("UPDATE later SET position = {LAST}, kind = ?2 WHERE id = ?3"),
                    params![project_id, kind.word(), id],
                )?;
                Ok((id, Change::Updated))
            }
            None => {
                self.conn.execute(
                    &format!("INSERT INTO later (project_id, kind, title, position) VALUES (?1, ?2, ?3, {LAST})"),
                    params![project_id, kind.word(), title],
                )?;
                Ok((self.conn.last_insert_rowid(), Change::Added))
            }
        }
    }

    /// Adds a task to a thing for later, last in its list, unless it has one
    /// in these words.
    pub fn add_later_task(&self, later: i64, title: &str) -> Result<(i64, Change)> {
        let held: Option<i64> = self
            .conn
            .query_row("SELECT id FROM tasks WHERE later_id = ?1 AND title = ?2", params![later, title], |r| r.get(0))
            .optional()?;
        if let Some(id) = held {
            return Ok((id, Change::Unchanged));
        }
        self.conn.execute(
            "INSERT INTO tasks (project_id, later_id, title, status, created_at, position)
             SELECT project_id, id, ?2, 'new', ?3, (SELECT COALESCE(MAX(position) + 1, 0) FROM tasks WHERE later_id = ?1) FROM later WHERE id = ?1",
            params![later, title, now()],
        )?;
        Ok((self.conn.last_insert_rowid(), Change::Added))
    }

    /// Brings a line of a hub to a thing for later: the task of these words,
    /// with the box and the theme the line has. A full box closes; an empty
    /// one takes nothing back. Returns whether any of it was news.
    pub fn later_line(&self, later: i64, line: &crate::hub::Task) -> Result<Change> {
        let (id, change) = self.add_later_task(later, line.title.trim())?;
        let mut news = false;
        if line.done {
            news |= self.conn.execute(
                "UPDATE tasks SET status = 'done', closed_at = ?2 WHERE id = ?1 AND status NOT IN ('done', 'dropped')",
                params![id, now()],
            )? > 0;
        }
        if let Some(theme) = &line.theme {
            news |= self.theme_as_written(id, theme)?;
        }
        Ok(match change {
            Change::Unchanged if news => Change::Updated,
            change => change,
        })
    }

    /// Takes what a hub says about it, when that is news.
    pub fn later_as_written(&self, later: i64, notes: &str, promise: Option<&str>) -> Result<bool> {
        let notes = Some(notes.trim()).filter(|text| !text.is_empty());
        let changed = self.conn.execute(
            "UPDATE later SET notes = ?2, promise = COALESCE(?3, promise)
              WHERE id = ?1 AND (notes IS NOT ?2 OR promise IS NOT COALESCE(?3, promise))",
            params![later, notes, promise],
        )?;
        Ok(changed > 0)
    }

    /// Adds a condition to a milestone that waits, unless it has one in these
    /// words. Returns its id and whether it is new.
    pub fn add_later_condition(&self, later: i64, text: &str) -> Result<(i64, bool)> {
        let held: Option<i64> = self
            .conn
            .query_row("SELECT id FROM conditions WHERE later_id = ?1 AND body = ?2", params![later, text], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(id) = held {
            return Ok((id, false));
        }
        self.conn.execute(
            "INSERT INTO conditions (later_id, body, position)
             VALUES (?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM conditions WHERE later_id = ?1))",
            params![later, text],
        )?;
        Ok((self.conn.last_insert_rowid(), true))
    }

    /// Takes a version out of the plan and keeps it for later, with its tasks
    /// and what it promises. The versions behind it close ranks.
    pub fn set_aside(&self, project_id: i64, version: &str, kind: LaterKind, title: Option<&str>) -> Result<(i64, Vec<Renumbered>)> {
        let id = self.version_id_of(project_id, version)?;
        let (name, had, status): (String, Option<String>, String) =
            self.conn.query_row("SELECT name, title, status FROM versions WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
        if status != "planned" {
            bail!("{name} has shipped, and what went out does not wait");
        }
        let done: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tasks WHERE version_id = ?1 AND status = 'done'", [id], |r| r.get(0))?;
        if done > 0 {
            bail!("{name} has work done in it: it is begun, and its place is in the plan");
        }
        let Some(title) = title.or(had.as_deref()).map(str::trim).filter(|title| !title.is_empty()) else {
            bail!("{name} has no title to wait under; `--title` gives it one");
        };
        let tx = self.conn.unchecked_transaction()?;
        let (later, _) = self.add_later(project_id, kind, title)?;
        // Into a reserve that is there already, after what it holds.
        let last: i64 = tx.query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM tasks WHERE later_id = ?1", [later], |r| r.get(0))?;
        for (sql, args) in [
            (
                "UPDATE tasks SET version_id = NULL, later_id = ?2, position = COALESCE(position, 0) + ?3 WHERE version_id = ?1",
                params![id, later, last],
            ),
            (
                "UPDATE OR IGNORE conditions SET version_id = NULL, later_id = ?2 WHERE version_id = ?1",
                params![id, later],
            ),
            (
                "UPDATE later SET promise = COALESCE((SELECT promise FROM versions WHERE id = ?1), promise),
                        notes = COALESCE((SELECT notes FROM versions WHERE id = ?1), notes) WHERE id = ?2",
                params![id, later],
            ),
            ("DELETE FROM versions WHERE id = ?1", params![id]),
        ] {
            tx.execute(sql, args)?;
        }
        tx.commit()?;
        Ok((later, self.close_ranks(project_id)?))
    }

    /// Gives a thing for later its place in the plan: a version of its own
    /// under this number, or one the plan has already.
    pub fn bring_in(&self, later: &Later, version: &str) -> Result<(String, Change)> {
        let tx = self.conn.unchecked_transaction()?;
        let held = self.holds_version(later.project_id, version)?;
        let promises = later.promise.is_some() || !later.conditions.is_empty();
        if promises && (held || !super::is_milestone(version)) {
            bail!("'{}' promises something, which a milestone of its own does", later.title);
        }
        let title = (!held).then_some(later.title.as_str());
        let (id, name, change) = self.add_version(later.project_id, version, title)?;
        self.put_into(&later.tasks.iter().map(|task| task.id).collect::<Vec<_>>(), id)?;
        tx.execute(
            "UPDATE conditions SET version_id = ?2, later_id = NULL WHERE later_id = ?1",
            params![later.id, id],
        )?;
        if !held {
            tx.execute(
                "UPDATE versions SET promise = ?2, notes = ?3 WHERE id = ?1",
                params![id, later.promise, later.notes],
            )?;
        }
        tx.execute("DELETE FROM later WHERE id = ?1", [later.id])?;
        tx.commit()?;
        Ok((name, change))
    }

    /// Puts it at a place among its kind, counted from one.
    pub fn move_later(&self, later: &Later, place: usize) -> Result<()> {
        let mut order: Vec<i64> = self
            .later(later.project_id)?
            .into_iter()
            .filter(|one| one.kind == later.kind && one.id != later.id)
            .map(|one| one.id)
            .collect();
        order.insert(place.saturating_sub(1).min(order.len()), later.id);
        let tx = self.conn.unchecked_transaction()?;
        for (at, id) in order.iter().enumerate() {
            tx.execute("UPDATE later SET position = ?2 WHERE id = ?1", params![id, at as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Says that an event happened, and closes what was still open of it.
    pub fn later_happened(&self, later: &Later) -> Result<usize> {
        if later.kind != LaterKind::Event {
            bail!("'{}' is no event; `rigger later plan` gives it a version to go out in", later.title);
        }
        if let Some(at) = &later.done_at {
            bail!("'{}' happened on {}", later.title, crate::db::day_of(at));
        }
        let tx = self.conn.unchecked_transaction()?;
        let closed = tx.execute(
            "UPDATE tasks SET status = 'done', closed_at = ?2 WHERE later_id = ?1 AND status NOT IN ('done', 'dropped')",
            params![later.id, now()],
        )?;
        tx.execute("UPDATE later SET done_at = ?2 WHERE id = ?1", params![later.id, now()])?;
        tx.commit()?;
        Ok(closed)
    }

    /// Strikes it, with the tasks nobody will do.
    pub fn drop_later(&self, later: &Later) -> Result<usize> {
        if later.done_at.is_some() {
            bail!("'{}' happened, and what happened is not struck", later.title);
        }
        let tx = self.conn.unchecked_transaction()?;
        let struck = tx.execute(
            "UPDATE tasks SET status = 'dropped' WHERE later_id = ?1 AND status NOT IN ('done', 'dropped')",
            [later.id],
        )?;
        tx.execute("DELETE FROM later WHERE id = ?1", [later.id])?;
        tx.commit()?;
        Ok(struck)
    }
}
