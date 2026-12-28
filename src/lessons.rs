//! What the record has already learnt, brought to where it is needed.
//!
//! A pitfall is written down so that nobody falls into it again, and somebody
//! does, often in the project next door. Nobody searches for what they do not
//! know is there. So the record says it by itself, at three moments - when the
//! lesson is written a second time, when a stage begins that something is known
//! about, and when a sitting opens.

use anyhow::Result;
use serde::Serialize;

use crate::alike::{ABOUT, SAME, Texts};
use crate::context::{headline, render_whole};
use crate::db::{Db, EventText, EventWritten, day_of};

/// What a lesson or a reason is written down as.
pub const KINDS: [&str; 3] = ["pitfall", "finding", "decision"];

/// What is learnt, as against what is decided: a decision said twice is one
/// that was kept to.
const LEARNT: [&str; 2] = ["pitfall", "finding"];

/// Something the record says, by what it takes to read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Known {
    pub id: i64,
    pub project: String,
    pub kind: String,
    /// The day it was recorded.
    pub day: String,
    /// What it says, in one line.
    pub says: String,
}

impl Known {
    /// The line it is named by, wherever that is.
    pub fn line(&self) -> String {
        format!("[{}] {} · {} · {} · {}", self.id, self.project, self.day, self.kind, self.says)
    }
}

/// A lesson met on more than one day.
#[derive(Debug, Serialize)]
pub struct Lesson {
    pub times: usize,
    /// The projects it was met in, by name.
    pub projects: Vec<String>,
    /// How it was put the last time.
    pub last: Known,
    /// The times before that, the newest first.
    pub before: Vec<i64>,
}

/// Every decision, finding and pitfall of the record, held side by side.
pub struct Lessons {
    all: Vec<Known>,
    bodies: Vec<String>,
    texts: Texts<usize>,
}

impl Lessons {
    pub fn of(db: &Db) -> Result<Lessons> {
        let events = db.events_said(&KINDS)?;
        let texts = Texts::new(events.iter().enumerate().map(|(at, event)| (at, event.body.as_str())));
        let known = |event: &EventText| Known {
            id: event.id,
            project: event.project.clone(),
            kind: event.kind.clone(),
            day: day_of(&event.created_at),
            says: headline(&event.body),
        };
        Ok(Lessons {
            all: events.iter().map(known).collect(),
            bodies: events.into_iter().map(|event| event.body).collect(),
            texts,
        })
    }

    /// What says the same as this event and was written on another day: what one
    /// sitting writes about one thing is one lesson in several parts. A lesson
    /// is held against all three kinds, a decision against decisions.
    pub fn same_as(&self, id: i64) -> Vec<&Known> {
        let Some(this) = self.all.iter().find(|known| known.id == id) else {
            return Vec::new();
        };
        let learnt = LEARNT.contains(&this.kind.as_str());
        let mut near = self.near(id, SAME);
        near.retain(|known| known.day != this.day && (learnt || known.kind == this.kind));
        near
    }

    /// What is as near to an event as `floor`, the event itself among it.
    fn near(&self, id: i64, floor: f64) -> Vec<&Known> {
        let body = self.all.iter().position(|known| known.id == id).map(|at| &self.bodies[at]);
        let near = body.map(|body| self.texts.nearest(body, floor)).unwrap_or_default();
        near.into_iter().map(|(at, _)| &self.all[at]).collect()
    }

    /// What one project knows about the thing a line of its plan names.
    pub fn about(&self, line: &str, project: &str) -> Vec<&Known> {
        let near = self.texts.nearest(line, ABOUT).into_iter().map(|(at, _)| &self.all[at]);
        near.filter(|known| known.project == project).collect()
    }

    /// The lessons met on more than one day, the most often met first and of
    /// those the one met last.
    pub fn met_again(&self) -> Vec<Lesson> {
        let mut leads: Vec<usize> = (0..self.all.len()).collect();
        for (at, known) in self.all.iter().enumerate() {
            if !LEARNT.contains(&known.kind.as_str()) {
                continue;
            }
            for (other, _) in self.texts.nearest(&self.bodies[at], SAME) {
                let them = &self.all[other];
                if other < at && them.day != known.day && LEARNT.contains(&them.kind.as_str()) {
                    let (a, b) = (lead(&leads, at), lead(&leads, other));
                    leads[a.max(b)] = a.min(b);
                }
            }
        }
        let mut met: std::collections::BTreeMap<usize, Vec<&Known>> = std::collections::BTreeMap::new();
        for (at, known) in self.all.iter().enumerate() {
            met.entry(lead(&leads, at)).or_default().push(known);
        }
        let mut lessons: Vec<Lesson> = met.into_values().filter(|times| times.len() > 1).map(Lesson::of).collect();
        lessons.sort_by(|a, b| b.times.cmp(&a.times).then_with(|| b.last.id.cmp(&a.last.id)));
        lessons
    }
}

