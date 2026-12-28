//! Why something is as it is: what was decided, found and hit on the way to it.
//!
//! Three questions of one kind. A version is answered by a window of time, from
//! the release before it to itself. A task is answered by what was written about
//! it, by what its own words name, and by the window it was done in. And a
//! project whole is its decisions, by the version they led to and the theme they
//! are about.
//!
//! What was written about a task and what merely fell into its window are told
//! apart. A decision written at the end of a sitting is about the whole of it,
//! and calling it the last theme's would state a guess as a fact.

use std::collections::BTreeSet;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::db::{Db, Found, Project, TaskFacts, VersionFacts, version_order};

/// Closings nearer than this are one: several lines closed at the end of a turn
/// were done in it together.
const AT_ONCE: i64 = 60;

/// The kinds that say why.
pub const REASONS: [&str; 4] = ["decision", "finding", "pitfall", "change"];

/// A version, the release it followed, and the work between them.
#[derive(Debug, Serialize)]
pub struct OfVersion {
    pub project: String,
    pub version: VersionFacts,
    pub after: Option<VersionFacts>,
    pub events: Vec<Found>,
}

/// What was recorded between the release before a version and itself.
pub fn of_version(db: &Db, project: &Project, version: &str) -> Result<OfVersion> {
    let Some((version, after)) = db.version_and_predecessor(project.id, version)? else {
        bail!("no version '{version}' recorded for {}; `rigger context` lists what there is", project.name);
    };

    // The window: from the previous release to this one. The moment is used
    // where it is known, because this line ships several versions on one day
    // and a day-wide window would hand every one of them the whole day's
    // work. A version imported from a hub has only the day, which is still
    // better than nothing; an unshipped version has no upper bound at all,
    // so its window runs to now - exactly the work in progress.
    let from = after.as_ref().and_then(bound_after);
    let until = bound_until(&version);
    let events = db.events_between(project.id, from.as_deref(), until.as_deref())?;

    Ok(OfVersion {
        project: project.name.clone(),
        version,
        after,
        events,
    })
}

/// A task, and everything the record can say about where it came from.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OfTask {
    pub project: String,
    pub task: TaskFacts,
    /// The other lines of its theme.
    pub beside: Vec<TaskFacts>,
    /// The events its words name, as a wish it came from.
    pub named: Vec<Found>,
    /// What was written about it or about a line beside it.
    pub about: Vec<Found>,
    /// What was written of nothing in particular while it was being done.
    pub meanwhile: Vec<Found>,
    /// The task closed before it, after which that begins.
    pub after: Option<TaskFacts>,
}

pub fn of_task(db: &Db, project: &Project, id: i64) -> Result<OfTask> {
    let Some(task) = db.task_facts(id)? else {
        bail!("there is no task [{id}] in the record; `plan` lists the ids");
    };
    let beside = match &task.theme {
        Some(theme) => db.lines_of_theme(theme.id)?.into_iter().filter(|line| line.id != id).collect(),
        None => Vec::new(),
    };
    let lines: Vec<&TaskFacts> = std::iter::once(&task).chain(&beside).collect();
    let ids: Vec<i64> = lines.iter().map(|line| line.id).collect();

    let words = lines
        .iter()
        .map(|line| line.title.as_str())
        .chain(task.theme.as_ref().map(|theme| theme.title.as_str()));
    let numbers: BTreeSet<i64> = words.flat_map(named_ids).collect();
    let named = db.events_named(project.id, &numbers.into_iter().collect::<Vec<_>>(), &task.created_at)?;
    let about = db.events_about(&ids)?;

    // The window it was done in: from the last closing before the first line
    // of it to the closing of the last. One still open is being done until now,
    // when something of it is: before that nothing was done for it.
    let closed: Vec<&str> = lines.iter().filter_map(|line| line.closed_at.as_deref()).collect();
    let being_done = lines.iter().any(|line| line.is_open());
    let (after, meanwhile) = match closed.iter().min() {
        None => (None, Vec::new()),
        Some(first) => {
            let until = if being_done { None } else { closed.iter().max().copied() };
            match db.closed_before(project.id, first, AT_ONCE, &ids)? {
                // The first thing the project ever closed began with the project.
                None => (None, Vec::new()),
                Some(before) => {
                    let mut window = db.events_between(project.id, before.closed_at.as_deref(), until)?;
                    let of_a_task = db.events_of_tasks(project.id)?;
                    window.retain(|event| REASONS.contains(&event.kind.as_str()) && !of_a_task.contains(&event.id));
                    window.retain(|event| !named.iter().any(|one| one.id == event.id));
                    (Some(before), window)
                }
            }
        }
    };
    Ok(OfTask {
        project: project.name.clone(),
        task,
        beside,
        named,
        about,
        meanwhile,
        after,
    })
}

