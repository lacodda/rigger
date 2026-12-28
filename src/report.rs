//! What a conversation has done, told back to it: whole, for the report it
//! ends with, and in short, when the beginning of it has been cut off.
//!
//! An assistant that works for hours is cut down to a summary many times over,
//! and writes at the end from what is left of its memory: versions that went
//! out are not named, and a question that waits for the owner is not said to
//! wait. The record saw all of it as it happened.

use std::collections::BTreeSet;

use anyhow::Result;
use serde::Serialize;

use crate::commands::plural;
use crate::context::{headline, named};
use crate::db::{self, AskKind, CurrentStage, Db, NextStep, On, Project, RecentEvent, Session, Stretch, WorkedOn};

/// How much of an assistant's context a hook may fill, in characters: the rest
/// is cut by the assistant, wherever it falls.
const HOOK_CHARS: usize = 9_000;

/// How many lines of one sort a conversation is reminded of.
const REMINDED: usize = 5;
const TASKS_REMINDED: usize = 8;
const PROJECTS_REMINDED: usize = 3;

/// A stretch of work, project by project.
#[derive(Debug, Serialize)]
pub struct Report {
    /// Whether it is one conversation's work, or everybody's.
    pub conversation: bool,
    /// The day it is told from.
    pub since: String,
    pub sessions: usize,
    pub projects: Vec<Worked>,
    /// The cards it worked on.
    pub cards: Vec<WorkedCard>,
}

/// A card, and what a stretch of work came to on it.
#[derive(Debug, Serialize)]
pub struct WorkedCard {
    pub card: String,
    pub title: String,
    pub status: String,
    /// Where it is worked: a repository, and the branch when one is known.
    pub worked_in: Vec<String>,
    /// The first lines of the commits that name it, oldest first.
    pub commits: Vec<String>,
    pub decided: Vec<Line>,
    pub found: Vec<Line>,
    pub waiting: Vec<Waits>,
    pub next_step: Option<NextStep>,
}

#[derive(Debug, Serialize)]
pub struct Worked {
    pub project: String,
    /// The versions the work went into: gone out, waiting for that, in the works.
    pub versions: Vec<Went>,
    pub decided: Vec<Line>,
    pub found: Vec<Line>,
    /// Wishes written down for its plan.
    pub wished: Vec<Line>,
    /// Everything the owner is asked about it, this stretch's own among the rest.
    pub waiting: Vec<Waits>,
    pub blocked: Vec<Line>,
    /// The version its plan goes on with.
    pub next: Option<Next>,
}

#[derive(Debug, Serialize)]
pub struct Went {
    /// `null` for tasks that are in no version.
    pub version: Option<String>,
    pub title: Option<String>,
    pub state: State,
    /// The day it went out.
    pub day: Option<String>,
    pub done: Vec<String>,
    /// Tasks still open in it.
    pub left: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Shipped,
    /// Nothing is left of it but its release.
    Assembled,
    Building,
}

/// An event, by its first words.
#[derive(Debug, Serialize)]
pub struct Line {
    pub id: i64,
    pub kind: String,
    pub says: String,
}

#[derive(Debug, Serialize)]
pub struct Waits {
    pub id: i64,
    pub kind: AskKind,
    pub says: String,
    /// Whether it was asked in this stretch.
    pub asked_now: bool,
}

#[derive(Debug, Serialize)]
pub struct Next {
    pub version: String,
    pub title: Option<String>,
}

fn line(event: &RecentEvent) -> Line {
    Line {
        id: event.id,
        kind: event.kind.clone(),
        says: headline(&event.body),
    }
}

fn lines(events: &[RecentEvent], kinds: &[&str]) -> Vec<Line> {
    events.iter().filter(|e| kinds.contains(&e.kind.as_str())).map(line).collect()
}

/// Puts a stretch of work together; of one project or one card, when it is named.
pub fn of(db: &Db, stretch: &Stretch, only: Option<On>) -> Result<Report> {
    let mut sittings = db.stretch_sittings(stretch)?;
    sittings.retain(|s| only.is_none_or(|only| (s.project_id, s.card) == (only.project, only.card)));
    let first = sittings.first().map(|s| db::day_of(&s.started_at));
    let mut projects = Vec::new();
    for project in db.projects()? {
        if only.is_some_and(|only| only.card.is_some() || only.project != project.id) {
            continue;
        }
        if let Some(worked) = worked(db, stretch, &project)? {
            projects.push(worked);
        }
    }
    let mut cards = Vec::new();
    for card in db.stretch_cards(stretch)? {
        if only.is_none_or(|only| only.card == Some(card)) {
            cards.extend(worked_card(db, stretch, card, &sittings)?);
        }
    }
    Ok(Report {
        conversation: stretch.conversation.is_some(),
        since: stretch.from.clone().or(first).unwrap_or_else(db::today),
        sessions: sittings.len(),
        projects,
        cards,
    })
}

