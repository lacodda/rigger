//! What comes next: every project in the work, in the order they get a turn.
//!
//! A line of products goes round. Each project has a weight, the projects with
//! more of it come round more often, and nothing here is tied to a date: a
//! place in the queue is all there is. The order is worked out from the record
//! each time rather than kept as a list, so there is no second copy to fall out
//! of step: change a weight and the order has changed, ship a version by hand
//! and that was its turn.
//!
//! A turn is one theme: a task of the current version, or the few that belong
//! together, closed and pushed. The turn that closes the version's last task
//! makes its release as well. A sitting is one turn at most, however much it
//! closed; a folder makes no releases, and there every sitting is one.
//!
//! The rule is an order of reasons, and a project's first reason that holds is
//! its reason:
//!
//! 1. `unfinished` - a turn begun and not over: work uncommitted or unpushed, a
//!    feature or a fix no closed task and no release covers, a version with
//!    every task closed and no tag, a release that did not get out, a sitting
//!    left open. The line does not move on past it.
//! 2. `moved` - something asked for it to come first, and it has not shipped
//!    since. The owner's word, and a neighbour's stage that cannot go on
//!    without it, move it at once. What a neighbour did that it has to take
//!    up, a release of what it builds against that broke it or an order of
//!    its own that was built, moves it once it has waited its share, below.
//! 3. `turn` - nothing presses, so it goes by waiting and weight: the highest
//!    `(waited + 1) * weight` is next, where `waited` is how many turns the
//!    line has had since this project's last one.
//!
//! Counting turns rather than days is what keeps the queue free of dates: a
//! week off changes nothing about whose turn it is. And that formula gives each
//! project exactly its weight's share of the turns, spaced evenly; without the
//! `+ 1` the lightest projects get more than their share.
//!
//! A neighbour's need does not buy a turn. A project has waited its share once
//! `(waited + 1) * weight` reaches the weight of the whole order - the point at
//! which the formula's turn comes round - and only from then does what its
//! neighbours did put it ahead of the projects in their turn, however long
//! those have waited. Moved any sooner, it would get one more turn than its
//! weight gives it each time a neighbour broke something, and two projects
//! that use each other would hand the line back and forth for good. Until then
//! it stands in its turn, and what will move it is named on its line.
//!
//! What cannot be finished from here is not unfinished: a project whose tag is
//! stopped by something out of reach - a missing key, a red pipeline, a broken
//! service - says so with a blocker, and is left out of the order with that
//! reason until the blocker is cleared or a release settles it. Without that,
//! the one project waiting on the outside world would stop every other. One
//! that waits for a service rather than the owner keeps it out for a few days
//! and no longer: the project comes back in its place, to look again first.
//!
//! Questions waiting on the owner do not take a project out - by the line's
//! rules a question does not stop a stage - and neither do its neighbours'
//! orders. Both are counted on its line instead.

mod ahead;
mod gather;
mod order;
#[cfg(test)]
mod sample;
mod uses;
mod words;

use anyhow::Result;
use serde::Serialize;

pub use ahead::{Ahead, ahead, render_ahead};
pub use gather::{blockers, gather, read_git, settled_by};
pub use order::{changed_weight, choose};
pub use uses::{Use, use_line, uses};
pub use words::{blocked, moved_up, moves_once_due, place_of, render, unfinished_parts, why};

use crate::blocker::Blocker;
use crate::commands::plural;
use crate::db::{Db, Kind};

/// Why a project comes where it does, strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Unfinished,
    Moved,
    Turn,
}

/// What a project holds that has not gone out: the turn it is on is not over.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Unfinished {
    /// Tracked files changed and not committed.
    pub changed: usize,
    /// Files git does not know, and does not ignore.
    pub untracked: usize,
    /// Commits on no remote.
    pub unpushed: usize,
    /// An operation git started and has not finished: `merge`, `rebase`.
    pub operation: Option<String>,
    /// The subjects of the features and fixes since the last release and the
    /// last closed task, whichever came later: work begun that nothing says is
    /// done. Docs and chores are not here: they wait for the next tag without
    /// holding the line up, and are never recorded as changes at all.
    pub untagged: Vec<String>,
    /// Whether it is a closed task they come after rather than a release.
    #[serde(skip)]
    pub since_task: bool,
    /// The version whose every task is closed and that has no tag.
    pub assembled: Option<String>,
    /// How the last release fell short of getting out, in a few words.
    pub undelivered: Option<String>,
    /// The branches whose checks call for work, each in a few words.
    pub checks: Vec<String>,
    /// When the sitting left open began.
    pub sitting: Option<String>,
    /// Whether anyone is at that sitting: `true` while the `go` that opened
    /// it runs, `false` once it has gone, nothing where nothing held it.
    pub sitting_live: Option<bool>,
}

impl Unfinished {
    fn is_empty(&self) -> bool {
        *self == Unfinished::default()
    }

