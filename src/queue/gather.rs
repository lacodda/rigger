//! What each project brings to the order, read from the record and from git.

use std::collections::HashMap;

use anyhow::Result;

use super::uses::{Drawn, Touched, Use, uses};
use super::{Building, Did, Neighbour, Note, Stage, Standing};
use crate::blocker::Blocker;
use crate::db::{Db, Kind};

/// How many themes of a stage are still to be done, not counting what was put
/// down on purpose.
pub(super) fn open_themes(stage: &crate::db::CurrentStage) -> usize {
    crate::db::by_theme(stage.tasks.iter().filter(|t| !t.is_put_down())).len()
}

/// Reads git for every repository in the work that has something new to say, as
/// `sync` does and without asking GitHub, so the order stands on today's commits rather than on the
/// last sitting's. A commit made in one project from a neighbour's sitting is
/// exactly what the record would otherwise not know. Returns the projects
/// whose git did not read.
pub fn read_git(db: &Db) -> Result<Vec<String>> {
    let projects = db.projects()?;
    let read: Vec<_> = projects.iter().filter(|project| project.kind.reads_git()).collect();
    let reports = crate::sync::catch_up(db, &read)?;
    Ok(reports
        .into_iter()
        .filter(|report| !report.warnings.is_empty())
        .map(|report| report.project)
        .collect())
}

/// What keeps a project's turn from being over that the record alone does not
/// say.
#[derive(Default)]
struct Outside {
    /// What its repository holds that has gone nowhere.
    held: crate::git::Held,
    /// How its last release fell short of getting out.
    undelivered: Option<String>,
    checks: Vec<crate::checks::Checks>,
}

/// Reads one repository. Nothing, for one that does not read: `read_git` has
/// said so already, and what cannot be read cannot hold the line up.
fn outside(project: &crate::db::Project, latest: Option<&crate::db::Delivered>, checks: &[crate::checks::Checks]) -> Outside {
    if !project.kind.reads_git() {
        return Default::default();
    }
    let Ok(repo) = crate::git::open(&project.path) else {
        return Default::default();
    };
    let held = crate::git::held(&repo).unwrap_or_default();
    let undelivered = latest.and_then(|latest| match latest.delivery {
        Some(state) if state.is_short() => Some(format!("{}: {}", latest.version, state.describe())),
        Some(_) => None,
        // No word on how far it got, so the one thing that can be asked
        // cheaply is: did the tag leave this machine at all?
        None => (crate::git::tag_on_remote(&repo, &latest.tag) == Some(false)).then(|| format!("{}: the tag is not on the remote", latest.version)),
    });
    // Checks speak of a commit: of one that something was pushed after, nobody
    // knows yet.
    let checks = checks
        .iter()
        .filter(|checks| crate::git::pushed(&repo, &checks.branch).is_none_or(|commit| commit == checks.commit))
        .cloned()
        .collect();
    Outside { held, undelivered, checks }
}

/// When what a project's neighbours did was last taken up: at its last release,
/// or for a folder, which makes none, at the end of its last sitting. A release
/// and not a turn: which of a version's themes took it up nothing says, and a
/// break forgotten after the first of them would reach nobody.
fn took_up(db: &Db, project: &crate::db::Project) -> Result<Option<String>> {
    Ok(match project.kind {
        Kind::Folder => db.last_ended_session(project.id)?.and_then(|s| s.ended_at),
        _ => db.last_release_moment(project.id)?,
    })
}

/// The moment a project's last turn settled what was said before it: the end
/// of a folder's last sitting, and for a repository, when its last release got
/// out rather than when its commit was made (see `Db::last_out_moment`). The
/// owner asking for it first while its release was on its way was answered by
/// that release, as a blocker said then was.
pub fn settled_by(db: &Db, project: &crate::db::Project) -> Result<Option<String>> {
    Ok(match project.kind {
        Kind::Folder => db.last_ended_session(project.id)?.and_then(|s| s.ended_at),
        _ => db.last_out_moment(project.id)?,
    })
}

