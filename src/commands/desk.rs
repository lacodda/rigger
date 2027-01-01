//! `rigger go`, `queue` and `today` where the work is told by tickets: they
//! lead cards, and not repositories.

use std::path::PathBuf;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::card::Card;
use crate::commands::place::{self, Place};
use crate::commands::queue::{Sat, holder_of, sit};
use crate::commands::task::take_up;
use crate::commands::{plural, print_json};
use crate::context::headline;
use crate::copies;
use crate::db::{self, Db};
use crate::desk::{self, Candidate, Desk, Reason};
use crate::{activity, git, go, open, profile};

/// Prints the order of the cards; of one card, its place in it.
pub(crate) fn show_order(name: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let card = name.map(|name| card_named(&db, name)).transpose()?;
    let mut found = desk::now(&db)?;
    if let Some(card) = card {
        if !json {
            print!("{}", place_of(&found, &card));
            return Ok(());
        }
        found.order.retain(|one| one.card == card.key);
        found.left_out.retain(|one| one.card == card.key);
    }
    if json {
        return print_json(&serde_json::json!({ "order": [], "left_out": [], "parted": [], "unread": [], "desk": found }));
    }
    print!("{}", desk::render(&found));
    Ok(())
}

/// The card a name means, where a card is what is asked for.
fn card_named(db: &Db, name: &str) -> Result<Card> {
    let place = place::named(db, name)?;
    match place.card {
        Some(card) => Ok(card),
        None => bail!(
            "{} is a repository, and the work here goes by tickets: name a card, or none for the one that comes next",
            place.project.name
        ),
    }
}

/// Where one card stands in the order.
fn place_of(found: &Desk, card: &Card) -> String {
    let key = &card.key;
    if let Some(at) = found.order.iter().position(|one| one.card == *key) {
        let ahead = match at {
            0 => "comes next".to_string(),
            n => format!("comes after {}", plural(n, "card", "cards")),
        };
        return format!("{key} {ahead}: {}\n", desk::why(&found.order[at]));
    }
    if let Some(held) = found.left_out.iter().find(|one| one.card == *key) {
        return format!("{key} is not in the order: {}\n", held.why);
    }
    match found.gone.iter().find(|one| one.card == *key) {
        Some(gone) => format!(
            "{key} is not in the order: its ticket is gone since {}. `rigger task close {key}` closes the card.\n",
            gone.gone_at
        ),
        None => format!("{key} is not in the order: it is {}\n", card.status),
    }
}

/// The document `today --json` prints at a desk, beside what the line's has.
#[derive(Debug, Serialize)]
struct Morning {
    #[serde(flatten)]
    desk: Desk,
    /// The cards closed in the last seven days, the latest first.
    closed: Vec<Closed>,
    /// What waits for the owner's answer.
    waiting: Vec<Asked>,
}

#[derive(Debug, Serialize)]
struct Closed {
    card: String,
    title: String,
    day: String,
}

#[derive(Debug, Serialize)]
struct Asked {
    id: i64,
    whose: String,
    says: String,
}

/// The morning of the desk on one screen.
pub(crate) fn morning(json: bool) -> Result<()> {
    let db = Db::current()?;
    let week_ago = db::day_before(7);
    let closed = db.cards_closed_since(&week_ago)?;
    let waiting = db.open_questions()?.into_iter().filter(|question| question.ask.put_off_until.is_none());
    let found = Morning {
        desk: desk::now(&db)?,
        closed: closed.into_iter().map(|(card, title, day)| Closed { card, title, day }).collect(),
        waiting: waiting
            .map(|question| Asked {
                id: question.id,
                whose: question.whose().to_string(),
                says: headline(&question.body),
            })
            .collect(),
    };
    let missed = copies::missed(&db)?;
    if json {
        return print_json(&serde_json::json!({
            "date": db::today(), "projects": [], "next": [], "copies_missed": missed, "desk": found,
        }));
    }
    println!("{}\n", db::today());
    if !missed.is_empty() {
        missed.iter().for_each(|one| println!("no copy     {}", one.line()));
        println!();
    }
    print!("{}", desk::render(&found.desk));
    if !found.waiting.is_empty() {
        println!("\nWaits for your answer: `rigger inbox`");
        found.waiting.iter().for_each(|one| println!("  [{}] {} · {}", one.id, one.whose, one.says));
    }
    if !found.closed.is_empty() {
        println!("\nClosed in the last seven days");
        found
            .closed
            .iter()
            .for_each(|one| println!("  {}  {}  {}", one.day, one.card, headline(&one.title)));
    }
    Ok(())
}

