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

use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use anyhow::Result;
use serde::Serialize;

use crate::blocker::{Blocker, age, age_marked};
use crate::commands::plural;
use crate::db::{Db, Kind};

/// Why a project comes where it does, strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Unfinished,
    Moved,
    Turn,
}

/// What a project holds that has not gone out: the turn it is on is not over.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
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
pub struct Neighbour {
    pub project: String,
    pub did: Did,
    /// The order, or the subject of the change.
    pub what: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
    /// What its neighbours did that it has to take up, oldest first: a break
    /// in what it uses, an order of its own built. It moves the project once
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
            open: open_themes(stage),
        }
    }

    fn line(&self) -> String {
        crate::context::named(&self.version, self.title.as_deref())
    }
}

/// How many themes of a stage are still to be done, not counting what was put
/// down on purpose.
fn open_themes(stage: &crate::db::CurrentStage) -> usize {
    crate::db::by_theme(stage.tasks.iter().filter(|t| !t.is_put_down())).len()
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
    let unread = read_git(db)?;
    let mut queue = choose(&gather(db)?);
    queue.parted = crate::link::parted(&db.pairs()?);
    queue.unread = unread;
    Ok(queue)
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
        None => (crate::git::tag_on_remote(&repo, &latest.version) == Some(false)).then(|| format!("{}: the tag is not on the remote", latest.version)),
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

/// A weight after `up`, `down` or a number.
pub fn changed_weight(current: u32, change: &str) -> Result<u32> {
    match change {
        "up" => Ok(current + 1),
        "down" => Ok(current.saturating_sub(1)),
        number => number
            .parse()
            .map_err(|_| anyhow::anyhow!("'{number}' is not a change of weight: say `up`, `down`, or a whole number")),
    }
}

/// One project drawing on another: what `deps` reads from the manifests, and the
/// ties the record keeps for what no manifest says, such as a command's output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    pub consumer: String,
    pub supplier: String,
    /// The package, or `None` for a tie the record keeps.
    pub package: Option<String>,
    /// The version the manifest asks for.
    pub requirement: Option<String>,
    /// Where the package's manifest is in the supplier's repository, from its
    /// root, `.` for the root; `None` for a tie the record keeps.
    pub directory: Option<String>,
    /// What the record says about the tie.
    pub note: Option<String>,
    /// The tie's id, which `link reads` takes; `None` for a manifest.
    pub link: Option<i64>,
    /// What a tie says the consumer reads of its supplier: commit scopes and
    /// paths. Empty for all of it, and for a manifest, whose package says.
    pub reads: Vec<String>,
    /// Whether the reading is still to come, so that no break reaches it yet.
    pub waits: bool,
    /// The version of the consumer it waits for, when one is named.
    #[serde(skip)]
    pub until: Option<String>,
}

/// Who draws on whom across the work, each pair once, a manifest over a tie.
pub fn uses(db: &Db) -> Result<Vec<Use>> {
    let projects = db.projects()?;
    let repos: Vec<(String, std::path::PathBuf)> = projects
        .iter()
        .filter(|p| p.kind.reads_git())
        .map(|p| (p.name.clone(), std::path::PathBuf::from(&p.path)))
        .collect();
    let mut out: Vec<Use> = crate::deps::uses(&repos)
        .into_iter()
        .map(|u| Use {
            consumer: u.consumer,
            supplier: u.supplier,
            package: Some(u.package),
            requirement: Some(u.requirement),
            directory: Some(u.directory),
            note: None,
            link: None,
            reads: Vec::new(),
            waits: false,
            until: None,
        })
        .collect();
    let working = |name: &str| projects.iter().any(|p| p.name == name);
    let mut ties = Vec::new();
    for project in &projects {
        for link in db.links_of(project.id)? {
            // Seen from both ends, each saying which it is: the consumer's end
            // is the one to read.
            if link.kind != crate::link::Kind::Consumer || !working(&link.far.project) {
                continue;
            }
            // A manifest says more about the same two than a tie that names
            // nothing of what it reads; a tie that names what it reads says
            // what no manifest can, such as the commands one program runs.
            let manifest = out.iter().any(|u| u.consumer == link.near.project && u.supplier == link.far.project);
            if manifest && link.reads.is_empty() {
                continue;
            }
            ties.push(Use {
                consumer: link.near.project.clone(),
                supplier: link.far.project.clone(),
                package: None,
                requirement: None,
                directory: None,
                note: link.note.clone(),
                link: Some(link.id),
                until: link.near.version.clone().filter(|_| link.waits && link.near.shipped == Some(false)),
                reads: link.reads,
                waits: link.waits,
            });
        }
    }
    out.extend(ties);
    out.sort_by(|a, b| {
        a.consumer
            .cmp(&b.consumer)
            .then_with(|| a.supplier.cmp(&b.supplier))
            .then_with(|| a.package.cmp(&b.package))
            .then_with(|| a.link.cmp(&b.link))
    });
    Ok(out)
}

/// One use, in a line.
pub fn use_line(item: &Use) -> String {
    let through = match (&item.package, &item.requirement, &item.note) {
        (Some(package), Some(requirement), _) => format!("{package} {requirement}"),
        (Some(package), None, _) => package.clone(),
        (None, _, Some(note)) => note.clone(),
        (None, _, None) => "a tie in the record".to_string(),
    };
    let mut line = match item.link {
        Some(id) => format!("{} uses {} [{id}] - {through}", item.consumer, item.supplier),
        None => format!("{} uses {} - {through}", item.consumer, item.supplier),
    };
    if !item.reads.is_empty() {
        line.push_str(&format!(" · reads {}", item.reads.join(", ")));
    }
    match (&item.until, item.waits) {
        (Some(version), _) => line.push_str(&format!(" · waits for {} {version}, which brings the reading", item.consumer)),
        (None, true) => line.push_str(" · waits: not read yet"),
        (None, false) => {}
    }
    line
}

/// What a consumer draws on of one supplier, gathered from every way it does:
/// the packages its manifests ask for, and what the record's ties say it
/// reads. What waits is left out: it reads nothing yet.
#[derive(Debug, Default)]
struct Drawn {
    /// A tie that names nothing it reads: all of the supplier.
    whole: bool,
    /// The directories of the packages it uses.
    packages: std::collections::BTreeSet<String>,
    /// The commit scopes its ties name.
    scopes: std::collections::BTreeSet<String>,
    /// The paths its ties name, from the root of the supplier's repository.
    paths: Vec<String>,
}

impl Drawn {
    /// What `consumer` draws on of `supplier`, or `None` when every way it
    /// does still waits for its reading.
    fn of(uses: &[Use], consumer: &str, supplier: &str) -> Option<Drawn> {
        let mut drawn = Drawn::default();
        let mut any = false;
        for item in uses.iter().filter(|u| u.consumer == consumer && u.supplier == supplier && !u.waits) {
            any = true;
            match &item.directory {
                Some(directory) => {
                    drawn.packages.insert(directory.clone());
                }
                None if item.reads.is_empty() => drawn.whole = true,
                None => {
                    for area in &item.reads {
                        match crate::link::Area::of(area) {
                            crate::link::Area::Scope(scope) => {
                                drawn.scopes.insert(scope.to_ascii_lowercase());
                            }
                            crate::link::Area::Path(path) => drawn.paths.push(path.to_string()),
                        }
                    }
                }
            }
        }
        any.then_some(drawn)
    }

    /// What a breaking commit's scope settles before its files are read:
    /// `Some(true)` when it reaches this, `Some(false)` when it cannot, and
    /// `None` when its files decide. A commit with no scope may have touched
    /// anything a scope names, so it reaches every named scope - a missed
    /// break costs more than a turn spent finding nothing to do.
    fn by_scope(&self, scope: Option<&str>) -> Option<bool> {
        if self.whole {
            return Some(true);
        }
        if !self.scopes.is_empty() {
            let named = match scope {
                None => true,
                // `feat(queue,next)!` is written for a commit with two.
                Some(scope) => scope.split(',').any(|part| self.scopes.contains(&part.trim().to_ascii_lowercase())),
            };
            if named {
                return Some(true);
            }
        }
        if self.packages.is_empty() && self.paths.is_empty() {
            Some(false)
        } else {
            None
        }
    }

