//! What git says, against what the record claims.
//!
//! Until now "what is done" depended on somebody writing it down. A stage
//! could be marked closed in a plan whose tag was never pushed, and a tag
//! could exist for a version the plan still listed as open - and nothing
//! noticed, because the plan was the only place anyone looked.
//!
//! So git is read directly: a tag matching `v*` means that version shipped,
//! on the date of the commit it points at, and commits since the newest tag
//! are the project's activity. Where the plan and git disagree, the record
//! follows git for the fact it can prove - a tag - and reports the rest
//! rather than correcting it silently (ADR 0005).
//!
//! Reading happens in-process through furca-core, the line's git library
//! (see `git`); `git` is never spawned. A shelled command would cost a
//! process per project, depend on git being installed and on its output
//! format, and inherit whatever the caller's environment did to it.

use std::path::Path;

use anyhow::{Context, Result, bail};
use furca_core::{Commit, Repository, Tips};
use serde::Serialize;

use crate::git::{day, moment};

use crate::db::{Change, Db, Project, is_early, version_order};
use crate::delivery::Delivery;
use crate::github::Unread;
use crate::tags::{Own, told_once};

/// What one project's repository says, and what changed in the record.
#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub project: String,
    /// Versions the record now knows shipped, because a tag proves it.
    pub shipped: Vec<Shipped>,
    /// Early builds of a version still being built, as `v2.0.0-alpha.1`: they
    /// went out, and the version is not closed by them.
    pub early: Vec<Shipped>,
    /// Versions an early build had closed, put back in the plan.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reopened: Vec<String>,
    /// Tags that name no release of this project: a package beside it, a day,
    /// a pointer that moves.
    pub other_tags: u32,
    /// Tags whose version the plan never mentioned.
    pub unplanned: Vec<String>,
    /// Versions the plan closed without a tag to show for it.
    pub untagged: Vec<String>,
    pub commits_since_tag: u32,
    pub last_commit_at: Option<String>,
    /// Changes read from commit messages that the record did not have.
    pub changes_recorded: u32,
    /// Changes it had under a hash that is no longer in the history, found
    /// again under the one their commit has now.
    pub changes_found_again: u32,
    /// Said rather than failed: a project can be recorded before its
    /// repository exists, and a hub can be imported from a directory that
    /// was never a checkout.
    pub warnings: Vec<String>,
    /// The address its repository has now, when the record had another or none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// What GitHub says about the newest shipped version, when it was asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery: Option<DeliveryNote>,
    /// How the checks of its branches stand, the main one first; none when
    /// GitHub was not asked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<crate::checks::Read>,
    /// Cards whose names this repository's branches or commits carry.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<crate::db::CardRead>,
}

/// How far the newest shipped version got past its tag, as GitHub told it.
#[derive(Debug, Serialize)]
pub struct DeliveryNote {
    pub version: String,
    pub state: Delivery,
    /// Whether this run is what learnt it.
    pub newly: bool,
}

#[derive(Debug, Serialize)]
pub struct Shipped {
    pub version: String,
    /// What it is called in the repository.
    pub tag: String,
    pub date: String,
    /// Whether this run is what closed it.
    pub newly: bool,
}

impl Report {
    pub fn changed(&self) -> bool {
        self.shipped.iter().chain(&self.early).any(|s| s.newly)
            || !self.reopened.is_empty()
            || !self.unplanned.is_empty()
            || self.changes_recorded > 0
            || self.changes_found_again > 0
            || self.delivery.as_ref().is_some_and(|d| d.newly)
            || self.checks.iter().any(crate::checks::Read::mended)
            || self.remote.is_some()
            || self.cards.iter().any(|c| c.linked_now || c.new_commits > 0)
    }

    /// Whether the checks of a branch call for work.
    pub fn checks_call_for_work(&self) -> bool {
        self.checks.iter().any(|read| read.checks.call_for_work())
    }

    /// Whether GitHub said something the owner has to hear: a version the
    /// calendar counts as shipped that nobody can install.
    pub fn short_delivery(&self) -> Option<&DeliveryNote> {
        self.delivery.as_ref().filter(|d| d.state.is_short())
    }
}

