//! A commit whose history was rewritten.
//!
//! A rebase, an amended message, a filter over the whole history: each gives a
//! commit another hash, and by its hash the record took it for another change.
//! After one such filter a project had a hundred changes twice.
//!
//! What a rewrite leaves alone is the moment the commit was authored. So two
//! recorded changes of one moment are one commit when the hash of the one is no
//! longer in the history and the other's is, or when neither is and they say
//! the same. The words alone would not do: `fix: a typo` is made twice in
//! earnest. Two commits that are both in the history stay two.

use std::collections::HashSet;

use anyhow::Result;
use furca_core::Repository;

use crate::db::{Db, Project};
use crate::git;

/// A change as the record has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    pub id: i64,
    pub hash: String,
    pub body: String,
}

/// Several recorded changes that are one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OneCommit {
    /// The one that stays: the first recorded.
    pub kept: i64,
    /// The one that has the commit as it is now.
    pub now: i64,
    pub given_up: Vec<i64>,
}

/// Finds the recorded changes whose commits were made anew and makes each one
/// change again. Returns what it found.
pub fn find_again(db: &Db, project: &Project, repo: &Repository) -> Result<Vec<OneCommit>> {
    // Recorded before the author's moment was kept: the commit says it, while
    // it is there.
    let undated = db.undated_commits(project.id)?;
    if !undated.is_empty() {
        let dated: Vec<(i64, String)> = undated
            .into_iter()
            .filter_map(|(id, hash)| Some((id, git::moment(git::commit(repo, &hash).ok()??.author.seconds))))
            .collect();
        db.date_commits(project.id, &dated)?;
    }

    let together = db.authored_together(project.id)?;
    if together.is_empty() {
        return Ok(Vec::new());
    }
    // The whole of it, and only when there is something to tell apart: a
    // commit further back than `sync` reads is in the history all the same.
    let mut history = HashSet::new();
    for commit in repo.history(None)? {
        let Ok(commit) = commit else { return Ok(Vec::new()) };
        history.insert(commit.id);
    }
    let found: Vec<OneCommit> = together
        .iter()
        .flat_map(|changes| same_commits(changes, |hash| history.contains(hash)))
        .collect();
    db.make_one(&found)?;
    Ok(found)
}

/// Which of the changes authored at one moment are one commit.
fn same_commits(changes: &[Told], in_history: impl Fn(&str) -> bool) -> Vec<OneCommit> {
    let (living, mut gone): (Vec<&Told>, Vec<&Told>) = changes.iter().partition(|change| in_history(&change.hash));
    let mut found: Vec<Vec<&Told>> = Vec::new();
    for now in living {
        // Said the same in two commits that are both there, each takes one.
        let twins = living_twins(changes, now, &in_history);
        let mut mine: Vec<&Told> = Vec::new();
        gone.retain(|old| {
            let takes = old.body == now.body && (twins == 1 || mine.is_empty());
            if takes {
                mine.push(old);
            }
            !takes
        });
        mine.push(now);
        found.push(mine);
    }
    // Its words were changed as well: said of one that is left on either side
    // and of no more, since a moment is only a second.
    let left: Vec<usize> = (0..found.len()).filter(|&at| found[at].len() == 1).collect();
    let words: HashSet<&str> = gone.iter().map(|old| old.body.as_str()).collect();
    if let ([at], 1) = (left.as_slice(), words.len()) {
        found[*at].splice(0..0, gone.drain(..));
    }
    // Neither is there any more, and they say the same: made anew twice, or
    // its branch is not the one checked out.
    while let Some(first) = gone.first().copied() {
        let (same, other) = gone.into_iter().partition(|old| old.body == first.body);
        gone = other;
        found.push(same);
    }
    found
        .into_iter()
        .filter(|same| same.len() > 1)
        .map(|same| {
            let now = same.last().map_or(0, |change| change.id);
            let kept = same.iter().map(|change| change.id).min().unwrap_or(now);
            OneCommit {
                kept,
                now,
                given_up: same.iter().map(|change| change.id).filter(|id| *id != kept).collect(),
            }
        })
        .collect()
}

/// How many commits of the history say what this one does.
fn living_twins(changes: &[Told], now: &Told, in_history: impl Fn(&str) -> bool) -> usize {
    changes.iter().filter(|change| change.body == now.body && in_history(&change.hash)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Changes by id, each as `(hash, body)`; a hash in capitals is in the
    /// history.
    fn found(changes: &[(&str, &str)]) -> Vec<(i64, i64, Vec<i64>)> {
        let told: Vec<Told> = changes
            .iter()
            .zip(1..)
            .map(|((hash, body), id)| Told {
                id,
                hash: hash.to_string(),
                body: body.to_string(),
            })
            .collect();
        same_commits(&told, |hash| hash.chars().all(|c| c.is_ascii_uppercase()))
            .into_iter()
            .map(|one| (one.kept, one.now, one.given_up))
            .collect()
    }

    #[test]
    fn a_commit_made_anew_is_the_change_it_was() {
        assert_eq!(found(&[("a", "feat: x"), ("A", "feat: x")]), [(1, 2, vec![2])]);
        // Made anew twice, and once more with other words.
        assert_eq!(found(&[("a", "feat: x"), ("b", "feat: x"), ("C", "feat: x")]), [(1, 3, vec![2, 3])]);
        assert_eq!(found(&[("a", "feat: ACME-1 x"), ("A", "feat: x")]), [(1, 2, vec![2])]);
        // The history of a branch that is not checked out now.
        assert_eq!(found(&[("a", "feat: x"), ("b", "feat: x")]), [(1, 2, vec![2])]);
        // An older reading of the same: the living one was recorded first.
        assert_eq!(found(&[("A", "feat: x"), ("b", "feat: x")]), [(1, 1, vec![2])]);
    }

    #[test]
    fn two_commits_of_one_second_stay_two() {
        assert_eq!(found(&[("A", "feat: x"), ("B", "feat: y")]), []);
        assert_eq!(found(&[("A", "fix: typo"), ("B", "fix: typo")]), []);
        assert_eq!(found(&[("a", "feat: x"), ("b", "feat: y")]), []);
        // Which of the two became this one cannot be said.
        assert_eq!(found(&[("a", "feat: x"), ("b", "feat: y"), ("C", "feat: z")]), []);
        // Two made anew, each with its own words, and with the same ones.
        assert_eq!(
            found(&[("a", "feat: x"), ("b", "feat: y"), ("A", "feat: x"), ("B", "feat: y")]),
            [(1, 3, vec![3]), (2, 4, vec![4])]
        );
        assert_eq!(
            found(&[("a", "fix: typo"), ("b", "fix: typo"), ("A", "fix: typo"), ("B", "fix: typo")]),
            [(1, 3, vec![3]), (2, 4, vec![4])]
        );
    }
}
