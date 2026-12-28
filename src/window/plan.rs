//! The plan of one project, whole, as the window draws and changes it.
//!
//! It is cut by the first number of a version: a milestone, and the stable line
//! that goes on from it. What a command says in a line, the window says in a
//! place on the page, so a change is told as one: a theme goes to a version and
//! a place in it, a version to a place among its neighbours. Each says where
//! that was before, which is what takes it back.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use super::{named, open};
use crate::db::{CurrentStage, Db, Later, Milestone, PlanNow, Project, Task, Theme, by_theme, is_milestone, version_order};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Plan {
    pub project: String,
    /// The major of the newest release and every one with something to come,
    /// lowest first.
    pub majors: Vec<Major>,
    /// What waits outside the plan.
    pub later: Vec<Later>,
}

/// The versions under one first number.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Major {
    pub number: u32,
    /// The version that opens it, out or to come. There is none before the
    /// first milestone.
    pub milestone: Option<Planned>,
    /// The others still to come, lowest first.
    pub versions: Vec<Planned>,
    /// The first and the last of them that went out.
    pub out: Option<(String, String)>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Planned {
    pub version: String,
    pub title: Option<String>,
    pub notes: Option<String>,
    pub stand: Stand,
    /// The day it went out.
    pub shipped_at: Option<String>,
    /// The newest early build on the way to it, and its day.
    pub early: Option<(String, String)>,
    pub milestone: Option<Milestone>,
    pub themes: Vec<InPlan>,
}

/// How far a version is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Stand {
    Shipped,
    /// Nothing is left of it but its release.
    Assembled,
    /// The stage of the stable line.
    Building,
    /// Built beside the stable line.
    Alpha,
    ToCome,
}

impl Stand {
    /// Of a version that is not out.
    pub(super) fn ahead(version: &str, now: &PlanNow) -> Stand {
        let is = |stage: &CurrentStage| stage.version == version;
        match () {
            () if now.alpha.as_ref().is_some_and(is) => Stand::Alpha,
            () if now.assembled.iter().any(is) => Stand::Assembled,
            () if now.current.as_ref().is_some_and(is) => Stand::Building,
            () => Stand::ToCome,
        }
    }
}

/// A theme in the place it has in a version. A line of none is one by itself.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InPlan {
    pub theme: Option<Theme>,
    pub lines: Vec<Task>,
}

/// Where a theme or a version stood before it was moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Stood {
    /// The version, by the number it has now.
    pub version: String,
    /// The place in it or among its neighbours, counted from one.
    pub place: usize,
}

pub fn plan(project: &str) -> Result<Plan> {
    let db = open()?;
    plan_in(&db, &named(&db, project)?)
}

fn plan_in(db: &Db, project: &Project) -> Result<Plan> {
    let now = db.plan_now(project.id)?;
    let lines = db.version_lines(project.id)?;
    let mut out: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    let mut majors: BTreeMap<u32, Major> = BTreeMap::new();
    let major = |number| Major {
        number,
        milestone: None,
        versions: Vec::new(),
        out: None,
    };
    for line in &lines {
        let (number, ..) = version_order(&line.version);
        if line.status == "shipped" {
            out.entry(number).or_default().push(line.version.clone());
        } else {
            majors.entry(number).or_insert_with(|| major(number));
        }
    }
    if let Some((&number, _)) = out.last_key_value() {
        majors.entry(number).or_insert_with(|| major(number));
    }
    for line in lines {
        let (number, ..) = version_order(&line.version);
        let Some(within) = majors.get_mut(&number) else { continue };
        let opens = is_milestone(&line.version);
        if line.status == "shipped" && !opens {
            continue;
        }
        let card = db
            .version_card(project.id, Some(&line.version))?
            .with_context(|| format!("{} is in no plan", line.version))?;
        let shipped = card.status == "shipped";
        let version = Planned {
            stand: match shipped {
                true => Stand::Shipped,
                false => Stand::ahead(&card.version, &now),
            },
            // What went out is history, and `why` tells it.
            themes: match shipped {
                true => Vec::new(),
                false => themes_of(&card.tasks),
            },
            early: card.early.into_iter().next_back().map(|build| (build.version, build.shipped_at)),
            version: card.version,
            title: card.title,
            notes: card.notes,
            shipped_at: card.shipped_at,
            milestone: card.milestone,
        };
        match opens {
            true => within.milestone = Some(version),
            false => within.versions.push(version),
        }
    }
    for (number, within) in &mut majors {
        within.versions.sort_by_key(|version| version_order(&version.version));
        let mut went = out.remove(number).unwrap_or_default();
        went.sort_by_key(|version| version_order(version));
        within.out = went.first().cloned().zip(went.last().cloned());
    }
    Ok(Plan {
        project: project.name.clone(),
        majors: majors.into_values().collect(),
        later: db.later(project.id)?,
    })
}

