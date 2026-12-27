//! Themes: the lines of a plan that make up one coherent thing.
//!
//! A version is some six to ten of them under one title, and a turn is one. A
//! line that belongs to none is a theme of its own, so a plan written before
//! there were themes reads as it always did.
//!
//! A theme does not say which version it is in: its lines do. When a version
//! ships with half a theme done and the rest moves on, both halves keep its
//! name. One with no line left is gone.

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Db, now};

/// The order lines stand in, for a query that calls the tasks `t`: a theme
/// where its first line is, its lines together.
pub const PLAN_ORDER: &str = "COALESCE((SELECT MIN(COALESCE(first.position, first.id)) FROM tasks first \
     WHERE first.version_id = t.version_id AND first.theme_id = t.theme_id AND first.status <> 'dropped'), t.position, t.id), \
     COALESCE(t.position, t.id), t.id";

/// What a line counts as when themes are counted, for a query that calls the
/// tasks `t`: its theme, or itself. Ids of both begin at 1, so the sign keeps
/// them apart.
pub const THEME_OF: &str = "COALESCE(t.theme_id, -t.id)";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Theme {
    pub id: i64,
    pub title: String,
}

/// A title as it is kept: one line, and without the marks a hub sets it off
/// with, which would end it early when the plan is read back.
fn theme_title(title: &str) -> Result<&str> {
    let title = title.trim();
    if title.is_empty() {
        bail!("a theme has a title; `rigger theme clear` takes lines out of one");
    }
    if title.contains(['\n', '\r']) || title.contains("**") {
        bail!("a theme's title is one line without `**`: a hub writes it in bold");
    }
    Ok(title)
}

/// Lines of a plan in the order they stand, cut where one theme ends and the
/// next begins. A line of none stands alone.
pub fn by_theme<'a>(tasks: impl IntoIterator<Item = &'a super::Task>) -> Vec<(Option<&'a Theme>, Vec<&'a super::Task>)> {
    let mut cut: Vec<(Option<&Theme>, Vec<&super::Task>)> = Vec::new();
    for task in tasks {
        match (cut.last_mut(), &task.theme) {
            (Some((Some(theme), lines)), Some(own)) if theme.id == own.id => lines.push(task),
            (_, own) => cut.push((own.as_ref(), vec![task])),
        }
    }
    cut
}

impl Db {
    /// Puts lines of a plan under one theme: the one of this title that their
    /// version has already, or a new one.
    ///
    /// The ids are the whole address, as an event's is. Lines of two versions
    /// are refused: a theme is what is done in one sitting.
    pub fn put_under_theme(&self, title: &str, tasks: &[i64]) -> Result<Theme> {
        let title = theme_title(title)?;
        let write = self.conn.unchecked_transaction()?;
        let mut home: Option<(i64, i64)> = None;
        for &task in tasks {
            let (project, version, status) = self.plan_line(task)?;
            if status == "dropped" {
                bail!("[{task}] was struck from the plan");
            }
            if *home.get_or_insert((project, version)) != (project, version) {
                bail!("[{task}] stands in another version than the lines before it; a theme is done in one");
            }
        }
        let Some((project, version)) = home else {
            bail!("name the lines that make it up: `rigger version show` lists their ids");
        };
        let held: Option<i64> = self
            .conn
            .query_row(
                "SELECT h.id FROM themes h JOIN tasks t ON t.theme_id = h.id WHERE t.version_id = ?1 AND h.title = ?2 ORDER BY h.id LIMIT 1",
                params![version, title],
                |r| r.get(0),
            )
            .optional()?;
        let id = match held {
            Some(id) => id,
            None => {
                self.conn
                    .execute("INSERT INTO themes (project_id, title) VALUES (?1, ?2)", params![project, title])?;
                self.conn.last_insert_rowid()
            }
        };
        for task in tasks {
            self.conn.execute("UPDATE tasks SET theme_id = ?1 WHERE id = ?2", params![id, task])?;
        }
        self.settle_order(version)?;
        self.forget_empty_themes()?;
        write.commit()?;
        Ok(Theme { id, title: title.to_string() })
    }