    /// Whether a commit that changed `changed` reached a package used or a
    /// path named, given the directory of every package in the supplier.
    fn by_paths(&self, homes: &std::collections::BTreeSet<String>, changed: &[String]) -> bool {
        crate::deps::reaches(homes, &self.packages, changed) || changed.iter().any(|path| self.paths.iter().any(|named| crate::deps::within(named, path)))
    }
}

/// The scope a breaking change's commit names, read from the event it was
/// recorded as.
fn scope_of(body: &str) -> Option<String> {
    let head = body.lines().next().unwrap_or_default().trim_start_matches("breaking: ");
    crate::commit::parse(head).and_then(|c| c.scope)
}

/// What the breaking commits of the work changed, read once each however many
/// projects use their supplier: a design system's break is asked about by
/// every product that draws on it.
#[derive(Default)]
pub struct Touched {
    /// Every package's directory, by supplier.
    homes: HashMap<i64, std::collections::BTreeSet<String>>,
    /// The paths of a breaking commit, by the change it is recorded as; `None`
    /// where they could not be read.
    paths: HashMap<i64, Option<Vec<String>>>,
}

impl Touched {
    /// Whether a supplier's breaking change reached what is drawn on of it:
    /// by its commit's scope when that settles it, by the files the commit
    /// changed when not. A commit whose files cannot be read reaches it.
    fn reaches(&mut self, db: &Db, supplier: &crate::db::Project, change: &crate::db::Breaking, drawn: &Drawn) -> Result<bool> {
        if let Some(settled) = drawn.by_scope(scope_of(&change.body).as_deref()) {
            return Ok(settled);
        }
        let homes = self
            .homes
            .entry(supplier.id)
            .or_insert_with(|| crate::deps::read(std::path::Path::new(&supplier.path)).homes);
        let paths = match self.paths.entry(change.id) {
            Entry::Occupied(read) => read.into_mut(),
            Entry::Vacant(unread) => unread.insert(paths_of(db, supplier, change)?),
        };
        Ok(paths.as_ref().is_none_or(|paths| drawn.by_paths(homes, paths)))
    }
}

/// The paths a breaking commit changed: from the record, and the first time
/// from git, which has to compare two whole trees to tell. `None` when git does
/// not say, and then it is asked again.
fn paths_of(db: &Db, supplier: &crate::db::Project, change: &crate::db::Breaking) -> Result<Option<Vec<String>>> {
    if let Some(known) = db.commit_paths(change.id)? {
        return Ok(Some(known));
    }
    let read = crate::git::open(&supplier.path)
        .ok()
        .and_then(|repo| crate::git::paths_of(&repo, &change.commit).ok());
    if let Some(paths) = &read {
        db.set_commit_paths(change.id, paths)?;
    }
    Ok(read)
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
        let pulled = pulls(db, project, took_up(db, project)?.as_deref(), &projects, &uses, &mut touched)?;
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

/// Puts every project in its place: the order, and what is left out of it.
pub fn choose(standings: &[Standing]) -> Queue {
    // What a project's share is measured against. Who is in the order does not
    // depend on what the neighbours did - that brings back nothing set aside -
    // so this can be known before any place is.
    let total: usize = standings.iter().filter(|s| in_the_order(s).is_ok()).map(|s| s.weight as usize).sum();
    let mut order = Vec::new();
    let mut left_out = Vec::new();
    for standing in standings {
        match candidate(standing, total) {
            Ok(found) => order.push(found),
            Err(why) => left_out.push(LeftOut {
                project: standing.project.clone(),
                why,
                blocker: standing.blockers.iter().find(|b| why == Aside::Blocked && b.holds()).cloned(),
            }),
        }
    }
    order.sort_by(in_order);
    left_out.sort_by(|a, b| a.project.cmp(&b.project));
    Queue {
        order,
        left_out,
        parted: Vec::new(),
        unread: Vec::new(),
    }
}

/// Set aside on purpose: weight 0, or everything planned put down.
fn set_aside(s: &Standing) -> bool {
    s.weight == 0 || s.stage.as_ref().is_some_and(|stage| stage.put_down)
}

/// Whether a project is in the order at all, and if not, why not.
fn in_the_order(s: &Standing) -> Result<(), Aside> {
    // Before anything else: nobody can ask for work that something out of
    // reach is stopping.
    if s.blockers.iter().any(Blocker::holds) {
        return Err(Aside::Blocked);
    }
    // Set aside on purpose, a project is not holding the line up, whatever it
    // was left holding - unless the owner moved it up, which is asking for it.
    if set_aside(s) && s.moves.is_empty() {
        return Err(if s.weight == 0 { Aside::Out } else { Aside::PutDown });
    }
    Ok(())
}

/// How many turns a project waits, at its weight, before what a neighbour
/// did moves it: the least `waited` at which `(waited + 1) * weight` reaches
/// the weight of the whole order. A project at weight 0 never gets there.
pub fn share(weight: u32, total: usize) -> usize {
    match weight {
        0 => usize::MAX,
        weight => total.div_ceil(weight as usize).saturating_sub(1),
    }
}

/// The reason a project is in the order, or the reason it is not. `total` is
/// the weight of the whole order.
fn candidate(s: &Standing, total: usize) -> Result<Candidate, Aside> {
    in_the_order(s)?;
    let unfinished = Unfinished {
        changed: s.held.changed,
        untracked: s.held.untracked,
        unpushed: s.held.unpushed,
        operation: s.held.operation.clone(),
        untagged: s.untagged.iter().map(|(_, subject)| subject.clone()).collect(),
        since_task: s.since_task && !s.untagged.is_empty(),
        assembled: s.stage.as_ref().filter(|stage| stage.assembled).map(|stage| stage.version.clone()),
        undelivered: s.undelivered.clone(),
        checks: s.checks.iter().map(|checks| checks.line()).collect(),
        sitting: s.sitting.clone(),
        sitting_live: s.sitting_live,
    };
    let aside = set_aside(s);
    let is_unfinished = !unfinished.is_empty() && !aside;
    // Only the owner's word reaches a project set aside.
    let mut moved = s.moves.clone();
    if !aside {
        moved.extend(s.awaited.iter().cloned());
        moved.extend(s.pulled.iter().cloned());
    }
    let share = share(s.weight, total);
    let early = !s.moves.is_empty() || (!aside && (!s.awaited.is_empty() || (!s.pulled.is_empty() && s.waited >= share)));

    let (reason, since) = if is_unfinished {
        let red_since = s.checks.iter().filter_map(|checks| checks.red_since.clone()).min();
        let since = s.untagged.first().map(|(at, _)| at.clone()).or(red_since).or_else(|| s.last_turn.clone());
        (Reason::Unfinished, since)
    } else if early {
        // The owner's word, a stage waiting, then what a neighbour did: the
        // first of them is what moves it.
        (Reason::Moved, moved.first().map(|first| first.since.clone()))
    } else {
        (Reason::Turn, None)
    };

    Ok(Candidate {
        project: s.project.clone(),
        kind: s.kind,
        weight: s.weight,
        reason,
        version: s.stage.as_ref().map_or_else(|| "unplanned".to_string(), |stage| stage.version.clone()),
        title: s.stage.as_ref().and_then(|stage| stage.title.clone()),
        assembled: s.assembled,
        gap_limit: s.gap_limit,
        then: s.then.clone(),
        alpha: s.alpha.clone(),
        unfinished: (reason == Reason::Unfinished).then_some(unfinished),
        moved,
        waited: s.waited,
        last_turn: s.last_turn.as_deref().map(crate::db::day_of),
        waiting: s.waiting,
        asked: s.asked,
        refactor: s.refactor,
        // Nothing here holds it out, or it would not be in the order.
        blockers: s.blockers.clone(),
        since,
        turn_at: s.last_turn.clone(),
        early,
        open: s.stage.as_ref().map_or(0, |stage| stage.open),
        share,
    })
}

/// How strongly a turn is due: see the head of this module.
fn due(c: &Candidate) -> usize {
    (c.waited + 1) * c.weight as usize
}

/// The order: the reason first, then what weighs within it, then the name, so
/// that two runs over one record agree.
fn in_order(a: &Candidate, b: &Candidate) -> Ordering {
    a.reason
        .cmp(&b.reason)
        .then_with(|| match a.reason {
            // What has waited longest first.
            Reason::Unfinished | Reason::Moved => a.since.cmp(&b.since),
            // On a tie the heavier one: it comes round sooner anyway, and the
            // lighter one's next look at the queue has one more to its count.
            Reason::Turn => due(b)
                .cmp(&due(a))
                .then_with(|| b.weight.cmp(&a.weight))
                .then_with(|| a.turn_at.cmp(&b.turn_at)),
        })
        .then_with(|| a.project.cmp(&b.project))
}

/// What a project left unfinished holds, in a phrase.
pub fn unfinished_parts(c: &Candidate) -> String {
    c.unfinished.as_ref().map(|u| u.parts().join(", ")).unwrap_or_default()
}

/// One turn ahead: who takes it, and on what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Turn {
    pub turn: usize,
    pub project: String,
    /// The stage it would be on by then; `unplanned` when the plan has run out.
    pub version: String,
    pub title: Option<String>,
    /// What this turn is besides a stage: `unfinished`, `moved`, `refactor`, or
    /// `grow` where the plan is short enough that the turn would start by growing it.
    pub note: Option<&'static str>,
    /// It closes the last of its stage, so it makes the release.
    pub ships: bool,
}

