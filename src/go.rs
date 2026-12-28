//! One command for a whole turn: which project, its stage, and the assistant
//! started on it.
//!
//! The record has known what comes next for a while, and sessions could be
//! started since v0.4, but the owner still looked at GitHub for what was
//! touched longest ago and called a project's skill by hand: a choice printed
//! on one screen and a session started from another is two steps, and two
//! steps is a routine that lapses. `go` is both, and it holds the line's rule
//! as it does: a project left unfinished comes back before anything new
//! starts, and only `--force` walks past it.
//!
//! The rule itself lives in `queue`, so `go`, `rigger queue` and the MCP tool
//! cannot disagree about what comes next. This module only decides what the answer
//! means for a command about to start something, and what to say before and
//! after.

use serde::Serialize;

use crate::commands::{ADD_ONE, plural};
use crate::db::Kind;
use crate::hold::Holder;
use crate::queue::{Candidate, Queue, Reason, Unfinished};

/// What `go` will start.
#[derive(Debug, Clone, Serialize)]
pub struct Target {
    pub project: String,
    pub kind: Kind,
    /// The stage it is on; `None` for a project named outright that has none
    /// planned.
    pub version: Option<String>,
    pub title: Option<String>,
    /// Why it comes now; `None` for a project named outright that the rule
    /// leaves out.
    pub reason: Option<Reason>,
    pub unfinished: Option<Unfinished>,
    /// Something asks for it, whatever else holds: see `Candidate::moved`.
    #[serde(skip)]
    pub moved: bool,
    /// What asks for it puts it before its turn; see `Candidate::early`.
    #[serde(skip)]
    pub early: bool,
    /// The milestone built beside the stable line, by its number.
    pub alpha: Option<String>,
    /// How many themes of the stage are still to be done.
    #[serde(skip)]
    pub open: usize,
    /// What stopped its tag, by id: to be looked at again before anything else.
    #[serde(skip)]
    pub blockers: Vec<i64>,
    /// The sentence that says why, for the screen.
    #[serde(skip)]
    pub why: Option<String>,
}

impl Target {
    fn of(c: &Candidate) -> Target {
        Target {
            project: c.project.clone(),
            kind: c.kind,
            version: (c.version != "unplanned").then(|| c.version.clone()),
            title: c.title.clone(),
            alpha: c.alpha.as_ref().map(|alpha| alpha.version.clone()),
            reason: Some(c.reason),
            unfinished: c.unfinished.clone(),
            moved: !c.moved.is_empty(),
            early: c.early,
            open: c.open,
            blockers: c.blockers.iter().map(|b| b.id).collect(),
            why: Some(crate::queue::why(c)),
        }
    }
}

/// What the pick means for a command about to start something.
#[derive(Debug, Clone)]
pub enum Choice {
    Start(Box<Target>),
    /// The project has a sitting open that someone may be at: one a running
    /// `go` holds (`live`), or one nothing ever held, which the record cannot
    /// tell from an abandoned one. A second assistant in a working tree
    /// another is writing to is the worse of the two mistakes, so `go` says
    /// so and starts nothing. A sitting whose holder has gone is not busy: it
    /// is work left unfinished, and `go` takes it over.
    Busy {
        project: String,
        since: String,
        live: bool,
    },
    /// Nothing to start, and why.
    Nothing(String),
}

/// The sitting a candidate has open, when someone may be at it: the moment
/// it began, and whether a running `go` holds it.
fn occupied(c: &Candidate) -> Option<(String, bool)> {
    let unfinished = c.unfinished.as_ref()?;
    let since = unfinished.sitting.clone()?;
    match unfinished.sitting_live {
        // Its holder has gone: nobody is at it.
        Some(false) => None,
        live => Some((since, live == Some(true))),
    }
}

