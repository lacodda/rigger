//! The order as the screens say it.

use super::{Candidate, LeftOut, Note, Queue, Reason};
use crate::blocker::{Blocker, age, age_marked};
use crate::commands::{ADD_ONE, plural};

/// What a project left unfinished holds, in a phrase.
pub fn unfinished_parts(c: &Candidate) -> String {
    c.unfinished.as_ref().map(|u| u.parts().join(", ")).unwrap_or_default()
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
/// Where one project of the order stands, and why.
pub fn place_of(queue: &Queue, project: &str) -> String {
    let Some(at) = queue.order.iter().position(|c| c.project == project) else {
        let Some(item) = queue.left_out.iter().find(|item| item.project == project) else {
            return format!("{project} is not in the queue: it has no turns.\n");
        };
        return format!("{project} is left out of the queue\n  {}\n", why_left_out(item));
    };
    let c = &queue.order[at];
    let title = c.title.as_deref().map(|t| format!(" · {t}")).unwrap_or_default();
    let mut out = format!(
        "{project}  {}{title}\n  {} of {} in the queue\n  {}\n",
        c.version,
        at + 1,
        queue.order.len(),
        why(c)
    );
    let also = also(c);
    if !also.is_empty() {
        out.push_str(&format!("  {}\n", also.join(" · ")));
    }
    out
}

fn why_left_out(item: &LeftOut) -> String {
    match &item.blocker {
        Some(blocker) => blocked_line(blocker, &age_marked(blocker.days)),
        None => item.why.describe().to_string(),
    }
}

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
        None if queue.left_out.is_empty() => out.push_str(&format!("Nothing in the queue: no project is in the work. {ADD_ONE}\n")),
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
            out.push_str(&format!("  {:<name$}  {}\n", item.project, why_left_out(item)));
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
    use std::collections::HashSet;

    use super::super::sample::on_stage;
    use super::super::{Standing, choose};
    use super::*;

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

    #[test]
    fn an_empty_queue_says_so() {
        assert!(render(&choose(&[])).starts_with("Nothing in the queue: no project"));
        assert!(render(&choose(&[on_stage("out", 0, 0)])).starts_with("Nothing in the queue: every project is left out"));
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
}