/// The orders a project holds that a neighbour's stage is waiting for. Resolving
/// the order settles it, whichever way.
fn awaited(db: &Db, project: &crate::db::Project) -> Result<Vec<Note>> {
    Ok(db
        .waited_on(project.id)?
        .into_iter()
        .map(|order| {
            let waits = Neighbour {
                what: crate::context::headline(&order.body),
                project: order.asked_by,
                did: Did::Waits,
            };
            Note::of(waits, order.id, String::new())
        })
        .collect())
}

/// What the owner has answered and nobody has taken up. It moves the project in
/// its share, like what a neighbour did: the owner who wants it at once has a
/// word for that.
fn answered(db: &Db, project: &crate::db::Project) -> Result<Vec<Note>> {
    Ok(db
        .answers_to_take_up(project.id)?
        .into_iter()
        .map(|answer| Note {
            id: answer.id,
            head: format!("the owner's answer opens: {}", answer.opens.join("; ")),
            since: answer.date,
            by: None,
        })
        .collect())
}

/// What a project's neighbours did that it has to take up: see the head of
/// this module. Worked out each time, so it needs nobody to remember to undo
/// it: the project's next release is what settles it.
///
/// A project that has never released has nothing to catch up with yet. An order
/// built and not yet released waits for the release, like the work it is.
///
/// A breaking release reaches a project through the packages it uses, so a
/// breaking commit moves it only where it changed one of them: `feat(release)!`
/// in a workspace's release crate breaks nothing for a user of its core crate
/// alone. A tie in the record reaches through what it says the project reads -
/// a commit scope it names, a path it names - and through all of the supplier
/// when it names nothing; a tie whose reading is still to come is reached by
/// nothing. A commit whose changes cannot be read reaches what it might have
/// touched: a missed break costs more than a turn spent finding nothing to do.
fn pulls(db: &Db, project: &crate::db::Project, last_turn: Option<&str>, all: &[crate::db::Project], uses: &[Use], touched: &mut Touched) -> Result<Vec<Note>> {
    let mut out = Vec::new();
    let Some(last_turn) = last_turn else {
        return Ok(out);
    };
    let mut seen = std::collections::HashSet::new();
    for item in uses.iter().filter(|u| u.consumer == project.name) {
        let Some(supplier) = all.iter().find(|p| p.name == item.supplier) else {
            continue;
        };
        if !seen.insert(supplier.id) {
            continue;
        }
        // Everything it draws on of this supplier; nothing while every way it
        // does still waits, and then no break reaches it. An order it placed
        // and the supplier built reaches it all the same.
        let drawn = Drawn::of(uses, &project.name, &supplier.name);
        let changes = match &drawn {
            Some(_) => db.breaking_released(supplier.id, last_turn)?,
            None => Vec::new(),
        };
        for change in changes {
            if let Some(drawn) = &drawn
                && !touched.reaches(db, supplier, &change, drawn)?
            {
                continue;
            }
            let subject = change.body.lines().next().unwrap_or_default().trim_start_matches("breaking: ");
            let broke = Neighbour {
                project: supplier.name.clone(),
                did: Did::Broke,
                what: subject.to_string(),
            };
            out.push(Note::of(broke, change.id, change.date));
        }
        let released = db.last_release_moment(supplier.id)?;
        if db.changes_after(supplier.id, released.as_deref())?.is_empty() {
            for built in db.built_orders(supplier.id, project.id, last_turn)? {
                let done = Neighbour {
                    project: supplier.name.clone(),
                    did: Did::Built,
                    what: crate::context::headline(&built.body),
                };
                out.push(Note::of(done, built.id, built.date));
            }
        }
    }
    out.sort_by(|a, b| a.since.cmp(&b.since).then_with(|| a.id.cmp(&b.id)));
    Ok(out)
}