fn themes_of(tasks: &[Task]) -> Vec<InPlan> {
    let own = |(theme, lines): (Option<&Theme>, Vec<&Task>)| InPlan {
        theme: theme.cloned(),
        lines: lines.into_iter().cloned().collect(),
    };
    by_theme(tasks).into_iter().map(own).collect()
}

/// Brings the theme of a line into a version, to a place in it or to its end.
/// What comes from outside the plan has no place there to go back to.
pub fn move_theme(project: &str, line: i64, version: &str, place: Option<usize>) -> Result<Option<Stood>> {
    let db = open()?;
    move_theme_in(&db, &named(&db, project)?, line, version, place)
}

fn move_theme_in(db: &Db, project: &Project, line: i64, version: &str, place: Option<usize>) -> Result<Option<Stood>> {
    let stood = match db.task_facts(line)?.with_context(|| format!("there is no [{line}] in the plan"))?.version {
        Some(from) => {
            let card = db.version_card(project.id, Some(&from))?.with_context(|| format!("{from} is in no plan"))?;
            let themes = by_theme(&card.tasks);
            let at = themes.iter().position(|(_, lines)| lines.iter().any(|one| one.id == line));
            at.map(|at| Stood {
                version: card.version,
                place: at + 1,
            })
        }
        None => None,
    };
    db.take_into(project.id, version, &[line], place)?;
    Ok(stood)
}

/// Puts a version of the stable line to a place among those of its major still
/// to come. They keep the numbers they have between them, in their new order.
pub fn move_version(project: &str, version: &str, place: usize) -> Result<Stood> {
    let db = open()?;
    move_version_in(&db, &named(&db, project)?, version, place)
}

fn move_version_in(db: &Db, project: &Project, version: &str, place: usize) -> Result<Stood> {
    let wanted = version_order(version);
    let mut beside: Vec<String> = db
        .version_lines(project.id)?
        .into_iter()
        .filter(|line| line.status != "shipped" && !is_milestone(&line.version) && version_order(&line.version).0 == wanted.0)
        .map(|line| line.version)
        .collect();
    beside.sort_by_key(|version| version_order(version));
    let Some(from) = beside.iter().position(|one| version_order(one) == wanted) else {
        bail!("{version} is no version of the stable line still to come");
    };
    let to = place.clamp(1, beside.len()) - 1;
    let numbers = beside.clone();
    let moving = beside.remove(from);
    beside.insert(to, moving);
    db.reorder_versions(project.id, &beside)?;
    Ok(Stood {
        version: numbers[to].clone(),
        place: from + 1,
    })
}

/// Gives a version still to come another title.
pub fn name_version(project: &str, version: &str, title: &str) -> Result<()> {
    let db = open()?;
    let project = named(&db, project)?;
    let title = title.trim();
    if title.is_empty() || title.contains(['\n', '\r']) {
        bail!("a version's title is one line");
    }
    match db.version_card(project.id, Some(version))? {
        Some(card) if card.status != "shipped" => db.add_version(project.id, &card.version, Some(title)).map(|_| ()),
        Some(card) => bail!("{} has shipped, and went out under its title", card.version),
        None => bail!("{version} is in no plan"),
    }
}

/// Says that a condition of a milestone is met, or that it is not after all.
pub fn meet(condition: i64, met: bool) -> Result<()> {
    open()?.meet_condition(condition, met).map(|_| ())
}