/// Asks GitHub how far the newest shipped version got, and records it.
///
/// Only the newest: the question is whether the release that counts now
/// reached anyone, and asking about every tag of every project would spend
/// a sync on history nobody is going to act on. A version the engine
/// reported, or one already seen published, is not asked about again -
/// the first because the engine outranks a look, the second because
/// nothing un-publishes a crate.
///
/// `Ok(None)` when there was nothing to ask: no GitHub remote, nothing
/// shipped, or a repository that makes no releases at all.
///
/// GitHub is asked about the tag by the tag's own name. A plan writes `v1.13`
/// where the tag says `v1.13.0`, the record matches the two by value, and
/// GitHub does not - asked about the plan's spelling, it answered "no release"
/// for a version released the day before. Found on the first run over the real
/// line.
pub fn read_delivery(db: &Db, project: &Project) -> Result<Result<Option<DeliveryNote>, Unread>> {
    let Some(repo) = project.remote.as_deref().and_then(crate::github::repo_of) else {
        return Ok(Ok(None));
    };
    let Some(latest) = db.latest_delivery(project.id)? else {
        return Ok(Ok(None));
    };
    if latest.by.as_deref() == Some("engine") || latest.delivery == Some(Delivery::Published) {
        return Ok(Ok(None));
    }
    let state = match crate::delivery::read(&repo, &latest.tag) {
        Ok(Some(state)) => state,
        Ok(None) => return Ok(Ok(None)),
        Err(unread) => return Ok(Err(unread)),
    };
    let change = db.set_delivery(latest.id, state, &[], "github")?;
    Ok(Ok(Some(DeliveryNote {
        version: latest.version,
        state,
        newly: change != Change::Unchanged,
    })))
}

/// A tag that names a version, and the day its commit was made.
struct Tag {
    version: String,
    /// What it is called itself.
    name: String,
    date: String,
    /// The commit's whole timestamp. The day is what a changelog speaks in,
    /// but this line ships several versions on one day, so the moment is
    /// what tells their work apart.
    moment: String,
}

pub fn sync(db: &Db, project: &Project) -> Result<Report> {
    write(db, project, read(project))
}

/// Several projects at once: their repositories are read side by side, and
/// what they say is written down one after another, in the order given.
pub fn sync_all(db: &Db, projects: &[&Project]) -> Result<Vec<Report>> {
    let read = crate::git::side_by_side(projects, |project| read(project));
    projects.iter().zip(read).map(|(project, said)| write(db, project, said)).collect()
}

/// Brings the record up to git for several projects, reading only the
/// repositories that have something new to say: the history of a project
/// nobody touched is most of what a screen would keep a person waiting for.
/// The reports are of the projects read.
pub fn catch_up(db: &Db, projects: &[&Project]) -> Result<Vec<Report>> {
    let states = crate::git::side_by_side(projects, |project| crate::repo::state(Path::new(&project.path)));
    let mut behind = Vec::new();
    for (project, state) in projects.iter().zip(states) {
        let said = state.map(|state| as_read(db, project, state)).transpose()?;
        if said.is_none() || said != db.git_read(project.id)? {
            behind.push(*project);
        }
    }
    sync_all(db, &behind)
}

/// A state of a repository together with the record it is written into, and the
/// rigger that reads it: another one may read more of the same history.
fn as_read(db: &Db, project: &Project, state: u64) -> Result<String> {
    Ok(format!("{} {state:016x} {:016x}", env!("CARGO_PKG_VERSION"), db.read_against(project.id)?))
}

/// What a repository says, or why it says nothing.
type Said = std::result::Result<Read, String>;

struct Read {
    repo: Repository,
    /// Taken before anything else is read, so that what changes meanwhile is
    /// read next time.
    state: Option<u64>,
    /// Where it is kept; `None` when the checkout does not say.
    remote: Option<String>,
    early: Vec<Tag>,
    tags: Vec<Tag>,
    other_tags: u32,
    history: Result<History>,
}

