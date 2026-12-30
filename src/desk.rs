//! The desk: whose turn it is among the cards, and what of the day is on no
//! card yet.
//!
//! A line of products goes by versions, and its order is of repositories. A
//! desk goes by tickets: the same repository is in three of them, and what
//! comes next is a card. One order with one reason to a card, as the queue of
//! the line has it, and the same one on every screen that shows it.

use anyhow::Result;
use serde::Serialize;

use crate::activity;
use crate::card::{Card, Link};
use crate::commands::inbox::{TakenTicket, Tickets, without_card};
use crate::commands::task::active_card;
use crate::context::headline;
use crate::db::{Db, NextStep, On};
use crate::hold::{self, Presence};
use crate::kasl::{self, Issue};
use crate::{handoff, tray};

/// How many cards after the first are named on a screen.
const NAMED: usize = 12;

/// How many tickets nobody has taken are named: an inbox may hold a hundred.
const TICKETS_NAMED: usize = 3;

#[derive(Debug, Default, Serialize)]
pub struct Desk {
    /// The cards to work on; the first comes next.
    pub order: Vec<Candidate>,
    /// Open cards with no turn, and why.
    pub left_out: Vec<LeftOut>,
    /// Cards still open whose ticket is gone from the tracker.
    pub gone: Vec<Gone>,
    /// Trays with something to sort.
    pub trays: Vec<Waits>,
    /// Tickets in kasl's inbox with no card, those taken there first; `null`
    /// when kasl was not asked, or could not answer.
    pub without_card: Option<Vec<TakenTicket>>,
    /// Why kasl did not answer.
    pub kasl_said: Option<String>,
}