/// Reads the pick for one run of `go`.
///
/// A project named outright is the owner's own word: it is started whatever
/// the rule says of it, and joins a sitting that is open - unless an
/// assistant is at work in it, which no word makes safe to walk into.
/// `force` passes over every project left unfinished, and only those - the
/// order of the rest is the rule's.
pub fn choose(queue: &Queue, named: Option<&str>, force: bool) -> Choice {
    let order = || queue.order.iter();
    if let Some(name) = named {
        if let Some(found) = order().find(|c| c.project == name) {
            if let Some((since, true)) = occupied(found) {
                return Choice::Busy {
                    project: found.project.clone(),
                    since,
                    live: true,
                };
            }
            return Choice::Start(Box::new(Target::of(found)));
        }
        let left = queue.left_out.iter().find(|l| l.project == name);
        return Choice::Start(Box::new(Target {
            project: name.to_string(),
            kind: Kind::Repo,
            version: None,
            title: None,
            alpha: None,
            reason: None,
            unfinished: None,
            moved: false,
            early: false,
            open: 0,
            blockers: left.iter().filter_map(|l| l.blocker.as_ref()).map(|b| b.id).collect(),
            why: left.map(|l| match &l.blocker {
                Some(blocker) => crate::queue::blocked(blocker),
                None => "left out of the order".to_string(),
            }),
        }));
    }

    let first = match force {
        true => order().find(|c| c.unfinished.is_none()),
        false => order().next(),
    };
    let Some(first) = first else {
        return Choice::Nothing(match (force, !queue.order.is_empty()) {
            (true, true) => "Nothing to go on to: every project in the order is unfinished.".to_string(),
            _ if queue.left_out.is_empty() => format!("Nothing to work on: no project is in the work. {ADD_ONE}"),
            _ => "Nothing to work on: every project is left out - `rigger queue` says why.".to_string(),
        });
    };
    if let Some((since, live)) = occupied(first) {
        return Choice::Busy {
            project: first.project.clone(),
            since,
            live,
        };
    }
    Choice::Start(Box::new(Target::of(first)))
}

/// The projects `--force` walks past to reach `target`.
pub fn passed_over(queue: &Queue, target: &Target) -> Vec<String> {
    queue
        .order
        .iter()
        .take_while(|c| c.project != target.project)
        .map(|c| c.project.clone())
        .collect()
}

/// The first message: one line, on purpose.
///
/// An assistant installed by npm is a batch file on Windows. A batch file
/// cannot be handed a line break in an argument, and Claude Code refuses to
/// start at all with its input piped, so the packet itself cannot travel
/// either way. It does not need to: the assistant reads it with its first
/// command, fresh, and this line only has to say what the sitting is for.
/// Commit subjects and stage titles stay out of it for the same reason: they
/// hold whatever their authors typed, and this passes through `cmd`.
pub fn first_message(target: &Target, tail: Option<&str>) -> String {
    let project = &target.project;
    let assembled = target.unfinished.as_ref().and_then(|u| u.assembled.as_ref());
    let order = match (&target.version, target.kind) {
        // A folder has no tags: what a turn there comes to is for its rules to say.
        (_, Kind::Folder) => format!("Work on {project}: one turn, one finished piece of work, as its rules say, without stopping to ask."),
        (Some(version), _) if assembled.is_some() => format!(
            "Work on {project}: every task of {version} is closed, so this turn makes its release - go through what was built once more, then one tag, without stopping to ask."
        ),
        (Some(version), _) if target.open > 0 && target.alpha.is_some() => format!(
            "Work on {project}: one theme - of its alpha {alpha}, or of {version} on the stable line when something is broken there or three small things have gathered - \
             closed and pushed with its checks green, without stopping to ask.",
            alpha = target.alpha.as_deref().unwrap_or_default(),
        ),
        (Some(version), _) if target.open > 0 => format!(
            "Work on {project}: one theme of {version} - a task of it, or the few that belong together - closed and pushed with its checks green, without stopping to ask. \
             If that closes the last task of {version}, this turn makes the release too."
        ),
        // Nothing to take it by.
        (Some(version), _) => format!("Work on {project}: take {version} to a release - one sitting, one tag, without stopping to ask."),
        (None, _) => {
            format!("Work on {project}: no stage is planned, so plan one and close its first theme - a task of it, or the few that belong together.")
        }
    };
    let unfinished = match target.unfinished.as_ref().map(Unfinished::left_over) {
        Some(parts) if !parts.is_empty() => format!(" It was left unfinished ({}): finish that first.", parts.join(", ")),
        _ => String::new(),
    };
    // By its id, for the same reason: what it says is in somebody's words.
    let stopped = match target.blockers.first() {
        Some(id) => format!(
            " Something out of its reach stopped it: before anything else read `rigger event {id}` and look whether it still does. \
             If it has gone, `rigger resolve {id}`; if it stands, `rigger resolve {id} --still` and stop there."
        ),
        None => String::new(),
    };
    // What moved it is in the owner's or a neighbour's words, which stay out of
    // this line, and `rigger queue` says them.
    // A neighbour's need that has not moved it yet is still its to take up.
    let moved = match (target.moved, target.early) {
        (true, true) => " It comes before its turn: `rigger queue` says why, and that comes first in this stage.",
        (true, false) => " Its neighbours left it something to take up: `rigger queue` says what, and that comes first in this stage.",
        (false, _) => "",
    };
    let tail = tail.unwrap_or_default();
    format!(
        "{order}{stopped}{unfinished}{moved}{tail} Read `rigger context {project}` and `rigger rules {project}` first: they give the stage, the gate and how the work is done here. \
         If something out of your reach stops the tag, record it with `rigger note {project} --kind blocker --waits-for service` - or `owner`, when only the owner can put it right - and stop; the queue goes on without it."
    )
}

