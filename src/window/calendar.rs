//! The releases of the line in lanes: what went out of a project, what is being
//! built, what comes after it.
//!
//! Left to right is an order and not a scale of time. Only what went out has a
//! day; a version gets its number and its day when it is released.

use anyhow::Result;
use serde::Serialize;

use super::plan::Stand;
use super::{named, open};
use crate::commands::day_before;
use crate::db::{Db, HeldTag, LaterKind, Project, VersionLine, is_milestone};
use crate::today::{self, Conditions, LATELY, Row};

/// A project from what went out to what comes last.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Lane {
    #[serde(flatten)]
    pub row: Row,
    /// Something was committed in the last seven days, or went out.
    pub moved: bool,
    /// The newest early build of what is not out yet.
    pub early: Option<Went>,
    /// What is being built or waits for its release: the stable line in its
    /// order, then the milestone beside it.
    pub now: Vec<Ahead>,
    /// What comes after, in its order; the milestones with no number yet last.
    pub next: Vec<Ahead>,
}

/// A version that went out, or an early build of one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Went {
    pub version: String,
    pub title: Option<String>,
    /// Older plans did not always say.
    pub date: Option<String>,
    /// The versions that went out in it, with no release of their own.
    pub carried: Vec<String>,
}

/// A version that is not out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Ahead {
    /// None for a milestone that waits outside the plan.
    pub version: Option<String>,
    pub title: Option<String>,
    pub stand: Stand,
    /// Whether it is a milestone, which is known by its name and not by its
    /// number.
    pub milestone: bool,
    /// Its themes, and how many are done.
    pub done: usize,
    pub themes: usize,
    /// What a milestone being built has to have met to go out.
    pub conditions: Option<Conditions>,
    /// The blockers that hold its release until the owner has done something.
    pub held_by: Vec<i64>,
}

/// Every project in the work, in its lane.
pub fn calendar() -> Result<Vec<Lane>> {
    lanes(&open()?)
}

fn lanes(db: &Db) -> Result<Vec<Lane>> {
    let held = db.blocked_on_owner()?;
    let since = day_before(LATELY);
    today::rows(db)?.into_iter().map(|row| lane(db, row, &held, &since)).collect()
}

fn lane(db: &Db, row: Row, held: &[HeldTag], since: &str) -> Result<Lane> {
    let project = named(db, &row.project)?;
    let plan = db.plan_now(project.id)?;
    let stages: Vec<_> = plan.assembled.iter().chain(&plan.current).chain(&plan.alpha).collect();
    let ahead = |line: &VersionLine| Ahead {
        title: line.title.clone(),
        stand: Stand::ahead(&line.version, &plan),
        milestone: is_milestone(&line.version),
        done: line.themes - line.open_themes,
        themes: line.themes,
        conditions: stages
            .iter()
            .find(|stage| stage.version == line.version)
            .and_then(|stage| Conditions::of(stage)),
        held_by: held
            .iter()
            .filter(|held| held.project == project.name && held.holds.as_ref() == Some(&line.version))
            .map(|held| held.id)
            .collect(),
        version: Some(line.version.clone()),
    };
    let lines = db.version_lines(project.id)?;
    let (mut now, mut next): (Vec<_>, Vec<_>) = lines
        .iter()
        .filter(|line| line.status != "shipped")
        .map(ahead)
        .partition(|version| version.stand != Stand::ToCome);
    now.sort_by_key(|version| version.stand == Stand::Alpha);
    let waits = db.later(project.id)?.into_iter().filter(|one| one.kind == LaterKind::Candidate);
    next.extend(waits.map(|one| Ahead {
        version: None,
        title: Some(one.title),
        stand: Stand::ToCome,
        milestone: true,
        done: 0,
        themes: one.tasks.len(),
        conditions: None,
        held_by: Vec::new(),
    }));
    let committed = db.activity(project.id)?.and_then(|activity| activity.last_commit_at);
    Ok(Lane {
        moved: !row.lately.is_empty() || committed.is_some_and(|at| at.as_str() >= since),
        early: db.early_ahead(project.id)?.map(|build| Went {
            version: build.version,
            title: None,
            date: Some(build.shipped_at),
            carried: Vec::new(),
        }),
        row,
        now,
        next,
    })
}