/// What a project has ahead of it, for playing the queue forward.
#[derive(Debug, Clone, Default)]
pub struct Ahead {
    /// Its planned stages, in order: number, title, and how many themes are
    /// still to be done in it.
    pub stages: Vec<(String, Option<String>, usize)>,
    /// With this many stages left or fewer, a turn starts by growing the plan.
    pub floor: i64,
}

/// Plays the queue forward: the same rule, assuming each turn closes one theme,
/// the last of a stage makes its release, and nothing else changes. It is a
/// forecast and says only that: a turn that closed three, a changed weight or a
/// neighbour's breaking change redraws it, which is the point of working it out
/// rather than keeping it.
pub fn ahead(queue: &Queue, plans: &HashMap<String, Ahead>, refactor: Option<&str>, turns: usize) -> Vec<Turn> {
    struct Walk<'a> {
        candidate: &'a Candidate,
        stages: std::collections::VecDeque<(String, Option<String>, usize)>,
        floor: i64,
        /// The plan was grown on this stage already.
        grown: bool,
        waited: usize,
        /// Which simulated turn it last had: none yet is the longest ago.
        played: usize,
        pressing: Option<&'static str>,
        /// What a neighbour did is waiting for it to have waited its share.
        lifted: bool,
        refactor: bool,
    }
    let total: usize = queue.order.iter().map(|c| c.weight as usize).sum();
    let mut walks: Vec<Walk> = queue
        .order
        .iter()
        .map(|candidate| {
            let plan = plans.get(&candidate.project).cloned().unwrap_or_default();
            // The stage it is on, not the lowest number planned: a version left
            // behind with nothing open in it is not what comes next.
            let from = plan.stages.iter().position(|(version, ..)| *version == candidate.version).unwrap_or(0);
            Walk {
                candidate,
                stages: plan.stages.into_iter().skip(from).collect(),
                floor: plan.floor,
                grown: false,
                waited: candidate.waited,
                played: 0,
                pressing: match candidate.reason {
                    Reason::Unfinished => Some("unfinished"),
                    Reason::Moved => Some("moved"),
                    Reason::Turn => None,
                },
                lifted: candidate.reason == Reason::Turn && !candidate.moved.is_empty(),
                refactor: refactor == Some(candidate.project.as_str()),
            }
        })
        .collect();

    let mut out = Vec::new();
    for turn in 1..=turns {
        // What presses goes first, in the order the queue already put it in;
        // then what a neighbour did, once its project has waited its share,
        // longest asked first; then the rule. A project at weight 0 is here
        // only for what pressed.
        let pressed = walks.iter().position(|w| w.pressing.is_some());
        let lifted = || {
            walks
                .iter()
                .enumerate()
                .filter(|(_, w)| w.lifted && w.waited >= share(w.candidate.weight, total))
                .min_by(|(_, a), (_, b)| {
                    let asked = |w: &Walk| w.candidate.moved.first().map(|n| n.since.clone());
                    asked(a).cmp(&asked(b)).then_with(|| a.candidate.project.cmp(&b.candidate.project))
                })
                .map(|(index, _)| index)
        };
        let by_turn = || {
            walks
                .iter()
                .enumerate()
                .filter(|(_, w)| w.candidate.weight > 0)
                .min_by(|(_, a), (_, b)| {
                    let due = |w: &Walk| (w.waited + 1) * w.candidate.weight as usize;
                    due(b)
                        .cmp(&due(a))
                        .then_with(|| b.candidate.weight.cmp(&a.candidate.weight))
                        .then_with(|| a.played.cmp(&b.played))
                        .then_with(|| a.candidate.turn_at.cmp(&b.candidate.turn_at))
                        .then_with(|| a.candidate.project.cmp(&b.candidate.project))
                })
                .map(|(index, _)| index)
        };
        let (next, moved) = match pressed {
            Some(next) => (Some(next), false),
            None => match lifted() {
                Some(next) => (Some(next), true),
                None => (by_turn(), false),
            },
        };
        let Some(next) = next else {
            break;
        };
        for walk in &mut walks {
            walk.waited += 1;
        }
        let walk = &mut walks[next];
        walk.waited = 0;
        walk.played = turn;

        let pressing = walk.pressing.take().or(moved.then_some("moved"));
        let refactoring = std::mem::take(&mut walk.refactor);
        let folder = walk.candidate.kind == Kind::Folder;
        // A refactoring ships no stage, and a folder's turn takes none off a
        // plan. A plan is grown once to a release, not on every turn before it.
        let short = !folder && !refactoring && walk.stages.len() as i64 <= walk.floor && (walk.stages.is_empty() || !std::mem::replace(&mut walk.grown, true));
        let mut ships = false;
        let (version, title) = if refactoring {
            ("refactoring".to_string(), None)
        } else if folder {
            ("unplanned".to_string(), None)
        } else {
            match walk.stages.front_mut() {
                // One theme a turn, and one turn for a stage with none written.
                Some((version, title, open)) => {
                    let now = (version.clone(), title.clone());
                    *open = open.saturating_sub(1);
                    ships = *open == 0;
                    now
                }
                None => ("unplanned".to_string(), None),
            }
        };
        if ships {
            walk.stages.pop_front();
            walk.grown = false;
        }
        // Its release settles what its neighbours did, however it got the turn;
        // a theme on the way there does not.
        walk.lifted &= !folder && !refactoring && !ships && !walk.stages.is_empty();
        let note = pressing
            .or(if refactoring { Some("refactor") } else { None })
            .or(if short { Some("grow") } else { None });
        out.push(Turn {
            turn,
            project: walk.candidate.project.clone(),
            version,
            title,
            note,
            ships,
        });
    }
    out
}

/// The forecast on a screen.
pub fn render_ahead(turns: &[Turn]) -> String {
    let name = turns.iter().map(|t| t.project.chars().count()).max().unwrap_or(0);
    let version = turns.iter().map(|t| t.version.chars().count()).max().unwrap_or(0);
    let number = turns.len().to_string().len();
    let mut out = String::new();
    for turn in turns {
        let title = turn.title.as_deref().map(|t| format!("  {t}")).unwrap_or_default();
        let said: Vec<&str> = turn.note.into_iter().chain(turn.ships.then_some("ships")).collect();
        let note = if said.is_empty() { String::new() } else { format!("  ({})", said.join(", ")) };
        out.push_str(&format!(
            "{:>number$}  {:<name$}  {:<version$}{title}{note}\n",
            turn.turn, turn.project, turn.version
        ));
    }
    out
}