/// Where a card is worked from.
struct Workplace {
    dir: PathBuf,
    repository: Option<String>,
    /// Whether the checkout is on the card's branch; `None` when none is known.
    on_branch: Option<bool>,
    /// The other repositories it is worked in.
    others: Vec<String>,
}

/// The repository whose checkout is on the card's branch, or else one it is
/// worked in; and a card worked nowhere yet is begun above all of them.
fn workplace(db: &Db, place: &Place, card: &Card) -> Result<Workplace> {
    let links = db.card_links(card.id)?;
    let mut found: Vec<(u8, db::Project)> = Vec::new();
    for project in place.worked_in(db)?.into_iter().filter(|project| project.kind.has_a_place()) {
        let known = links.iter().find(|link| link.project == project.name).and_then(|link| link.branch.as_deref());
        let head = git::open(&project.path).ok().and_then(|repo| repo.head().ok()?.branch);
        let on_it = head.is_some_and(|head| known == Some(&head) || activity::needles(card).iter().any(|name| activity::names(&head, name)));
        let rank = match (on_it, known) {
            (true, _) => 0,
            (false, Some(_)) => 1,
            (false, None) => 2,
        };
        found.push((rank, project));
    }
    found.sort_by_key(|(rank, _)| *rank);
    if !found.is_empty() {
        let (rank, project) = found.remove(0);
        return Ok(Workplace {
            dir: PathBuf::from(&project.path),
            repository: Some(project.name),
            on_branch: match rank {
                0 => Some(true),
                1 => Some(false),
                _ => None,
            },
            others: found.into_iter().map(|(_, project)| project.name).collect(),
        });
    }
    let config = profile::Config::load()?;
    match config.current()?.1.roots.as_slice() {
        [root] => Ok(Workplace {
            dir: root.clone(),
            repository: None,
            on_branch: None,
            others: Vec::new(),
        }),
        _ => bail!(
            "nothing says where {0} is worked: `rigger task link {0} <repository>` does, and so does a branch named after it",
            card.key
        ),
    }
}

/// The first message of the assistant: one line, for the reason the line's own
/// is, and with nothing in it that somebody typed.
fn first_message(key: &str, at: &Workplace) -> String {
    let rules = match &at.repository {
        Some(name) => format!("`rigger rules {name}` says how the work is done there."),
        None => "Nothing says yet which repository it is worked in: find out, and say so with `rigger task link`.".to_string(),
    };
    let branch = match (at.on_branch, &at.repository) {
        (Some(true), _) | (_, None) => "",
        (Some(false), _) => {
            " The checkout is on another branch than the ticket's, which the packet names: go over to it first, and lose nothing that is not committed."
        }
        (None, _) => " No branch of it is known yet: the first commit goes into one named after the ticket.",
    };
    let others = match at.others.as_slice() {
        [] => String::new(),
        others => format!(" It is worked in {} too.", others.join(" and ")),
    };
    format!(
        "Work on the ticket {key}: take it as far as one sitting goes, without stopping to ask. Read `rigger context {key}` first: what is asked, where it is worked, what was found and the next step. \
         {rules}{branch}{others} Write what you decide and find with `rigger note {key} --kind decision` and `--kind finding`, ask what only the owner can settle with `rigger ask {key}`, \
         and leave the next step with `rigger note {key} --kind next` before you stop."
    )
}

/// What `go` is about to do.
enum Choice {
    Start(Box<Candidate>),
    Busy(Box<Candidate>),
    Nothing(String),
}

fn choose(db: &Db, found: Desk, named: Option<&Card>, force: bool) -> Result<Choice> {
    if let Some(card) = named {
        let one = desk::one(db, card)?;
        let live = one.sitting.as_ref().is_some_and(|open| open.live == Some(true));
        return Ok(if live { Choice::Busy(Box::new(one)) } else { Choice::Start(Box::new(one)) });
    }
    let some = !found.order.is_empty();
    let next = found.order.into_iter().find(|one| !force || one.reason > Reason::Unfinished);
    let Some(next) = next else {
        let tickets = found.without_card.unwrap_or_default();
        return Ok(Choice::Nothing(match tickets.iter().find(|ticket| ticket.taken_at.is_some()) {
            _ if some => "Nothing to go on to: the only cards in the order are the one in hand and those left unfinished.".to_string(),
            Some(ticket) => format!(
                "No card is waiting for its turn. {} is taken in kasl and has none: `rigger task take {}`",
                ticket.key, ticket.key
            ),
            None => "No card is waiting for its turn: `rigger queue` says why.".to_string(),
        }));
    };
    // One whose holder has gone is work left unfinished, and is taken over.
    let taken = next.sitting.as_ref().is_some_and(|open| open.live != Some(false));
    Ok(if taken { Choice::Busy(Box::new(next)) } else { Choice::Start(Box::new(next)) })
}