fn worked_card(db: &Db, stretch: &Stretch, id: i64, sittings: &[Session]) -> Result<Option<WorkedCard>> {
    let Some(card) = db.card(id)? else { return Ok(None) };
    let on = On {
        project: db.desk_project()?.id,
        card: Some(id),
    };
    let events = db.stretch_events(stretch, on)?;
    let asked = events.iter().filter(|e| e.kind == "question").map(|e| e.id).collect();
    let mut commits: Vec<String> = Vec::new();
    for sitting in sittings.iter().filter(|s| s.card == Some(id)) {
        for commit in db.sitting_commits(sitting, sitting.ended_at.as_deref().unwrap_or(&db::now()))? {
            if !commits.contains(&commit) {
                commits.push(commit);
            }
        }
    }
    Ok(Some(WorkedCard {
        worked_in: db
            .card_links(id)?
            .into_iter()
            .map(|link| match link.branch {
                Some(branch) => format!("{} on {branch}", link.project),
                None => link.project,
            })
            .collect(),
        commits,
        decided: lines(&events, &["decision"]),
        found: lines(&events, &["finding", "pitfall"]),
        waiting: waiting(db, &card.key, &asked)?,
        next_step: db.next_step(on)?,
        card: card.key,
        title: card.title,
        status: card.status,
    }))
}

fn worked(db: &Db, stretch: &Stretch, project: &Project) -> Result<Option<Worked>> {
    let events = db.stretch_events(stretch, project.id)?;
    let plan = db.plan_now(project.id)?;
    let went: Vec<Went> = versions(db, stretch, project)?.into_iter().map(|one| went(one, &plan.assembled)).collect();
    let decided = lines(&events, &["decision"]);
    let found = lines(&events, &["finding", "pitfall"]);
    let wished = lines(&events, &["wish"]);
    let asked: BTreeSet<i64> = events.iter().filter(|e| e.kind == "question").map(|e| e.id).collect();
    if went.is_empty() && decided.is_empty() && found.is_empty() && wished.is_empty() && asked.is_empty() {
        return Ok(None);
    }
    let blocked = db
        .blockers(project.id)?
        .iter()
        .map(|blocker| Line {
            id: blocker.id,
            kind: "blocker".to_string(),
            says: headline(&blocker.body),
        })
        .collect();
    let next = plan.current.filter(|stage| !went.iter().any(|w| w.version.as_ref() == Some(&stage.version)));
    Ok(Some(Worked {
        project: project.name.clone(),
        versions: went,
        decided,
        found,
        wished,
        waiting: waiting(db, &project.name, &asked)?,
        blocked,
        next: next.map(|stage| Next {
            version: stage.version,
            title: stage.title,
        }),
    }))
}

/// The versions a stretch went into. A desk has none: what it closed is cards.
fn versions(db: &Db, stretch: &Stretch, project: &Project) -> Result<Vec<WorkedOn>> {
    match project.name.as_str() {
        db::DESK => Ok(Vec::new()),
        _ => db.stretch_versions(stretch, project.id),
    }
}

fn went(one: WorkedOn, assembled: &[CurrentStage]) -> Went {
    Went {
        state: match &one.version {
            _ if one.shipped.is_some() => State::Shipped,
            Some(version) if assembled.iter().any(|stage| stage.version == *version) => State::Assembled,
            _ => State::Building,
        },
        version: one.version,
        title: one.title,
        day: one.shipped.as_deref().map(db::day_of),
        done: one.done.iter().map(|title| headline(title)).collect(),
        left: one.left,
    }
}

fn waiting(db: &Db, whose: &str, asked: &BTreeSet<i64>) -> Result<Vec<Waits>> {
    Ok(db
        .open_questions()?
        .into_iter()
        .filter(|question| question.whose() == whose)
        .map(|question| Waits {
            id: question.id,
            kind: question.ask.kind,
            says: question.said.subject,
            asked_now: asked.contains(&question.id),
        })
        .collect())
}