/// What the turn begins with when something stopped the project days ago and
/// nobody has looked since: said before the reason, because it comes first.
fn look_again(c: &Candidate) -> String {
    match c.blockers.as_slice() {
        [] => String::new(),
        [first, rest @ ..] => {
            let more = match rest.len() {
                0 => String::new(),
                n => format!(" (and {n} more)"),
            };
            let when = match first.days {
                0 => age(0),
                n => format!("{} ago", age_marked(n)),
            };
            format!("look again at what stopped it {when}: {} [{}]{more}; ", first.head, first.id)
        }
    }
}

/// The reason in a sentence.
pub fn why(c: &Candidate) -> String {
    look_again(c) + &reason(c)
}

fn reason(c: &Candidate) -> String {
    match c.reason {
        Reason::Unfinished => format!("not finished: {}{}", unfinished_parts(c), moved_too(c)),
        Reason::Moved => moved_up(&c.moved),
        Reason::Turn => {
            let turn = match &c.last_turn {
                Some(_) => format!("its turn: {} since its last, at weight {}", plural(c.waited, "turn", "turns"), c.weight),
                None => format!("its turn: it has had none yet, at weight {}", c.weight),
            };
            match c.moved.is_empty() {
                true => turn,
                false => format!("{turn}; to take up: {}", heads(&c.moved)),
            }
        }
    }
}

/// The first thing that asks, in full, and how many more there are. `--json`
/// has every one of them.
fn heads(moved: &[Note]) -> String {
    match moved {
        [] => String::new(),
        [first] => format!("{} [{}]", first.head, first.id),
        [first, rest @ ..] => format!("{} [{}] (and {} more)", first.head, first.id, rest.len()),
    }
}

/// What moved a project up, in a line.
pub fn moved_up(moved: &[Note]) -> String {
    match moved {
        [] => "moved up".to_string(),
        _ => format!("moved up: {}", heads(moved)),
    }
}

/// What a neighbour did, for a project in its turn that has not waited its
/// share yet: how far it has got, and what moves it once it has.
pub fn moves_once_due(c: &Candidate) -> String {
    format!(
        "waited {} of {} before moving up: {}",
        c.waited,
        plural(c.share, "turn", "turns"),
        heads(&c.moved)
    )
}

/// What moved a project that is also unfinished, said after the first reason.
///
/// `rigger go` opens a sitting and only then starts the assistant, so a project
/// moved up reads as unfinished from the moment its turn begins. Its first
/// message sends the assistant here for what moved it, and this is that answer.
/// What a neighbour did that has not moved it up yet is still there to take up.
fn moved_too(c: &Candidate) -> String {
    match (c.moved.is_empty(), c.early) {
        (true, _) => String::new(),
        (false, true) => format!("; {}", moved_up(&c.moved)),
        (false, false) => format!("; to take up: {}", heads(&c.moved)),
    }
}

/// The reason in a few words, for a line among others.
fn short(c: &Candidate) -> String {
    look_again(c) + &short_reason(c)
}

fn short_reason(c: &Candidate) -> String {
    match c.reason {
        Reason::Unfinished => format!("{}{}", unfinished_parts(c), moved_too(c)),
        Reason::Moved => moved_up(&c.moved),
        Reason::Turn if !c.moved.is_empty() => moves_once_due(c),
        // The weight beside the wait, or an order by `(waited + 1) * weight`
        // reads as no order at all.
        Reason::Turn => match &c.last_turn {
            Some(_) => format!("waited {} at weight {}", plural(c.waited, "turn", "turns"), c.weight),
            None => format!("no turn yet at weight {}", c.weight),
        },
    }
}

/// "1 question waits", "2 questions wait".
fn waits(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", plural(n, one, many), if n == 1 { "waits" } else { "wait" })
}

/// What else is true of a project, beside its reason.
fn also(c: &Candidate) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(then) = &c.then
        && !c.gap_is_full()
    {
        out.push(format!("while it goes out: {}", then.line()));
    }
    if let Some(alpha) = &c.alpha {
        out.push(format!("its alpha: {}", alpha.line()));
    }
    if c.refactor {
        out.push("this turn is a refactoring".to_string());
    }
    if c.waiting > 0 {
        out.push(format!("{} on the owner", waits(c.waiting, "question", "questions")));
    }
    if c.asked > 0 {
        out.push(format!("{} from neighbours", plural(c.asked, "order", "orders")));
    }
    out
}

/// How long a project has been out, whom it waits for, and why.
fn blocked_line(blocker: &Blocker, stood: &str) -> String {
    let stood = match blocker.days {
        0 => "since today".to_string(),
        _ => format!("for {stood}"),
    };
    format!("blocked {stood}, waits for {}: {} [{}]", blocker.waits_for.describe(), blocker.head, blocker.id)
}

/// The same line where no colour goes: `go` says it over the assistant.
pub fn blocked(blocker: &Blocker) -> String {
    blocked_line(blocker, &age(blocker.days))
}