/// Starts the assistant on the card that comes next, or on the one named.
pub(crate) fn go_on_card(named: Option<&str>, force: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let named = named.map(|name| card_named(&db, name)).transpose()?;
    let choice = choose(&db, desk::now(&db)?, named.as_ref(), force)?;
    if json {
        return print_json(&as_json(&db, &choice, &open::assistant().0)?);
    }
    let next = match choice {
        Choice::Start(next) => next,
        Choice::Busy(one) => {
            let since = one.sitting.as_ref().map(|open| open.since.as_str()).unwrap_or_default();
            let live = one.sitting.as_ref().is_some_and(|open| open.live == Some(true));
            let place = place::named(&db, &one.card)?;
            bail!("{}", go::busy(&one.card, since, live, holder_of(&db, &place)?))
        }
        Choice::Nothing(said) => {
            println!("{said}");
            return Ok(());
        }
    };
    let place = place::named(&db, &next.card)?;
    let Some(card) = &place.card else {
        bail!("{} is a project, and not a card", next.card);
    };
    let at = workplace(&db, &place, card)?;
    let program = open::ready()?;
    println!("Work on {}  {}", next.card, headline(&next.title));
    println!("  {}", desk::why(&next));
    if at.on_branch == Some(false) {
        println!("  the checkout is on another branch than the ticket's");
    }
    println!("Starting {program} in {}", at.dir.display());
    take_up(&db, card)?;
    let Sat { code, began } = sit(&db, &place, &at.dir, &first_message(&next.card, &at))?;
    print!("{}", after(&db, &place, card, &began)?);
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

/// What `go --json` says of a card: the keys it has for a project, and the card.
fn as_json(db: &Db, choice: &Choice, program: &str) -> Result<serde_json::Value> {
    let start = match choice {
        Choice::Start(next) => {
            let place = place::named(db, &next.card)?;
            place.card.as_ref().map(|card| workplace(db, &place, card)).transpose()?.map(|at| (next, at))
        }
        _ => None,
    };
    let start = start.as_ref();
    Ok(serde_json::json!({
        "card": start.map(|(next, _)| &next.card),
        "project": start.and_then(|(_, at)| at.repository.as_ref()),
        "version": null,
        "title": start.map(|(next, _)| &next.title),
        "reason": start.map(|(next, _)| next.reason),
        "alpha": null,
        "unfinished": null,
        "dir": start.map(|(_, at)| at.dir.display().to_string()),
        "program": program,
        "message": start.map(|(next, at)| first_message(&next.card, at)),
        "passed_over": [],
        "busy": match choice {
            Choice::Busy(one) => one.sitting.as_ref().map(|open| {
                Ok::<_, anyhow::Error>(serde_json::json!({
                    "project": one.card,
                    "since": open.since,
                    "live": open.live == Some(true),
                    "holder": holder_of(db, &place::named(db, &one.card)?)?,
                }))
            }).transpose()?,
            _ => None,
        },
        "nothing": match choice {
            Choice::Nothing(said) => Some(said),
            _ => None,
        },
    }))
}

/// How the sitting went, and what comes next.
fn after(db: &Db, place: &Place, card: &Card, began: &str) -> Result<String> {
    let key = &card.key;
    let now = db.card(card.id)?;
    let status = now.map_or_else(|| "gone".to_string(), |card| card.status);
    let commits = db.commits_of_card(card.id, began, &db::now())?.len();
    let written = db.task_events(card.id)?.len();
    let mut said = vec![format!("{key} is {status}")];
    if commits > 0 {
        said.push(plural(commits, "commit", "commits"));
    }
    let mut out = format!("\n{}.\n", said.join(", "));
    match db.next_step(place.on())? {
        _ if !db::is_open_status(&status) => {}
        Some(step) if step.at.as_str() >= began => out.push_str(&format!("  next step: {}\n", headline(&step.text))),
        Some(step) => out.push_str(&format!(
            "  no next step was left, and the one of {} stands: {}\n",
            step.day,
            headline(&step.text)
        )),
        _ if written == 0 => out.push_str("  nothing was written down about it, and no next step was left\n"),
        _ => out.push_str("  no next step was left\n"),
    }
    let found = desk::now(db)?;
    let still = found.order.first().is_some_and(|one| one.card == *key);
    if let Some(next) = found.order.iter().find(|one| one.card != *key) {
        out.push_str(&match still {
            true => format!(
                "`rigger go` comes back to it; `rigger go --force` goes on to {} {}\n",
                next.card,
                headline(&next.title)
            ),
            false => format!("Next: {} {} - `rigger go`\n", next.card, headline(&next.title)),
        });
    }
    Ok(out)
}
