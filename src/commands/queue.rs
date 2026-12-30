//! `rigger go`, `queue`, `priority`, `tail`, `refactor`, `ideas` and `config`: whose turn it is, and the numbers that decide it.

use super::NO_PROJECT;
use anyhow::{Result, bail};
use std::path::Path;

use crate::checks;
use crate::cli::short_command_line;
use crate::commands::desk::{go_on_card, show_order};
use crate::commands::place::{self, Place};
use crate::commands::session::{close_forgotten, session_end, tell_kasl};
use crate::commands::{days_since_utc, open_project, plural, print_json, working_project};
use crate::config;
use crate::context;
use crate::db;
use crate::db::Db;
use crate::go;
use crate::hold;
use crate::hook::Closing;
use crate::open;
use crate::paths;
use crate::profile;
use crate::queue;
use crate::refactor;
use crate::rescue::Places;
use crate::tail;

/// What a turn should start with besides its stage: a refactoring, when it is
/// this project's, or the plan. One thing to a turn: a refactoring leaves the
/// plan for the turn after.
fn first_order(db: &Db, project: &db::Project) -> Result<Option<String>> {
    if let Some(order) = refactor::rota(db)?.order(&project.name) {
        return Ok(Some(order));
    }
    Ok(tail::of(db, project)?.order())
}

/// Starts the assistant on what comes next, and says how the turn went.
///
/// One turn, and then it stops: the next project is another `go`, so the
/// owner sees each one end before the next begins.
pub(crate) fn go_on(named: Option<&str>, force: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    if by_cards(&db, named)? {
        return go_on_card(named, force, json);
    }
    // A name that is no project is a typo, and must not read as "left out".
    if let Some(name) = named {
        working_project(&db, name)?;
    }
    // Usually a second or two, but a machine that has just woken has been seen
    // to take over a minute, and a silent command looks hung.
    if !json && std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        eprintln!("Reading git across the line...");
    }
    // A branch that went red since the last turn is the next turn.
    checks::look(&db, &db.projects()?, jiff::SignedDuration::from_hours(1))?;
    let chosen = queue::now(&db)?;
    let choice = go::choose(&chosen, named, force);

    // What would be started, and with what - the assistant is not started:
    // a program reading JSON is not a person about to work in a terminal.
    if json {
        let (program, _) = open::assistant();
        let start = match &choice {
            go::Choice::Start(target) => Some(target),
            _ => None,
        };
        return print_json(&serde_json::json!({
            "card": null,
            "project": start.map(|t| &t.project),
            "version": start.and_then(|t| t.version.as_ref()),
            "title": start.and_then(|t| t.title.as_ref()),
            "reason": start.and_then(|t| t.reason),
            "alpha": start.and_then(|t| t.alpha.as_ref()),
            "unfinished": start.and_then(|t| t.unfinished.as_ref()),
            "dir": start.map(|t| working_project(&db, &t.project).map(|p| p.path)).transpose()?,
            "program": program,
            "message": start.map(|t| {
                let order = open_project(&db, &t.project).ok().and_then(|p| first_order(&db, &p).ok()).flatten();
                go::first_message(t, order.as_deref())
            }),
            "passed_over": start.filter(|_| force && named.is_none()).map(|t| go::passed_over(&chosen, t)).unwrap_or_default(),
            "busy": match &choice {
                go::Choice::Busy { project, since, live } => {
                    Some(serde_json::json!({ "project": project, "since": since, "live": live, "holder": holder_of(&db, &open_project(&db, project)?.into())? }))
                }
                _ => None,
            },
            "nothing": match &choice {
                go::Choice::Nothing(said) => Some(said),
                _ => None,
            },
        }));
    }

    let target = match choice {
        go::Choice::Start(target) => target,
        go::Choice::Busy { project, since, live } => bail!("{}", go::busy(&project, &since, live, holder_of(&db, &open_project(&db, &project)?.into())?)),
        go::Choice::Nothing(said) => {
            println!("{said}");
            return Ok(());
        }
    };
    if !chosen.unread.is_empty() {
        eprintln!(
            "Git did not read for {}: what this knows of them is as of the last time it did.",
            chosen.unread.join(", ")
        );
    }

    let project = working_project(&db, &target.project)?;
    if !project.kind.has_a_place() {
        bail!("{} is a place the record keeps for itself: there is nothing to work in", project.name);
    }
    let dir = Path::new(&project.path);
    open::check_dir(dir)?;
    let program = open::ready()?;
    let message = go::first_message(&target, first_order(&db, &project)?.as_deref());
    if force && named.is_none() {
        let past = go::passed_over(&chosen, &target);
        if !past.is_empty() {
            println!("Going past {}.", past.join(", "));
        }
    }
    print!("{}", go::before(&target, &program, &project.path));

    let shipped_before = db.latest_delivery(project.id)?.map(|d| d.version);
    let Sat { code, began } = sit(&db, &project.clone().into(), dir, &message)?;
    let after = queue::now(&db)?;
    let shipped_now = db.latest_delivery(project.id)?.map(|d| d.version);
    let shipped = shipped_now.as_deref().filter(|_| shipped_now != shipped_before);
    print!("{}", go::after(&target, shipped, db.tasks_closed_since(project.id, &began)?, &after));
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

