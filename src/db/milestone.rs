//! Milestones: the versions that promise something.
//!
//! A major version, `vN.0.0`, is one named large thing. It says in a line what
//! it will be, and in a few conditions when it is ready - a state somebody can
//! look at, never a day. It goes out when its tasks are done and its
//! conditions met.
//!
//! One milestone of a project can be its alpha: a second line, built beside
//! the stable one.

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Db, now, version_order};

/// Whether a number is that of a milestone.
pub fn is_milestone(name: &str) -> bool {
    let (major, minor, patch) = version_order(name);
    major > 0 && minor == 0 && patch == 0
}

/// What a milestone is for, and when it is ready.
#[derive(Debug, Clone, Default, Serialize)]
// The page has a `Milestone` already: one still to begin.
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "Promised"))]
pub struct Milestone {
    /// What it will be, in one line.
    pub promise: Option<String>,
    /// What has to be true for it to go out, in order.
    pub conditions: Vec<Condition>,
}

impl Milestone {
    /// How many of its conditions nobody has said are met.
    pub fn unmet(&self) -> usize {
        self.conditions.iter().filter(|c| c.met_at.is_none()).count()
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Condition {
    pub id: i64,
    pub text: String,
    /// When somebody said it was met, in RFC 3339 UTC.
    pub met_at: Option<String>,
}

impl Db {
    /// What a version promises; nothing, for one that is no milestone.
    pub fn milestone(&self, version: i64) -> Result<Option<Milestone>> {
        let (name, promise): (String, Option<String>) = self
            .conn
            .query_row("SELECT name, promise FROM versions WHERE id = ?1", [version], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if !is_milestone(&name) {
            return Ok(None);
        }
        let mut stmt = self
            .conn
            .prepare("SELECT id, body, met_at FROM conditions WHERE version_id = ?1 ORDER BY position, id")?;
        let conditions = stmt
            .query_map([version], |r| {
                Ok(Condition {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    met_at: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(Milestone { promise, conditions }))
    }

    /// Says what a milestone promises, in place of what it promised before.
    /// Returns whether that changed anything.
    pub fn set_promise(&self, version: i64, promise: &str) -> Result<bool> {
        self.only_a_milestone(version)?;
        let promise = one_line(promise, "a promise")?;
        let changed = self.conn.execute(
            "UPDATE versions SET promise = ?1 WHERE id = ?2 AND promise IS NOT ?1",
            params![promise, version],
        )?;
        Ok(changed > 0)
    }

    /// Adds a condition of a milestone, last, unless it has one in these
    /// words. Returns its id and whether it is new.
    pub fn add_condition(&self, version: i64, text: &str) -> Result<(i64, bool)> {
        self.only_a_milestone(version)?;
        let text = one_line(text, "a condition")?;
        let held: Option<i64> = self
            .conn
            .query_row("SELECT id FROM conditions WHERE version_id = ?1 AND body = ?2", params![version, text], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(id) = held {
            return Ok((id, false));
        }
        self.conn.execute(
            "INSERT INTO conditions (version_id, body, position)
             VALUES (?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM conditions WHERE version_id = ?1))",
            params![version, text],
        )?;
        Ok((self.conn.last_insert_rowid(), true))
    }

    /// Says a condition is met, or that it is not after all. Returns it as it
    /// stands, and whether that is news.
    pub fn meet_condition(&self, id: i64, met: bool) -> Result<(Condition, bool)> {
        let changed = self.conn.execute(
            "UPDATE conditions SET met_at = ?1 WHERE id = ?2 AND (met_at IS NULL) = ?3",
            params![met.then(now), id, met],
        )?;
        Ok((self.condition(id)?, changed > 0))
    }

    /// Takes a condition off its milestone. Returns its words.
    pub fn drop_condition(&self, id: i64) -> Result<String> {
        let text = self.condition(id)?.text;
        self.conn.execute("DELETE FROM conditions WHERE id = ?1", [id])?;
        Ok(text)
    }

    /// Makes a milestone still to come the project's alpha, or leaves the
    /// project with none. Returns whether that changed anything.
    pub fn set_alpha(&self, project: i64, version: Option<i64>) -> Result<bool> {
        if let Some(version) = version {
            self.only_a_milestone(version)?;
            let (name, status): (String, String) = self
                .conn
                .query_row("SELECT name, status FROM versions WHERE id = ?1", [version], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if status != "planned" {
                bail!("{name} is out already; an alpha is on the way to a milestone still to come");
            }
        }
        // An alpha whose milestone went out is none, so leaving that one is no news.
        let was = self.alpha_of(project)?;
        self.conn
            .execute("UPDATE projects SET alpha_id = ?1 WHERE id = ?2", params![version, project])?;
        Ok(was != version)
    }

    /// The milestone a project builds as its alpha, while it is still to come.
    pub fn alpha_of(&self, project: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT v.id FROM projects p JOIN versions v ON v.id = p.alpha_id WHERE p.id = ?1 AND v.status = 'planned'",
                [project],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The id of a version of a project by its name, which has to be there.
    pub fn version_id_of(&self, project: i64, name: &str) -> Result<i64> {
        self.version_id(project, Some(name))?
            .with_context(|| format!("no version {name} in the record"))
    }

    fn condition(&self, id: i64) -> Result<Condition> {
        let found = self
            .conn
            .query_row("SELECT id, body, met_at FROM conditions WHERE id = ?1", [id], |r| {
                Ok(Condition {
                    id: r.get(0)?,
                    text: r.get(1)?,
                    met_at: r.get(2)?,
                })
            })
            .optional()?;
        match found {
            Some(condition) => Ok(condition),
            None => bail!("no condition [{id}] in the record; `rigger version show` lists them"),
        }
    }

    fn only_a_milestone(&self, version: i64) -> Result<()> {
        let name: String = self.conn.query_row("SELECT name FROM versions WHERE id = ?1", [version], |r| r.get(0))?;
        if !is_milestone(&name) {
            bail!("{name} is not a milestone: a promise and its conditions belong to a major version, such as v2.0.0");
        }
        Ok(())
    }
}

/// A text kept as a line of a list, which is what a hub makes of it.
fn one_line<'a>(text: &'a str, what: &str) -> Result<&'a str> {
    let text = text.trim();
    if text.is_empty() || text.contains(['\n', '\r']) {
        bail!("{what} is one line");
    }
    Ok(text)
}
