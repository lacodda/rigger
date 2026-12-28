//! The rule: a project's reason, its place, and what is left out of the order.
//! Worked out from what was gathered and from nothing else, so that a forecast
//! can play it forward.

use std::cmp::Ordering;

use anyhow::Result;

use super::{Aside, Candidate, LeftOut, Queue, Reason, Standing, Unfinished};
use crate::blocker::Blocker;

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
pub(super) fn share(weight: u32, total: usize) -> usize {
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::sample::{blocker, note, on_stage, order_of};
    use super::super::{render, why};
    use super::*;
    use crate::blocker::WaitsFor;
    use crate::db::Kind;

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
}