/// Whether what is asked is a matter of cards: one is named, or none is and the
/// work here is told by them.
fn by_cards(db: &Db, named: Option<&str>) -> Result<bool> {
    Ok(profile::at_a_desk()? || named.is_some_and(|name| place::named(db, name).is_ok_and(|place| place.card.is_some())))
}

/// Refuses what is said of a project's turn where the work goes by tickets:
/// there it would be taken down and change nothing.
pub(crate) fn projects_have_turns() -> Result<()> {
    if profile::at_a_desk()? {
        bail!("the work here goes by tickets, and a project has no turn: the ticket in hand comes first, and `rigger task open <KEY>` puts one there");
    }
    Ok(())
}

/// How a sitting ended: the code the assistant left with, and when it began.
pub(crate) struct Sat {
    pub(crate) code: i32,
    pub(crate) began: String,
}

/// Runs the assistant in a sitting on a project or a card, and closes it after.
pub(crate) fn sit(db: &Db, place: &Place, dir: &Path, message: &str) -> Result<Sat> {
    open::check_dir(dir)?;
    // Asked again here, whatever the queue said a moment ago: another
    // terminal may have started on it since, and a project named outright was
    // never asked at all.
    close_forgotten(db, place)?;
    let open = db.open_session(place.on())?;
    let presence = open.as_ref().map(|s| hold::presence(db.path(), s.id));
    if let (Some(open), Some(hold::Presence::Live)) = (&open, presence) {
        bail!("{}", go::busy(place.name(), &open.started_at, true, holder_of(db, place)?));
    }
    // The sitting is opened here rather than left to the assistant, and held
    // while the assistant runs, so that a second `go` in another terminal sees
    // someone at work from the first moment to the last. One whose holder has
    // gone is taken over: the work in it is this turn's to finish. One nothing
    // ever held belongs to whoever opened it, and is theirs to close.
    let joined = presence == Some(hold::Presence::Unknown);
    let (change, held) = match joined {
        true => (db.start_session(place.on(), &db::now())?.1, None),
        false => {
            // Held from its first moment: a conversation left open in this
            // directory takes a sitting it sees free, and would take this one.
            let opened = db.start_session_held(place.on(), &db::now(), |s| hold::take(db.path(), s.id, hold::Holder::Go));
            match (opened, db.open_session(place.on())?) {
                (Ok((_, change, held)), _) => (change, Some(held)),
                // Somebody was quicker, and is at work in it.
                (Err(_), Some(open)) if hold::presence(db.path(), open.id) == hold::Presence::Live => {
                    bail!("{}", go::busy(place.name(), &open.started_at, true, hold::holder(db.path(), open.id)))
                }
                (Err(e), _) => return Err(e),
            }
        }
    };
    tell_kasl(db, place, change)?;
    let began = db::now();
    let code = open::run(dir, message);
    // Let go before closing: the close of a held sitting is left to its
    // holder, and this is the holder.
    drop(held);
    if !joined {
        // Unless the assistant ended the sitting itself, this is where it ends:
        // the assistant has exited, and nobody is at it any more.
        session_end(Some(place.name()), None, None, None, Closing::Reminded, false)?;
    }
    Ok(Sat { code: code?, began })
}