/// Why a card comes where it does. In the order they come.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    InHand,
    /// A session on it was left open.
    Unfinished,
    /// It slept, and its day has come.
    Woke,
    Begun,
    New,
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub card: String,
    pub title: String,
    pub status: String,
    pub reason: Reason,
    /// The repositories it is worked in, with the branch where one is known.
    pub worked_in: Vec<Link>,
    /// What the tracker says of it, when kasl knows the ticket.
    pub priority: Option<String>,
    pub score: Option<f64>,
    pub pinned: bool,
    /// Whole days since anything was written or committed on it.
    pub quiet_days: i64,
    pub next_step: Option<NextStep>,
    /// The session open on it.
    pub sitting: Option<Sitting>,
    #[serde(skip)]
    pub id: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sitting {
    pub since: String,
    /// Whether an assistant is at it: `null` when nothing can tell.
    pub live: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct LeftOut {
    pub card: String,
    pub title: String,
    pub why: String,
}

#[derive(Debug, Serialize)]
pub struct Gone {
    pub card: String,
    pub title: String,
    pub gone_at: String,
}

#[derive(Debug, Serialize)]
pub struct Waits {
    pub card: String,
    pub files: usize,
    pub form_filled: bool,
}

/// One card as the order has it, whatever holds it.
pub fn one(db: &Db, card: &Card) -> Result<Candidate> {
    let in_hand = active_card(db)?.map(|card| card.id);
    candidate(db, card.clone(), kasl::ticket_of(card, &kasl::inbox()), in_hand)
}

/// The desk as it stands now. Git is read first, and nothing but what it says
/// of the cards: a branch made since the last `sync` is work begun.
pub fn now(db: &Db) -> Result<Desk> {
    db.read_through(standing)
}

fn standing(db: &Db) -> Result<Desk> {
    crate::sync::cards(db)?;
    let tickets = kasl::inbox();
    let mut out = Desk::default();
    let in_hand = active_card(db)?.map(|card| card.id);
    for card in db.cards(Some("open"))? {
        let ticket = kasl::ticket_of(&card, &tickets);
        if let Some(gone_at) = ticket.as_ref().and_then(|ticket| ticket.gone_at.as_deref()) {
            out.gone.push(Gone {
                gone_at: kasl::day(gone_at).to_string(),
                card: card.key,
                title: card.title,
            });
            continue;
        }
        if let Some(why) = held(db, &card)? {
            out.left_out.push(LeftOut {
                card: card.key,
                title: card.title,
                why,
            });
            continue;
        }
        out.order.push(candidate(db, card, ticket, in_hand)?);
    }
    out.order.sort_by(|a, b| {
        a.reason
            .cmp(&b.reason)
            .then(b.pinned.cmp(&a.pinned))
            .then(b.score.unwrap_or(f64::MIN).total_cmp(&a.score.unwrap_or(f64::MIN)))
            .then(b.quiet_days.cmp(&a.quiet_days))
            .then(a.id.cmp(&b.id))
    });
    for (name, tray) in tray::all(&tray::root()?)? {
        if tray.holds_anything() {
            out.trays.push(Waits {
                card: name,
                files: tray.files.len(),
                form_filled: tray.form.filled,
            });
        }
    }
    (out.without_card, out.kasl_said) = match without_card(db, &tickets)? {
        Tickets::NotAsked => (None, None),
        Tickets::Read(issues) => (Some(issues.iter().map(TakenTicket::from).collect()), None),
        Tickets::Refused(why) => (None, Some(why)),
    };
    Ok(out)
}

/// Why a card has no turn; `None` when it has one.
fn held(db: &Db, card: &Card) -> Result<Option<String>> {
    if let Some(day) = &card.snoozed_until {
        return Ok(Some(format!("asleep until {day}")));
    }
    Ok(match card.status.as_str() {
        "waiting-handoff" => {
            let handed = handoff::list(&tray::locate(&tray::root()?, card)?)?;
            Some(match handed.last() {
                Some(last) => format!("handed over to {} on {}", last.to, last.day),
                None => "waits to be handed over".to_string(),
            })
        }
        "frozen" => {
            let events = db.task_events(card.id)?;
            let why = events
                .iter()
                .rev()
                .filter(|e| e.kind == "decision")
                .find_map(|e| e.body.strip_prefix(SET_ASIDE));
            Some(match why {
                Some(why) => format!("set aside: {}", headline(why)),
                None => "set aside".to_string(),
            })
        }
        _ => None,
    })
}

/// What a card's reason to be frozen is written with.
pub const SET_ASIDE: &str = "Set aside: ";

fn candidate(db: &Db, card: Card, ticket: Option<Issue>, in_hand: Option<i64>) -> Result<Candidate> {
    let on = On {
        project: db.desk_project()?.id,
        card: Some(card.id),
    };
    let sitting = db.open_session(on)?.map(|open| Sitting {
        live: match hold::presence(db.path(), open.id) {
            Presence::Live => Some(true),
            Presence::Gone => Some(false),
            Presence::Unknown => None,
        },
        since: open.started_at,
    });
    let reason = match () {
        _ if in_hand == Some(card.id) => Reason::InHand,
        _ if sitting.is_some() => Reason::Unfinished,
        _ if card.woke.is_some() => Reason::Woke,
        _ if card.status == "new" => Reason::New,
        _ => Reason::Begun,
    };
    Ok(Candidate {
        id: card.id,
        reason,
        worked_in: db.card_links(card.id)?,
        priority: ticket.as_ref().and_then(|ticket| ticket.priority.clone()),
        score: ticket.as_ref().and_then(|ticket| ticket.score),
        pinned: ticket.is_some_and(|ticket| ticket.pinned),
        quiet_days: activity::days_since(&db.card_moved_at(card.id)?).unwrap_or_default(),
        next_step: db.next_step(on)?,
        sitting,
        card: card.key,
        title: card.title,
        status: card.status,
    })
}

/// Why a card comes where it does, in words.
pub fn why(one: &Candidate) -> String {
    let mut parts = vec![match (one.reason, &one.sitting) {
        (Reason::InHand, _) => "in hand".to_string(),
        (Reason::Unfinished, Some(open)) => format!("a session on it is open since {}", crate::db::day_of(&open.since)),
        (Reason::Woke, _) => "its day has come: it slept until now".to_string(),
        (Reason::New, _) => "not begun".to_string(),
        _ => "begun".to_string(),
    }];
    if one.pinned {
        parts.push("pinned".to_string());
    }
    parts.extend(one.priority.as_ref().map(|priority| format!("priority {priority}")));
    parts.extend(one.score.map(|score| format!("score {}", kasl::trim_score(score))));
    if one.quiet_days > 0 && one.reason != Reason::New {
        parts.push(crate::commands::card::describe_idle(one.quiet_days));
    }
    parts.join(" · ")
}

/// Where a card is worked, in one line.
pub fn where_worked(one: &Candidate) -> Option<String> {
    let each = one.worked_in.iter().map(|link| match &link.branch {
        Some(branch) => format!("{} on {branch}", link.project),
        None => link.project.clone(),
    });
    let line = each.collect::<Vec<_>>().join(", ");
    (!line.is_empty()).then_some(line)
}

/// The order as it is read, with what stands outside it under it.
pub fn render(desk: &Desk) -> String {
    let mut parts = Vec::new();
    match desk.order.split_first() {
        None => parts.push(match desk.left_out.is_empty() && desk.gone.is_empty() {
            true => "No card is open. `rigger task take <KEY>` makes one from kasl's inbox, `rigger task new \"<title>\"` by hand.".to_string(),
            false => "Nothing to work on: every open card waits for something.".to_string(),
        }),
        Some((next, then)) => {
            parts.push(first(next));
            if !then.is_empty() {
                let mut lines: Vec<[String; 3]> = then.iter().take(NAMED).map(|one| [one.card.clone(), one.title.clone(), why(one)]).collect();
                if then.len() > NAMED {
                    lines.push([format!("and {} more", then.len() - NAMED), "`rigger task list`".to_string(), String::new()]);
                }
                parts.push(format!("Then\n{}", columns(&lines)));
            }
        }
    }
    parts.extend(beside(desk));
    parts.join("\n\n") + "\n"
}

/// The card that comes next, with all that is said of it.
fn first(next: &Candidate) -> String {
    let mut lines = vec![format!("Next: {}  {}", next.card, headline(&next.title)), format!("  {}", why(next))];
    lines.extend(where_worked(next).map(|line| format!("  {line}")));
    lines.extend(
        next.next_step
            .as_ref()
            .map(|step| format!("  next step, {}: {}", step.standing(), headline(&step.text))),
    );
    lines.join("\n")
}

/// What is on the desk beside the order: a heading and its lines each.
fn beside(desk: &Desk) -> Vec<String> {
    let mut parts = Vec::new();
    if !desk.left_out.is_empty() {
        let lines: Vec<[String; 3]> = desk.left_out.iter().map(|one| [one.card.clone(), one.title.clone(), one.why.clone()]).collect();
        parts.push(format!("Not in the order\n{}", columns(&lines)));
    }
    if !desk.gone.is_empty() {
        let lines: Vec<[String; 3]> = desk
            .gone
            .iter()
            .map(|one| [one.card.clone(), one.title.clone(), format!("gone {}", one.gone_at)])
            .collect();
        parts.push(format!(
            "The ticket is closed or somebody else's, and the card is open: `rigger task close <KEY>`\n{}",
            columns(&lines)
        ));
    }
    if !desk.trays.is_empty() {
        let lines: Vec<[String; 3]> = desk
            .trays
            .iter()
            .map(|one| {
                let mut what = Vec::new();
                if one.files > 0 {
                    what.push(crate::commands::plural(one.files, "file", "files"));
                }
                if one.form_filled {
                    what.push("the form filled".to_string());
                }
                [one.card.clone(), what.join(", "), String::new()]
            })
            .collect();
        parts.push(format!("Waits in a tray: `rigger tray show <KEY>`\n{}", columns(&lines)));
    }
    if let Some(why) = &desk.kasl_said {
        parts.push(format!("kasl did not list its inbox ({why}): the tickets there are not counted"));
    }
    if let Some(tickets) = desk.without_card.as_ref().filter(|tickets| !tickets.is_empty()) {
        // Those taken are the person's already; the rest are only there.
        let taken = tickets.iter().filter(|ticket| ticket.taken_at.is_some()).count();
        let shown = taken.clamp(TICKETS_NAMED.min(tickets.len()), NAMED);
        let mut lines: Vec<[String; 3]> = tickets
            .iter()
            .take(shown)
            .map(|ticket| {
                let taken = ticket.taken_at.as_deref().map(|at| format!("taken {}", kasl::day(at)));
                let said: Vec<String> = ticket.status.clone().into_iter().chain(taken).collect();
                [ticket.key.clone(), ticket.summary.clone(), said.join(" · ")]
            })
            .collect();
        if tickets.len() > shown {
            lines.push([
                format!("and {} more", tickets.len() - shown),
                "`rigger task incoming`".to_string(),
                String::new(),
            ]);
        }
        parts.push(format!("No card yet: `rigger task take <KEY>`\n{}", columns(&lines)));
    }
    parts
}

/// Rows with their first two columns in line, long titles cut.
fn columns(rows: &[[String; 3]]) -> String {
    const TITLE: usize = 48;
    let rows: Vec<[String; 3]> = rows
        .iter()
        .map(|[key, title, rest]| [key.clone(), crate::show::trim_to(title, TITLE), rest.clone()])
        .collect();
    let width = |at: usize| rows.iter().map(|row| row[at].chars().count()).max().unwrap_or(0);
    let (key, title) = (width(0), width(1));
    let lines = rows.iter().map(|[a, b, c]| format!("  {a:<key$}  {b:<title$}  {c}").trim_end().to_string());
    lines.collect::<Vec<_>>().join("\n")
}