impl Lesson {
    /// One lesson, by the times it was written down, oldest first.
    fn of(mut times: Vec<&Known>) -> Lesson {
        times.sort_by(|a, b| (&a.day, a.id).cmp(&(&b.day, b.id)));
        let mut projects: Vec<String> = times.iter().map(|known| known.project.clone()).collect();
        projects.sort_unstable();
        projects.dedup();
        let last = times.pop().expect("a lesson was met at least once").clone();
        Lesson {
            times: times.len() + 1,
            projects,
            last,
            before: times.iter().rev().map(|known| known.id).collect(),
        }
    }
}

/// The first of the texts one is of a kind with.
fn lead(leads: &[usize], mut at: usize) -> usize {
    while leads[at] != at {
        at = leads[at];
    }
    at
}

/// What was decided, found or hit about a line of a plan.
#[derive(Debug, Serialize)]
pub struct AboutTask {
    pub task: i64,
    #[serde(flatten)]
    pub known: Known,
}

impl AboutTask {
    /// Its project goes without saying: it is the plan's own.
    pub fn line(&self) -> String {
        let Known { id, day, kind, says, .. } = &self.known;
        format!("[{id}] {day} · {kind} · {says} (task {})", self.task)
    }
}

/// The most of it that is told at once.
const TOLD: usize = 5;

/// What a project knows about the lines of its plan, one thing at most for a
/// line. `but` leaves out a day: who writes a plan knows what today decided.
pub fn about_tasks(db: &Db, project: &str, tasks: &[(i64, &str)], but: Option<&str>) -> Result<Vec<AboutTask>> {
    let mut found: Vec<AboutTask> = Vec::new();
    if tasks.is_empty() {
        return Ok(found);
    }
    let lessons = Lessons::of(db)?;
    for (task, title) in tasks {
        if found.len() == TOLD {
            break;
        }
        // One thing can be known about several lines, and is told once.
        let news = |known: &&Known| Some(known.day.as_str()) != but && found.iter().all(|one| one.known.id != known.id);
        let near = lessons.about(title, project).into_iter().find(news).cloned();
        found.extend(near.map(|known| AboutTask { task: *task, known }));
    }
    Ok(found)
}

/// An event read whole, and the other days the same was written down.
#[derive(Serialize)]
pub struct Read {
    #[serde(flatten)]
    event: EventWritten,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    same: Vec<Known>,
}

impl Read {
    pub fn whole(&self) -> String {
        let mut out = render_whole(&self.event);
        if !self.same.is_empty() {
            out.push_str("\nWritten down on other days too:\n");
            self.same.iter().for_each(|known| out.push_str(&format!("{}\n", known.line())));
        }
        out
    }
}

/// How many other days one event is shown with.
const OTHER_DAYS: usize = 5;

/// Events, each with the other days the same was written down.
pub fn with_the_same(db: &Db, events: Vec<EventWritten>) -> Result<Vec<Read>> {
    // The whole record is read only for what can be a lesson.
    let lessons = match events.iter().any(|event| KINDS.contains(&event.kind.as_str())) {
        true => Some(Lessons::of(db)?),
        false => None,
    };
    let same = |id: i64| lessons.iter().flat_map(|lessons| lessons.same_as(id)).take(OTHER_DAYS).cloned().collect();
    Ok(events.into_iter().map(|event| Read { same: same(event.id), event }).collect())
}

/// Says that what was just written down was known, and where it stands.
pub fn known_lines(known: &[Known]) -> String {
    if known.is_empty() {
        return String::new();
    }
    let lines: String = known.iter().map(|one| format!("  {}\n", one.line())).collect();
    format!("  written about the same before; `rigger event <id>` reads one whole:\n{lines}")
}

/// What more than one project has fallen into, for a sitting that opens on any
/// of them: the ones met most often, and of those the one met last. Two about
/// one thing would take two places of the few there are, so the second waits.
pub fn of_the_line(db: &Db) -> Result<Vec<Lesson>> {
    let lessons = Lessons::of(db)?;
    let mut told: Vec<Lesson> = Vec::new();
    for lesson in lessons.met_again().into_iter().filter(|lesson| lesson.projects.len() > 1) {
        if told.len() == OF_THE_LINE {
            break;
        }
        let near = lessons.near(lesson.last.id, ABOUT);
        if told.iter().all(|one| near.iter().all(|known| known.id != one.last.id)) {
            told.push(lesson);
        }
    }
    Ok(told)
}

/// How many of them a sitting opens with.
const OF_THE_LINE: usize = 5;

/// What said the same as an event before it was written; nothing for one that
/// is news to the record.
pub fn known_already(db: &Db, id: Option<i64>) -> Result<Vec<Known>> {
    let Some(id) = id else { return Ok(Vec::new()) };
    if !db.event_written(id)?.is_some_and(|event| KINDS.contains(&event.kind.as_str())) {
        return Ok(Vec::new());
    }
    Ok(Lessons::of(db)?.same_as(id).into_iter().take(NAMED).cloned().collect())
}

/// How many earlier texts are named when one is written down.
const NAMED: usize = 3;