/// Reads a repository, and nothing else: what it takes most of the time for.
fn read(project: &Project) -> Said {
    let state = crate::repo::state(Path::new(&project.path));
    let repo = crate::git::open(&project.path).map_err(|why| format!("{} is not a git repository rigger can read ({why})", project.path))?;
    // A reference that does not read fails the listing of all of them; the
    // sync says so rather than failing, as it does for a missing repository.
    let (tags, other_tags) = read_tags(&repo, &Own::of(project)).map_err(|err| format!("the tags of {} do not read ({err:#})", project.path))?;
    // An early build has the numbers of the version it leads to. Everything
    // below matches by numbers, so it is told apart here, once: it closes
    // nothing, and the commits since a release are not counted from it.
    let (early, tags): (Vec<Tag>, Vec<Tag>) = tags.into_iter().partition(|tag| is_early(&tag.version));
    let tags = told_once(tags, |tag| &tag.version, |tag| &tag.moment);
    let newest = tags.iter().max_by_key(|tag| version_order(&tag.version));
    let history = read_history(&repo, newest.map(|tag| tag.name.as_str()));
    let remote = crate::repo::detect_remote(Path::new(&project.path));
    Ok(Read {
        repo,
        state,
        remote,
        early,
        tags,
        other_tags,
        history,
    })
}

fn write(db: &Db, project: &Project, said: Said) -> Result<Report> {
    let mut report = Report {
        project: project.name.clone(),
        ..Report::default()
    };

    let Read {
        repo,
        state,
        remote,
        early,
        tags,
        other_tags,
        history,
    } = match said {
        Ok(read) => read,
        Err(why) => {
            report.warnings.push(why);
            return Ok(report);
        }
    };

    // The address a repository was given, or moved to, after its project was
    // recorded. A checkout that has none takes nothing away.
    if let Some(remote) = remote.filter(|remote| project.remote.as_ref() != Some(remote)) {
        db.set_remote(project.id, &remote)?;
        report.remote = Some(remote);
    }

    report.other_tags = other_tags;

    // Taken before anything is written: once a tag has been recorded, its
    // version is in the record, and "did the plan know about this?" can no
    // longer be asked. Nor, once this read is recorded, "is it the first?".
    let known_before = db.version_names(project.id)?;
    let sitting = db.commit_sitting(project.id)?;

    db.at_once(|| {
        for tag in early {
            let change = db.mark_early(project.id, &tag.version, &tag.date, &tag.moment, "tag")?;
            report.early.push(Shipped {
                version: tag.version,
                tag: tag.name,
                date: tag.date,
                newly: change != Change::Unchanged,
            });
        }
        for tag in &tags {
            // A tag is proof the version shipped; the plan does not get a vote.
            // With no such version in the plan, the tag is a fact all the same
            // and is recorded. Whether that is worth reporting depends on where
            // it falls - see `unplanned` below.
            let change = db.mark_shipped(project.id, &tag.version, &tag.name, &tag.date, &tag.moment)?;
            report.shipped.push(Shipped {
                version: tag.version.clone(),
                tag: tag.name.clone(),
                date: tag.date.clone(),
                newly: change != Change::Unchanged,
            });
        }
        let tagged: Vec<&str> = tags.iter().map(|tag| tag.version.as_str()).collect();
        report.reopened = db.reopen_closed_by_early(project.id, &tagged)?;
        Ok(())
    })?;

    // A release the plan never mentioned is only news if the plan was
    // supposed to know about it. Every hub starts somewhere - one plan
    // begins at v1.4 and its repository carries twenty-one releases from
    // 2024 - and calling all of those unplanned buries the one that matters
    // under the history of the project. So the floor is the oldest version
    // the plan does know, and only tags above it are reported.
    let floor = known_before.iter().map(|n| version_order(n)).min();
    for tag in &tags {
        if !known_before.iter().any(|k| version_order(k) == version_order(&tag.version)) && floor.is_none_or(|floor| version_order(&tag.version) > floor) {
            report.unplanned.push(tag.version.clone());
        }
    }

    // The other direction: closed in the plan, with no tag to show for it.
    // Left exactly as the owner wrote it - the record cannot prove a
    // negative, a tag may simply not have been fetched - but said out loud.
    let tagged: Vec<&str> = tags.iter().map(|t| t.version.as_str()).collect();
    for claimed in db.shipped_versions(project.id)? {
        if !tagged.iter().any(|t| version_order(t) == version_order(&claimed)) {
            report.untagged.push(claimed);
        }
    }

    // One damaged repository is that project's to say, and not the end of the
    // run for all the others.
    let history = match history {
        Ok(history) => history,
        Err(err) => {
            report.warnings.push(format!("the history of {} does not read ({err:#})", project.path));
            return Ok(report);
        }
    };
    report.commits_since_tag = history.commits_since_tag;
    report.last_commit_at = history.last_commit_at.clone();
    db.record_activity(project.id, history.commits_since_tag, history.last_commit_at.as_deref())?;

    // Changes are recorded oldest first, so that the record reads forwards
    // even though history is walked backwards.
    let before = db.newest_event()?;
    // Where the work is told by task cards, a commit without a type speaks of
    // a card, and there it is read.
    let line = !crate::profile::at_a_desk()?;
    let mut added = 0;
    db.at_once(|| {
        for change in history.changes.iter().rev().filter(|change| change.typed || line) {
            // The timestamp is the commit's own: an event about a change that
            // landed in August must not date from the sync that read it, and a
            // change made after a tag must not sort before it. The sitting is
            // the one open now, for a commit young enough to be its work.
            let session = sitting.as_ref().filter(|(_, from)| change.moment.as_str() >= from.as_str()).map(|(id, _)| *id);
            if db.record_commit_event(project.id, &change.hash, &change.body, &change.moment, &change.authored, session)? == Change::Added {
                added += 1;
            }
        }
        Ok(())
    })?;
    let found = crate::rewritten::find_again(db, project, &repo)?;
    // One read a moment ago that proved to be an old one is no news.
    let old = found.iter().flat_map(|one| &one.given_up).filter(|id| **id > before).count();
    report.changes_found_again = u32::try_from(found.len()).unwrap_or(u32::MAX);
    report.changes_recorded = u32::try_from(added - old).unwrap_or(u32::MAX);

    // A record with no cards - a line of products - pays nothing for this.
    let cards = db.cards(None)?;
    if !cards.is_empty() {
        let seen = crate::activity::read(&repo, &cards)?;
        report.cards = db.record_card_activity(project.id, &seen)?;
    }

    let said = state.filter(|_| history.whole).map(|state| as_read(db, project, state)).transpose()?;
    db.set_git_read(project.id, said.as_deref())?;
    Ok(report)
}

