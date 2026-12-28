//! The morning of the line: what goes out, what is red, what waits for its
//! release, what went out lately, what comes next, and where every project
//! stands.
//!
//! Each of these had a command of its own, and the answer to "how do we stand"
//! was four of them read one after another. Here a project is one row with all
//! of it, and whoever draws the rows picks out what is on its way or red: a list
//! of those beside the rows would be a second account of the same.
//!
//! The rows are read from the record alone. What comes next reads git across the
//! line, which can take seconds, so it is asked for apart.

use std::collections::HashMap;

use anyhow::Result;
use serde::Serialize;

use crate::checks::{Checks, Standing};
use crate::commands::inbox;
use crate::db::{CurrentStage, Db, Kind, Project, by_theme, is_milestone, is_open_status};
use crate::delivery::Delivery;
use crate::queue::{self, Candidate};
use crate::tags::Own;

/// How many days back a release is news.
pub(crate) const LATELY: i64 = 7;

/// Where one project stands.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Row {
    pub project: String,
    pub kind: Kind,
    pub weight: u32,
    /// The newest version that went out.
    pub shipped: Option<Out>,
    /// What went out in the last seven days, the newest first.
    pub lately: Vec<Out>,
    /// The release on its way to the shops.
    pub release: Option<Release>,
    /// How the checks of its branches stood when GitHub was last asked, the main
    /// one first.
    pub checks: Vec<Checks>,
    /// Versions with nothing left but their release, the first to go out first.
    pub assembled: Vec<String>,
    /// With this many of them it begins no other; 0 sets no limit.
    pub gap_limit: usize,
    /// The stage being built on the stable line.
    pub stable: Option<Stretch>,
    /// The milestone built beside it.
    pub alpha: Option<Stretch>,
    /// The next milestone, where none is being built.
    pub milestone: Option<Milestone>,
    /// What waits for the owner's word, by id: `event` reads one, `resolve`
    /// answers it.
    pub waiting: Vec<i64>,
}

/// A version that went out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Out {
    pub version: String,
    pub title: Option<String>,
    pub date: String,
}

/// A release between its commit and its shops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Release {
    pub version: String,
    pub step: Step,
    /// How many of the checks and builds of its commit have ended, and how many
    /// there are; nothing where GitHub said only that it is being published.
    pub done: Option<usize>,
    pub total: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// Its commit is being checked; the tag comes after.
    Checking,
    /// Tagged, and being built and published.
    Publishing,
}

/// A version being built, and how far it got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Stretch {
    pub version: String,
    pub title: Option<String>,
    pub done: usize,
    pub themes: usize,
    /// What a milestone has to have met to go out; nothing for a version that
    /// promises nothing.
    pub conditions: Option<Conditions>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Conditions {
    pub met: usize,
    pub of: usize,
}

impl Conditions {
    /// Of a milestone that names any.
    pub(crate) fn of(stage: &CurrentStage) -> Option<Conditions> {
        let milestone = stage.milestone.as_ref().filter(|m| !m.conditions.is_empty())?;
        Some(Conditions {
            met: milestone.conditions.len() - milestone.unmet(),
            of: milestone.conditions.len(),
        })
    }
}

/// A milestone still to begin. One that waits outside the plan has no number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Milestone {
    pub version: Option<String>,
    pub title: Option<String>,
}

/// One turn ahead: whose it is, why, and what it is about.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Turn {
    #[serde(flatten)]
    pub candidate: Candidate,
    /// The theme it goes on with; nothing when its release or a refactoring is
    /// what it is about.
    pub theme: Option<Place>,
}

/// A theme and where it stands in its version, counted from one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Place {
    pub title: String,
    pub place: usize,
    pub of: usize,
}