/// The screen: the next project with all it carries, then the order of the rest.
pub fn render(queue: &Queue) -> String {
    let mut out = String::new();
    match queue.order.first() {
        Some(first) => {
            let title = first.title.as_deref().map(|t| format!(" · {t}")).unwrap_or_default();
            out.push_str(&format!("Next: {}  {}{title}\n", first.project, first.version));
            out.push_str(&format!("  {}\n", why(first)));
            if first.gap_is_full() {
                out.push_str(&format!(
                    "  {} versions are assembled and not out, so no other begins; meanwhile, in this order:\n    {}\n",
                    first.assembled,
                    crate::context::MEANWHILE.replace("; ", "\n    ")
                ));
            }
            let also = also(first);
            if !also.is_empty() {
                out.push_str(&format!("  {}\n", also.join(" · ")));
            }
        }
        None if queue.left_out.is_empty() => out.push_str("Nothing in the queue: no project is in the work.\n"),
        None => out.push_str("Nothing in the queue: every project is left out, below.\n"),
    }

    let rest = queue.order.get(1..).unwrap_or_default();
    if !rest.is_empty() {
        let name = rest.iter().map(|c| c.project.chars().count()).max().unwrap_or(0);
        let version = rest.iter().map(|c| c.version.chars().count()).max().unwrap_or(0);
        out.push_str("\nThen\n");
        for c in rest {
            out.push_str(&format!("  {:<name$}  {:<version$}  {}\n", c.project, c.version, short(c)));
        }
    }

    if !queue.left_out.is_empty() {
        let name = queue.left_out.iter().map(|l| l.project.chars().count()).max().unwrap_or(0);
        out.push_str("\nLeft out\n");
        for item in &queue.left_out {
            let why = match &item.blocker {
                Some(blocker) => blocked_line(blocker, &age_marked(blocker.days)),
                None => item.why.describe().to_string(),
            };
            out.push_str(&format!("  {:<name$}  {why}\n", item.project));
        }
    }

    if !queue.parted.is_empty() {
        out.push_str("\nPairs out of step\n");
        for item in &queue.parted {
            out.push_str(&format!("  {}\n", crate::commands::link::drift_line(item)));
        }
    }

    if !queue.unread.is_empty() {
        out.push_str(&format!(
            "\nGit did not read for {}: what this knows of {} is as of the last time it did.\n",
            queue.unread.join(", "),
            if queue.unread.len() == 1 { "it" } else { "them" }
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocker::{LOOK_AGAIN_AFTER, WaitsFor};
    use std::collections::{BTreeMap, HashSet};

    fn on_stage(project: &str, weight: u32, waited: usize) -> Standing {
        Standing {
            project: project.to_string(),
            kind: Kind::Repo,
            weight,
            stage: Some(Stage {
                version: "v0.2.0".to_string(),
                title: Some("Second".to_string()),
                put_down: false,
                assembled: false,
                open: 1,
            }),
            untagged: Vec::new(),
            since_task: false,
            held: Default::default(),
            undelivered: None,
            checks: Vec::new(),
            sitting: None,
            sitting_live: None,
            last_turn: Some("2026-10-26T10:00:00Z".to_string()),
            waited,
            refactor: false,
            blockers: Vec::new(),
            moves: Vec::new(),
            awaited: Vec::new(),
            pulled: Vec::new(),
            waiting: 0,
            asked: 0,
            assembled: 0,
            gap_limit: 2,
            then: None,
            alpha: None,
        }
    }

    fn note(id: i64, head: &str, since: &str) -> Note {
        Note {
            id,
            head: head.to_string(),
            since: since.to_string(),
            by: None,
        }
    }

    fn blocker(id: i64, days: i64, waits_for: WaitsFor) -> Blocker {
        Blocker {
            id,
            head: "The signing key has expired".to_string(),
            more: 0,
            since: "2026-11-01".to_string(),
            days,
            waits_for,
            look_again: waits_for == WaitsFor::Service && days >= LOOK_AGAIN_AFTER,
        }
    }

    fn tie(reads: &[&str], waits: bool) -> Use {
        Use {
            consumer: "reader".into(),
            supplier: "record".into(),
            package: None,
            requirement: None,
            directory: None,
            note: None,
            link: Some(1),
            reads: reads.iter().map(|r| r.to_string()).collect(),
            waits,
            until: None,
        }
    }

    fn package(directory: &str) -> Use {
        Use {
            package: Some("record-core".into()),
            requirement: Some("1".into()),
            directory: Some(directory.into()),
            link: None,
            ..tie(&[], false)
        }
    }

    fn set(items: &[&str]) -> std::collections::BTreeSet<String> {
        items.iter().map(|i| i.to_string()).collect()
    }

    fn changed(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    fn drawn(uses: &[Use]) -> Option<Drawn> {
        Drawn::of(uses, "reader", "record")
    }

    /// The furca -> rigger case: a program that runs `version show` and
    /// `note` is not reached by a break of `queue`, and is by a break of
    /// either command it runs.
    #[test]
    fn a_tie_that_names_scopes_is_reached_only_through_them() {
        let reads = drawn(&[tie(&["version", "note"], false)]).unwrap();
        assert_eq!(reads.by_scope(Some("queue")), Some(false));
        assert_eq!(reads.by_scope(Some("version")), Some(true));
        assert_eq!(reads.by_scope(Some("Note")), Some(true), "a scope is read in any case");
        assert_eq!(reads.by_scope(Some("queue, note")), Some(true), "one of two scopes");
        assert_eq!(reads.by_scope(None), Some(true), "a commit with no scope may have touched anything");
    }

    /// A path is reached by a file changed under it, and a file that only
    /// begins with its name is not under it.
    #[test]
    fn a_tie_that_names_paths_is_reached_through_the_files_changed() {
        let reads = drawn(&[tie(&["src/line.rs", "docs/"], false)]).unwrap();
        assert_eq!(reads.by_scope(Some("queue")), None, "the files decide");
        assert_eq!(reads.by_scope(None), None, "the files decide");
        let none = set(&[]);
        assert!(reads.by_paths(&none, &changed(&["src/queue.rs", "src/line.rs"])));
        assert!(reads.by_paths(&none, &changed(&["docs/guide.md"])));
        assert!(!reads.by_paths(&none, &changed(&["src/line.rs.orig", "src/queue.rs", "docsite/a.md"])));
        let root = drawn(&[tie(&["./release.toml"], false)]).unwrap();
        assert!(root.by_paths(&none, &changed(&["release.toml"])));
        assert!(!root.by_paths(&none, &changed(&["crates/x/release.toml"])));
    }

    /// A tie that names nothing reads all of its supplier, as every tie did
    /// before it could say more.
    #[test]
    fn a_tie_that_names_nothing_is_reached_by_every_break() {
        let reads = drawn(&[tie(&[], false)]).unwrap();
        assert_eq!(reads.by_scope(Some("anything")), Some(true));
        assert_eq!(reads.by_scope(None), Some(true));
    }

    /// A reading still to come is reached by nothing; what else the project
    /// draws on of the same supplier still is.
    #[test]
    fn a_tie_that_waits_is_reached_by_nothing_but_a_package_still_is() {
        assert!(drawn(&[tie(&[], true)]).is_none());
        assert!(drawn(&[tie(&["summary"], true)]).is_none());
        let both = drawn(&[tie(&[], true), package("crates/core")]).unwrap();
        assert!(!both.whole, "the tie that waits says nothing: {both:?}");
        assert_eq!(both.by_scope(Some("summary")), None);
        assert!(both.by_paths(&set(&["crates/core"]), &changed(&["crates/core/src/lib.rs"])));
        assert!(!both.by_paths(&set(&["crates/core", "crates/cli"]), &changed(&["crates/cli/src/main.rs"])));
    }

    /// Every way a project draws on one supplier counts: a scope one tie
    /// names, a path another names, a package its manifest asks for.
    #[test]
    fn what_is_drawn_on_adds_up_across_ties_and_packages() {
        let uses = [tie(&["version"], false), tie(&["src/line.rs"], false), package("crates/core")];
        let all = drawn(&uses).unwrap();
        assert_eq!(all.by_scope(Some("version")), Some(true));
        assert_eq!(all.by_scope(Some("queue")), None);
        let homes = set(&["crates/core"]);
        assert!(all.by_paths(&homes, &changed(&["crates/core/src/lib.rs"])));
        assert!(all.by_paths(&homes, &changed(&["src/line.rs"])));
        assert!(!all.by_paths(&homes, &changed(&["src/queue.rs"])));
        // Another consumer, or another supplier, is another question.
        assert!(Drawn::of(&uses, "reader", "elsewhere").is_none());
        assert!(Drawn::of(&uses, "other", "record").is_none());
    }

    /// The scope is read from the event a breaking commit was recorded as.
    #[test]
    fn the_scope_of_a_break_is_read_from_its_event() {
        assert_eq!(scope_of("breaking: feat(history): read paths when asked").as_deref(), Some("history"));
        assert_eq!(scope_of("breaking: feat: profiles of their own").as_deref(), None);
        assert_eq!(scope_of("breaking: refactor(queue): one order\n\nmore").as_deref(), Some("queue"));
    }

    /// The line `link uses` prints says what a tie reads, and when it waits,
    /// what it waits for.
    #[test]
    fn a_use_says_what_it_reads_and_what_it_waits_for() {
        let mut reads = tie(&["note", "version"], false);
        reads.note = Some("runs two commands".into());
        assert_eq!(use_line(&reads), "reader uses record [1] - runs two commands · reads note, version");
        assert_eq!(use_line(&tie(&[], true)), "reader uses record [1] - a tie in the record · waits: not read yet");
        let mut until = tie(&[], true);
        until.until = Some("v0.9.0".into());
        assert_eq!(
            use_line(&until),
            "reader uses record [1] - a tie in the record · waits for reader v0.9.0, which brings the reading"
        );
        assert_eq!(use_line(&package(".")), "reader uses record - record-core 1");
    }

    fn order_of(standings: &[Standing]) -> Vec<String> {
        choose(standings).order.iter().map(|c| c.project.clone()).collect()
    }

    /// The whole point of the formula: played out over many turns, each project
    /// gets its weight's share, and no long gaps open between its turns.
    #[test]
    fn every_project_gets_its_weights_share_of_the_turns() {
        let weights = [("a", 6), ("b", 3), ("c", 3), ("d", 2), ("e", 2), ("f", 1), ("g", 1), ("h", 1), ("i", 1)];
        let total: usize = weights.iter().map(|(_, w)| *w as usize).sum();
        let mut waited: BTreeMap<&str, usize> = weights.iter().enumerate().map(|(i, (name, _))| (*name, i)).collect();
        let mut turns: Vec<String> = Vec::new();
        let rounds = 40;
        for _ in 0..total * rounds {
            let standings: Vec<Standing> = weights.iter().map(|(name, w)| on_stage(name, *w, waited[name])).collect();
            let first = choose(&standings).order[0].project.clone();
            for count in waited.values_mut() {
                *count += 1;
            }
            *waited.get_mut(first.as_str()).unwrap() = 0;
            turns.push(first);
        }
        // Past the first few rounds, where the starting order still shows.
        let settled = &turns[total * 4..];
        for (name, weight) in weights {
            let got = settled.iter().filter(|t| t.as_str() == name).count();
            let wanted = (rounds - 4) * weight as usize;
            assert!(got.abs_diff(wanted) <= 1, "{name} at weight {weight}: {got} turns, wanted {wanted}");
            let at: Vec<usize> = settled.iter().enumerate().filter(|(_, t)| t.as_str() == name).map(|(i, _)| i).collect();
            let widest = at.windows(2).map(|w| w[1] - w[0]).max().unwrap();
            assert!(widest <= total / weight as usize + 2, "{name}: a gap of {widest} in a round of {total}");
        }
    }

    #[test]
    fn a_higher_weight_comes_first_and_waiting_catches_it_up() {
        assert_eq!(order_of(&[on_stage("light", 1, 3), on_stage("heavy", 3, 3)]), vec!["heavy", "light"]);
        // Six turns at weight 1 outweigh one at weight 3.
        assert_eq!(order_of(&[on_stage("light", 1, 6), on_stage("heavy", 3, 1)]), vec!["light", "heavy"]);
        // Level: the heavier one, then the older turn, then the name.
        assert_eq!(order_of(&[on_stage("light", 1, 5), on_stage("heavy", 3, 1)]), vec!["heavy", "light"]);
        let mut older = on_stage("older", 2, 2);
        older.last_turn = Some("2026-10-01T10:00:00Z".into());
        assert_eq!(order_of(&[on_stage("newer", 2, 2), older.clone()]), vec!["older", "newer"]);
        assert_eq!(order_of(&[on_stage("b", 2, 2), on_stage("a", 2, 2)]), vec!["a", "b"]);
    }

    /// The order of the reasons is the rule itself, whatever the waiting says.
    #[test]
    fn each_reason_outranks_the_next() {
        let turn = on_stage("turn", 9, 99);
        let mut moved = on_stage("moved", 1, 0);
        moved.moves = vec![note(1, "the owner put it first", "2026-11-01")];
        let mut unfinished = on_stage("unfinished", 1, 0);
        unfinished.untagged = vec![("2026-10-27T09:00:00Z".into(), "feat: a thing".into())];
        assert_eq!(order_of(&[turn, moved, unfinished]), vec!["unfinished", "moved", "turn"]);
    }

    /// Each thing a turn can be left holding is enough on its own, and says
    /// what it is.
    #[test]
    fn whatever_has_not_gone_out_leaves_a_project_unfinished() {
        type Case = (&'static str, fn(&mut Standing));
        let cases: [Case; 11] = [
            ("1 changed file not committed", |s| s.held.changed = 1),
            ("2 untracked files", |s| s.held.untracked = 2),
            ("a merge left halfway", |s| s.held.operation = Some("merge".into())),
            ("3 commits not pushed", |s| s.held.unpushed = 3),
            ("1 change since the last release", |s| {
                s.untagged = vec![("2026-10-27T09:00:00Z".into(), "fix: a thing".into())]
            }),
            ("2 changes since the last closed task", |s| {
                s.untagged = vec![
                    ("2026-10-27T09:00:00Z".into(), "fix: a thing".into()),
                    ("2026-10-27T09:10:00Z".into(), "fix: a thing".into()),
                ];
                s.since_task = true;
            }),
            ("every task of v0.2.0 is closed and it has no tag", |s| {
                s.stage.as_mut().unwrap().assembled = true;
            }),
            ("v0.1.0: released, publish failed", |s| {
                s.undelivered = Some("v0.1.0: released, publish failed".into())
            }),
            ("a sitting open since 2026-11-05", |s| s.sitting = Some("2026-11-05T10:00:00Z".into())),
            // Who is at it, when the record can tell.
            ("a sitting at work since 2026-11-05", |s| {
                s.sitting = Some("2026-11-05T10:00:00Z".into());
                s.sitting_live = Some(true);
            }),
            ("a sitting left open since 2026-11-05 by an assistant that has gone", |s| {
                s.sitting = Some("2026-11-05T10:00:00Z".into());
                s.sitting_live = Some(false);
            }),
        ];
        for (said, set) in cases {
            let mut s = on_stage("alpha", 2, 0);
            set(&mut s);
            let queue = choose(&[s]);
            assert_eq!(queue.order[0].reason, Reason::Unfinished, "{said}");
            assert_eq!(why(&queue.order[0]), format!("not finished: {said}"));
        }
        // With nothing held, nothing is said - a version in the middle of its
        // tasks is not held.
        let mut midway = on_stage("alpha", 2, 0);
        midway.since_task = true;
        let queue = choose(&[midway]);
        assert_eq!(queue.order[0].reason, Reason::Turn);
        assert_eq!(queue.order[0].unfinished, None);
    }

    /// Work done with nothing planned still has to go out; work left in a
    /// project set aside on purpose holds nothing up.
    #[test]
    fn a_project_set_aside_is_not_unfinished_and_one_without_a_plan_is() {
        let mut bare = on_stage("bare", 2, 0);
        bare.stage = None;
        bare.held.changed = 1;
        let queue = choose(&[bare]);
        assert_eq!(queue.order[0].reason, Reason::Unfinished);
        assert_eq!(queue.order[0].version, "unplanned");

        let mut out = on_stage("out", 0, 0);
        out.held.changed = 1;
        let mut asleep = on_stage("asleep", 2, 0);
        asleep.stage.as_mut().unwrap().put_down = true;
        asleep.held.changed = 1;
        let queue = choose(&[out, asleep]);
        assert!(queue.order.is_empty(), "{:?}", queue.order);
        let aside: Vec<Aside> = queue.left_out.iter().map(|l| l.why).collect();
        assert_eq!(aside, vec![Aside::PutDown, Aside::Out]);
    }

    /// What a service stopped ends without telling anyone. The project comes
    /// back in its place, and the first thing said of it is to look again.
    #[test]
    fn a_project_a_service_stopped_comes_back_to_be_looked_at() {
        let mut stopped = on_stage("stopped", 2, 0);
        stopped.blockers = vec![blocker(7, 1, WaitsFor::Service)];
        assert_eq!(choose(std::slice::from_ref(&stopped)).left_out[0].why, Aside::Blocked);

        stopped.blockers = vec![blocker(7, 27, WaitsFor::Service)];
        let queue = choose(std::slice::from_ref(&stopped));
        assert_eq!(queue.order[0].blockers.len(), 1);
        let said = render(&queue);
        assert!(
            said.contains("look again at what stopped it 27 days ago: The signing key has expired [7]; its turn"),
            "{said}"
        );

        // One that waits for the owner holds it out all the same.
        stopped.blockers.push(blocker(9, 40, WaitsFor::Owner));
        let queue = choose(&[stopped]);
        assert_eq!(queue.left_out[0].blocker.as_ref().map(|b| b.id), Some(9));
    }

    /// A blocker is the way out for a project waiting on the outside world: it
    /// leaves the order with its reason, unfinished or moved or not.
    #[test]
    fn a_blocked_project_is_left_out_with_what_blocks_it() {
        let mut blocked = on_stage("blocked", 9, 99);
        blocked.held.unpushed = 2;
        blocked.moves = vec![note(2, "asked for", "2026-11-02")];
        blocked.blockers = vec![blocker(7, 5, WaitsFor::Owner)];
        let queue = choose(&[blocked, on_stage("next", 1, 0)]);
        assert_eq!(queue.order[0].project, "next");
        assert_eq!(queue.left_out[0].why, Aside::Blocked);
        let said = render(&queue);
        assert!(
            said.contains("blocked for 5 days, waits for the owner: The signing key has expired [7]"),
            "{said}"
        );
    }

    /// Weight 0 and everything put down are left out, each with its reason, and
    /// being moved up brings either back, because that is asking for it. A project
    /// with nothing planned is in the order: its turn is what plans it.
    #[test]
    fn out_and_put_down_are_left_out_unless_moved() {
        let out = on_stage("out", 0, 9);
        let mut bare = on_stage("bare", 2, 0);
        bare.stage = None;
        let mut asleep = on_stage("asleep", 2, 9);
        asleep.stage.as_mut().unwrap().put_down = true;
        let mut asked = on_stage("asked", 0, 9);
        asked.stage = None;
        asked.moves = vec![note(1, "the owner put it first", "2026-11-01")];
        let mut folder = on_stage("folder", 1, 0);
        folder.kind = Kind::Folder;
        folder.stage = None;

        let queue = choose(&[out, bare, asleep, asked, folder]);
        let order: Vec<(&str, Reason)> = queue.order.iter().map(|c| (c.project.as_str(), c.reason)).collect();
        assert_eq!(order, vec![("asked", Reason::Moved), ("bare", Reason::Turn), ("folder", Reason::Turn)]);
        assert_eq!(queue.order[0].version, "unplanned");
        let aside: Vec<(&str, Aside)> = queue.left_out.iter().map(|l| (l.project.as_str(), l.why)).collect();
        assert_eq!(aside, vec![("asleep", Aside::PutDown), ("out", Aside::Out)]);
    }

    #[test]
    fn of_two_moved_or_unfinished_the_one_waiting_longer_comes_first() {
        let mut newer = on_stage("newer", 9, 9);
        newer.untagged = vec![("2026-10-27T09:00:00Z".into(), "feat: b".into())];
        let mut older = on_stage("older", 1, 0);
        older.untagged = vec![("2026-10-26T11:00:00Z".into(), "feat: a".into())];
        assert_eq!(order_of(&[newer, older]), vec!["older", "newer"]);

        let mut newer = on_stage("newer", 9, 9);
        newer.moves = vec![note(2, "b", "2026-11-02")];
        let mut older = on_stage("older", 1, 0);
        older.moves = vec![note(1, "a", "2026-11-01")];
        assert_eq!(order_of(&[newer, older]), vec!["older", "newer"]);
    }

    /// What a neighbour did moves a project only once it has waited its share:
    /// before that it stands in its turn, behind the ones that have waited
    /// longer, and says how far it has got. The owner's word and a stage
    /// waiting on it do not wait for a share.
    #[test]
    fn a_neighbours_need_moves_a_project_once_it_has_waited_its_share() {
        // The whole order weighs 5, so at weight 2 the share is 2 turns.
        let broke = note(4, "lib broke what it uses: feat!: a part", "2026-11-03");
        let mut pulled = on_stage("pulled", 2, 1);
        pulled.pulled = vec![broke.clone()];
        let line = |pulled: Standing| vec![pulled, on_stage("heavy", 2, 9), on_stage("light", 1, 30)];

        let queue = choose(&line(pulled.clone()));
        let order: Vec<(&str, Reason)> = queue.order.iter().map(|c| (c.project.as_str(), c.reason)).collect();
        assert_eq!(order, vec![("light", Reason::Turn), ("heavy", Reason::Turn), ("pulled", Reason::Turn)]);
        assert_eq!(queue.order[2].moved, vec![broke.clone()], "what will move it is named all the same");
        let said = render(&queue);
        assert!(
            said.contains("pulled  v0.2.0  waited 1 of 2 turns before moving up: lib broke what it uses: feat!: a part [4]"),
            "{said}"
        );
        // What is left out of the order is not part of what the share is of.
        let mut blocked = on_stage("blocked", 6, 0);
        blocked.blockers = vec![blocker(7, 5, WaitsFor::Owner)];
        let mut with_blocked = line(pulled.clone());
        with_blocked.push(blocked);
        assert_eq!(choose(&with_blocked).order[2].share, 2);

        // One more turn, and it has: ahead of everyone in their turn.
        pulled.waited = 2;
        let queue = choose(&line(pulled.clone()));
        assert_eq!(queue.order[0].project, "pulled");
        assert_eq!(queue.order[0].reason, Reason::Moved);
        // With the id that reads it whole, whichever project the event is in.
        assert_eq!(why(&queue.order[0]), "moved up: lib broke what it uses: feat!: a part [4]");

        // The owner's word, and a stage that cannot go on, move it at once.
        let asks: [fn(&mut Standing); 2] = [
            |s| s.moves = vec![note(5, "the owner asked", "2026-11-04")],
            |s| s.awaited = vec![note(6, "app waits on it: a part", "")],
        ];
        for asked in asks {
            let mut now = on_stage("pulled", 2, 0);
            asked(&mut now);
            let queue = choose(&line(now));
            assert_eq!(
                (queue.order[0].project.as_str(), queue.order[0].reason),
                ("pulled", Reason::Moved),
                "{:?}",
                queue.order[0]
            );
        }

        // Unfinished, it says what is still there to take up.
        pulled.waited = 0;
        pulled.held.changed = 1;
        let queue = choose(&line(pulled));
        assert_eq!(
            why(&queue.order[0]),
            "not finished: 1 changed file not committed; to take up: lib broke what it uses: feat!: a part [4]"
        );
    }

    /// The loop that took the line over: two projects that use each other, each
    /// release of one breaking the other. Played out over many turns, everyone
    /// still gets the weight's share, and no gap opens wider than a round.
    #[test]
    fn two_projects_that_break_each_other_cannot_take_the_line_over() {
        let weights = [("a", 2), ("b", 2), ("c", 3), ("d", 2), ("e", 1), ("f", 1), ("g", 1)];
        let total: usize = weights.iter().map(|(_, w)| *w as usize).sum();
        let mut waited: BTreeMap<&str, usize> = weights.iter().enumerate().map(|(i, (name, _))| (*name, i)).collect();
        // What the other one broke since its own last release.
        let mut broken: BTreeMap<&str, Option<usize>> = weights.iter().map(|(name, _)| (*name, None)).collect();
        let mut turns: Vec<String> = Vec::new();
        let rounds = 40;
        for turn in 0..total * rounds {
            let standings: Vec<Standing> = weights
                .iter()
                .map(|(name, w)| {
                    let mut s = on_stage(name, *w, waited[name]);
                    if let Some(at) = broken[name] {
                        s.pulled = vec![note(at as i64, "the other broke what it uses", &format!("{at:05}"))];
                    }
                    s
                })
                .collect();
            let first = choose(&standings).order[0].project.clone();
            for count in waited.values_mut() {
                *count += 1;
            }
            *waited.get_mut(first.as_str()).unwrap() = 0;
            *broken.get_mut(first.as_str()).unwrap() = None;
            let other = match first.as_str() {
                "a" => Some("b"),
                "b" => Some("a"),
                _ => None,
            };
            if let Some(other) = other {
                broken.get_mut(other).unwrap().get_or_insert(turn);
            }
            turns.push(first);
        }
        let settled = &turns[total * 4..];
        for (name, weight) in weights {
            let got = settled.iter().filter(|t| t.as_str() == name).count();
            let wanted = (rounds - 4) * weight as usize;
            assert!(got.abs_diff(wanted) <= 1, "{name} at weight {weight}: {got} turns, wanted {wanted}");
            let at: Vec<usize> = settled.iter().enumerate().filter(|(_, t)| t.as_str() == name).map(|(i, _)| i).collect();
            let widest = at.windows(2).map(|w| w[1] - w[0]).max().unwrap();
            assert!(widest <= total / weight as usize + 2, "{name}: a gap of {widest} in a round of {total}");
        }
    }

    /// A question to the owner does not stop a stage, so it does not take a
    /// project out - it is counted on its line.
    #[test]
    fn questions_and_orders_are_counted_not_obeyed() {
        let mut s = on_stage("alpha", 2, 0);
        s.waiting = 3;
        s.asked = 2;
        let queue = choose(&[s]);
        assert_eq!(queue.order[0].reason, Reason::Turn);
        let said = render(&queue);
        assert!(said.contains("3 questions wait on the owner"), "{said}");
        assert!(said.contains("2 orders from neighbours"), "{said}");
    }

    #[test]
    fn the_screen_says_why_and_lists_every_project() {
        let standings: Vec<Standing> = (0..9).map(|n| on_stage(&format!("p{n}"), 1, 20 - n)).collect();
        let said = render(&choose(&standings));
        assert!(
            said.starts_with("Next: p0  v0.2.0 · Second\n  its turn: 20 turns since its last, at weight 1\n"),
            "{said}"
        );
        let named: HashSet<&str> = said.split_whitespace().collect();
        for n in 0..9 {
            assert!(named.contains(format!("p{n}").as_str()), "{said}");
        }
        assert!(said.contains("waited 12 turns at weight 1"), "{said}");
    }

    /// The forecast is the same rule, so it comes out in the weights' shares, each
    /// project moving on through its own plan.
    #[test]
    fn the_forecast_plays_the_rule_forward() {
        let queue = choose(&[on_stage("heavy", 3, 0), on_stage("light", 1, 0)]);
        let plan = |versions: &[&str]| Ahead {
            stages: versions.iter().map(|v| (v.to_string(), None, 0)).collect(),
            floor: 0,
        };
        let plans = HashMap::from([
            ("heavy".to_string(), plan(&["v1", "v2", "v3", "v4", "v5", "v6"])),
            ("light".to_string(), plan(&["v7", "v8"])),
        ]);
        let turns = ahead(&queue, &plans, None, 8);
        let said: Vec<(&str, &str)> = turns.iter().map(|t| (t.project.as_str(), t.version.as_str())).collect();
        assert_eq!(
            said,
            vec![
                ("heavy", "v1"),
                ("heavy", "v2"),
                ("heavy", "v3"),
                ("light", "v7"),
                ("heavy", "v4"),
                ("heavy", "v5"),
                ("heavy", "v6"),
                ("light", "v8"),
            ]
        );
        assert_eq!(turns[0].turn, 1);
        assert_eq!(turns[7].turn, 8);
        assert!(turns.iter().all(|t| t.ships), "a stage with no tasks written is one turn: {turns:?}");
    }

    /// A stage takes as many turns as it has tasks to close, and only the last
    /// of them ships. The plan is grown once on the way there, and a neighbour's
    /// break stays to be taken up until the release.
    #[test]
    fn the_forecast_gives_a_stage_a_turn_for_each_of_its_tasks() {
        let mut pulled = on_stage("alpha", 1, 0);
        pulled.pulled = vec![note(4, "lib broke what it uses", "2026-11-03")];
        let queue = choose(&[pulled, on_stage("beta", 1, 1)]);
        let plans = HashMap::from([
            (
                "alpha".to_string(),
                Ahead {
                    stages: vec![("v0.2.0".into(), None, 2), ("v0.3.0".into(), None, 1)],
                    floor: 2,
                },
            ),
            (
                "beta".to_string(),
                Ahead {
                    stages: vec![("v0.2.0".into(), None, 9)],
                    floor: 0,
                },
            ),
        ]);
        let turns = ahead(&queue, &plans, None, 6);
        let alpha: Vec<(&str, Option<&str>, bool)> = turns
            .iter()
            .filter(|t| t.project == "alpha")
            .map(|t| (t.version.as_str(), t.note, t.ships))
            .collect();
        assert_eq!(
            alpha,
            vec![
                ("v0.2.0", Some("moved"), false),
                ("v0.2.0", Some("moved"), true),
                ("v0.3.0", Some("grow"), true)
            ],
            "{turns:?}"
        );
        assert!(turns.iter().filter(|t| t.project == "beta").all(|t| !t.ships), "{turns:?}");
        assert!(render_ahead(&turns).contains("(moved, ships)"), "{}", render_ahead(&turns));
    }

    /// The forecast plays the share too: what a neighbour did moves its project
    /// ahead of the ones that waited longer, but not before it has waited its
    /// share, and only once.
    #[test]
    fn the_forecast_moves_what_a_neighbour_needs_once_the_share_is_waited() {
        let mut pulled = on_stage("pulled", 2, 1);
        pulled.pulled = vec![note(4, "lib broke what it uses", "2026-11-03")];
        let queue = choose(&[pulled, on_stage("heavy", 2, 30), on_stage("light", 1, 30)]);
        let plan = Ahead {
            stages: ["v1", "v2", "v3", "v4"].iter().map(|v| (v.to_string(), None, 0)).collect(),
            floor: 0,
        };
        let plans: HashMap<String, Ahead> = ["pulled", "heavy", "light"].iter().map(|p| (p.to_string(), plan.clone())).collect();
        let turns = ahead(&queue, &plans, None, 6);
        let said: Vec<(&str, Option<&str>)> = turns.iter().map(|t| (t.project.as_str(), t.note)).collect();
        assert_eq!(said[..3], [("heavy", None), ("pulled", Some("moved")), ("light", None)], "{said:?}");
        assert!(said[3..].iter().all(|t| t.1.is_none()), "its release settled it: {said:?}");
    }

    /// What presses goes first, once; a refactoring takes a turn and no stage; a
    /// plan that runs short and then out says so.
    #[test]
    fn the_forecast_says_what_each_turn_is() {
        let mut left = on_stage("left", 1, 0);
        left.held.changed = 1;
        let mut moved = on_stage("moved", 1, 0);
        moved.moves = vec![note(1, "asked for", "2026-11-01")];
        let plain = on_stage("plain", 1, 9);
        let queue = choose(&[plain, moved, left]);
        let plan = |versions: &[&str], floor: i64| Ahead {
            stages: versions.iter().map(|v| (v.to_string(), None, 0)).collect(),
            floor,
        };
        let plans = HashMap::from([
            ("left".to_string(), plan(&["l1", "l2", "l3"], 0)),
            ("moved".to_string(), plan(&["m1", "m2", "m3"], 0)),
            ("plain".to_string(), plan(&["p1"], 1)),
        ]);
        let turns = ahead(&queue, &plans, Some("plain"), 6);
        let said: Vec<(&str, &str, Option<&str>)> = turns.iter().map(|t| (t.project.as_str(), t.version.as_str(), t.note)).collect();
        assert_eq!(said[0], ("left", "l1", Some("unfinished")));
        assert_eq!(said[1], ("moved", "m1", Some("moved")));
        assert_eq!(said[2], ("plain", "refactoring", Some("refactor")));
        let plain: Vec<_> = said.iter().filter(|t| t.0 == "plain").collect();
        assert_eq!(*plain[1], ("plain", "p1", Some("grow")), "{said:?}");
        assert!(said[3..].iter().all(|t| t.2 != Some("unfinished") && t.2 != Some("moved")), "{said:?}");
        assert!(render_ahead(&turns).contains("(refactor)"));
    }

    /// A version left behind in the plan is not what comes next: the stage the
    /// project is on is where the forecast starts.
    #[test]
    fn the_forecast_starts_from_the_stage_it_is_on() {
        let queue = choose(&[on_stage("alpha", 1, 0)]);
        let plan = Ahead {
            stages: ["v0.1.5", "v0.2.0", "v0.3.0"].iter().map(|v| (v.to_string(), None, 0)).collect(),
            floor: 0,
        };
        let plans = HashMap::from([("alpha".to_string(), plan)]);
        let turns = ahead(&queue, &plans, None, 2);
        assert_eq!(turns[0].version, "v0.2.0");
        assert_eq!(turns[1].version, "v0.3.0");
    }

    #[test]
    fn a_plan_that_has_run_out_is_said_and_nothing_loops_on_nothing() {
        let queue = choose(&[on_stage("only", 1, 0)]);
        let plans = HashMap::from([("only".to_string(), Ahead::default())]);
        let turns = ahead(&queue, &plans, None, 2);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[1].version, "unplanned");
        assert_eq!(turns[1].note, Some("grow"));

        let mut out = on_stage("out", 0, 0);
        out.moves = vec![note(1, "asked for", "2026-11-01")];
        let queue = choose(&[out]);
        assert_eq!(ahead(&queue, &HashMap::new(), None, 5).len(), 1, "weight 0 has only what pressed");
        assert!(ahead(&choose(&[]), &HashMap::new(), None, 5).is_empty());
    }

    #[test]
    fn an_empty_queue_says_so() {
        assert!(render(&choose(&[])).starts_with("Nothing in the queue: no project"));
        assert!(render(&choose(&[on_stage("out", 0, 0)])).starts_with("Nothing in the queue: every project is left out"));
    }
}