/// The report as it is read.
pub fn render(report: &Report) -> String {
    let whose = match report.conversation {
        true => "What this conversation has done",
        false => "What has been done",
    };
    let over = plural(report.sessions, "session", "sessions");
    if report.projects.is_empty() && report.cards.is_empty() {
        return format!("{whose} since {}: nothing that was written down, over {over}.\n", report.since);
    }
    let mut out = format!("{whose} since {}, over {over}.\n", report.since);
    for project in &report.projects {
        out.push_str(&format!("\n{}\n", project.project));
        // What waits for an answer comes first: a long report is read in pieces.
        section(&mut out, "waits for the owner", project.waiting.iter().map(waits_line));
        section(&mut out, "blocked", project.blocked.iter().map(|e| format!("[{}] {}", e.id, e.says)));
        for version in &project.versions {
            out.push_str(&format!("  {}\n", version_line(version)));
            version.done.iter().for_each(|task| out.push_str(&format!("    - {task}\n")));
        }
        section(&mut out, "decided", project.decided.iter().map(|e| format!("[{}] {}", e.id, e.says)));
        section(&mut out, "found", project.found.iter().map(|e| format!("[{}] {} · {}", e.id, e.kind, e.says)));
        section(&mut out, "wished for", project.wished.iter().map(|e| format!("[{}] {}", e.id, e.says)));
        if let Some(next) = &project.next {
            out.push_str(&format!("  next: {}\n", named(&next.version, next.title.as_deref())));
        }
    }
    for card in &report.cards {
        out.push_str(&format!("\n{} · {}\n  {}\n", card.card, card.title, standing(card)));
        section(&mut out, "waits for the owner", card.waiting.iter().map(waits_line));
        section(&mut out, "commits", card.commits.iter().cloned());
        section(&mut out, "decided", card.decided.iter().map(|e| format!("[{}] {}", e.id, e.says)));
        section(&mut out, "found", card.found.iter().map(|e| format!("[{}] {} · {}", e.id, e.kind, e.says)));
        if let Some(next) = &card.next_step {
            out.push_str(&format!("  next step, {}: {}\n", next.standing(), headline(&next.text)));
        }
    }
    out.push_str(&format!("\n{}\n", crate::search::read_whole()));
    out
}

/// A card's status and where it is worked, in one line.
fn standing(card: &WorkedCard) -> String {
    match card.worked_in.is_empty() {
        true => card.status.clone(),
        false => format!("{} · {}", card.status, card.worked_in.join(", ")),
    }
}

/// Lines under a name; nothing at all when there are none.
fn section(out: &mut String, name: &str, lines: impl Iterator<Item = String>) {
    let mut lines = lines.peekable();
    if lines.peek().is_some() {
        out.push_str(&format!("  {name}\n"));
        lines.for_each(|line| out.push_str(&format!("    {line}\n")));
    }
}

fn version_line(went: &Went) -> String {
    let Some(version) = &went.version else {
        return "tasks in no version".to_string();
    };
    let name = named(version, went.title.as_deref());
    match (went.state, &went.day) {
        (State::Shipped, Some(day)) => format!("shipped {name}, {day}"),
        (State::Shipped, None) => format!("shipped {name}"),
        (State::Assembled, _) => format!("waits for its release: {name}"),
        (State::Building, _) => format!("in the works: {name}, {} left", plural(went.left, "task", "tasks")),
    }
}

fn waits_line(waits: &Waits) -> String {
    let now = if waits.asked_now { ", asked now" } else { "" };
    format!("[{}] {}{now} · {}", waits.id, waits.kind.heading().to_lowercase(), waits.says)
}

/// What a conversation is in the middle of.
#[derive(Debug, Serialize)]
pub struct Recall {
    pub projects: Vec<AtWork>,
    pub cards: Vec<CardAtWork>,
    /// What else it worked on, and left.
    pub earlier: Vec<Earlier>,
}

#[derive(Debug, Serialize)]
pub struct AtWork {
    pub project: String,
    /// When its open session began; `null` when it has been closed.
    pub open_since: Option<String>,
    pub building: Option<Stage>,
    /// Versions with nothing left but their release.
    pub assembled: Vec<String>,
    /// What this conversation has put out.
    pub shipped: Vec<String>,
    pub waiting: Vec<Waits>,
    /// The last things it wrote down, the newest first.
    pub written: Vec<Line>,
    pub next_step: Option<NextStep>,
}