    /// What is unfinished, a few words for each thing.
    ///
    /// Counts rather than subjects: this reaches an assistant's command
    /// line, and a commit message may hold whatever its author typed.
    pub fn parts(&self) -> Vec<String> {
        let mut out = self.left_over();
        if let Some(version) = &self.assembled {
            out.push(format!("every task of {version} is closed and it has no tag"));
        }
        out
    }

    /// The parts somebody left halfway. A version with every task closed and
    /// no tag is not one of them: nothing in it is left to finish, and its
    /// release is the turn itself.
    pub fn left_over(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.changed > 0 {
            out.push(format!("{} not committed", plural(self.changed, "changed file", "changed files")));
        }
        if self.untracked > 0 {
            out.push(plural(self.untracked, "untracked file", "untracked files"));
        }
        if let Some(operation) = &self.operation {
            out.push(format!("a {operation} left halfway"));
        }
        if self.unpushed > 0 {
            out.push(format!("{} not pushed", plural(self.unpushed, "commit", "commits")));
        }
        if !self.untagged.is_empty() {
            let since = if self.since_task { "closed task" } else { "release" };
            out.push(format!("{} since the last {since}", plural(self.untagged.len(), "change", "changes")));
        }
        out.extend(self.undelivered.iter().chain(&self.checks).cloned());
        if let Some(sitting) = &self.sitting {
            let day = crate::db::day_of(sitting);
            out.push(match self.sitting_live {
                Some(true) => format!("a sitting at work since {day}"),
                Some(false) => format!("a sitting left open since {day} by an assistant that has gone"),
                None => format!("a sitting open since {day}"),
            });
        }
        out
    }
}

/// An event that asked for a project to come first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Note {
    /// The id `rigger resolve` closes it by.
    pub id: i64,
    pub head: String,
    pub since: String,
    /// The neighbour whose doing it is; nothing for the owner's word.
    pub by: Option<Neighbour>,
}

/// What a neighbour did that asks a project to come first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Neighbour {
    pub project: String,
    pub did: Did,
    /// The order, or the subject of the change.
    pub what: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Did {
    /// Its stage waits on an order this project holds.
    Waits,
    /// It released a change that breaks what this project uses.
    Broke,
    /// It built and released what this project ordered.
    Built,
}

impl Note {
    fn of(neighbour: Neighbour, id: i64, since: String) -> Self {
        let Neighbour { project, did, what } = &neighbour;
        let head = match did {
            Did::Waits => format!("{project} waits on it: {what}"),
            Did::Broke => format!("{project} broke what it uses: {what}"),
            Did::Built => format!("{project} built what it asked for: {what}"),
        };
        Note {
            id,
            head,
            since,
            by: Some(neighbour),
        }
    }
}

/// What one project brings to the queue.
#[derive(Debug, Clone)]
pub struct Standing {
    pub project: String,
    pub kind: Kind,
    pub weight: u32,
    pub stage: Option<Stage>,
    /// Changes since its last release and its last closed task, whichever came
    /// later, oldest first: moment and subject.
    pub untagged: Vec<(String, String)>,
    /// It is a closed task they come after.
    pub since_task: bool,
    /// What git says the repository holds that has gone nowhere yet.
    pub held: crate::git::Held,
    /// How its last release fell short of getting out.
    pub undelivered: Option<String>,
    /// The branches whose checks call for work.
    pub checks: Vec<crate::checks::Checks>,
    /// When the sitting left open began.
    pub sitting: Option<String>,
    /// Whether anyone is at it; see `Unfinished::sitting_live`.
    pub sitting_live: Option<bool>,
    /// When it last had a turn; see `Db::turns`.
    pub last_turn: Option<String>,
    /// How many turns the line has had since then.
    pub waited: usize,
    /// Its next turn is a refactoring.
    pub refactor: bool,
    /// What stops its tag and is out of reach, oldest first.
    pub blockers: Vec<Blocker>,
    /// What the owner asked to come first, oldest first.
    pub moves: Vec<Note>,
    /// The orders it holds that a neighbour's stage waits on: that stage cannot
    /// go on without them, so they move it at once. Unlike the owner's word
    /// they do not bring back a project set aside on purpose.
    pub awaited: Vec<Note>,
    /// What it has to take up: the owner's answers that open something, then
    /// what its neighbours did, oldest first - a break in what it uses, an
    /// order of its own built. It moves the project once
    /// that has waited its share, and brings back nothing set aside either.
    pub pulled: Vec<Note>,
    pub waiting: usize,
    pub asked: usize,
    /// How many of its versions have nothing left but their release.
    pub assembled: usize,
    /// With this many of them no other version begins.
    pub gap_limit: usize,
    /// What it goes on with once those are on their way.
    pub then: Option<Building>,
    /// The milestone it builds beside its stable line.
    pub alpha: Option<Building>,
}

