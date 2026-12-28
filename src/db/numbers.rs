//! The numbers of a plan: how a version gets one, gives it up, and what
//! happens to the versions behind it.
//!
//! What a version is called in a plan is its title, and its place is its order.
//! The number is the next free one, and stays provisional until the release: a
//! version struck, or gone out as part of another, leaves no hole behind it.

use anyhow::{Context, Result, bail};
use rusqlite::{Transaction, params};
use serde::Serialize;

use super::releases::OWN_RELEASE;
use super::{Change, Db, is_milestone, named_order, version_order};

/// A number a stage gave up for another, as `version move` left it.
#[derive(Debug, Clone, Serialize)]
pub struct Renumbered {
    pub from: String,
    pub to: String,
}

/// What became of a version folded into another.
#[derive(Debug, Clone, Serialize)]
pub struct Folded {
    pub version: String,
    pub title: Option<String>,
    /// It keeps its own entry, as a version that went out in the other's
    /// release. Otherwise its tasks are the other's now and its number is free.
    pub went_out: bool,
    /// How many of its tasks the other took over.
    pub tasks: usize,
}

/// A version as its number is worked out.
struct Row {
    id: i64,
    name: String,
    title: Option<String>,
    heading: Option<String>,
    status: String,
    /// It went out by itself: a tag says so, or the engine that released it.
    own_release: bool,
    shipped_in: Option<i64>,
}

impl Row {
    fn order(&self) -> (u32, u32, u32) {
        version_order(&self.name)
    }

    fn is_planned(&self) -> bool {
        self.status == "planned"
    }

    fn is_shipped(&self) -> bool {
        self.status == "shipped"
    }
}

/// The heading of a stage the record composes itself.
fn stage_heading(name: &str, title: Option<&str>) -> String {
    match title {
        Some(title) => format!("{name} · {title}"),
        None => name.to_string(),
    }
}

/// The number after this one, in the same spelling: a patch counts patches,
/// and anything else counts minors. Never a major: a major is a place on the
/// owner's map, not the next free number.
fn next_number(name: &str) -> String {
    let (major, minor, patch) = version_order(name);
    let parts = name.trim_start_matches(['v', 'V']).split('.').count();
    match (patch, parts) {
        (1.., _) => format!("v{major}.{minor}.{}", patch + 1),
        (0, 3..) => format!("v{major}.{}.0", minor + 1),
        (0, _) => format!("v{major}.{}", minor + 1),
    }
}