/// What the screen says before the assistant starts.
pub fn before(target: &Target, program: &str, dir: &str) -> String {
    let stage = match (&target.version, &target.title) {
        (Some(version), Some(title)) => format!("  {version} · {title}"),
        (Some(version), None) => format!("  {version}"),
        (None, _) => String::new(),
    };
    let why = target.why.as_deref().map(|w| format!("  {w}\n")).unwrap_or_default();
    format!("Work on {}{stage}\n{why}Starting {program} in {dir}\n", target.project)
}

/// What the screen says after it stopped: how the turn went - what it shipped,
/// how many tasks it closed - and what comes next. Starting that is another
/// `go`: the owner sees each turn end.
pub fn after(target: &Target, shipped: Option<&str>, closed: usize, queue: &Queue) -> String {
    let project = target.project.as_str();
    let mut out = String::from("\n");
    let order = || queue.order.iter();
    if let Some(version) = shipped {
        out.push_str(&format!("{project} {version} went out.\n"));
    } else if closed > 0 {
        out.push_str(&format!("{project} closed {}.\n", plural(closed, "task", "tasks")));
    }
    if let Some(left) = order().find(|c| c.project == project && c.unfinished.is_some()) {
        out.push_str(&format!(
            "{project} is not finished: {}. `rigger go` comes back to it; `rigger go --force` goes past it.\n",
            crate::queue::unfinished_parts(left)
        ));
    } else if let Some(blocked) = queue.left_out.iter().find(|l| l.project == project).and_then(|l| l.blocker.as_ref()) {
        out.push_str(&format!(
            "{project} is blocked: {}. The queue goes on without it; `rigger resolve {}` puts it back.\n",
            blocked.head, blocked.id
        ));
    } else if shipped.is_none() && closed == 0 {
        out.push_str(&format!(
            "{project} closed no task, made no release and left nothing over: it is still its turn.\n"
        ));
    }
    match order().next() {
        Some(next) if next.project == project => {}
        Some(next) => out.push_str(&format!("Next: {} {} - `rigger go`\n", next.project, next.version)),
        None => out.push_str("Nothing comes next: `rigger queue` says why.\n"),
    }
    out
}

