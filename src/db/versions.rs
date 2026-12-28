//! Versions as the plan holds them: their names, their order, what stands
//! under each.

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::tasks::{row_to_task, task_columns};
use super::theme::{PLAN_ORDER, THEME_OF};
use super::{Change, Db, EarlyBuild, Milestone, Task, named_order, today};

/// A version whose open work was all put down on purpose: it is not the
/// stage being built, and it is not shipped either.
#[derive(Debug, Clone, Serialize)]
pub struct SetAside {
    pub version: String,
    pub title: Option<String>,
    pub frozen: u32,
    pub asleep: u32,
    /// Tasks whose theme's mockup waits for the owner.
    pub unseen: u32,
}

/// One version, on the screen of a whole plan.
#[derive(Debug, Clone, Serialize)]
pub struct VersionLine {
    pub version: String,
    pub title: Option<String>,
    pub status: String,
    pub shipped_at: Option<String>,
    /// The version whose release it went out in, when it had none of its own.
    pub shipped_in: Option<String>,
    /// Its themes, and how many have work left. A task in none is one.
    pub themes: usize,
    pub open_themes: usize,
    /// Its tasks, and how many are open.
    pub tasks: usize,
    pub open: usize,
    /// It is the stage the project is on.
    pub current: bool,
    /// It has nothing left but its release.
    pub assembled: bool,
    /// It is the milestone built beside the stable line.
    pub alpha: bool,
}

/// One version, whole: what `version show` prints and a release engine reads.
#[derive(Debug, Clone, Serialize)]
pub struct VersionCard {
    pub version: String,
    pub title: Option<String>,
    /// What was written about it.
    pub notes: Option<String>,
    pub status: String,
    pub shipped_at: Option<String>,
    /// The version whose release it went out in, when it had none of its own.
    pub shipped_in: Option<String>,
    pub delivery: Option<crate::delivery::Delivery>,
    pub registries: Vec<String>,
    /// When the release engine said it was installed for the owner.
    pub installed_at: Option<String>,
    /// When the release engine said it was deployed.
    pub deployed_at: Option<String>,
    /// The early builds that went out on the way to it, oldest first.
    pub early: Vec<EarlyBuild>,
    /// What it promises, when it is a milestone.
    pub milestone: Option<Milestone>,
    /// It is built beside the stable line.
    pub alpha: bool,
    pub tasks: Vec<Task>,
}

/// How a hub wrote a stage's heading, as against what it said.
///
/// Kept apart from the content because it is the part an export cannot
/// invent: the same hub writes both `выпущен` and `выпущена`, nests some
/// stages deeper than others, and puts its prose before the tasks in a plan
/// and after them in a changelog. Guessing any of it rewrites real files.
#[derive(Debug, Clone, Default, PartialEq)]
struct Shape {
    heading: Option<String>,
    depth: Option<i64>,
    after_prose: Option<i64>,
    gap_after: Option<i64>,
    rank: Option<i64>,
}

/// What recording a stage did, and whether the stage stands shipped now -
/// the import needs the last to know whether the plan's boxes still speak
/// for its tasks.
pub struct Upserted {
    pub id: i64,
    pub change: Change,
    pub shipped: bool,
    /// What this number was called until this reading, when it was called
    /// something else: another stage may have come to stand on the number.
    pub was_titled: Option<String>,
}

/// A stage as the record already holds it: its id, title, status, the
/// date it shipped, the prose written before and after its list, and the
/// shape its heading had. Named because an upsert compares all of it at
/// once.
type Recorded = (i64, Option<String>, String, Option<String>, Option<String>, Option<String>, Shape);

impl Shape {
    fn of(stage: &crate::hub::Stage) -> Shape {
        Shape {
            heading: (!stage.heading.trim().is_empty()).then(|| stage.heading.clone()),
            depth: Some(stage.depth as i64),
            after_prose: Some(stage.after_prose as i64),
            gap_after: Some(stage.gap_after as i64),
            rank: Some(stage.rank as i64),
        }
    }
}

