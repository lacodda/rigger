//! The one door rigger reads git through: furca-core, the line's git library.
//!
//! rigger reads git and never writes it, and never spawns `git` to do it.
//! Every read goes through furca-core, so that what the line has learnt about
//! gitoxide - its feature flags, peeling an annotated tag, packed refs, the
//! edge of a shallow clone - lives in one crate rather than in each product
//! that happens to look at a repository.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Result;
use furca_core::{Commit, Repository};
use serde::Serialize;

/// Opens the repository whose root is `path`, and only that one.
///
/// furca-core finds a repository the way git does, walking up through the
/// parent directories. A project recorded at a directory that is not a
/// checkout of its own must not borrow the tags of whatever repository
/// happens to contain it: a release read from the wrong history is worse
/// than no release read at all.
///
/// The error is a sentence for the owner, not a failure: a project can be
/// recorded before its repository exists.
pub fn open(path: &str) -> Result<Repository, String> {
    let repo = Repository::open(path).map_err(|e| e.to_string())?;
    let root = repo.workdir().unwrap_or_else(|| repo.git_dir());
    if !same_dir(root, Path::new(path)) {
        return Err(format!("it lies inside the repository at {}", root.display()));
    }
    Ok(repo)
}

/// Whether two paths name one directory. Compared as canonical paths, and so
/// component by component: `C:\a\b` and `C:/a/b/` are one directory, and the
/// same letters in another case are too on a file system that ignores case.
fn same_dir(a: &Path, b: &Path) -> bool {
    match (dunce::canonicalize(a), dunce::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// How many repositories are read at a time. Each read of a working tree is
/// spread over the machine already: past this many they only take turns.
const AT_A_TIME: usize = 6;

/// Asks one question of several repositories side by side, and gives the
/// answers in the order of what was asked. Reading a repository is mostly
/// waiting on the disk, and a person is waiting on the screen that needs it.
pub fn side_by_side<T: Sync, R: Send>(of: &[T], read: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let taken = |_| {
        let mut said = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(one) = of.get(at) else { return said };
            said.push((at, read(one)));
        }
    };
    let mut said: Vec<(usize, R)> = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..of.len().min(AT_A_TIME)).map(|n| scope.spawn(move || taken(n))).collect();
        readers
            .into_iter()
            .flat_map(|reader| reader.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    said.sort_by_key(|(at, _)| *at);
    said.into_iter().map(|(_, one)| one).collect()
}

/// What a repository holds that has gone nowhere yet.
///
/// A stash is left out, where furca-core's `settled` counts it: nobody means
/// to finish a stash by the next tag, and one forgotten in a corner would
/// hold the whole line up for good.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Held {
    pub changed: usize,
    pub untracked: usize,
    pub unpushed: usize,
    pub operation: Option<String>,
}

/// Reads what a repository holds. A repository with no remote has nowhere to
/// push to, so nothing in it counts as unpushed.
pub fn held(repo: &Repository) -> Result<Held, String> {
    let standing = repo.standing().map_err(|e| e.to_string())?;
    let remotes = repo.remotes().map_err(|e| e.to_string())?;
    Ok(Held {
        changed: standing.changed,
        untracked: standing.untracked,
        unpushed: if remotes.is_empty() { 0 } else { standing.unpushed },
        operation: standing
            .operation
            .and_then(|op| serde_json::to_value(op).ok())
            .and_then(|op| op.as_str().map(str::to_string)),
    })
}

/// Whether a version's tag is on the remote; `None` when that cannot be said:
/// no such tag here, no remote, no answer. Not being able to ask is not a
/// reason to stop the line.
///
/// Asked over the network, so only for a version nothing else speaks for. A
/// scratch record reaches no remote that is not a path on this machine: its
/// projects' remotes are made up or borrowed.
pub fn tag_on_remote(repo: &Repository, version: &str) -> Option<bool> {
    let wanted = crate::db::version_order(version);
    let tag = repo
        .refs()
        .ok()?
        .tags
        .into_iter()
        .find(|t| crate::db::version_order(&t.name) == wanted && !crate::db::is_early(&t.name))?;
    let upstream = repo.upstream().ok().flatten().map(|u| u.remote);
    let remote = match upstream {
        Some(name) => name,
        None => repo.remotes().ok()?.into_iter().next()?.name,
    };
    let url = repo.remote_url(&remote).ok().flatten()?;
    if crate::paths::scratch() && reaches_the_network(&url) {
        return None;
    }
    let found = repo.git().remote_ref(&remote, &format!("refs/tags/{}", tag.name)).ok()?;
    Some(found.is_some())
}

