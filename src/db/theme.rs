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

use super::mockups::{MOCKUP_COLUMNS, MOCKUP_JOIN, mockup_from};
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
    /// The mockup it begins with, when there is a screen in it.
    pub mockup: Option<super::Mockup>,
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

/// Where lines stand together: a version of the plan, or a thing that waits
/// outside it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Home {
    project: i64,
    version: Option<i64>,
    later: Option<i64>,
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
        let mut home: Option<Home> = None;
        for &task in tasks {
            let (stands, status) = self.plan_line(task)?;
            if status == "dropped" {
                bail!("[{task}] was struck from the plan");
            }
            if *home.get_or_insert(stands) != stands {
                bail!("[{task}] stands in another version than the lines before it; a theme is done in one");
            }
        }
        let Some(home) = home else {
            bail!("name the lines that make it up: `rigger version show` lists their ids");
        };
        let held: Option<i64> = self
            .conn
            .query_row(
                "SELECT h.id FROM themes h JOIN tasks t ON t.theme_id = h.id WHERE t.version_id IS ?1 AND t.later_id IS ?2 AND h.title = ?3 ORDER BY h.id LIMIT 1",
                params![home.version, home.later, title],
                |r| r.get(0),
            )
            .optional()?;
        let id = match held {
            Some(id) => id,
            None => {
                self.conn
                    .execute("INSERT INTO themes (project_id, title) VALUES (?1, ?2)", params![home.project, title])?;
                self.conn.last_insert_rowid()
            }
        };
        for task in tasks {
            self.conn.execute("UPDATE tasks SET theme_id = ?1 WHERE id = ?2", params![id, task])?;
        }
        self.settle_order(home)?;
        self.forget_empty_themes()?;
        write.commit()?;
        self.theme(id)
    }

    /// Brings themes into a version still to come, from another one, from what
    /// waits outside the plan or from another place in the same version. Each is
    /// named by any line of it, and a line in no theme is one. They stand
    /// together from `place`, counted from one, or last. Returns the lines
    /// brought, in the order they stand.
    ///
    /// What is done of a theme stays where it was done, and goes out from there.
    /// Within one version the whole of it moves.
    pub fn take_into(&self, project: i64, version: &str, lines: &[i64], place: Option<usize>) -> Result<(String, Vec<i64>)> {
        let id = self.version_id(project, Some(version))?.context("no version was named")?;
        let (name, status): (String, String) = self
            .conn
            .query_row("SELECT name, status FROM versions WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if status != "planned" {
            bail!("{name} has shipped, and nothing more goes into it");
        }
        let write = self.conn.unchecked_transaction()?;
        let mut from: Vec<Home> = Vec::new();
        let mut brought: Vec<i64> = Vec::new();
        for &line in lines {
            let (home, status) = self.plan_line(line)?;
            if home.project != project {
                bail!("[{line}] is in the plan of another project");
            }
            let stays = home.version == Some(id);
            if status == "dropped" || (status == "done" && !stays) {
                bail!(
                    "[{line}] is {}, and stays where it is",
                    if status == "done" { "done" } else { "struck from the plan" }
                );
            }
            let theme = self.lines_with(home, line, stays)?;
            brought.extend(theme.into_iter().filter(|one| !brought.contains(one)).collect::<Vec<_>>());
            if !from.contains(&home) {
                from.push(home);
            }
        }
        self.join_same_titles(id, &brought)?;
        for line in &brought {
            self.conn
                .execute("UPDATE tasks SET version_id = ?2, later_id = NULL WHERE id = ?1", params![line, id])?;
        }
        for home in from.into_iter().filter(|home| home.version != Some(id)) {
            self.settle_order(home)?;
        }

        let here = Home {
            project,
            version: Some(id),
            later: None,
        };
        // The lines in the order they stand without the ones brought, a theme
        // at a time; a theme that was here already takes in its new lines.
        let mut standing: Vec<(Option<i64>, Vec<i64>)> = Vec::new();
        let mut coming: Vec<(Option<i64>, Vec<i64>)> = Vec::new();
        for (line, theme) in self.lines_of(here)? {
            let into = if brought.contains(&line) { &mut coming } else { &mut standing };
            match into.iter_mut().find(|(of, _)| of.is_some() && *of == theme) {
                Some((_, lines)) => lines.push(line),
                None => into.push((theme, vec![line])),
            }
        }
        coming.sort_by_key(|(_, lines)| brought.iter().position(|line| lines.contains(line)));
        for (theme, lines) in std::mem::take(&mut coming) {
            match standing.iter_mut().find(|(of, _)| of.is_some() && *of == theme) {
                Some((_, held)) => held.extend(lines),
                None => coming.push((theme, lines)),
            }
        }
        let at = place.map_or(standing.len(), |place| place.saturating_sub(1).min(standing.len()));
        standing.splice(at..at, coming);
        let order: Vec<i64> = standing.into_iter().flat_map(|(_, lines)| lines).collect();
        self.number(&order)?;
        self.forget_empty_themes()?;
        write.commit()?;
        brought.sort_by_key(|line| order.iter().position(|one| one == line));
        Ok((name, brought))
    }

    /// The lines of the theme a line is in, where it stands: every one of them,
    /// or those still open.
    fn lines_with(&self, home: Home, line: i64, done_too: bool) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.id FROM tasks t JOIN tasks named ON named.id = ?1
              WHERE t.id = named.id
                 OR (t.theme_id = named.theme_id AND t.version_id IS ?2 AND t.later_id IS ?3
                     AND t.status <> 'dropped' AND (?4 OR t.status <> 'done'))
              ORDER BY COALESCE(t.position, t.id), t.id",
        )?;
        let lines = stmt.query_map(params![line, home.version, home.later, done_too], |r| r.get(0))?;
        Ok(lines.collect::<rusqlite::Result<_>>()?)
    }

    /// Puts lines on their way to a version under the theme it has of the same
    /// title: two of one title side by side are one.
    fn join_same_titles(&self, version: i64, lines: &[i64]) -> Result<()> {
        for line in lines {
            self.conn.execute(
                "UPDATE tasks SET theme_id = COALESCE(
                     (SELECT MIN(held.id) FROM themes held JOIN tasks t ON t.theme_id = held.id
                       WHERE t.version_id = ?2 AND t.status <> 'dropped'
                         AND held.title = (SELECT title FROM themes WHERE id = tasks.theme_id)),
                     theme_id)
                  WHERE id = ?1 AND theme_id IS NOT NULL",
                params![line, version],
            )?;
        }
        Ok(())
    }

    /// Takes lines out of their themes. Says how many were in one.
    pub fn take_out_of_theme(&self, tasks: &[i64]) -> Result<usize> {
        let write = self.conn.unchecked_transaction()?;
        let mut taken = 0;
        for &task in tasks {
            let (home, _) = self.plan_line(task)?;
            taken += self
                .conn
                .execute("UPDATE tasks SET theme_id = NULL WHERE id = ?1 AND theme_id IS NOT NULL", [task])?;
            self.settle_order(home)?;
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

    /// The project a theme is of.
    pub fn project_of_theme(&self, id: i64) -> Result<i64> {
        self.theme(id)?;
        Ok(self.conn.query_row("SELECT project_id FROM themes WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// Closes every line of a theme still open, wherever it stands. Returns
    /// their ids: none, when it was done already. An id is one digit away from
    /// another project's, and one of those is refused.
    pub fn close_theme(&self, project: i64, id: i64) -> Result<(Theme, Vec<i64>)> {
        let theme = self.theme(id)?;
        if self.project_of_theme(id)? != project {
            bail!("theme {id} is another project's: {}", theme.title);
        }
        theme.ensure_drawn()?;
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
            .query_row(
                &format!("SELECT h.id, h.title, {MOCKUP_COLUMNS} FROM themes h {MOCKUP_JOIN} WHERE h.id = ?1"),
                [id],
                |r| {
                    Ok(Theme {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        mockup: mockup_from(r, 2)?,
                    })
                },
            )
            .optional()?
            .with_context(|| format!("no theme {id} in the record; `rigger version show` lists them"))
    }

    /// Where a line of a plan stands, and its status.
    fn plan_line(&self, task: i64) -> Result<(Home, String)> {
        let found: Option<(Home, String)> = self
            .conn
            .query_row("SELECT project_id, version_id, later_id, status FROM tasks WHERE id = ?1", [task], |r| {
                let home = Home {
                    project: r.get(0)?,
                    version: r.get(1)?,
                    later: r.get(2)?,
                };
                Ok((home, r.get(3)?))
            })
            .optional()?;
        match found {
            Some((
                Home {
                    version: None, later: None, ..
                },
                _,
            )) => bail!("[{task}] is a card, not a line of a plan"),
            Some(found) => Ok(found),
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

    /// Numbers the lines that stand together as they are shown, so that a hub written
    /// from the record and read back finds each where it left it.
    fn settle_order(&self, home: Home) -> Result<()> {
        let order: Vec<i64> = self.lines_of(home)?.into_iter().map(|(line, _)| line).collect();
        self.number(&order)
    }

    /// The lines that stand together, in the order they are shown, each with
    /// its theme.
    fn lines_of(&self, home: Home) -> Result<Vec<(i64, Option<i64>)>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.id, t.theme_id FROM tasks t WHERE t.version_id IS ?1 AND t.later_id IS ?2 AND t.status <> 'dropped' ORDER BY {PLAN_ORDER}"
        ))?;
        let lines = stmt.query_map([home.version, home.later], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(lines.collect::<rusqlite::Result<_>>()?)
    }

    fn number(&self, lines: &[i64]) -> Result<()> {
        for (at, line) in lines.iter().enumerate() {
            self.conn.execute("UPDATE tasks SET position = ?1 WHERE id = ?2", params![at as i64, line])?;
        }
        Ok(())
    }

    fn forget_empty_themes(&self) -> Result<()> {
        self.conn
            .execute("DELETE FROM themes WHERE NOT EXISTS (SELECT 1 FROM tasks WHERE theme_id = themes.id)", [])?;
        Ok(())
    }
}