/// What holds the open sitting on a project or a card, when something does.
pub(crate) fn holder_of(db: &Db, place: &Place) -> Result<Option<hold::Holder>> {
    Ok(db.open_session(place.on())?.and_then(|s| hold::holder(db.path(), s.id)))
}

/// What comes next, across the line.
pub(crate) fn show_queue(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    if by_cards(&db, project)? {
        return show_order(project, json);
    }
    let project = project.map(|name| open_project(&db, name)).transpose()?;
    let mut found = queue::now(&db)?;
    if let Some(project) = project {
        if !json {
            print!("{}", queue::place_of(&found, &project.name));
            return Ok(());
        }
        found.order.retain(|one| one.project == project.name);
        found.left_out.retain(|one| one.project == project.name);
    }
    if json {
        let mut found = serde_json::to_value(&found)?;
        found["desk"] = serde_json::Value::Null;
        return print_json(&found);
    }
    print!("{}", queue::render(&found));
    if ideas_due(&db)? {
        let open = db.open_ideas()?.len();
        println!(
            "\n{} wait{} for your answer - `rigger ideas`",
            plural(open, "big idea", "big ideas"),
            if open == 1 { "s" } else { "" }
        );
    }
    Ok(())
}

/// The queue played forward.
pub(crate) fn show_ahead(turns: usize, json: bool) -> Result<()> {
    projects_have_turns()?;
    let db = Db::current()?;
    let found = queue::now(&db)?;
    let mut plans = std::collections::HashMap::new();
    for project in db.projects()? {
        plans.insert(
            project.name.clone(),
            queue::Ahead {
                stages: db.planned_versions(project.id)?,
                floor: config::value(&db, Some(&project), config::TAIL_FLOOR)?,
            },
        );
    }
    let rota = refactor::rota(&db)?;
    let ahead = queue::ahead(&found, &plans, rota.next.as_deref(), turns);
    if json {
        return print_json(&serde_json::json!({ "ahead": ahead }));
    }
    print!("{}", queue::render_ahead(&ahead));
    if ahead.is_empty() {
        println!("Nothing in the queue.");
    }
    Ok(())
}

/// What `rigger` alone does: the queue, the one thing worth seeing without
/// asking. Before there is a record there is no queue, and what there is to
/// see is how to begin.
pub(crate) fn bare(json: bool) -> Result<()> {
    let path = paths::db_path()?;
    // A record gone from beside its copies was here, and that is said there.
    if path.is_file() || Places::of(&path).count() > 0 {
        return show_queue(None, json);
    }
    short_command_line().print_help()?;
    println!(
        "\nThere is no record on this computer yet:\n  \
         rigger init                  makes one\n  \
         rigger project add <PATH>    puts a project into it\n  \
         rigger adopt <ROOT>          puts in every repository of a folder"
    );
    Ok(())
}

/// Puts a project first until its next release. An event rather than a field:
/// it stays in the record with its reason, and being settled by a release
/// needs nobody to remember it.
pub(crate) fn queue_first(project: &str, why: Option<&str>, json: bool) -> Result<()> {
    projects_have_turns()?;
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    if !project.kind.has_a_place() {
        bail!("{} is a place the record keeps for itself: it has no turn to move", project.name);
    }
    let why = why.map(str::trim).filter(|w| !w.is_empty()).unwrap_or("the owner put it first");
    db.record_event(project.id, "moved", why, &db::now(), "owner")?;
    if json {
        return show_queue(None, true);
    }
    println!("{} comes first until its next release: {why}", project.name);
    Ok(())
}

/// Puts a project back in its turn.
pub(crate) fn queue_back(project: &str, json: bool) -> Result<()> {
    projects_have_turns()?;
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let settled = queue::settled_by(&db, &project)?;
    let open = db.moves(project.id, settled.as_deref())?;
    for moved in &open {
        db.resolve_event(moved.id, None, false)?;
    }
    if json {
        return show_queue(None, true);
    }
    // What its neighbours need of it is not the owner's to take back.
    let found = queue::choose(&queue::gather(&db)?);
    let left = found.order.iter().find(|c| c.project == project.name);
    let name = &project.name;
    match left {
        Some(c) if c.early => println!("{name} stays {}. Its next release settles that.", queue::moved_up(&c.moved)),
        Some(c) if !c.moved.is_empty() => match open.is_empty() {
            true => println!("{name} was not moved up: it is in its turn already - {}.", queue::moves_once_due(c)),
            false => println!("{name} is back in its turn - {}.", queue::moves_once_due(c)),
        },
        _ if open.is_empty() => println!("{name} was not moved up: it is in its turn already."),
        _ => println!("{name} is back in its turn."),
    }
    Ok(())
}