/// Every project in the work: the ones that come round more often first.
pub fn rows(db: &Db) -> Result<Vec<Row>> {
    let since = crate::db::day_before(LATELY);
    let waiting = inbox::gather(db, None)?;
    let mut ids: HashMap<&str, Vec<i64>> = HashMap::new();
    for (project, id) in waiting
        .blocked
        .iter()
        .map(|held| (&held.project, held.id))
        .chain(waiting.waiting.iter().map(|question| (&question.project, question.id)))
    {
        ids.entry(project).or_default().push(id);
    }
    let mut rows = db
        .projects()?
        .into_iter()
        .filter(|project| project.kind.has_a_place())
        .map(|project| row(db, &project, &since, ids.remove(project.name.as_str()).unwrap_or_default()))
        .collect::<Result<Vec<_>>>()?;
    rows.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.project.cmp(&b.project)));
    Ok(rows)
}

fn row(db: &Db, project: &Project, since: &str, waiting: Vec<i64>) -> Result<Row> {
    let plan = db.plan_now(project.id)?;
    let lines = db.version_lines(project.id)?;
    let stretch = |stage: &CurrentStage| {
        let line = lines.iter().find(|line| line.version == stage.version);
        let (themes, open) = line.map_or((0, 0), |line| (line.themes, line.open_themes));
        Stretch {
            version: stage.version.clone(),
            title: stage.title.clone(),
            done: themes - open,
            themes,
            conditions: Conditions::of(stage),
        }
    };
    let shipped = db.last_shipped_version(project.id)?.map(|(version, date)| Out {
        title: lines.iter().find(|line| line.version == version).and_then(|line| line.title.clone()),
        version,
        date,
    });
    let mut lately: Vec<Out> = lines
        .iter()
        .filter(|line| line.shipped_in.is_none())
        .filter_map(|line| {
            let date = line.shipped_at.clone().filter(|date| date.as_str() >= since)?;
            Some(Out {
                version: line.version.clone(),
                title: line.title.clone(),
                date,
            })
        })
        .collect();
    lately.reverse();
    let checks = db.checks(project.id)?;
    let built = [&plan.current, &plan.alpha].map(|stage| stage.as_ref().map(|stage| stage.version.as_str()));
    let milestone = match plan.alpha {
        Some(_) => None,
        None => lines
            .iter()
            .find(|line| line.status != "shipped" && is_milestone(&line.version) && !built.contains(&Some(line.version.as_str())))
            .map(|line| Milestone {
                version: Some(line.version.clone()),
                title: line.title.clone(),
            })
            .or(db
                .later(project.id)?
                .into_iter()
                .find(|one| one.kind == crate::db::LaterKind::Candidate)
                .map(|one| Milestone {
                    version: None,
                    title: Some(one.title),
                })),
    };
    Ok(Row {
        release: release(
            &Own::of(project),
            checks.iter().find(|checks| checks.main),
            shipped.as_ref(),
            db.latest_delivery(project.id)?.and_then(|latest| latest.delivery),
        ),
        project: project.name.clone(),
        kind: project.kind,
        weight: project.weight,
        lately,
        shipped,
        checks,
        assembled: plan.assembled.iter().map(|stage| stage.version.clone()).collect(),
        gap_limit: crate::context::gap_limit(db, project)?,
        stable: plan.current.as_ref().map(stretch),
        alpha: plan.alpha.as_ref().map(stretch),
        milestone,
        waiting,
    })
}

/// The version a release commit names, as the engine writes it.
fn released_by(own: &Own, subject: &str) -> Option<String> {
    crate::delivery::tag_version(own, subject.strip_prefix("chore(release): ")?).ok()
}

/// The release on its way: the newest commit is one and its checks still run,
/// or the tag is out and the shops are being filled.
fn release(own: &Own, checks: Option<&Checks>, shipped: Option<&Out>, delivery: Option<Delivery>) -> Option<Release> {
    let out = |version: &str| shipped.is_some_and(|shipped| shipped.version == version);
    let running = checks.filter(|checks| checks.standing == Standing::Running);
    if let Some((checks, version)) = running.and_then(|checks| Some((checks, released_by(own, &checks.subject)?))) {
        return Some(Release {
            step: if out(&version) { Step::Publishing } else { Step::Checking },
            version,
            done: Some(checks.done),
            total: Some(checks.total),
        });
    }
    shipped.filter(|_| delivery == Some(Delivery::PublishRunning)).map(|shipped| Release {
        version: shipped.version.clone(),
        step: Step::Publishing,
        done: None,
        total: None,
    })
}