/// What the screen says when the next project has a sitting someone may be
/// at: `live` when something holds it now. A conversation holds its sitting
/// until it is closed, long after it has done what it was asked, so the way
/// past that one is to close it.
pub fn busy(project: &str, since: &str, live: bool, holder: Option<Holder>) -> String {
    match live {
        true if holder == Some(Holder::Conversation) => format!(
            "{project} is at work: a conversation open in its directory has held its sitting since {since}, and a second assistant in that tree \
             would write over it. Close that conversation if it is done, or go past it with `rigger go --force`."
        ),
        true => format!(
            "{project} is at work: an assistant has held its sitting since {since}, and a second one in that tree would write over it. \
             Let it finish, or go past it with `rigger go --force`."
        ),
        false => format!(
            "{project} has a sitting open since {since}. Finish it there, go back to it with `rigger go {project}`, or go past it with `rigger go --force`."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocker::{Blocker, WaitsFor};
    use crate::queue::{LeftOut, Note};

    fn candidate(project: &str, unfinished: Option<Unfinished>) -> Candidate {
        Candidate {
            project: project.to_string(),
            kind: Kind::Repo,
            weight: 2,
            reason: if unfinished.is_some() { Reason::Unfinished } else { Reason::Turn },
            version: "v0.2.0".to_string(),
            title: Some("Second".to_string()),
            unfinished,
            moved: Vec::new(),
            waited: 0,
            last_turn: None,
            waiting: 0,
            asked: 0,
            assembled: 0,
            gap_limit: 2,
            then: None,
            alpha: None,
            refactor: false,
            blockers: Vec::new(),
            since: None,
            turn_at: None,
            early: false,
            open: 3,
            share: 0,
        }
    }

    fn blocker(id: i64) -> Blocker {
        Blocker {
            id,
            head: "No signing key".to_string(),
            more: 0,
            since: "2026-11-05".to_string(),
            days: 4,
            waits_for: WaitsFor::Service,
            look_again: true,
        }
    }

    fn pick_of(order: Vec<Candidate>, left_out: Vec<LeftOut>) -> Queue {
        Queue {
            order,
            left_out,
            parted: Vec::new(),
            unread: Vec::new(),
        }
    }

    fn dirty() -> Unfinished {
        Unfinished {
            changed: 2,
            ..Unfinished::default()
        }
    }

    fn started(choice: Choice) -> Target {
        match choice {
            Choice::Start(target) => *target,
            other => panic!("expected a start, got {other:?}"),
        }
    }

    /// The owner's rule: while a tag is not out, the next project does not
    /// start. It comes back to the unfinished one, and only `--force` moves on.
    #[test]
    fn an_unfinished_project_comes_back_until_forced_past() {
        let pick = pick_of(
            vec![candidate("left", Some(dirty())), candidate("also", Some(dirty())), candidate("next", None)],
            vec![],
        );

        assert_eq!(started(choose(&pick, None, false)).project, "left");

        let forced = started(choose(&pick, None, true));
        assert_eq!(forced.project, "next");
        assert_eq!(passed_over(&pick, &forced), vec!["left", "also"]);
    }

    /// `--force` passes over what is unfinished, not over the order: with
    /// nothing unfinished it changes nothing.
    #[test]
    fn force_with_nothing_unfinished_takes_the_first() {
        let pick = pick_of(vec![candidate("first", None), candidate("second", None)], vec![]);
        assert_eq!(started(choose(&pick, None, true)).project, "first");
    }

    #[test]
    fn with_only_unfinished_projects_force_has_nowhere_to_go() {
        let pick = pick_of(vec![candidate("left", Some(dirty()))], vec![]);
        match choose(&pick, None, true) {
            Choice::Nothing(said) => assert!(said.contains("every project in the order is unfinished"), "{said}"),
            other => panic!("{other:?}"),
        }
    }

    /// A sitting left open may be someone at work: `go` starts nothing rather
    /// than put a second assistant in that tree - but the owner naming the
    /// project, or forcing past it, is the owner's word.
    #[test]
    fn an_open_sitting_is_not_walked_into() {
        let open = Unfinished {
            sitting: Some("2026-11-05T10:00:00Z".to_string()),
            ..Unfinished::default()
        };
        let pick = pick_of(vec![candidate("busy", Some(open)), candidate("next", None)], vec![]);

        match choose(&pick, None, false) {
            Choice::Busy { project, since, live } => {
                assert_eq!(project, "busy");
                assert!(!live);
                assert!(busy(&project, &since, live, None).contains("rigger go --force"));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(started(choose(&pick, Some("busy"), false)).project, "busy");
        assert_eq!(started(choose(&pick, None, true)).project, "next");
    }

    /// A sitting an assistant is at work in is not walked into even by name:
    /// the owner naming the project does not make two writers in one tree
    /// safe. `--force` still goes past it to the next.
    #[test]
    fn a_sitting_at_work_is_not_walked_into_even_by_name() {
        let live = Unfinished {
            sitting: Some("2026-11-08T10:20:00Z".to_string()),
            sitting_live: Some(true),
            ..Unfinished::default()
        };
        let pick = pick_of(vec![candidate("working", Some(live)), candidate("next", None)], vec![]);
        for named in [None, Some("working")] {
            match choose(&pick, named, false) {
                Choice::Busy { project, since, live } => {
                    assert_eq!(project, "working");
                    assert!(live, "{named:?}");
                    let said = busy(&project, &since, live, Some(Holder::Go));
                    assert!(said.contains("is at work"), "{said}");
                }
                other => panic!("{named:?}: {other:?}"),
            }
        }
        assert_eq!(started(choose(&pick, None, true)).project, "next");
    }

    /// A sitting whose holder has gone is work left unfinished, not someone at
    /// work: `go` comes back to it, and the assistant is told how it was left.
    #[test]
    fn a_sitting_whose_assistant_has_gone_is_taken_over() {
        let gone = Unfinished {
            sitting: Some("2026-11-08T10:20:00Z".to_string()),
            sitting_live: Some(false),
            ..Unfinished::default()
        };
        let pick = pick_of(vec![candidate("left", Some(gone)), candidate("next", None)], vec![]);
        let target = started(choose(&pick, None, false));
        assert_eq!(target.project, "left");
        let said = first_message(&target, None);
        assert!(said.contains("a sitting left open since 2026-11-08 by an assistant that has gone"), "{said}");
        assert!(said.contains("finish that first"), "{said}");
    }

    /// Named outright, a project the rule leaves out is still started: the
    /// way to work on a blocked one is to ask for it.
    #[test]
    fn a_project_named_outright_starts_though_left_out() {
        let pick = pick_of(
            vec![candidate("first", None)],
            vec![LeftOut {
                project: "bare".to_string(),
                why: crate::queue::Aside::Out,
                blocker: None,
            }],
        );
        let target = started(choose(&pick, Some("bare"), false));
        assert_eq!(target.project, "bare");
        assert_eq!(target.version, None);
        assert!(first_message(&target, None).contains("no stage is planned"), "{}", first_message(&target, None));
    }

    /// The whole of why this is one line: a line break cannot reach a batch
    /// file, and a quote or a percent sign is read by `cmd` on the way.
    /// What moved a project is told whatever else holds: a project both moved up
    /// and unfinished has to hear both, or what moved it is never done. The words
    /// stay out of the line itself, which passes through `cmd`.
    #[test]
    fn the_first_message_says_a_project_was_moved_up_whatever_else_holds() {
        let asked = Note {
            id: 1,
            head: "needed for Monday".to_string(),
            since: "2026-11-05".to_string(),
            by: None,
        };
        let mut moved = candidate("urgent", None);
        moved.reason = Reason::Moved;
        moved.moved = vec![asked.clone()];
        moved.early = true;
        let said = first_message(&Target::of(&moved), None);
        assert!(said.contains("It comes before its turn"), "{said}");
        assert!(!said.contains("needed for Monday"), "{said}");

        let mut both = candidate("urgent", Some(dirty()));
        both.moved = vec![asked.clone()];
        both.early = true;
        let said = first_message(&Target::of(&both), None);
        assert!(said.contains("It was left unfinished (2 changed files not committed)"), "{said}");
        assert!(said.contains("It comes before its turn"), "{said}");

        // In its own turn, what a neighbour did is still there to take up, and
        // it is not said to be early.
        let mut due = candidate("due", None);
        due.moved = vec![asked];
        let said = first_message(&Target::of(&due), None);
        assert!(said.contains("Its neighbours left it something to take up"), "{said}");
        assert!(!said.contains("It comes before its turn"), "{said}");

        let said = first_message(&Target::of(&candidate("plain", None)), None);
        assert!(!said.contains("It comes before its turn"), "{said}");
        assert!(!said.contains("to take up"), "{said}");
    }

    #[test]
    fn the_first_message_can_pass_through_a_batch_file() {
        let target = started(choose(&pick_of(vec![candidate("left", Some(dirty()))], vec![]), None, false));
        let message = first_message(&target, None);
        assert!(!message.contains(['\n', '\r', '"', '%']), "{message}");
        assert!(message.starts_with("Work on left: one theme of v0.2.0"), "{message}");
        assert!(
            message.contains("It was left unfinished (2 changed files not committed): finish that first."),
            "{message}"
        );
        assert!(message.contains("rigger context left"), "{message}");
        assert!(message.contains("--kind blocker --waits-for service"), "{message}");
        // Nothing from the title, which holds whatever its author typed.
        assert!(!message.contains("Second"), "{message}");
    }

    /// A turn is one theme, and the one that closes a version's last task makes
    /// its release: the message says which of the two this one is.
    #[test]
    fn the_first_message_says_what_one_turn_comes_to() {
        let said = |c: Candidate| first_message(&Target::of(&c), None);
        let midway = said(candidate("widget", None));
        assert!(midway.contains("one theme of v0.2.0"), "{midway}");
        assert!(
            midway.contains("If that closes the last task of v0.2.0, this turn makes the release too."),
            "{midway}"
        );

        let assembled = Unfinished {
            assembled: Some("v0.2.0".into()),
            ..Unfinished::default()
        };
        let mut whole = candidate("widget", Some(assembled.clone()));
        whole.open = 0;
        let message = said(whole);
        assert!(message.contains("every task of v0.2.0 is closed, so this turn makes its release"), "{message}");
        assert!(!message.contains("left unfinished"), "said twice: {message}");
        // What else it holds is still said.
        let mut dirty_too = candidate("widget", Some(Unfinished { changed: 2, ..assembled }));
        dirty_too.open = 0;
        let message = said(dirty_too);
        assert!(message.contains("It was left unfinished (2 changed files not committed): finish"), "{message}");

        // With an alpha beside it, the turn is the milestone's first.
        let mut two_lines = candidate("widget", None);
        two_lines.alpha = Some(crate::queue::Building {
            version: "v1.0.0".into(),
            title: Some("The window".into()),
            open: 4,
        });
        let message = said(two_lines);
        assert!(
            message.contains("one theme - of its alpha v1.0.0, or of v0.2.0 on the stable line when"),
            "{message}"
        );
        assert!(!message.contains("The window"), "{message}");

        let mut bare = candidate("widget", None);
        bare.open = 0;
        assert!(said(bare).contains("take v0.2.0 to a release - one sitting, one tag"));
        let mut unplanned = candidate("widget", None);
        unplanned.version = "unplanned".into();
        assert!(said(unplanned).contains("no stage is planned, so plan one"));
    }

    #[test]
    fn after_a_turn_that_closed_a_task_the_line_moves_on() {
        let target = started(choose(&pick_of(vec![candidate("done", None)], vec![]), None, false));
        let pick = pick_of(vec![candidate("next", None), candidate("done", None)], vec![]);
        let said = after(&target, None, 2, &pick);
        assert_eq!(said, "\ndone closed 2 tasks.\nNext: next v0.2.0 - `rigger go`\n");
    }

    #[test]
    fn after_a_release_the_screen_names_what_comes_next() {
        let target = started(choose(&pick_of(vec![candidate("done", None)], vec![]), None, false));
        let pick = pick_of(vec![candidate("next", None), candidate("done", None)], vec![]);
        let said = after(&target, Some("v0.2.0"), 1, &pick);
        assert!(said.contains("done v0.2.0 went out."), "{said}");
        assert!(said.contains("Next: next v0.2.0 - `rigger go`"), "{said}");
    }

    #[test]
    fn after_a_turn_left_unfinished_the_screen_says_it_comes_back() {
        let target = started(choose(&pick_of(vec![candidate("left", Some(dirty()))], vec![]), None, false));
        let pick = pick_of(vec![candidate("left", Some(dirty())), candidate("next", None)], vec![]);
        let said = after(&target, None, 0, &pick);
        assert!(said.contains("left is not finished: 2 changed files not committed."), "{said}");
        assert!(said.contains("rigger go --force"), "{said}");
        // It is still what comes next, so nothing else is announced as next.
        assert!(!said.contains("Next:"), "{said}");
    }

    #[test]
    fn after_a_blocker_the_screen_says_how_it_comes_back() {
        let target = started(choose(&pick_of(vec![candidate("stuck", None)], vec![]), None, false));
        let pick = pick_of(
            vec![candidate("next", None)],
            vec![LeftOut {
                project: "stuck".to_string(),
                why: crate::queue::Aside::Blocked,
                blocker: Some(blocker(9)),
            }],
        );
        let said = after(&target, None, 0, &pick);
        assert!(said.contains("stuck is blocked: No signing key."), "{said}");
        assert!(said.contains("rigger resolve 9"), "{said}");
        assert!(said.contains("Next: next v0.2.0"), "{said}");
    }

    /// The look comes before the stage, and by id: what stopped it is in
    /// somebody's words, which stay out of a command line.
    #[test]
    fn a_turn_on_what_a_service_stopped_begins_by_looking_again() {
        let mut stopped = candidate("stopped", None);
        stopped.blockers = vec![blocker(9)];
        let message = first_message(&started(choose(&pick_of(vec![stopped], vec![]), None, false)), None);
        assert!(message.contains("read `rigger event 9`"), "{message}");
        assert!(message.contains("`rigger resolve 9 --still`"), "{message}");
        assert!(!message.contains("No signing key"), "{message}");
        let clean = first_message(&started(choose(&pick_of(vec![candidate("clean", None)], vec![]), None, false)), None);
        assert!(!clean.contains("out of its reach"), "{clean}");
    }

    #[test]
    fn a_turn_that_changed_nothing_says_so() {
        let target = started(choose(&pick_of(vec![candidate("idle", None)], vec![]), None, false));
        let pick = pick_of(vec![candidate("next", None), candidate("idle", None)], vec![]);
        let said = after(&target, None, 0, &pick);
        assert!(
            said.contains("idle closed no task, made no release and left nothing over: it is still its turn."),
            "{said}"
        );
    }
}
