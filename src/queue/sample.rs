//! Projects made up for the tests of the order.

use super::order::choose;
use super::{Note, Stage, Standing};
use crate::blocker::{Blocker, LOOK_AGAIN_AFTER, WaitsFor};
use crate::db::Kind;

pub fn on_stage(project: &str, weight: u32, waited: usize) -> Standing {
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

pub fn note(id: i64, head: &str, since: &str) -> Note {
    Note {
        id,
        head: head.to_string(),
        since: since.to_string(),
        by: None,
    }
}

pub fn blocker(id: i64, days: i64, waits_for: WaitsFor) -> Blocker {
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

pub fn order_of(standings: &[Standing]) -> Vec<String> {
    choose(standings).order.iter().map(|c| c.project.clone()).collect()
}