/// Shows the weights, or changes one.
pub(crate) fn priority(name: Option<&str>, change: Option<&str>, json: bool) -> Result<()> {
    projects_have_turns()?;
    let db = Db::current()?;
    let Some(name) = name else {
        return show_weights(&db, json);
    };
    let mut project = working_project(&db, name)?;
    if !project.kind.has_a_place() {
        bail!("{} is a place the record keeps for itself: it has no turn", project.name);
    }
    if let Some(change) = change {
        project.weight = queue::changed_weight(project.weight, change)?;
        db.set_weight(project.id, project.weight)?;
    }
    if json {
        return print_json(&serde_json::json!({ "project": project.name, "weight": project.weight }));
    }
    match project.weight {
        0 => println!("{} has weight 0: out of the queue, worked on when asked", project.name),
        weight => println!("{} has weight {weight}", project.name),
    }
    Ok(())
}

/// Every project's weight, heaviest first, with the share of the turns it means.
fn show_weights(db: &Db, json: bool) -> Result<()> {
    let mut projects: Vec<db::Project> = db.projects()?.into_iter().filter(|p| p.kind.has_a_place()).collect();
    projects.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.name.cmp(&b.name)));
    if json {
        let weights: Vec<serde_json::Value> = projects.iter().map(|p| serde_json::json!({ "project": p.name, "weight": p.weight })).collect();
        return print_json(&serde_json::json!({ "weights": weights }));
    }
    let total: u32 = projects.iter().map(|p| p.weight).sum();
    let name = projects.iter().map(|p| p.name.chars().count()).max().unwrap_or(0);
    for project in &projects {
        let turns = match (project.weight, total) {
            (0, _) | (_, 0) => "out of the queue".to_string(),
            (weight, _) => format!("{weight} turn{} in every {total}", if weight == 1 { "" } else { "s" }),
        };
        println!("{:<name$}  {:>2}  {turns}", project.name, project.weight);
    }
    Ok(())
}

/// Whose turn it is to be refactored.
pub(crate) fn show_refactor(json: bool) -> Result<()> {
    let db = Db::current()?;
    let rota = refactor::rota(&db)?;
    if json {
        return print_json(&rota);
    }
    print!("{}", rota.render());
    Ok(())
}

/// Says a project was refactored.
pub(crate) fn refactor_done(project: &str, text: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    refactor::done(&db, &project, text)?;
    if json {
        return show_refactor(true);
    }
    println!("{} starts counting again.", project.name);
    Ok(())
}

/// How a plan is grown, with the name of the one it is read for in its
/// commands: they are typed from here.
pub(crate) fn tail_ritual(project: Option<&str>, json: bool) -> Result<()> {
    let ritual = match project {
        Some(name) => tail::RITUAL.replace("<project>", &working_project(&Db::current()?, name)?.name),
        None => tail::RITUAL.to_string(),
    };
    if json {
        return print_json(&serde_json::json!({ "ritual": ritual }));
    }
    print!("{ritual}");
    Ok(())
}

/// How much of each plan is left.
pub(crate) fn show_tail(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let projects = match project {
        Some(name) => vec![working_project(&db, name)?],
        None => db.projects()?.into_iter().filter(|p| p.kind.has_a_place()).collect(),
    };
    let tails = projects.iter().map(|p| tail::of(&db, p)).collect::<Result<Vec<_>>>()?;
    if json {
        return print_json(&serde_json::json!({ "tails": tails }));
    }
    if tails.is_empty() {
        println!("{NO_PROJECT}");
    }
    let name = tails.iter().map(|t| t.project.chars().count()).max().unwrap_or(0);
    for item in &tails {
        println!("{:<name$}  {}", item.project, item.line());
    }
    Ok(())
}

/// Says the plan has been gone through.
pub(crate) fn tail_done(project: &str, text: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    db.record_event(project.id, "tail", text, &db::now(), "assistant")?;
    let now = tail::of(&db, &project)?;
    if json {
        return print_json(&now);
    }
    println!("{}: {}", project.name, now.line());
    Ok(())
}