    /// Takes lines out of their themes. Says how many were in one.
    pub fn take_out_of_theme(&self, tasks: &[i64]) -> Result<usize> {
        let write = self.conn.unchecked_transaction()?;
        let mut taken = 0;
        for &task in tasks {
            let (_, version, _) = self.plan_line(task)?;
            taken += self
                .conn
                .execute("UPDATE tasks SET theme_id = NULL WHERE id = ?1 AND theme_id IS NOT NULL", [task])?;
            self.settle_order(version)?;
        }
        self.forget_empty_themes()?;
        write.commit()?;
        Ok(taken)
    }

    /// Gives a theme another title, wherever its lines stand. Returns the one
    /// it had.
    pub fn rename_theme(&self, id: i64, title: &str) -> Result<String> {
        let title = theme_title(title)?;
        let was = self.theme(id)?.title;
        self.conn.execute("UPDATE themes SET title = ?1 WHERE id = ?2", params![title, id])?;
        Ok(was)
    }

    /// Closes every line of a theme still open, wherever it stands. Returns
    /// their ids: none, when it was done already.
    pub fn close_theme(&self, id: i64) -> Result<(Theme, Vec<i64>)> {
        let theme = self.theme(id)?;
        let mut stmt = self.conn.prepare(
            "UPDATE tasks SET status = 'done', closed_at = ?2
              WHERE theme_id = ?1 AND status NOT IN ('done', 'dropped')
             RETURNING id",
        )?;
        let mut closed: Vec<i64> = stmt.query_map(params![id, now()], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        closed.sort_unstable();
        Ok((theme, closed))
    }

    pub fn theme(&self, id: i64) -> Result<Theme> {
        self.conn
            .query_row("SELECT id, title FROM themes WHERE id = ?1", [id], |r| {
                Ok(Theme {
                    id: r.get(0)?,
                    title: r.get(1)?,
                })
            })
            .optional()?
            .with_context(|| format!("no theme {id} in the record; `rigger version show` lists them"))
    }

    /// Which project and version a line of a plan stands in, and its status.
    fn plan_line(&self, task: i64) -> Result<(i64, i64, String)> {
        let found: Option<(i64, Option<i64>, String)> = self
            .conn
            .query_row("SELECT project_id, version_id, status FROM tasks WHERE id = ?1", [task], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        match found {
            Some((project, Some(version), status)) => Ok((project, version, status)),
            Some((_, None, _)) => bail!("[{task}] is a card, not a line of a plan"),
            None => bail!("no task [{task}] in the record; `rigger version show` lists the ids"),
        }
    }

    /// The theme a hub's plan writes a line under. A line it writes under none
    /// keeps the one the record gave it: a hub written before there were themes
    /// says nothing of them. Returns whether that changed anything.
    pub fn theme_as_written(&self, task: i64, title: &str) -> Result<bool> {
        let held: Option<String> = self
            .conn
            .query_row("SELECT h.title FROM tasks t JOIN themes h ON h.id = t.theme_id WHERE t.id = ?1", [task], |r| {
                r.get(0)
            })
            .optional()?;
        if held.as_deref() == Some(title.trim()) {
            return Ok(false);
        }
        self.put_under_theme(title, &[task])?;
        Ok(true)
    }

    /// Numbers the lines of a version as they are shown, so that a hub written
    /// from the record and read back finds each where it left it.
    fn settle_order(&self, version: i64) -> Result<()> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.id FROM tasks t WHERE t.version_id = ?1 AND t.status <> 'dropped' ORDER BY {PLAN_ORDER}"
        ))?;
        let ids: Vec<i64> = stmt.query_map([version], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for (at, id) in ids.iter().enumerate() {
            self.conn.execute("UPDATE tasks SET position = ?1 WHERE id = ?2", params![at as i64, id])?;
        }
        Ok(())
    }

    fn forget_empty_themes(&self) -> Result<()> {
        self.conn
            .execute("DELETE FROM themes WHERE NOT EXISTS (SELECT 1 FROM tasks WHERE theme_id = themes.id)", [])?;
        Ok(())
    }
}