/// Everything that went out of a project, the newest first.
pub fn went_out(project: &str) -> Result<Vec<Went>> {
    let db = open()?;
    went_out_of(&db, &named(&db, project)?)
}

fn went_out_of(db: &Db, project: &Project) -> Result<Vec<Went>> {
    let lines = db.version_lines(project.id)?;
    let carried = |version: &str| {
        let inside = lines.iter().filter(|line| line.shipped_in.as_deref() == Some(version));
        inside.map(|line| line.version.clone()).collect()
    };
    let out = lines.iter().filter(|line| line.status == "shipped" && line.shipped_in.is_none());
    Ok(out
        .rev()
        .map(|line| Went {
            version: line.version.clone(),
            title: line.title.clone(),
            date: line.shipped_at.clone(),
            carried: carried(&line.version),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Kind;

    fn record() -> (tempfile::TempDir, Db, Project) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::create(&dir.path().join("rigger.db")).unwrap();
        let project = db.add_project("sample", &dir.path().display().to_string(), None, Kind::Repo).unwrap();
        for (version, title, lines) in [
            ("v0.2.0", "Reading", &["one", "two"][..]),
            ("v0.3.0", "Writing", &["three"]),
            ("v1.0.0", "Trusted", &["four"]),
        ] {
            let (id, ..) = db.add_version(project.id, version, Some(title)).unwrap();
            for line in lines {
                db.add_plan_task(project.id, id, line).unwrap();
            }
        }
        db.mark_released(project.id, "v0.1.0", "2026-09-01", "2026-09-01T00:00:00Z").unwrap();
        (dir, db, project)
    }

    fn names(of: &[Ahead]) -> Vec<(&str, Stand)> {
        of.iter()
            .map(|one| (one.version.as_deref().or(one.title.as_deref()).unwrap(), one.stand))
            .collect()
    }

    #[test]
    fn a_lane_goes_from_what_is_out_to_what_comes_last() {
        let (_dir, db, project) = record();
        db.add_later(project.id, LaterKind::Candidate, "The second device").unwrap();
        db.add_later(project.id, LaterKind::Reserve, "Small things").unwrap();
        let [lane] = &lanes(&db).unwrap()[..] else { panic!("one project, one lane") };
        assert_eq!(names(&lane.now), [("v0.2.0", Stand::Building)]);
        let next = [("v0.3.0", Stand::ToCome), ("v1.0.0", Stand::ToCome), ("The second device", Stand::ToCome)];
        assert_eq!(names(&lane.next), next);
        assert_eq!((lane.now[0].done, lane.now[0].themes), (0, 2));
        assert!(!lane.moved, "it went out months ago");
        db.record_activity(project.id, 1, Some(&crate::commands::day_before(1))).unwrap();
        assert!(lanes(&db).unwrap()[0].moved);
    }

    #[test]
    fn a_version_that_went_out_in_anothers_release_is_named_by_it() {
        let (_dir, db, project) = record();
        db.mark_released(project.id, "v0.3.0", "2026-10-01", "2026-10-01T00:00:00Z").unwrap();
        db.add_version(project.id, "v0.2.1", Some("Mending")).unwrap();
        db.fold_version(project.id, "v0.2.1", "v0.3.0").unwrap();
        let out = went_out_of(&db, &project).unwrap();
        let told: Vec<_> = out.iter().map(|one| (one.version.as_str(), one.carried.clone())).collect();
        assert_eq!(told, [("v0.3.0", vec!["v0.2.1".to_string()]), ("v0.1.0", vec![])]);
    }
}