/// Whether the owner should be asked about the big ideas now: there are some, and
/// it has been long enough since the last time.
fn ideas_due(db: &Db) -> Result<bool> {
    if db.open_ideas()?.is_empty() {
        return Ok(false);
    }
    let every = config::value(db, None, config::IDEAS_EVERY_DAYS)?;
    Ok(match db.setting("ideas.asked_at")? {
        Some(at) => days_since_utc(&at).is_none_or(|days| days >= every),
        None => true,
    })
}

/// The big ideas waiting for an answer, across the line.
pub(crate) fn show_ideas(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = project.map(|name| open_project(&db, name)).transpose()?;
    let mut ideas = db.open_ideas()?;
    if let Some(project) = &project {
        ideas.retain(|idea| idea.project == project.name);
    }
    let due = ideas_due(&db)?;
    if json {
        return print_json(&serde_json::json!({ "ideas": ideas, "due": due, "asked_at": db.setting("ideas.asked_at")? }));
    }
    if ideas.is_empty() {
        match &project {
            Some(project) => println!("No big ideas for {} wait for an answer.", project.name),
            None => println!("No big ideas wait for an answer."),
        }
        return Ok(());
    }
    println!(
        "{} wait{}",
        plural(ideas.len(), "big idea", "big ideas"),
        if ideas.len() == 1 { "s" } else { "" }
    );
    for idea in &ideas {
        println!("  {} [{}] {}  {}", idea.project, idea.id, idea.date, context::headline(&idea.body));
    }
    if due {
        println!(
            "\nTime to ask: have your assistant put them in one questionnaire, then `rigger ideas take <id>` or `drop <id>` each, and `rigger ideas asked`."
        );
    }
    Ok(())
}

pub(crate) fn idea_add(project: &str, text: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    db.record_event(project.id, "idea", text, &db::now(), "assistant")?;
    if json {
        return show_ideas(None, true);
    }
    println!("Raised a big idea for {}: it waits for the next questionnaire.", project.name);
    Ok(())
}

pub(crate) fn idea_answer(id: i64, take: bool, note: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = db.project_of_event(id)?;
    project.ensure_working()?;
    let body = db.answer_idea(&project, id, take, note)?;
    if json {
        return show_ideas(None, true);
    }
    let first = body.lines().next().unwrap_or(&body);
    match take {
        true => println!("Taken [{id}]: {first}\n  it joins {}'s wishes, to be given a place in the plan", project.name),
        false => println!("Declined [{id}]: {first}"),
    }
    Ok(())
}

pub(crate) fn ideas_asked(json: bool) -> Result<()> {
    let db = Db::current()?;
    db.set_setting("ideas.asked_at", Some(&db::now()))?;
    if json {
        return show_ideas(None, true);
    }
    let every = config::value(&db, None, config::IDEAS_EVERY_DAYS)?;
    println!(
        "Noted: the owner has been asked. The next questionnaire comes in {}.",
        plural(every.max(0) as usize, "day", "days")
    );
    Ok(())
}

/// Shows the settings, or changes one.
pub(crate) fn config_command(key: Option<&str>, value: Option<i64>, project: Option<&str>, clear: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = project.map(|name| working_project(&db, name)).transpose()?;
    if let Some(key) = key
        && (value.is_some() || clear)
    {
        config::set(&db, project.as_ref(), key, value)?;
    } else if key.is_some() || project.is_some() {
        // Reading one is checked here: a key mistyped must not look like an unset one.
        if let Some(key) = key {
            config::value(&db, project.as_ref(), key)?;
        }
    }
    let standing: Vec<config::Standing> = config::standing(&db)?.into_iter().filter(|s| key.is_none_or(|k| k == s.key)).collect();
    if json {
        return print_json(&serde_json::json!({ "settings": standing }));
    }
    let width = standing.iter().map(|s| s.key.len()).max().unwrap_or(0);
    for item in &standing {
        let changed = if item.value == item.default {
            String::new()
        } else {
            format!(" (default {})", item.default)
        };
        println!("{:<width$}  {}{changed}  {}", item.key, item.value, item.about);
        for own in &item.projects {
            println!("{:<width$}  {} for {}", "", own.value, own.project);
        }
    }
    Ok(())
}