/// Looks for the desk's cards in every repository, and reads nothing else: what
/// a card just made is worked in is known before the next `sync`.
///
/// A repository that does not open keeps what was known of it.
pub fn cards(db: &Db) -> Result<()> {
    let cards = db.cards(None)?;
    for project in db.projects()?.into_iter().filter(|project| project.kind.reads_git()) {
        let Ok(repo) = crate::git::open(&project.path) else { continue };
        if let Ok(seen) = crate::activity::read(&repo, &cards) {
            db.record_card_activity(project.id, &seen)?;
        }
    }
    Ok(())
}

/// Tags that name a version, each with the day of the commit it points at.
///
/// The commit's date rather than the tag's own: a lightweight tag - which is
/// what `git tag v0.5.0` makes, and what this line uses - has no date of its
/// own at all, so the commit is the only date both kinds share. An annotated
/// tag is peeled through to its commit; a tag on a tree or a blob is not a
/// release of anything and is left out.
fn read_tags(repo: &Repository, own: &Own) -> Result<(Vec<Tag>, u32)> {
    let refs = repo.refs().context("cannot read the repository's references")?;
    let mut tags = Vec::new();
    let mut others = 0;
    for tag in refs.tags {
        let Some(version) = own.version(&tag.name) else {
            others += 1;
            continue;
        };
        let Some(commit) = crate::git::commit(repo, &tag.target)? else { continue };
        tags.push(Tag {
            version,
            name: tag.name,
            date: day(&commit.committer),
            moment: moment(commit.committer.seconds),
        });
    }
    Ok((tags, others))
}

