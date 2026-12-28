//! The order played forward: who comes when, and on which stage.

use std::collections::HashMap;

use serde::Serialize;

use super::order::share;
use super::{Candidate, Queue, Reason};
use crate::db::Kind;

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

#[cfg(test)]
mod tests {
    use super::super::choose;
    use super::super::sample::{note, on_stage};
    use super::*;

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
}