impl Db {
    /// Adds a stage to a project's plan, or finds the one already there by
    /// value (`v1.4` is `v1.4.0`). A title given to a stage that has one
    /// replaces it; one left out keeps it.
    ///
    /// The heading is written as an export would compose it, so that the
    /// stage reads as the plan's own - one with neither title nor heading
    /// is what a tag leaves behind, and `doctor` tells the two apart.
    pub fn add_version(&self, project_id: i64, name: &str, title: Option<&str>) -> Result<(i64, String, Change)> {
        let wanted = version_order(name);
        // A number the plan struck is free: finding its row said the stage was
        // in the plan already, and put new tasks under a stage nothing shows.
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, title FROM versions WHERE project_id = ?1 AND status <> 'dropped'")?;
        let found = stmt
            .query_map([project_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .find(|(_, n, _)| version_order(n) == wanted);
        match found {
            Some((id, name, had)) => match title {
                Some(title) if had.as_deref() != Some(title) => {
                    self.conn.execute(
                        "UPDATE versions SET title = ?1, heading = ?2 WHERE id = ?3",
                        params![title, stage_heading(&name, Some(title)), id],
                    )?;
                    Ok((id, name, Change::Updated))
                }
                _ => Ok((id, name, Change::Unchanged)),
            },
            None => {
                // Last in the plan, in the block the plan's last stage is in,
                // laid out as an import of the exported plan would lay it out
                // - so that the trip through a hub and back changes nothing.
                vacate_struck(&self.conn, project_id, name)?;
                let (rank, after_prose): (i64, i64) = self.conn.query_row(
                    "SELECT COALESCE(MAX(rank) + 1, 0), COALESCE((SELECT after_prose FROM versions WHERE project_id = ?1 AND status <> 'shipped' ORDER BY rank DESC LIMIT 1), 0)
                     FROM versions WHERE project_id = ?1 AND status <> 'shipped'",
                    [project_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                self.conn.execute(
                    "INSERT INTO versions (project_id, name, title, status, heading, heading_depth, rank, after_prose, gap_after)
                     VALUES (?1, ?2, ?3, 'planned', ?4, 2, ?5, ?6, 1)",
                    params![project_id, name, title, stage_heading(name, title), rank, after_prose],
                )?;
                Ok((self.conn.last_insert_rowid(), name.to_string(), Change::Added))
            }
        }
    }

    /// Says what there is to know about a version beyond its tasks, in place
    /// of what was said before. Nothing, when the text is empty.
    pub fn note_version(&self, version: i64, notes: &str) -> Result<()> {
        let notes = Some(notes.trim()).filter(|notes| !notes.is_empty());
        self.conn
            .execute("UPDATE versions SET notes = ?2 WHERE id = ?1 AND notes IS NOT ?2", params![version, notes])?;
        Ok(())
    }

    /// Gives a stage still to come another number, in the record.
    ///
    /// The row keeps its id, so its tasks, their history and the links anchored
    /// on it follow without being matched by anything. A number another stage
    /// holds is refused unless `shift` says to move that stage up as well, and
    /// the one behind it if it is in the way too; the shift stops at the first
    /// free number, the one this stage just gave up among them.
    pub fn move_version(&self, project_id: i64, from: &str, to: &str, shift: bool) -> Result<Vec<Renumbered>> {
        let rows = self.numbered(project_id)?;
        let planned = || rows.iter().filter(|row| row.is_planned());

        let wanted = named_order(from)?;
        let Some(moving) = planned().find(|row| version_order(&row.name) == wanted) else {
            match rows.iter().find(|row| row.is_shipped() && version_order(&row.name) == wanted) {
                Some(row) => bail!("{} has shipped, and its number belongs to its tag", row.name),
                None => bail!("{from} is not a stage of the plan; `rigger version list` shows what is"),
            }
        };
        let target = version_order(to);
        if target == wanted {
            return Ok(Vec::new());
        }
        let promises = self
            .milestone(moving.id)?
            .is_some_and(|m| m.promise.is_some() || !m.conditions.is_empty() || self.alpha_of(project_id).ok().flatten() == Some(moving.id));
        if promises && !is_milestone(to) {
            bail!("{} is a milestone with a promise to keep, and {to} is not a milestone's number", moving.name);
        }
        let newest = rows.iter().filter(|row| row.is_shipped()).max_by_key(|row| version_order(&row.name));
        if let Some(newest) = newest.filter(|newest| target <= version_order(&newest.name)) {
            bail!("{to} is not ahead of {}, the last release; a stage still to come goes after it", newest.name);
        }

        let mut moves: Vec<(&Row, String)> = vec![(moving, to.to_string())];
        let mut at = target;
        while let Some(held) = planned().find(|row| row.id != moving.id && version_order(&row.name) == at) {
            let called = held.title.as_deref().map(|t| format!(" ({t})")).unwrap_or_default();
            if !shift {
                bail!(
                    "{} is taken by the stage{called} there; --shift moves it and what stands behind it up a number",
                    held.name
                );
            }
            if at.1 == 0 && at.2 == 0 {
                bail!(
                    "{}{called} opens a major, and has no next number to shift to; move it by name if that is what is meant",
                    held.name
                );
            }
            let next = next_number(&held.name);
            at = version_order(&next);
            moves.push((held, next));
        }

        let tx = self.conn.unchecked_transaction()?;
        give_numbers(&tx, project_id, &moves)?;
        tx.commit()?;
        Ok(moves.into_iter().map(|(row, to)| Renumbered { from: row.name.clone(), to }).collect())
    }

    /// Gives versions still to come the numbers they have between them, in the
    /// order they are named: the first of them the lowest.
    pub fn reorder_versions(&self, project_id: i64, order: &[String]) -> Result<()> {
        let rows = self.numbered(project_id)?;
        let row = |name: &String| {
            rows.iter()
                .find(|row| row.is_planned() && row.order() == version_order(name))
                .with_context(|| format!("{name} is not a stage of the plan"))
        };
        let named: Vec<&Row> = order.iter().map(row).collect::<Result<_>>()?;
        let mut numbers: Vec<String> = named.iter().map(|row| row.name.clone()).collect();
        numbers.sort_by_key(|number| version_order(number));
        let moves: Vec<(&Row, String)> = named.into_iter().zip(numbers).filter(|(row, to)| row.name != *to).collect();
        let tx = self.conn.unchecked_transaction()?;
        give_numbers(&tx, project_id, &moves)?;
        tx.commit()?;
        Ok(())
    }

    /// The number a version gets when nobody names one: the next minor at the
    /// end of the stable line, or the next major for a milestone.
    pub fn free_number(&self, project_id: i64, milestone: bool) -> Result<String> {
        let rows = self.numbered(project_id)?;
        if milestone {
            let major = rows.iter().map(|row| row.order().0).max().unwrap_or(0);
            return Ok(format!("v{}.0.0", major + 1));
        }
        let last = |planned: bool| {
            rows.iter()
                .filter(|row| match planned {
                    true => row.is_planned() && !is_milestone(&row.name),
                    false => row.is_shipped(),
                })
                .map(Row::order)
                .max()
        };
        let Some((major, minor, _)) = last(true).max(last(false)) else {
            return Ok("v0.1.0".to_string());
        };
        let mut minor = minor + 1;
        while rows.iter().any(|row| row.order() == (major, minor, 0)) {
            minor += 1;
        }
        Ok(format!("v{major}.{minor}.0"))
    }

    /// Whether a number is taken, by a version still to come or one that shipped.
    pub(super) fn holds_version(&self, project_id: i64, version: &str) -> Result<bool> {
        Ok(self.numbered(project_id)?.iter().any(|row| row.order() == version_order(version)))
    }

    /// The version of the plan that goes by this title.
    pub fn planned_as(&self, project_id: i64, title: &str) -> Result<Option<String>> {
        Ok(self
            .numbered(project_id)?
            .into_iter()
            .find(|row| row.is_planned() && row.title.as_deref() == Some(title))
            .map(|row| row.name))
    }

    /// Closes the gaps in the numbers of a plan: every version still to come
    /// takes the number after the one before it, in the order they stand.
    ///
    /// A milestone takes the next major, a patch the next patch, and anything
    /// else the next minor. One the last release has gone past is left alone:
    /// it is not the next of anything.
    pub fn close_ranks(&self, project_id: i64) -> Result<Vec<Renumbered>> {
        let rows = self.numbered(project_id)?;
        let mut before = rows.iter().filter(|row| row.is_shipped()).map(Row::order).max();
        let mut planned: Vec<&Row> = rows.iter().filter(|row| row.is_planned() && Some(row.order()) > before).collect();
        planned.sort_by_key(|row| row.order());
        // What stands before a version, by the number it had and the one it
        // has now: a version is the next of its neighbour, wherever that went.
        let mut stood = before;
        let mut moves: Vec<(&Row, String)> = Vec::new();
        for row in planned {
            let (major, minor, patch) = row.order();
            let next = match (before, stood) {
                (Some((now, ..)), _) if is_milestone(&row.name) => (now + 1, 0, 0),
                (Some((now, under, last)), Some((was, ..))) if was == major => match patch {
                    0 => (now, under + 1, 0),
                    _ => (now, under, last + 1),
                },
                _ => (major, minor, patch),
            };
            stood = Some(row.order());
            before = Some(next);
            if next != row.order() {
                moves.push((row, spelled_like(&row.name, next)));
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        give_numbers(&tx, project_id, &moves)?;
        tx.commit()?;
        Ok(moves.into_iter().map(|(row, to)| Renumbered { from: row.name.clone(), to }).collect())
    }

    /// Says that a version went out as part of another, or will.
    ///
    /// One the other's release already carried keeps its entry and names that
    /// release. One still to come gives the other its tasks and its number up:
    /// two versions in the plan for one release would be two answers to what
    /// goes out next.
    pub fn fold_version(&self, project_id: i64, version: &str, into: &str) -> Result<Folded> {
        let rows = self.numbered(project_id)?;
        let find = |name: &str| {
            let wanted = named_order(name)?;
            let row = rows.iter().find(|row| row.order() == wanted);
            row.with_context(|| format!("{name} is not in the record; `rigger version list --all` shows what is"))
        };
        let (from, to) = (find(version)?, find(into)?);
        if from.id == to.id {
            bail!("{} is the version to fold and the one to fold it into", from.name);
        }
        if from.is_shipped() && from.own_release {
            bail!("{} had a release of its own, and it is not part of another", from.name);
        }
        if let Some(carrier) = to.shipped_in {
            let carrier = rows.iter().find(|row| row.id == carrier).map_or("another", |row| row.name.as_str());
            bail!("{} went out in {carrier} itself; fold {} into that", to.name, from.name);
        }
        if from.is_shipped() && to.is_planned() {
            bail!("{} went out and {} has not", from.name, to.name);
        }
        let open: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE version_id = ?1 AND status NOT IN ('done', 'dropped')",
            [from.id],
            |r| r.get(0),
        )?;
        if to.is_shipped() && from.is_planned() && open > 0 {
            bail!(
                "{} has {open} still open, so not all of it went out in {}; `rigger version leftovers` sorts them",
                from.name,
                to.name
            );
        }
        let folded = |went_out, tasks| Folded {
            version: from.name.clone(),
            title: from.title.clone(),
            went_out,
            tasks,
        };
        let tx = self.conn.unchecked_transaction()?;
        if to.is_shipped() && from.order() < to.order() {
            tx.execute(
                "UPDATE versions SET shipped_in = ?2, shipped_at = (SELECT shipped_at FROM versions WHERE id = ?2),
                        shipped_ts = NULL, shipped_source = NULL, went_out_at = NULL, delivery = NULL, delivered_by = NULL,
                        registries = NULL, installed_at = NULL, deployed_at = NULL
                  WHERE id = ?1",
                params![from.id, to.id],
            )?;
            // It leaves the plan as a release does, with nothing of its shape
            // there left to say where it stands in the changelog.
            tx.execute(
                "UPDATE versions SET status = 'shipped', heading = NULL, heading_depth = NULL, rank = NULL, after_prose = NULL, gap_after = NULL
                  WHERE id = ?1 AND status <> 'shipped'",
                [from.id],
            )?;
            tx.commit()?;
            return Ok(folded(true, 0));
        }
        let promises = self.milestone(from.id)?.is_some_and(|m| m.promise.is_some() || !m.conditions.is_empty());
        if promises || self.alpha_of(project_id)? == Some(from.id) {
            bail!("{} is a milestone with a promise to keep; fold the other into it", from.name);
        }
        let last: i64 = tx.query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM tasks WHERE version_id = ?1", [to.id], |r| r.get(0))?;
        let tasks = tx.execute(
            "UPDATE tasks SET version_id = ?2, position = COALESCE(position, 0) + ?3 WHERE version_id = ?1",
            params![from.id, to.id, last],
        )?;
        for moved in [
            "UPDATE events SET version_id = ?2 WHERE version_id = ?1",
            "UPDATE links SET from_version = ?2 WHERE from_version = ?1",
            "UPDATE links SET to_version = ?2 WHERE to_version = ?1",
            "UPDATE versions SET shipped_in = ?2 WHERE shipped_in = ?1",
        ] {
            tx.execute(moved, params![from.id, to.id])?;
        }
        tx.execute(
            "UPDATE versions SET notes = CASE
                 WHEN (SELECT notes FROM versions WHERE id = ?1) IS NULL THEN notes
                 WHEN notes IS NULL THEN (SELECT notes FROM versions WHERE id = ?1)
                 ELSE notes || char(10) || char(10) || (SELECT notes FROM versions WHERE id = ?1) END
              WHERE id = ?2",
            params![from.id, to.id],
        )?;
        tx.execute("DELETE FROM versions WHERE id = ?1", [from.id])?;
        tx.commit()?;
        Ok(folded(false, tasks))
    }

    /// Strikes a version from the plan, with the tasks nobody has done, and
    /// says how many those were.
    pub fn drop_version(&self, project_id: i64, version: &str) -> Result<(String, usize)> {
        let rows = self.numbered(project_id)?;
        let wanted = named_order(version)?;
        let Some(row) = rows.iter().find(|row| row.order() == wanted) else {
            bail!("{version} is not in the record; `rigger version list` shows what is");
        };
        if row.is_shipped() {
            bail!("{} has shipped, and what went out is not struck", row.name);
        }
        let done: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tasks WHERE version_id = ?1 AND status = 'done'", [row.id], |r| r.get(0))?;
        if done > 0 {
            bail!(
                "{} has work done in it; `rigger version fold` gives it to the version that will carry it",
                row.name
            );
        }
        let tx = self.conn.unchecked_transaction()?;
        let struck = tx.execute("UPDATE tasks SET status = 'dropped' WHERE version_id = ?1 AND status <> 'dropped'", [row.id])?;
        tx.execute("UPDATE versions SET status = 'dropped' WHERE id = ?1", [row.id])?;
        tx.execute("UPDATE projects SET alpha_id = NULL WHERE alpha_id = ?1", [row.id])?;
        tx.commit()?;
        Ok((row.name.clone(), struck))
    }

    /// Every version the plan and the changelog hold.
    fn numbered(&self, project_id: i64) -> Result<Vec<Row>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, name, title, heading, status, {OWN_RELEASE}, shipped_in FROM versions WHERE project_id = ?1 AND status <> 'dropped'"
        ))?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(Row {
                id: r.get(0)?,
                name: r.get(1)?,
                title: r.get(2)?,
                heading: r.get(3)?,
                status: r.get(4)?,
                own_release: r.get(5)?,
                shipped_in: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// A number in the spelling of the one it takes the place of: a plan that says
/// `v1.9` goes on with `v1.10`.
fn spelled_like(name: &str, (major, minor, patch): (u32, u32, u32)) -> String {
    match (name.split('.').count(), patch) {
        (..3, 0) => format!("v{major}.{minor}"),
        _ => format!("v{major}.{minor}.{patch}"),
    }
}

/// Gives stages of the plan their new numbers, all at once.
fn give_numbers(tx: &Transaction, project_id: i64, moves: &[(&Row, String)]) -> Result<()> {
    for (_, to) in moves {
        vacate_struck(tx, project_id, to)?;
    }
    // Every one of them leaves its number before any takes another: moved in
    // turn, one would be given a number the next has not left yet.
    for (row, _) in moves {
        tx.execute("UPDATE versions SET name = name || '+moving' WHERE id = ?1", [row.id])?;
    }
    for (row, to) in moves {
        let heading = row.heading.as_deref().filter(|h| !h.trim().is_empty()).map(|h| match h.contains(&row.name) {
            true => h.replacen(&row.name, to, 1),
            false => stage_heading(to, row.title.as_deref()),
        });
        tx.execute("UPDATE versions SET name = ?1, heading = ?2 WHERE id = ?3", params![to, heading, row.id])?;
    }
    // The places in the plan stay where they are and the stages take them
    // in their new order, so a stage changes block with the number that
    // puts it there and the prose between the blocks does not move.
    type Place = (i64, Option<i64>, Option<i64>, Option<i64>);
    let mut placed: Vec<(i64, String, Place)> = tx
        .prepare(
            "SELECT id, name, rank, after_prose, gap_after, heading_depth FROM versions \
             WHERE project_id = ?1 AND status = 'planned' AND rank IS NOT NULL ORDER BY rank, id",
        )?
        .query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))))?
        .collect::<rusqlite::Result<_>>()?;
    let places: Vec<Place> = placed.iter().map(|(_, _, place)| *place).collect();
    placed.sort_by_key(|(_, name, _)| version_order(name));
    for ((id, ..), place) in placed.iter().zip(places) {
        tx.execute(
            "UPDATE versions SET rank = ?1, after_prose = ?2, gap_after = ?3, heading_depth = ?4 WHERE id = ?5",
            params![place.0, place.1, place.2, place.3, id],
        )?;
    }
    Ok(())
}

/// Lets go of a number a struck stage still spells. The number is free, and
/// the row stays for its history, under a spelling that reads as the same
/// number and can no longer be asked for by accident.
fn vacate_struck(conn: &rusqlite::Connection, project_id: i64, name: &str) -> Result<()> {
    conn.execute(
        "UPDATE versions SET name = name || '+struck-' || id WHERE project_id = ?1 AND status = 'dropped' AND name = ?2",
        params![project_id, name],
    )?;
    Ok(())
}