#[derive(Debug, Serialize)]
pub struct CardAtWork {
    /// When its open session began; `null` when it has been closed.
    pub open_since: Option<String>,
    #[serde(flatten)]
    pub worked: WorkedCard,
}

#[derive(Debug, Serialize)]
pub struct Stage {
    pub version: String,
    pub title: Option<String>,
    pub done: usize,
    pub open: Vec<Open>,
}

#[derive(Debug, Serialize)]
pub struct Open {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Serialize)]
pub struct Earlier {
    pub project: String,
    pub shipped: Vec<String>,
}

/// What a conversation is in the middle of, or `None` when the record knows
/// nothing of it: most conversations are about something else.
pub fn recall(db: &Db, conversation: &str) -> Result<Option<Recall>> {
    let stretch = Stretch {
        conversation: Some(conversation.to_string()),
        from: None,
    };
    let sittings = db.stretch_sittings(&stretch)?;
    let Some(last) = sittings.last() else { return Ok(None) };
    let projects = db.projects()?;
    // Those it has open, and the one it was at last, whose session a hook may
    // have closed at the end of a turn.
    let mut at_work: Vec<i64> = Vec::new();
    let mut cards_at_work: Vec<i64> = Vec::new();
    for sitting in sittings.iter().rev().filter(|s| s.ended_at.is_none() || s.id == last.id) {
        let (list, id) = match sitting.card {
            Some(card) => (&mut cards_at_work, card),
            None => (&mut at_work, sitting.project_id),
        };
        if !list.contains(&id) && list.len() < PROJECTS_REMINDED {
            list.push(id);
        }
    }
    let mut out = Recall {
        projects: Vec::new(),
        cards: Vec::new(),
        earlier: Vec::new(),
    };
    for id in &at_work {
        let Some(project) = projects.iter().find(|p| p.id == *id) else { continue };
        let open = sittings.iter().rev().find(|s| s.project_id == *id && s.card.is_none() && s.ended_at.is_none());
        let events = db.stretch_events(&stretch, *id)?;
        let asked = events.iter().filter(|e| e.kind == "question").map(|e| e.id).collect();
        let plan = db.plan_now(*id)?;
        let since = &sittings[0].started_at;
        out.projects.push(AtWork {
            project: project.name.clone(),
            open_since: open.map(|s| s.started_at.clone()),
            building: plan.current.map(stage),
            assembled: plan.assembled.iter().map(|stage| named(&stage.version, stage.title.as_deref())).collect(),
            shipped: shipped(db, &stretch, *id)?,
            waiting: waiting(db, &project.name, &asked)?,
            written: {
                let mut written = lines(&events, &["decision", "finding", "pitfall", "blocker", "question", "wish"]);
                written.reverse();
                written.truncate(REMINDED);
                written
            },
            // One left before it began is in the packet it began with.
            next_step: db.next_step(*id)?.filter(|next| next.at >= *since),
        });
    }
    for id in cards_at_work {
        let open = sittings.iter().rev().find(|s| s.card == Some(id) && s.ended_at.is_none());
        let Some(worked) = worked_card(db, &stretch, id, &sittings)? else { continue };
        out.cards.push(CardAtWork {
            open_since: open.map(|s| s.started_at.clone()),
            worked,
        });
    }
    for project in projects.iter().filter(|p| !at_work.contains(&p.id)) {
        if sittings.iter().any(|s| s.project_id == project.id && s.card.is_none()) {
            out.earlier.push(Earlier {
                project: project.name.clone(),
                shipped: shipped(db, &stretch, project.id)?,
            });
        }
    }
    Ok(Some(out))
}

fn stage(stage: CurrentStage) -> Stage {
    Stage {
        version: stage.version,
        title: stage.title,
        done: stage.closed,
        open: stage
            .tasks
            .iter()
            .map(|task| Open {
                id: task.id,
                title: headline(&task.title),
            })
            .collect(),
    }
}

fn shipped(db: &Db, stretch: &Stretch, project: i64) -> Result<Vec<String>> {
    let versions = db.stretch_versions(stretch, project)?;
    Ok(versions.into_iter().filter(|v| v.shipped.is_some()).filter_map(|v| v.version).collect())
}