/// A version number as numbers, so that v0.10.0 sorts above v0.9.0.
///
/// Hubs write versions in more shapes than semver allows: `v1.9` alongside
/// `v1.9.0`, and `v0.19.0+` for a stage that shipped as two releases. Missing
/// parts count as zero, and anything after the digits is ignored - it never
/// distinguishes two versions of one project.
pub fn version_order(name: &str) -> (u32, u32, u32) {
    let digits = name.trim_start_matches(['v', 'V']);
    let mut parts = digits
        .split('.')
        .map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

impl Db {
    /// One version as a release engine asks for it: its number, where it is
    /// aimed, how far it got, and its tasks with their ids.
    ///
    /// Without a name, the one that goes out next on the stable line: what
    /// waits for its release, or else the stage being built.
    pub fn version_card(&self, project_id: i64, name: Option<&str>) -> Result<Option<VersionCard>> {
        let id = match name {
            Some(name) => self.version_id(project_id, Some(name))?,
            None => match self.plan_now(project_id)?.next_out() {
                Some(stage) => self.version_id(project_id, Some(&stage.version))?,
                None => None,
            },
        };
        let Some(id) = id else {
            return Ok(None);
        };
        let mut card = self.conn.query_row(
            "SELECT name, title, status, shipped_at, delivery, registries, installed_at, deployed_at, \
                    (SELECT name FROM versions c WHERE c.id = versions.shipped_in), notes FROM versions WHERE id = ?1",
            [id],
            |r| {
                let registries: Option<String> = r.get(5)?;
                Ok(VersionCard {
                    version: r.get(0)?,
                    title: r.get(1)?,
                    notes: r
                        .get::<_, Option<String>>(9)?
                        .map(|notes| notes.trim().to_string())
                        .filter(|notes| !notes.is_empty()),
                    status: r.get(2)?,
                    shipped_at: r.get(3)?,
                    shipped_in: r.get(8)?,
                    delivery: r.get::<_, Option<String>>(4)?.as_deref().and_then(crate::delivery::Delivery::parse),
                    registries: registries
                        .map(|all| all.split(',').map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect())
                        .unwrap_or_default(),
                    installed_at: r.get(6)?,
                    deployed_at: r.get(7)?,
                    early: Vec::new(),
                    milestone: None,
                    alpha: false,
                    tasks: Vec::new(),
                })
            },
        )?;
        card.milestone = self.milestone(id)?;
        card.alpha = self.alpha_of(project_id)? == Some(id);
        let wanted = version_order(&card.version);
        card.early = self.early_builds(project_id)?;
        card.early.retain(|build| version_order(&build.version) == wanted);
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {} WHERE t.version_id = ?1 AND t.status <> 'dropped' ORDER BY {PLAN_ORDER}",
            task_columns()
        ))?;
        let today = today();
        card.tasks = stmt.query_map([id], |r| row_to_task(r, &today))?.collect::<rusqlite::Result<_>>()?;
        Ok(Some(card))
    }

    /// Records a stage, or updates the one already recorded under that
    /// version. Returns its id and whether anything changed - the import
    /// report counts on the difference, and a second import of an unchanged
    /// hub must report nothing.
    ///
    /// `owns_shape` says whether this reading of the stage may say how it
    /// is written. A version appears in both files of a hub - the plan
    /// keeps its shipped stages in the major map, the changelog holds the
    /// entry about each - and only one of them can decide the heading, the
    /// depth and the place. The changelog does, for a stage that shipped.
    pub fn upsert_version(&self, project_id: i64, stage: &crate::hub::Stage, from_changelog: bool) -> Result<Upserted> {
        let mut existing: Option<Recorded> = self
            .conn
            .query_row(
                "SELECT id, title, status, shipped_at, notes, notes_after, heading, heading_depth, after_prose, rank, gap_after \
                 FROM versions WHERE project_id = ?1 AND name = ?2",
                params![project_id, stage.version],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        Shape {
                            heading: r.get(6)?,
                            depth: r.get(7)?,
                            after_prose: r.get(8)?,
                            rank: r.get(9)?,
                            gap_after: r.get(10)?,
                        },
                    ))
                },
            )
            .optional()?;

        // A stage recorded under its own number before rigger learnt to read
        // the number it shipped as (`v1.9` heading, `v1.9.0` release) is the
        // same stage: same title, same numbers. Two rows for one stage
        // inflate every count, so the older spelling goes - whether or not
        // the new one is already there.
        if let Some((twin_id, _)) = self.version_twin(project_id, stage)? {
            if existing.is_some() {
                // Both spellings present: the stage was imported twice, once
                // before this rule existed. Keep the row the record points at.
                self.conn.execute("DELETE FROM versions WHERE id = ?1", [twin_id])?;
            } else {
                // Only the old spelling: rename it, so the tasks and events
                // hanging off it stay attached.
                self.conn
                    .execute("UPDATE versions SET name = ?1 WHERE id = ?2", params![stage.version, twin_id])?;
                existing = Some((twin_id, stage.title.clone(), String::new(), None, None, None, Shape::default()));
            }
        }
        // A version a tag proved shipped keeps the day the tag says. The
        // changelog may carry another - written up the day after, or the
        // day before the tag was pushed - and a fact from git outranks what
        // was written. Found by adopting a line twice: each import put the
        // hub's day back, and each sync then reported the version shipped
        // anew.
        let from_git: Option<String> = match &existing {
            Some((id, ..)) => self
                .conn
                .query_row("SELECT shipped_at FROM versions WHERE id = ?1 AND shipped_source = 'tag'", [id], |r| r.get(0))
                .optional()?,
            None => None,
        };
        // Nor does the plan's copy of a shipped stage un-ship it: a major
        // map lists what went out without a date, and reading it as
        // "planned" moved the whole changelog into the plan on the second
        // import of a hub.
        let already_shipped = match &existing {
            Some((_, _, was, was_at, ..)) if was == "shipped" && stage.shipped_on.is_none() => Some(was_at.clone()),
            _ => None,
        };
        let (status, shipped_on) = match (from_git, already_shipped) {
            (Some(day), _) => ("shipped", Some(day)),
            (None, Some(day)) => ("shipped", day),
            (None, None) => (if stage.shipped_on.is_some() { "shipped" } else { "planned" }, stage.shipped_on.clone()),
        };
        // A reading that does not own the shape keeps the one already
        // recorded, so the plan's copy of a shipped stage cannot move it
        // out of the changelog it was written in.
        // Which reading says how a stage is written. The changelog always
        // does. The plan does for a stage that has not shipped - it is the
        // only file that holds one - and never for a stage that has: its
        // copy of one is a line in the major map, or a stage the tag
        // closed before the plan was told, and the plan's depth and place
        // say nothing about where the entry stands in the changelog.
        let owns_shape = from_changelog || status != "shipped";
        let shape = match owns_shape {
            true => Shape::of(stage),
            false => existing.as_ref().map(|(.., recorded)| recorded.clone()).unwrap_or_else(|| Shape::of(stage)),
        };
        // An empty body is no body: a stage written without prose and one
        // whose prose was deleted are the same thing to the record, and
        // storing "" would make an export print a blank line for it.
        let notes = (!stage.notes.trim().is_empty()).then(|| stage.notes.clone());
        let notes_after = (!stage.notes_after.trim().is_empty()).then(|| stage.notes_after.clone());
        // A reading that defers on the shape defers on the prose too. The
        // plan's copy of a shipped stage carries a line of its own - "already
        // out" under the major map - and writing it over the changelog's
        // entry lost what was written about the release.
        let (notes, notes_after) = match (owns_shape, &existing) {
            (false, Some((_, _, _, _, was_notes, was_after, _))) => (was_notes.clone(), was_after.clone()),
            _ => (notes, notes_after),
        };
        // Only between two titles: a stage a tag left untitled that a plan
        // now names is being named, and nothing says it was anything else.
        let was_titled = existing
            .as_ref()
            .and_then(|(_, title, ..)| title.clone())
            .filter(|was| stage.title.as_deref().is_some_and(|now| now != was));
        match existing {
            Some((id, title, was_status, shipped_at, was_notes, was_after, was_shape)) => {
                // The prose and the shape join the comparison, or a hub whose
                // entry was rewritten would import as "nothing changed" and
                // the record would keep serving the old words to an export.
                // The heading is part of that: it is what an export writes,
                // and it cannot be composed from the other fields.
                if title.as_deref() == stage.title.as_deref()
                    && was_status == status
                    && shipped_at == shipped_on
                    && was_notes == notes
                    && was_after == notes_after
                    && was_shape == shape
                {
                    return Ok(Upserted {
                        id,
                        change: Change::Unchanged,
                        shipped: status == "shipped",
                        was_titled,
                    });
                }
                self.conn.execute(
                    "UPDATE versions SET title = ?1, status = ?2, shipped_at = ?3, notes = ?4, \
                     notes_after = ?5, heading_depth = ?6, heading = ?7, after_prose = ?8, rank = ?9, gap_after = ?10 \
                     WHERE id = ?11",
                    params![
                        stage.title,
                        status,
                        shipped_on,
                        notes,
                        notes_after,
                        shape.depth,
                        shape.heading,
                        shape.after_prose,
                        shape.rank,
                        shape.gap_after,
                        id
                    ],
                )?;
                Ok(Upserted {
                    id,
                    change: Change::Updated,
                    shipped: status == "shipped",
                    was_titled,
                })
            }
            None => {
                self.conn.execute(
                    "INSERT INTO versions (project_id, name, title, status, shipped_at, notes, notes_after, heading_depth, heading, after_prose, rank, gap_after) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        project_id,
                        stage.version,
                        stage.title,
                        status,
                        shipped_on,
                        notes,
                        notes_after,
                        shape.depth,
                        shape.heading,
                        shape.after_prose,
                        shape.rank,
                        shape.gap_after
                    ],
                )?;
                Ok(Upserted {
                    id: self.conn.last_insert_rowid(),
                    change: Change::Added,
                    shipped: status == "shipped",
                    was_titled,
                })
            }
        }
    }

    /// The same stage recorded under a different spelling of its number:
    /// same title, same numbers, different text (`v1.9` against `v1.9.0`).
    fn version_twin(&self, project_id: i64, stage: &crate::hub::Stage) -> Result<Option<(i64, String)>> {
        let Some(title) = stage.title.as_deref() else { return Ok(None) };
        let candidate: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT id, name FROM versions WHERE project_id = ?1 AND title = ?2 AND name <> ?3",
                params![project_id, title, stage.version],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(candidate.filter(|(_, name)| version_order(name) == version_order(&stage.version)))
    }

    /// Strikes a stage to come that has nothing left in it, the last of its
    /// tasks having gone to whichever stage now lists them. A generated plan
    /// cannot strike a stage for not naming it, since a stage added after the
    /// export is not named either, but this one is empty because the plan
    /// said so, line by line.
    pub fn drop_version_if_emptied(&self, version_id: i64) -> Result<u32> {
        let dropped = self.conn.execute(
            "UPDATE versions SET status = 'dropped' WHERE id = ?1 AND status = 'planned' \
             AND NOT EXISTS (SELECT 1 FROM tasks WHERE version_id = ?1 AND status <> 'dropped')",
            [version_id],
        )?;
        Ok(dropped as u32)
    }

    /// Marks the planned versions a hub no longer names, in either file.
    ///
    /// A stage renumbered by hand - v1.10 becoming v1.11 when the queue
    /// moved - left its old number in the record as a stage still to come,
    /// with every task under it, and the export printed both.
    pub fn drop_versions_not_in(&self, project_id: i64, keep: &[&str]) -> Result<u32> {
        let marks = std::iter::repeat_n("?", keep.len()).collect::<Vec<_>>().join(",");
        let sql = format!("UPDATE versions SET status = 'dropped' WHERE project_id = ?1 AND status = 'planned' AND name NOT IN ({marks})");
        let mut stmt = self.conn.prepare(&sql)?;
        let mut args: Vec<&dyn rusqlite::ToSql> = vec![&project_id];
        args.extend(keep.iter().map(|k| k as &dyn rusqlite::ToSql));
        let dropped = stmt.execute(args.as_slice())?;
        // Its open tasks go with it: they would otherwise go on being
        // counted as the project's open work under a stage nobody can see.
        self.conn.execute(
            "UPDATE tasks SET status = 'dropped' WHERE status NOT IN ('done', 'dropped') \
             AND version_id IN (SELECT id FROM versions WHERE project_id = ?1 AND status = 'dropped')",
            [project_id],
        )?;
        Ok(dropped as u32)
    }

    /// Every version name the record holds for a project.
    pub fn version_names(&self, project_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT name FROM versions WHERE project_id = ?1")?;
        let rows = stmt.query_map([project_id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count_versions(&self, project_id: i64, status: &str) -> Result<u64> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM versions WHERE project_id = ?1 AND status = ?2",
            params![project_id, status],
            |r| r.get(0),
        )?;
        Ok(n.unsigned_abs())
    }

    /// The versions of the stable line planned and not shipped, in order: number, title, and how
    /// many themes are still to be done in it - not counting what was put down
    /// on purpose.
    pub fn planned_versions(&self, project_id: i64) -> Result<Vec<(String, Option<String>, usize)>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT name, title,
                    (SELECT COUNT(DISTINCT {THEME_OF}) FROM tasks t WHERE t.version_id = v.id AND t.status NOT IN ('done', 'dropped', 'frozen'))
               FROM versions v WHERE project_id = ?1 AND status = 'planned' AND id IS NOT (SELECT alpha_id FROM projects WHERE id = ?1)"
        ))?;
        let rows = stmt.query_map([project_id], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, i64>(2)? as usize)))?;
        let mut all: Vec<(String, Option<String>, usize)> = rows.collect::<rusqlite::Result<_>>()?;
        all.sort_by_key(|a| version_order(&a.0));
        Ok(all)
    }

    /// A project's versions in order, each with how far its tasks have got.
    pub fn version_lines(&self, project_id: i64) -> Result<Vec<VersionLine>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT v.name, v.title, v.status, v.shipped_at,
                    (SELECT COUNT(*) FROM tasks t WHERE t.version_id = v.id AND t.status <> 'dropped'),
                    (SELECT COUNT(*) FROM tasks t WHERE t.version_id = v.id AND t.status NOT IN ('done', 'dropped')),
                    (SELECT COUNT(DISTINCT {THEME_OF}) FROM tasks t WHERE t.version_id = v.id AND t.status <> 'dropped'),
                    (SELECT COUNT(DISTINCT {THEME_OF}) FROM tasks t WHERE t.version_id = v.id AND t.status NOT IN ('done', 'dropped')),
                    (SELECT name FROM versions WHERE id = v.shipped_in)
               FROM versions v WHERE v.project_id = ?1 AND v.status <> 'dropped'"
        ))?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(VersionLine {
                version: r.get(0)?,
                title: r.get(1)?,
                status: r.get(2)?,
                shipped_at: r.get(3)?,
                tasks: r.get::<_, i64>(4)? as usize,
                open: r.get::<_, i64>(5)? as usize,
                themes: r.get::<_, i64>(6)? as usize,
                open_themes: r.get::<_, i64>(7)? as usize,
                shipped_in: r.get(8)?,
                current: false,
                assembled: false,
                alpha: false,
            })
        })?;
        let mut all: Vec<VersionLine> = rows.collect::<rusqlite::Result<_>>()?;
        all.sort_by_key(|line| version_order(&line.version));
        Ok(all)
    }

    /// How many versions of the stable line are still to be built: not counting
    /// the ones with nothing left but their release.
    pub fn planned_count(&self, project_id: i64) -> Result<usize> {
        let assembled = self.plan_now(project_id)?.assembled.len();
        Ok(self.planned_versions(project_id)?.len().saturating_sub(assembled))
    }

    /// The name a version is recorded under, for an id that may be absent.
    pub(super) fn version_name(&self, version_id: Option<i64>) -> Result<Option<String>> {
        let Some(id) = version_id else {
            return Ok(None);
        };
        Ok(self.conn.query_row("SELECT name FROM versions WHERE id = ?1", [id], |r| r.get(0)).optional()?)
    }

    /// The id of a named version of a project, refusing a name the project
    /// does not have.
    ///
    /// A typo in a version is the likeliest mistake at this door, and a
    /// link silently anchored to nothing would be a link that never drifts
    /// - a warning that can never fire is worse than no warning.
    pub fn version_id(&self, project_id: i64, version: Option<&str>) -> Result<Option<i64>> {
        let Some(name) = version else {
            return Ok(None);
        };
        // Matched by value rather than by text, the way `why` already reads
        // a version: the hubs of this line do not agree on how to spell one,
        // and one writes `v1.13` where the other writes `v0.23.0`. A door
        // that insisted on the text would make anchoring a pair a matter of
        // remembering which of two products spells it which way.
        let wanted = named_order(name)?;
        // A struck stage only when nothing else has the number: `+struck` and
        // the `+` of a hub read as the same value as the stage standing there.
        let mut stmt = self
            .conn
            .prepare("SELECT id, name FROM versions WHERE project_id = ?1 ORDER BY status = 'dropped', id")?;
        let rows = stmt.query_map([project_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        let mut found = None;
        for row in rows {
            let (id, spelt) = row?;
            if version_order(&spelt) == wanted {
                // An exact spelling wins over a match by value, so a project
                // holding both `v1.13` and `v1.13.0` anchors to the one that
                // was actually asked for.
                if spelt == name {
                    return Ok(Some(id));
                }
                found = found.or(Some(id));
            }
        }
        match found {
            Some(id) => Ok(Some(id)),
            None => {
                let project: String = self.conn.query_row("SELECT name FROM projects WHERE id = ?1", [project_id], |r| r.get(0))?;
                bail!("{project} has no version {name} in the record; `rigger show {project}` lists what it has")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::version_order;

    #[test]
    fn ten_sorts_above_nine() {
        // The defect this ordering exists for: a project that had reached
        // v0.10.0 reported v0.1.0 as its latest release.
        assert!(version_order("v0.10.0") > version_order("v0.9.0"));
        assert!(version_order("v0.20.1") > version_order("v0.19.0"));
    }

    #[test]
    fn a_two_part_number_is_a_version_too() {
        // A hub writes `v1.9 · Title — shipped, released **v1.9.0**`.
        assert_eq!(version_order("v1.9"), (1, 9, 0));
        assert!(version_order("v1.10") > version_order("v1.9"));
    }

    #[test]
    fn a_suffix_after_the_digits_is_ignored() {
        // A hub writes `v0.19.0+` for a stage that shipped as two releases.
        assert_eq!(version_order("v0.19.0+"), (0, 19, 0));
    }

    #[test]
    fn an_unparseable_name_sorts_lowest_rather_than_panicking() {
        assert_eq!(version_order("draft"), (0, 0, 0));
    }
}
