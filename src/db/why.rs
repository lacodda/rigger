//! What `why` asks of the record: see `crate::why`.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use super::projects::{PROJECT_COLUMNS, row_to_project};
use super::theme::THEME_OF;
use super::{Db, Found, Project, VersionFacts, is_open_status};

/// A task as an answer about it says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TaskFacts {
    pub id: i64,
    pub title: String,
    pub status: String,
    /// The version it is in; none while it waits outside the plan.
    pub version: Option<String>,
    pub theme: Option<ThemeNamed>,
    pub created_at: String,
    pub closed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ThemeNamed {
    pub id: i64,
    pub title: String,
}

impl TaskFacts {
    pub fn is_open(&self) -> bool {
        is_open_status(&self.status)
    }
}

const FACTS: &str = "SELECT t.id, t.title, t.status, v.name, h.id, h.title, t.created_at, t.closed_at
     FROM tasks t LEFT JOIN versions v ON v.id = t.version_id LEFT JOIN themes h ON h.id = t.theme_id";

fn facts(r: &Row) -> rusqlite::Result<TaskFacts> {
    let theme: Option<i64> = r.get(4)?;
    Ok(TaskFacts {
        id: r.get(0)?,
        title: r.get(1)?,
        status: r.get(2)?,
        version: r.get(3)?,
        theme: match theme {
            Some(id) => Some(ThemeNamed { id, title: r.get(5)? }),
            None => None,
        },
        created_at: r.get(6)?,
        closed_at: r.get(7)?,
    })
}

/// The columns of a `Found`, from the events `e` of the projects `p`.
const FOUND: &str = "SELECT e.id, p.name, e.kind, e.created_at, e.body, e.author, e.commit_hash, (SELECT key FROM tasks WHERE id = e.task_id)
     FROM events e JOIN projects p ON p.id = e.project_id";

impl Db {
    pub fn task_facts(&self, id: i64) -> Result<Option<TaskFacts>> {
        Ok(self.conn.query_row(&format!("{FACTS} WHERE t.id = ?1"), [id], facts).optional()?)
    }

    pub fn project_of_task(&self, id: i64) -> Result<Project> {
        Ok(self.conn.query_row(
            &format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE id = (SELECT project_id FROM tasks WHERE id = ?1)"),
            [id],
            row_to_project,
        )?)
    }

    /// The line a project's work is about right now: the first active one, when
    /// every active line is of one theme. With two themes in hand there is no
    /// telling which of them something is about, and it is left unsaid.
    pub fn theme_in_hand(&self, project_id: i64) -> Result<Option<i64>> {
        let (themes, first): (i64, Option<i64>) = self.conn.query_row(
            &format!(
                "SELECT COUNT(DISTINCT {THEME_OF}), MIN(t.id) FROM tasks t
                  WHERE t.project_id = ?1 AND t.key IS NULL AND t.status = 'active'"
            ),
            [project_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(first.filter(|_| themes == 1))
    }

    pub fn lines_of_theme(&self, theme: i64) -> Result<Vec<TaskFacts>> {
        let mut stmt = self.conn.prepare(&format!(
            "{FACTS} WHERE t.theme_id = ?1 AND t.status <> 'dropped' ORDER BY COALESCE(t.position, t.id), t.id"
        ))?;
        let rows = stmt.query_map([theme], facts)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The task a project closed last before a moment, by more than `apart`
    /// seconds, and none of `except`.
    pub fn closed_before(&self, project_id: i64, moment: &str, apart: i64, except: &[i64]) -> Result<Option<TaskFacts>> {
        let mut stmt = self.conn.prepare(&format!(
            "{FACTS} WHERE t.project_id = ?1 AND t.status = 'done' AND unixepoch(t.closed_at) < unixepoch(?2) - ?3
              ORDER BY unixepoch(t.closed_at) DESC, t.id DESC"
        ))?;
        let rows = stmt.query_map(params![project_id, moment, apart], facts)?;
        for row in rows {
            let task = row?;
            if !except.contains(&task.id) {
                return Ok(Some(task));
            }
        }
        Ok(None)
    }

    /// The events of a project by these ids that were there when a task was
    /// written, and that a task can come from: a number in its words may well
    /// be another task, or nothing.
    pub fn events_named(&self, project_id: i64, ids: &[i64], written: &str) -> Result<Vec<Found>> {
        let marks = vec!["?"; ids.len()].join(",");
        let sql = format!(
            "{FOUND} WHERE e.id IN ({marks}) AND e.project_id = ? AND e.created_at <= ?
                AND e.kind NOT IN ('change', 'gate', 'shipped', 'next', 'withdrawn') ORDER BY e.created_at, e.id"
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = ids.iter().map(|id| Box::new(*id) as Box<dyn rusqlite::ToSql>).collect();
        params.push(Box::new(project_id));
        params.push(Box::new(written.to_string()));
        self.found(&sql, &params)
    }

    /// What was written about these tasks, oldest first.
    pub fn events_about(&self, tasks: &[i64]) -> Result<Vec<Found>> {
        let marks = vec!["?"; tasks.len()].join(",");
        let sql = format!("{FOUND} WHERE e.task_id IN ({marks}) AND e.kind <> 'withdrawn' ORDER BY e.created_at, e.id");
        let params: Vec<Box<dyn rusqlite::ToSql>> = tasks.iter().map(|id| Box::new(*id) as Box<dyn rusqlite::ToSql>).collect();
        self.found(&sql, &params)
    }

    /// The ids of the events of a project that say which task they are about.
    pub fn events_of_tasks(&self, project_id: i64) -> Result<HashSet<i64>> {
        let mut stmt = self.conn.prepare("SELECT id FROM events WHERE project_id = ?1 AND task_id IS NOT NULL")?;
        let rows = stmt.query_map([project_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every version of a project that is in the plan or out of it.
    pub fn version_facts(&self, project_id: i64) -> Result<Vec<VersionFacts>> {
        self.versions_where("project_id = ?1", project_id)
    }

    /// Its releases: a version that went out inside another's is none.
    pub fn releases(&self, project_id: i64) -> Result<Vec<VersionFacts>> {
        self.versions_where("project_id = ?1 AND shipped_at IS NOT NULL AND shipped_in IS NULL", project_id)
    }

    fn versions_where(&self, which: &str, project_id: i64) -> Result<Vec<VersionFacts>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT name, title, status, shipped_at, shipped_ts FROM versions WHERE {which}"))?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(VersionFacts {
                name: r.get(0)?,
                title: r.get(1)?,
                status: r.get(2)?,
                shipped_at: r.get(3)?,
                shipped_ts: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The decisions of a project, oldest first, each with what it is about - a
    /// theme, or a task of none - and its moment.
    pub fn decisions(&self, project_id: i64) -> Result<Vec<(Option<String>, String, Found)>> {
        let sql = format!("{FOUND} WHERE e.project_id = ?1 AND e.kind = 'decision' ORDER BY e.created_at, e.id");
        let found = self.found(&sql, &[Box::new(project_id)])?;
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(h.title, t.title), e.created_at FROM events e
               LEFT JOIN tasks t ON t.id = e.task_id LEFT JOIN themes h ON h.id = t.theme_id
              WHERE e.project_id = ?1 AND e.kind = 'decision' ORDER BY e.created_at, e.id",
        )?;
        let about = stmt
            .query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(Option<String>, String)>>>()?;
        Ok(about.into_iter().zip(found).map(|((theme, at), found)| (theme, at, found)).collect())
    }
}