/// The first and the last of several, and how many they are.
fn span(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first, .., last] => format!("{first} to {last} ({} releases)", names.len()),
    }
}

/// What is said to a conversation that has lost its beginning.
pub fn render_recall(recall: &Recall) -> String {
    let mut out = String::from("From rigger, the record of the projects: what this conversation is in the middle of, whatever its summary left out.\n");
    let open = |since: &Option<String>, name: &str| match since {
        Some(at) => format!("a session is open since {}", db::day_of(at)),
        None => format!("its session is closed; `rigger session start {name}` opens one"),
    };
    for project in &recall.projects {
        out.push_str(&format!("\n{} · {}\n", project.project, open(&project.open_since, &project.project)));
        if let Some(stage) = &project.building {
            out.push_str(&format!(
                "  in the works: {}, {} done, {} open\n",
                named(&stage.version, stage.title.as_deref()),
                plural(stage.done, "task", "tasks"),
                stage.open.len()
            ));
            stage
                .open
                .iter()
                .take(TASKS_REMINDED)
                .for_each(|task| out.push_str(&format!("    [{}] {}\n", task.id, task.title)));
            if stage.open.len() > TASKS_REMINDED {
                out.push_str(&format!(
                    "    and {} more: `rigger version show {} {}`\n",
                    stage.open.len() - TASKS_REMINDED,
                    project.project,
                    stage.version
                ));
            }
        }
        if !project.assembled.is_empty() {
            out.push_str(&format!("  waits for its release: {}\n", project.assembled.join(", ")));
        }
        if !project.shipped.is_empty() {
            out.push_str(&format!("  gone out in this conversation: {}\n", span(&project.shipped)));
        }
        if !project.waiting.is_empty() {
            out.push_str("  waits for the owner\n");
            project
                .waiting
                .iter()
                .take(REMINDED)
                .for_each(|one| out.push_str(&format!("    {}\n", waits_line(one))));
            if project.waiting.len() > REMINDED {
                out.push_str(&format!(
                    "    and {} more: `rigger inbox {}`\n",
                    project.waiting.len() - REMINDED,
                    project.project
                ));
            }
        }
        if !project.written.is_empty() {
            out.push_str("  last written down\n");
            project
                .written
                .iter()
                .for_each(|e| out.push_str(&format!("    [{}] {} · {}\n", e.id, e.kind, e.says)));
        }
        if let Some(next) = &project.next_step {
            out.push_str(&format!("  next step, {}: {}\n", next.standing(), headline(&next.text)));
        }
    }
    for CardAtWork { open_since, worked } in &recall.cards {
        out.push_str(&format!(
            "\n{} · {} · {}\n  {}\n",
            worked.card,
            worked.title,
            open(open_since, &worked.card),
            standing(worked)
        ));
        section(&mut out, "waits for the owner", worked.waiting.iter().take(REMINDED).map(waits_line));
        section(&mut out, "commits", worked.commits.iter().rev().take(REMINDED).cloned());
        let mut written: Vec<&Line> = worked.decided.iter().chain(&worked.found).collect();
        written.sort_by_key(|e| std::cmp::Reverse(e.id));
        section(
            &mut out,
            "last written down",
            written.iter().take(REMINDED).map(|e| format!("[{}] {} · {}", e.id, e.kind, e.says)),
        );
        if let Some(next) = &worked.next_step {
            out.push_str(&format!("  next step, {}: {}\n", next.standing(), headline(&next.text)));
        }
        out.push_str(&format!("  the whole of it: `rigger context {}`\n", worked.card));
    }
    if !recall.earlier.is_empty() {
        let each = recall.earlier.iter().map(|one| match one.shipped.is_empty() {
            true => one.project.clone(),
            false => format!("{}, {}", one.project, span(&one.shipped)),
        });
        out.push_str(&format!("\nEarlier in it: {}\n", each.collect::<Vec<_>>().join("; ")));
    }
    let rest = "\nAll it did, for the report at its end: `rigger session report`. How the work is done: `rigger rules <project>`. An [id] reads whole with `rigger event <id>`.\n";
    let room = HOOK_CHARS - rest.chars().count();
    if out.chars().count() > room {
        let cut: String = out.chars().take(room).collect();
        out = cut.rsplit_once('\n').map_or(cut.clone(), |(whole, _)| format!("{whole}\n"));
    }
    out + rest
}