/// What every repository holds: walking the working trees is the longest thing
/// a person asking for the order waits for.
fn read_outside(db: &Db, projects: &[crate::db::Project]) -> Result<HashMap<i64, Outside>> {
    // The record first: its connection stays on this thread.
    let asked = projects
        .iter()
        .map(|project| {
            Ok((
                project,
                db.latest_delivery(project.id)?,
                db.checks(project.id)?.into_iter().filter(|checks| checks.call_for_work()).collect::<Vec<_>>(),
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let read = crate::git::side_by_side(&asked, |(project, latest, checks)| (project.id, outside(project, latest.as_ref(), checks)));
    Ok(read.into_iter().collect())
}

fn notes(events: Vec<crate::db::Queued>) -> Vec<Note> {
    events
        .into_iter()
        .map(|event| Note {
            id: event.id,
            head: crate::context::headline(&event.body),
            since: event.date,
            by: None,
        })
        .collect()
}

/// What stops a project's tag, as the screens say it.
pub fn blockers(db: &Db, project_id: i64) -> Result<Vec<Blocker>> {
    Ok(db.blockers(project_id)?.iter().map(Blocker::of).collect())
}

/// What each project in the work brings, read from the record and from git.
pub fn gather(db: &Db) -> Result<Vec<Standing>> {
    let mut out = Vec::new();
    let projects = db.projects()?;
    let mut outside = read_outside(db, &projects)?;
    let turns = db.turns()?;
    let uses = uses(db)?;
    let rota = crate::refactor::rota(db)?;
    let mut touched = Touched::default();
    for project in &projects {
        // A place the record keeps for itself is not work anyone does.
        if !project.kind.has_a_place() {
            continue;
        }
        let last_turn = turns.iter().filter(|(of, _)| *of == project.id).map(|(_, at)| at).max().cloned();
        let mut pulled = answered(db, project)?;
        pulled.extend(pulls(db, project, took_up(db, project)?.as_deref(), &projects, &uses, &mut touched)?);
        let plan = db.plan_now(project.id)?;
        // A project with nothing to build on its stable line builds its alpha.
        let building = plan.current.as_ref().filter(|stage| !stage.is_put_down());
        let on = plan.assembled.first().or(building).or(plan.alpha.as_ref()).or(plan.current.as_ref());
        let stage = on.map(|stage| Stage {
            put_down: stage.is_put_down(),
            assembled: !plan.assembled.is_empty() || (building.is_none() && plan.alpha.as_ref().is_some_and(|alpha| alpha.is_assembled())),
            open: open_themes(stage),
            version: stage.version.clone(),
            title: stage.title.clone(),
        });
        let is_the_turn = |other: &crate::db::CurrentStage| on.is_some_and(|on| on.version == other.version);

        let released = db.last_release_moment(project.id)?;
        let closed = db.last_task_moment(project.id)?;
        let since_task = closed > released;
        let open = db.open_session(project.id)?;
        let waited = last_turn
            .as_deref()
            .map_or(turns.len(), |at| turns.iter().filter(|(_, moment)| moment.as_str() > at).count());
        let Outside { held, undelivered, checks } = outside.remove(&project.id).unwrap_or_default();

        out.push(Standing {
            kind: project.kind,
            weight: project.weight,
            stage,
            untagged: db.changes_after(project.id, if since_task { &closed } else { &released }.as_deref())?,
            since_task,
            held,
            undelivered,
            checks,
            sitting_live: open.as_ref().and_then(|s| crate::hold::presence(db.path(), s.id).live()),
            sitting: open.map(|s| s.started_at),
            blockers: blockers(db, project.id)?,
            moves: notes(db.moves(project.id, settled_by(db, project)?.as_deref())?),
            awaited: awaited(db, project)?,
            pulled,
            last_turn,
            waited,
            refactor: rota.is_next(&project.name),
            waiting: db.count_open_events(project.id, "question")? as usize,
            asked: db.asked_wishes(project.id)?.len(),
            assembled: plan.assembled.len(),
            gap_limit: crate::context::gap_limit(db, project)?,
            then: building.filter(|stage| !is_the_turn(stage)).map(Building::of),
            alpha: plan.alpha.as_ref().filter(|stage| !is_the_turn(stage)).map(Building::of),
            project: project.name.clone(),
        });
    }
    Ok(out)
}