/// Puts what waits outside the plan to a place among its kind.
pub fn move_later(id: i64, place: usize) -> Result<usize> {
    let db = open()?;
    let later = db.later_by_id(id)?;
    let beside = db.later(later.project_id)?;
    let was = beside.iter().filter(|one| one.kind == later.kind).position(|one| one.id == id);
    db.move_later(&later, place)?;
    Ok(was.map_or(1, |at| at + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Kind, LaterKind};

    /// A project with v0.1.0 out, three versions of the stable line and a
    /// milestone, each version with the lines given.
    fn planned() -> (tempfile::TempDir, Db, Project) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::create(&dir.path().join("rigger.db")).unwrap();
        let project = db.add_project("sample", &dir.path().display().to_string(), None, Kind::Repo).unwrap();
        for (version, title, lines) in [
            ("v0.2.0", "Reading", &["one", "two", "three"][..]),
            ("v0.3.0", "Writing", &["four"]),
            ("v0.4.0", "Asking", &["five"]),
            ("v1.0.0", "Trusted", &["six"]),
        ] {
            let (id, ..) = db.add_version(project.id, version, Some(title)).unwrap();
            for line in lines {
                db.add_plan_task(project.id, id, line).unwrap();
            }
        }
        db.mark_released(project.id, "v0.1.0", "2026-09-01", "2026-09-01T00:00:00Z").unwrap();
        (dir, db, project)
    }

    /// The plan in words: a version to a line, with its lines.
    fn told(db: &Db, project: &Project) -> Vec<String> {
        let plan = plan_in(db, project).unwrap();
        let versions = plan.majors.iter().flat_map(|major| major.milestone.iter().chain(&major.versions));
        versions
            .map(|version| {
                let lines = version.themes.iter().flat_map(|theme| &theme.lines).map(|line| line.title.as_str());
                let title = version.title.as_deref().unwrap_or_default();
                format!("{} {title}: {}", version.version, lines.collect::<Vec<_>>().join(", "))
            })
            .collect()
    }

    fn line(db: &Db, project: &Project, title: &str) -> i64 {
        let plan = plan_in(db, project).unwrap();
        let versions = plan.majors.iter().flat_map(|major| major.milestone.iter().chain(&major.versions));
        let mut lines = versions.flat_map(|version| &version.themes).flat_map(|theme| &theme.lines);
        lines.find(|line| line.title == title).unwrap().id
    }

    #[test]
    fn a_plan_is_cut_by_its_milestones() {
        let (_dir, db, project) = planned();
        let plan = plan_in(&db, &project).unwrap();
        let cut: Vec<(u32, Option<&str>, usize)> = plan
            .majors
            .iter()
            .map(|major| (major.number, major.milestone.as_ref().map(|v| v.version.as_str()), major.versions.len()))
            .collect();
        assert_eq!(cut, [(0, None, 3), (1, Some("v1.0.0"), 0)]);
        assert_eq!(plan.majors[0].out, Some(("v0.1.0".to_string(), "v0.1.0".to_string())));
        assert_eq!(plan.majors[0].versions[0].stand, Stand::Building);
        assert_eq!(plan.majors[0].versions[1].stand, Stand::ToCome);
    }

    #[test]
    fn a_theme_moved_is_moved_back_by_what_is_said_of_it() {
        let (_dir, db, project) = planned();
        let before = told(&db, &project);
        let two = line(&db, &project, "two");
        let stood = move_theme_in(&db, &project, two, "v0.3.0", Some(1)).unwrap().unwrap();
        assert_eq!((stood.version.as_str(), stood.place), ("v0.2.0", 2));
        assert_eq!(told(&db, &project)[..2], ["v0.2.0 Reading: one, three", "v0.3.0 Writing: two, four"]);
        move_theme_in(&db, &project, two, &stood.version, Some(stood.place)).unwrap();
        assert_eq!(told(&db, &project), before);
    }

    #[test]
    fn a_version_moved_takes_the_number_of_its_place() {
        let (_dir, db, project) = planned();
        let before = told(&db, &project);
        let stood = move_version_in(&db, &project, "v0.2.0", 3).unwrap();
        assert_eq!((stood.version.as_str(), stood.place), ("v0.4.0", 1));
        assert_eq!(
            told(&db, &project),
            [
                "v0.2.0 Writing: four",
                "v0.3.0 Asking: five",
                "v0.4.0 Reading: one, two, three",
                "v1.0.0 Trusted: six"
            ]
        );
        move_version_in(&db, &project, &stood.version, stood.place).unwrap();
        assert_eq!(told(&db, &project), before);
        // A milestone is no place in a line of versions.
        assert!(move_version_in(&db, &project, "v1.0.0", 1).is_err());
    }

    #[test]
    fn what_waits_outside_the_plan_has_no_place_to_go_back_to() {
        let (_dir, db, project) = planned();
        let (later, _) = db.add_later(project.id, LaterKind::Reserve, "Small things").unwrap();
        let (small, _) = db.add_later_task(later, "small").unwrap();
        assert_eq!(move_theme_in(&db, &project, small, "v0.2.0", None).unwrap(), None);
        assert_eq!(told(&db, &project)[0], "v0.2.0 Reading: one, two, three, small");
    }
}
