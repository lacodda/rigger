//! What stops a project's tag and is out of its reach.
//!
//! A blocker takes its project out of the queue so that the line goes on
//! without it. That is right for a day and wrong for a month: a project once
//! stood for four weeks on an outage that had ended the same evening, because
//! nothing on any screen said how long, and nobody was due to look.
//!
//! So a blocker says whom it waits for. One that waits for a service - a
//! pipeline, somebody else's server - ends without telling anyone, so after a
//! few days the project comes back to the queue with one thing to do first:
//! look again. One that waits for the owner is not going to end by itself, and
//! an assistant looking again would only find the owner still asked; it stays
//! out of the queue and stands in the owner's inbox instead, with the tag it
//! holds.

use serde::Serialize;

use crate::commands::{days_since_utc, plural};
use crate::db::Blocking;

/// How many days a blocker stands before it is old: it is shown as late, and
/// one that waits for a service is due another look.
pub const LOOK_AGAIN_AFTER: i64 = 3;

/// Whom a blocker waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum WaitsFor {
    /// Only the owner can put it right: a key, an account, a month of use
    Owner,
    /// A service outside: a pipeline, a registry, somebody else's server
    Service,
}

impl WaitsFor {
    pub fn as_str(self) -> &'static str {
        match self {
            WaitsFor::Owner => "owner",
            WaitsFor::Service => "service",
        }
    }

    pub fn parse(word: &str) -> Option<WaitsFor> {
        [WaitsFor::Owner, WaitsFor::Service].into_iter().find(|who| who.as_str() == word)
    }

    pub fn describe(self) -> &'static str {
        match self {
            WaitsFor::Owner => "the owner",
            WaitsFor::Service => "a service outside",
        }
    }
}

/// A blocker as every screen says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Blocker {
    /// The id `rigger resolve` closes it by.
    pub id: i64,
    pub head: String,
    /// How many characters the whole holds beyond `head`.
    pub more: usize,
    /// The day it was recorded.
    pub since: String,
    /// How many days it has stood.
    pub days: i64,
    pub waits_for: WaitsFor,
    /// It waits for a service and nobody has looked for days: it no longer
    /// keeps the project out of the queue.
    pub look_again: bool,
}

impl Blocker {
    pub fn of(row: &Blocking) -> Blocker {
        let head = crate::context::headline(&row.body);
        let looked = days_since_utc(&row.looked_at).unwrap_or(0);
        Blocker {
            id: row.id,
            more: row.body.trim().chars().count().saturating_sub(head.chars().count()),
            head,
            since: row.created_at.split('T').next().unwrap_or(&row.created_at).to_string(),
            days: days_since_utc(&row.created_at).unwrap_or(0),
            waits_for: row.waits_for,
            look_again: row.waits_for == WaitsFor::Service && looked >= LOOK_AGAIN_AFTER,
        }
    }

    /// Whether it keeps its project out of the queue.
    pub fn holds(&self) -> bool {
        !self.look_again
    }
}

/// How long something has stood: `today`, `1 day`, `27 days`.
pub fn age(days: i64) -> String {
    match days {
        0 => "today".to_string(),
        n => plural(n as usize, "day", "days"),
    }
}

/// The same, in red for a person once it is old.
pub fn age_marked(days: i64) -> String {
    match days >= LOOK_AGAIN_AFTER {
        true => crate::paint::red(&age(days)),
        false => age(days),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(waits_for: WaitsFor, stood: i64, looked: i64) -> Blocking {
        let ago = |days: i64| {
            jiff::Timestamp::from_second(jiff::Timestamp::now().as_second() - days * 86_400 - 60)
                .unwrap()
                .to_string()
        };
        Blocking {
            id: 7,
            body: "The runner is down".to_string(),
            created_at: ago(stood),
            looked_at: ago(looked),
            waits_for,
        }
    }

    #[test]
    fn only_one_that_waits_for_a_service_is_due_another_look() {
        assert!(Blocker::of(&row(WaitsFor::Service, 1, 1)).holds());
        assert!(!Blocker::of(&row(WaitsFor::Service, LOOK_AGAIN_AFTER, LOOK_AGAIN_AFTER)).holds());
        // Nobody finds the owner has answered by looking at the pipeline.
        assert!(Blocker::of(&row(WaitsFor::Owner, 40, 40)).holds());
    }

    #[test]
    fn a_look_holds_it_again_and_does_not_make_it_young() {
        let looked = Blocker::of(&row(WaitsFor::Service, 27, 0));
        assert!(looked.holds());
        assert_eq!(looked.days, 27);
    }
}