/// The first turns ahead, each with the theme it goes on with. Reads git across
/// the line, as the queue does.
pub fn next(db: &Db, turns: usize) -> Result<Vec<Turn>> {
    queue::now(db)?
        .order
        .into_iter()
        .take(turns)
        .map(|candidate| {
            let theme = match candidate.assembled > 0 || candidate.refactor {
                true => None,
                false => theme_of(db, &candidate)?,
            };
            Ok(Turn { candidate, theme })
        })
        .collect()
}

/// The first theme of a turn's version with work left in it.
fn theme_of(db: &Db, candidate: &Candidate) -> Result<Option<Place>> {
    let Some(project) = db.project_by_name(&candidate.project)? else {
        return Ok(None);
    };
    // A project with nothing planned is in the order all the same, when
    // something of it was left unfinished.
    let plan = db.plan_now(project.id)?;
    let built = [&plan.current, &plan.alpha];
    if !built.into_iter().flatten().any(|stage| stage.version == candidate.version) {
        return Ok(None);
    }
    let Some(card) = db.version_card(project.id, Some(&candidate.version))? else {
        return Ok(None);
    };
    let themes = by_theme(&card.tasks);
    let of = themes.len();
    let awake = |task: &&crate::db::Task| is_open_status(&task.status) && !task.is_put_down();
    let first = themes.iter().enumerate().find_map(|(at, (theme, tasks))| {
        let task = tasks.iter().copied().find(awake)?;
        Some((at, theme.map_or(task.title.as_str(), |theme| &theme.title)))
    });
    Ok(first.map(|(at, title)| Place {
        title: title.lines().next().unwrap_or_default().trim().to_string(),
        place: at + 1,
        of,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_on_its_way_from_its_commit_to_its_shops() {
        let checks = |subject: &str, done: usize| Checks {
            standing: Checks::standing_of(&[], done, 5),
            branch: "main".into(),
            commit: "c0ffee".into(),
            subject: subject.into(),
            done,
            total: 5,
            main: true,
            unpassed: Vec::new(),
            red_since: None,
            read_at: "2026-12-22T03:00:00Z".into(),
        };
        let own = Own::called(["sample".to_string()]);
        let out = |version: &str| Out {
            version: version.into(),
            title: None,
            date: "2026-12-22".into(),
        };
        let at = |step, done: Option<usize>| {
            Some(Release {
                version: "v0.3.0".into(),
                step,
                done,
                total: done.map(|_| 5),
            })
        };
        let commit = checks("chore(release): v0.3.0", 2);
        assert_eq!(release(&own, Some(&commit), Some(&out("v0.2.0")), None), at(Step::Checking, Some(2)));
        assert_eq!(release(&own, Some(&commit), Some(&out("v0.3.0")), None), at(Step::Publishing, Some(2)));
        // Its builds are over and the shops are not: only the delivery says so.
        let built = checks("chore(release): v0.3.0", 5);
        assert_eq!(
            release(&own, Some(&built), Some(&out("v0.3.0")), Some(Delivery::PublishRunning)),
            at(Step::Publishing, None)
        );
        assert_eq!(release(&own, Some(&built), Some(&out("v0.3.0")), Some(Delivery::Published)), None);
        // Work being checked is no release, and neither is a word after the colon.
        assert_eq!(release(&own, Some(&checks("feat: draw the header", 2)), Some(&out("v0.2.0")), None), None);
        assert_eq!(release(&own, Some(&checks("chore(release): notes", 2)), Some(&out("v0.2.0")), None), None);
    }
}