/// What history says: what has landed since the newest release, and the
/// changes worth recording.
///
/// Two walks with two ends. The counting stops at the newest tag - the
/// answer is "work since the release", not the length of history - but the
/// reading goes further back, so that a project synced for the first time
/// arrives with its recent changes rather than with only what happened since
/// Friday.
struct History {
    /// Whether the walk went as far as it meant to. A commit missing on the
    /// way ends it, and what is known up to there is still worth having.
    whole: bool,
    commits_since_tag: u32,
    last_commit_at: Option<String>,
    changes: Vec<CommitChange>,
}

/// A commit that changed the product, ready to be recorded.
struct CommitChange {
    hash: String,
    /// Whether the message named its type.
    typed: bool,
    body: String,
    /// The commit's whole timestamp. The day alone would place every change
    /// of a day at midnight, before any tag made that day - and `why` bounds
    /// a version's work by the moments its tags were made.
    moment: String,
    /// When it was authored: what a rewritten history leaves alone.
    authored: String,
}

/// How far back changes are read. Deep enough that a first sync brings a
/// project's recent history, shallow enough that syncing the whole line
/// stays a thing you run at the start of a session. Older changes are not
/// lost - they are in git, which is where a question about 2024 belongs.
pub const READ_DEPTH: usize = 300;

fn read_history(repo: &Repository, newest_tag: Option<&str>) -> Result<History> {
    let head = repo.log(Tips::Head, 1).context("cannot read HEAD")?;
    let Some(head) = head.commits.first() else {
        // A damaged repository is not an empty one, which has no commits and
        // nothing to say about them.
        if let Some(gone) = repo.head()?.commit {
            bail!("HEAD is at {gone}, and that commit is not there");
        }
        return Ok(History {
            whole: true,
            commits_since_tag: 0,
            last_commit_at: None,
            changes: Vec::new(),
        });
    };
    let last_commit_at = Some(day(&head.committer));

    // What the newest tag cannot reach - `git log <tag>..HEAD` - so that a
    // branch begun before the release and merged after it counts as new
    // work. The full name: a branch called `v0.5.0` must not stand in for
    // the tag of that name.
    let since = newest_tag.map(|name| format!("refs/tags/{name}"));
    let walk = repo.history(since.as_deref()).context("cannot walk the history since the release")?;
    let since_tag = walk.take_while(Result::is_ok).count();
    let commits_since_tag = u32::try_from(since_tag).unwrap_or(u32::MAX);

    let mut whole = true;
    let mut manner = crate::commit::Manner::default();
    let mut said = Vec::new();
    let walk = repo.history(None).context("cannot walk the history")?;
    for step in walk.take(READ_DEPTH) {
        let Ok(commit) = step else {
            whole = false;
            break;
        };
        let Ok(message) = repo.message(&commit.id) else { continue };
        // Worded by git or by a robot, and no work of anyone here.
        let by_hand = commit.parents.len() < 2 && !commit.author.name.ends_with("[bot]");
        if by_hand {
            manner.hear(&message);
        }
        said.push((commit, message, by_hand));
    }
    let plain = manner.is_plain();
    let changes = said
        .iter()
        .filter_map(|(commit, message, by_hand)| read_change(commit, message, plain && *by_hand))
        .collect();
    Ok(History {
        whole,
        commits_since_tag,
        last_commit_at,
        changes,
    })
}

/// A commit, if its message says it changed the product. In a repository that
/// keeps no convention a message with no type says so as well.
fn read_change(commit: &Commit, message: &str, plain: bool) -> Option<CommitChange> {
    let parsed = crate::commit::parse(message).filter(|parsed| !plain || parsed.is_typed());
    let (typed, body) = match parsed {
        Some(parsed) => (true, parsed.is_a_change().then(|| parsed.body())),
        None => (false, plain.then(|| crate::commit::plain(message).map(str::to_string)).flatten()),
    };
    Some(CommitChange {
        hash: commit.id.clone(),
        typed,
        body: body?,
        moment: moment(commit.committer.seconds),
        authored: moment(commit.author.seconds),
    })
}