/// The commit a branch is at on the remote, as of the last fetch or push from
/// here; `None` when nothing here says.
pub fn pushed(repo: &Repository, branch: &str) -> Option<String> {
    let refs = repo.refs().ok()?;
    let of_a_remote = |name: &str| name.split_once('/').is_some_and(|(_, rest)| rest == branch);
    refs.remote_branches
        .into_iter()
        .find(|tracked| of_a_remote(&tracked.name))
        .map(|tracked| tracked.target)
}

/// Whether a remote's address leaves this machine: a URL with a scheme other
/// than `file`, or the `host:path` form ssh takes. A drive letter is one
/// character before its colon, so `C:/repos/x` is a path.
fn reaches_the_network(url: &str) -> bool {
    if let Some((scheme, _)) = url.split_once("://") {
        return scheme != "file";
    }
    url.split_once(':').is_some_and(|(host, _)| host.len() > 1 && !host.contains(['/', '\\']))
}

/// The commit a ref's target names, read by its id: the commit a release
/// tag points at, the tip of a card's branch.
///
/// A lookup, not a walk: how deep the commit lies in the history does not
/// change what reading it costs. `None` when the id names no commit - a tag
/// on a tree, or a commit a shallow clone does not hold - since that is a
/// release or a branch of nothing. Any other failure to read is an error:
/// a damaged commit must not pass for a missing one.
pub fn commit(repo: &Repository, id: &str) -> Result<Option<Commit>> {
    match repo.commit(id) {
        Ok(commit) => Ok(Some(commit)),
        Err(furca_core::Error::Revision { .. }) => Ok(None),
        Err(e) => Err(anyhow::Error::new(e).context(format!("cannot read the commit {id}"))),
    }
}

/// The paths a commit changed against its first parent, each from the root of
/// the repository with `/` between the parts. A file moved by the commit
/// counts where it was as well as where it went: the package it left was
/// changed too.
pub fn paths_of(repo: &Repository, id: &str) -> Result<Vec<String>> {
    let changes = repo
        .changes(id)
        .map_err(|e| anyhow::Error::new(e).context(format!("cannot read what {id} changed")))?;
    let mut paths: Vec<String> = changes.files.into_iter().flat_map(|file| std::iter::once(file.path).chain(file.from)).collect();
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// A commit's message, its first line only.
pub fn subject(repo: &Repository, id: &str) -> Option<String> {
    let message = repo.message(id).ok()?;
    Some(message.lines().next().unwrap_or_default().trim().to_string())
}

/// A UNIX timestamp whole, in UTC - the moment, not the day.
pub fn moment(seconds: i64) -> String {
    jiff::Timestamp::from_second(seconds).map(|t| t.to_string()).unwrap_or_default()
}

/// The day someone made a commit, by their own clock: git writes the offset
/// beside the moment, so the answer is the same on every machine that reads it.
pub fn day(person: &furca_core::Person) -> String {
    person.time.split('T').next().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_come_in_the_order_of_what_was_asked() {
        let asked: Vec<u64> = (0..40).collect();
        let said = side_by_side(&asked, |n| {
            // The first are the slowest, so that the last are answered first.
            std::thread::sleep(std::time::Duration::from_millis((40 - n) / 8));
            n * 2
        });
        assert_eq!(said, asked.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert!(side_by_side(&[] as &[u64], |n| *n).is_empty());
    }

    #[test]
    fn a_commit_is_of_the_day_its_author_had() {
        let by = |time: &str| furca_core::Person {
            name: "Fixture".to_string(),
            email: "fixture@example.com".to_string(),
            time: time.to_string(),
            seconds: 0,
        };
        // One moment, late in an evening and early on the next morning.
        assert_eq!(day(&by("2026-12-27T21:51:44-03:00")), "2026-12-27");
        assert_eq!(day(&by("2026-12-28T00:51:44+00:00")), "2026-12-28");
    }

    #[test]
    fn only_an_address_that_leaves_the_machine_reaches_the_network() {
        for far in ["https://github.com/a/b.git", "ssh://git@host/a/b", "git@github.com:a/b.git"] {
            assert!(reaches_the_network(far), "{far}");
        }
        for near in ["C:/repos/b.git", "C:\\repos\\b.git", "/srv/b.git", "../b.git", "file:///srv/b.git"] {
            assert!(!reaches_the_network(near), "{near}");
        }
    }

    #[test]
    fn one_directory_spelt_two_ways_is_one_directory() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("a");
        std::fs::create_dir(&inner).unwrap();
        assert!(same_dir(&inner, &dir.path().join("a").join(".").join("..").join("a")));
        assert!(!same_dir(&inner, dir.path()));
        assert!(!same_dir(&inner, &dir.path().join("missing")));
    }
}