/// The ids a line names as people write them, in brackets of either kind:
/// `[6933]`, `(wish 11519)`. A number in the open is a size or a year.
fn named_ids(text: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    for piece in text.split_inclusive(['(', '[', ')', ']']) {
        let (words, mark) = match piece.char_indices().next_back() {
            Some((at, mark)) if "([)]".contains(mark) => (&piece[..at], Some(mark)),
            _ => (piece, None),
        };
        if depth > 0 {
            out.extend(
                words
                    .split(|c: char| !(c.is_alphanumeric() || "-._:/".contains(c)))
                    .filter_map(|word| word.trim_end_matches(['.', ':']).parse::<i64>().ok()),
            );
        }
        depth = match mark {
            Some('(' | '[') => depth + 1,
            Some(_) => depth.saturating_sub(1),
            None => depth,
        };
    }
    out
}

/// The decisions of a project, by the version they led to.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Journal {
    pub project: String,
    /// The newest first; what is decided for the version being built stands
    /// under it.
    pub versions: Vec<Chapter>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Chapter {
    /// None for what was decided when nothing was being built.
    pub version: Option<VersionFacts>,
    pub themes: Vec<Decided>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Decided {
    /// What they are about: a theme, or a task of none. None for what was
    /// decided about the version, which stands first.
    pub theme: Option<String>,
    pub decisions: Vec<Found>,
}

pub fn journal(db: &Db, project: &Project) -> Result<Journal> {
    let mut shipped = db.releases(project.id)?;
    // By the moment they went out: a patch of an older version ends the window
    // it was tagged in, whatever its number.
    shipped.sort_by_cached_key(|version| (bound_until(version), version_order(&version.name)));
    let built = match db.plan_now(project.id)?.current {
        Some(stage) => db.version_and_predecessor(project.id, &stage.version)?.map(|(version, _)| version),
        None => None,
    };
    let mut chapters: Vec<Chapter> = Vec::new();
    for (theme, at, decision) in db.decisions(project.id)? {
        let version = shipped.iter().find(|version| bound_until(version).is_some_and(|until| at <= until));
        let version = version.or(built.as_ref());
        let name = version.map(|version| version.name.as_str());
        let chapter = match chapters.iter().position(|c| c.version.as_ref().map(|v| v.name.as_str()) == name) {
            Some(at) => &mut chapters[at],
            None => {
                chapters.push(Chapter {
                    version: version.cloned(),
                    themes: Vec::new(),
                });
                chapters.last_mut().expect("just pushed")
            }
        };
        match chapter.themes.iter_mut().find(|decided| decided.theme == theme) {
            Some(decided) => decided.decisions.push(decision),
            None => chapter.themes.push(Decided {
                theme,
                decisions: vec![decision],
            }),
        }
    }
    chapters.reverse();
    for chapter in &mut chapters {
        chapter.themes.sort_by_key(|decided| decided.theme.is_some());
    }
    Ok(Journal {
        project: project.name.clone(),
        versions: chapters,
    })
}

/// The lower bound of a window: everything after the previous release.
///
/// A day is padded to its end, so that a release dated only `2026-09-03`
/// does not claim the events of that whole day as its successor's work.
fn bound_after(v: &VersionFacts) -> Option<String> {
    match (&v.shipped_ts, &v.shipped_at) {
        (Some(ts), _) => Some(ts.clone()),
        (None, Some(day)) => Some(format!("{day}T23:59:59Z")),
        (None, None) => None,
    }
}

/// The upper bound: everything up to and including this release.
fn bound_until(v: &VersionFacts) -> Option<String> {
    match (&v.shipped_ts, &v.shipped_at) {
        (Some(ts), _) => Some(ts.clone()),
        (None, Some(day)) => Some(format!("{day}T23:59:59Z")),
        // Still being built: no upper bound, so the window runs to now.
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_an_event_in_brackets_and_a_size_in_the_open() {
        assert_eq!(named_ids("Know a commit again (wish 11519)."), [11519]);
        assert_eq!(named_ids("Why a task was done (idea 6933, was [3792])"), [6933, 3792]);
        assert_eq!(named_ids("Read 300 lines of v0.57.0 on 2026-12-28"), Vec::<i64>::new());
        // A date, a version and a ticket are not ids.
        assert_eq!(named_ids("Moved (2026-12-28, v0.15, ACME-7310, 12:30)"), Vec::<i64>::new());
        assert_eq!(named_ids("Closed early) and (40"), [40]);
    }
}