/// A version somebody is building.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Building {
    pub version: String,
    pub title: Option<String>,
    /// How many of its themes are still to be done.
    pub open: usize,
}

impl Building {
    fn of(stage: &crate::db::CurrentStage) -> Building {
        Building {
            version: stage.version.clone(),
            title: stage.title.clone(),
            open: gather::open_themes(stage),
        }
    }

    fn line(&self) -> String {
        crate::context::named(&self.version, self.title.as_deref())
    }
}

/// The stage a turn of a project is about.
#[derive(Debug, Clone)]
pub struct Stage {
    pub version: String,
    pub title: Option<String>,
    /// Every open task of it is frozen or asleep: nobody is building it.
    pub put_down: bool,
    /// Every task of it is closed: only its release is left.
    pub assembled: bool,
    /// Its themes still to be done.
    pub open: usize,
}

/// One project in the order, with what put it there.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Candidate {
    pub project: String,
    pub kind: Kind,
    pub weight: u32,
    pub reason: Reason,
    /// The version the turn is about: one that waits for its release, or else
    /// the stage being built; `unplanned` when there is none.
    pub version: String,
    pub title: Option<String>,
    /// How many of its versions have nothing left but their release.
    pub assembled: usize,
    /// With this many of them it begins no other; 0 sets no limit.
    pub gap_limit: usize,
    /// What it goes on with once those are on their way.
    pub then: Option<Building>,
    /// The milestone it builds beside its stable line.
    pub alpha: Option<Building>,
    /// What it holds that has not gone out, for `unfinished`.
    pub unfinished: Option<Unfinished>,
    /// Everything that asks for it to come first, while it stands, whatever
    /// the reason: the owner's word first, oldest first, then its neighbours',
    /// oldest first. A screen names the first and counts the rest, so that a
    /// note with nothing to do in it cannot hide a release that broke the
    /// build. What a neighbour did moves it only once it has waited its share,
    /// so a project in its turn can have something here.
    pub moved: Vec<Note>,
    /// How many turns the line has had since its last one.
    pub waited: usize,
    /// The day of its last turn.
    pub last_turn: Option<String>,
    pub waiting: usize,
    pub asked: usize,
    /// Its next turn is a refactoring instead of a stage.
    pub refactor: bool,
    /// What stopped its tag and nobody has looked at for days, oldest first:
    /// the turn begins by looking again.
    pub blockers: Vec<Blocker>,
    /// When the reason began to hold.
    #[serde(skip)]
    pub(crate) since: Option<String>,
    #[serde(skip)]
    pub(crate) turn_at: Option<String>,
    /// What asks for it puts it before its turn: the owner's word, a stage
    /// waiting on it, or what a neighbour did, once it has waited its share.
    /// Being unfinished does not hide it.
    #[serde(skip)]
    pub(crate) early: bool,
    /// How many themes of the current stage are still to be done.
    #[serde(skip)]
    pub(crate) open: usize,
    /// How many turns it waits, at its weight, before what a neighbour did
    /// moves it: its share of the order.
    #[serde(skip)]
    pub(crate) share: usize,
}

impl Candidate {
    /// As many of its versions wait for their release as may.
    pub fn gap_is_full(&self) -> bool {
        crate::context::gap_is_full(self.assembled, self.gap_limit)
    }
}

/// Why a project is not in the order at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Aside {
    /// Something out of reach stops its tag.
    Blocked,
    /// Its weight is 0: worked on when asked.
    Out,
    /// Everything planned was frozen or put to sleep on purpose.
    PutDown,
}

impl Aside {
    fn describe(self) -> &'static str {
        match self {
            Aside::Blocked => "blocked",
            Aside::Out => "weight 0 - worked on when asked",
            Aside::PutDown => "everything planned is put down",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LeftOut {
    pub project: String,
    pub why: Aside,
    /// What blocks it, for `blocked`.
    pub blocker: Option<Blocker>,
}

/// The whole answer: the order, and what it does not consider.
#[derive(Debug, Clone, Serialize)]
pub struct Queue {
    pub order: Vec<Candidate>,
    pub left_out: Vec<LeftOut>,
    /// Pairs whose halves have parted company: a warning, not a place in the
    /// order. The next turn of the half behind is what puts it right.
    pub parted: Vec<crate::link::Parted>,
    /// Projects whose git did not read: their facts are as of the last
    /// time it did.
    pub unread: Vec<String>,
}

/// The queue as it stands now: git read first, so that a commit made since the
/// last sitting counts, then the rule.
pub fn now(db: &Db) -> Result<Queue> {
    db.read_through(|db| {
        let unread = read_git(db)?;
        let mut queue = choose(&gather(db)?);
        queue.parted = crate::link::parted(&db.pairs()?);
        queue.unread = unread;
        Ok(queue)
    })
}
