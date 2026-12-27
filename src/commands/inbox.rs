//! `rigger inbox` and `rigger digest`: what waits for the owner, and what moved lately.

use anyhow::{Context, Result};
use serde::Serialize;
use std::path::Path;

use crate::blocker::age_marked;
use crate::commands::ask::ask_lines;
use crate::commands::task::card_of;
use crate::commands::{days_since_utc, open_project, plural, print_json};
use crate::db;
use crate::db::Db;
use crate::kasl;
use crate::owner;
use crate::paint;
use crate::paths;
use crate::profile;

/// What waits for the owner: the document `inbox --json` prints.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Inbox {
    /// What only the owner can put right, and holds a tag until they do: ahead
    /// of the questions, which by the line's rules hold nothing up.
    pub blocked: Vec<db::HeldTag>,
    /// The questions, by what they ask of the owner - a choice is made in a
    /// minute and a week of use is not - and oldest first within a project.
    pub waiting: Vec<db::Waiting>,
    /// The ones the owner put off: still open, and out of sight until their day.
    pub put_off: Vec<db::Waiting>,
    /// One answer that settles several projects.
    pub shared: Vec<owner::Shared>,
    /// The orders neighbours have placed. Not questions - nobody is being
    /// asked to decide anything - but the inbox is where the owner looks for
    /// what is waiting.
    pub asked_by_neighbours: Vec<db::AskedOf>,
    /// The tickets taken in kasl that have no card; none when kasl was not
    /// asked, or could not answer.
    pub taken_without_card: Option<Vec<TakenTicket>>,
    /// Why kasl did not answer.
    pub kasl_said: Option<String>,
}

/// Gathers what waits, of one project or of every one.
pub fn gather(db: &Db, project: Option<&str>) -> Result<Inbox> {
    let of = |name: &str| project.is_none_or(|p| p == name);
    let (put_off, mut waiting): (Vec<_>, Vec<_>) = db
        .open_questions()?
        .into_iter()
        .filter(|q| of(&q.project))
        .partition(|q| q.ask.put_off_until.is_some());
    waiting.sort_by_key(|q| q.ask.kind);
    let (taken_without_card, kasl_said) = match project {
        Some(_) => (None, None),
        None => match taken_without_card(db)? {
            Taken::NotAsked => (None, None),
            Taken::Read(issues) => (Some(issues.iter().map(TakenTicket::from).collect()), None),
            Taken::Refused(why) => (None, Some(why)),
        },
    };
    Ok(Inbox {
        blocked: db.blocked_on_owner()?.into_iter().filter(|b| of(&b.project)).collect(),
        shared: owner::shared_subjects(&waiting),
        waiting,
        put_off,
        asked_by_neighbours: db.all_asked_wishes()?.into_iter().filter(|a| of(&a.project)).collect(),
        taken_without_card,
        kasl_said,
    })
}

/// What waits for the owner, gathered from every project.
pub(crate) fn inbox(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    if let Some(name) = project {
        open_project(&db, name)?;
    }
    let found = gather(&db, project)?;
    if json {
        return print_json(&found);
    }
    let ticket_line = taken_line(&found);
    let Inbox {
        blocked,
        waiting,
        put_off,
        shared,
        asked_by_neighbours: asked,
        ..
    } = found;

    print_blocked(&blocked);
    if waiting.is_empty() && asked.is_empty() {
        match (&ticket_line, project) {
            (Some(line), _) => println!("{line}"),
            _ if !blocked.is_empty() => {}
            (None, Some(name)) => println!("{name} is waiting on nothing."),
            (None, None) => println!("Nothing is waiting on you."),
        }
        print_put_off(&put_off);
        return Ok(());
    }

    let projects: std::collections::BTreeSet<&str> = waiting.iter().map(|q| q.project.as_str()).collect();
    if waiting.is_empty() {
        print_asked(&asked, project.is_some());
        print_tickets_line(ticket_line.as_deref());
        print_put_off(&put_off);
        return Ok(());
    }
    let late = waiting.iter().filter(|q| q.overdue).count();
    let late = match late {
        0 => String::new(),
        n => format!(", {}", paint::red(&format!("{n} overdue"))),
    };
    match project {
        Some(_) => println!(
            "{}{late}
",
            plural(waiting.len(), "question", "questions")
        ),
        None => println!(
            "{} in {}{late}
",
            plural(waiting.len(), "question", "questions"),
            plural(projects.len(), "project", "projects")
        ),
    }

    // One kind alone needs no heading to be told from the others.
    let headed = waiting.iter().any(|q| q.ask.kind != waiting[0].ask.kind) || waiting[0].ask.kind != db::AskKind::Decide;
    let mut last: Option<(db::AskKind, &str)> = None;
    for question in &waiting {
        let kind = question.ask.kind;
        if headed && last.is_none_or(|(of, _)| of != kind) {
            if last.is_some() {
                println!();
            }
            println!("{}", kind.heading());
        }
        let name = match last == Some((kind, question.project.as_str())) {
            true => "",
            false => question.project.as_str(),
        };
        last = Some((kind, &question.project));
        println!(
            "{name:<12} [{:>3}] {}  {}{}",
            question.id,
            question.date,
            question.said.subject,
            due_mark(question)
        );
        for line in ask_lines(&question.ask) {
            println!("{:<18} {line}", "");
        }
        if let Some(url) = &question.url {
            println!("{:<18} {url}", "");
        }
    }

    // One answer that settles three projects is the most valuable thing on
    // this screen, and without saying so it looks like three separate jobs.
    if !shared.is_empty() {
        println!(
            "
Asked by several projects - one answer settles each group:"
        );
        for group in &shared {
            println!("  {} — {}", group.subject, group.projects.join(", "));
        }
    }
    print_asked(&asked, project.is_some());
    print_tickets_line(ticket_line.as_deref());
    print_put_off(&put_off);
    println!(
        "
Answer one with: rigger resolve <id> \"<answer>\"{}{}",
        match waiting.iter().any(|q| !q.ask.options.is_empty()) {
            true => ", or --option <n>",
            false => "",
        },
        // Only a mockup has an address to show.
        match waiting.iter().any(|q| q.url.is_some()) {
            true => ", or --approve for a mockup",
            false => "",
        }
    );
    Ok(())
}

/// How many questions the owner put off, and when the first of them is back.
fn print_put_off(put_off: &[db::Waiting]) {
    if let Some(first) = put_off.iter().filter_map(|q| q.ask.put_off_until.as_deref()).min() {
        println!("\n{} put off, the first back {first}", plural(put_off.len(), "question", "questions"));
    }
}

/// What waits for the owner and holds a tag, longest first.
fn print_blocked(blocked: &[db::HeldTag]) {
    if blocked.is_empty() {
        return;
    }
    println!(
        "{} for you, and the {} with {}\n",
        match blocked.len() {
            1 => "1 blocker waits".to_string(),
            n => format!("{n} blockers wait"),
        },
        if blocked.len() == 1 { "tag" } else { "tags" },
        if blocked.len() == 1 { "it" } else { "them" }
    );
    for item in blocked {
        let holds = item.holds.as_deref().map(|tag| format!(", holds {tag}")).unwrap_or_default();
        println!(
            "{:<12} [{:>3}] {}  {}  {}{holds}",
            item.project,
            item.id,
            item.date,
            item.said.subject,
            age_marked(item.days)
        );
    }
    println!("\nClear one once it is done: rigger resolve <id>\n");
}

/// What kasl's inbox puts on the owner's screen: the tickets taken there
/// that have no card yet.
///
/// Asked only in a ticket profile, where tickets are the work, and only for
/// the whole inbox: a ticket is the desk's, not one project's. kasl is not
/// needed for the questions, so a kasl that is not here is silence, and one
/// that cannot answer is a line - never the inbox failing.
enum Taken {
    NotAsked,
    Read(Vec<kasl::Issue>),
    Refused(String),
}

fn taken_without_card(db: &Db) -> Result<Taken> {
    let config = profile::Config::load()?;
    if config.current()?.1.kind != profile::Kind::Tickets {
        return Ok(Taken::NotAsked);
    }
    let issues = match kasl::inbox() {
        kasl::Inbox::Read(issues) => issues,
        kasl::Inbox::Absent => return Ok(Taken::NotAsked),
        kasl::Inbox::Refused(why) => return Ok(Taken::Refused(why)),
    };
    let cards = db.cards(None)?;
    let mut taken: Vec<kasl::Issue> = issues
        .into_iter()
        .filter(|i| i.taken_at.is_some() && !i.is_gone() && !i.is_asleep() && card_of(&cards, i).is_none())
        .collect();
    // Taken longest ago first: that is the one that has gone without a card
    // the longest.
    taken.sort_by(|a, b| a.taken_at.cmp(&b.taken_at).then_with(|| a.key.cmp(&b.key)));
    Ok(Taken::Read(taken))
}

/// A ticket taken in kasl without a card.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TakenTicket {
    pub key: String,
    pub summary: String,
    pub status: Option<String>,
    pub taken_at: Option<String>,
}

impl From<&kasl::Issue> for TakenTicket {
    fn from(issue: &kasl::Issue) -> TakenTicket {
        TakenTicket {
            key: issue.key.clone(),
            summary: issue.summary.clone(),
            status: issue.status.clone(),
            taken_at: issue.taken_at.clone(),
        }
    }
}

/// How many taken tickets the inbox names before it counts the rest.
const TAKEN_NAMED: usize = 5;

/// The tickets taken in kasl without a card, in one line; nothing when
/// there are none or kasl was not asked.
fn taken_line(found: &Inbox) -> Option<String> {
    if let Some(why) = &found.kasl_said {
        return Some(format!("kasl did not list its inbox ({why}): the tickets taken there are not counted"));
    }
    let tickets = found.taken_without_card.as_ref().filter(|t| !t.is_empty())?;
    let named = tickets.iter().take(TAKEN_NAMED).map(|t| t.key.as_str()).collect::<Vec<_>>().join(", ");
    let more = match tickets.len().saturating_sub(TAKEN_NAMED) {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    Some(format!(
        "{} taken in kasl {} no card: {named}{more} - rigger task incoming",
        plural(tickets.len(), "ticket", "tickets"),
        if tickets.len() == 1 { "has" } else { "have" }
    ))
}

fn print_tickets_line(line: Option<&str>) {
    if let Some(line) = line {
        println!();
        println!("{line}");
    }
}

/// What a question's day says, as the tail of its line.
///
/// A question past its day is written out as overdue and, for a person at a
/// terminal, in red - the words carry it for a pipe, the colour for an eye
/// scanning a list of forty lines that otherwise all look the same.
fn due_mark(question: &db::Waiting) -> String {
    match (&question.due, question.overdue) {
        (Some(due), true) => format!("  {}", paint::red(&format!("overdue since {due}"))),
        (Some(due), false) => format!("  due {due}"),
        (None, _) => String::new(),
    }
}

/// The orders neighbours have placed, as their own group.
///
/// These are not questions and the owner is not being asked to decide
/// anything: they are work one product is waiting on another to do. They
/// belong on this screen because it is where the owner looks for what is
/// waiting - and apart from the questions because the two are answered in
/// entirely different ways.
fn print_asked(asked: &[db::AskedOf], one_project: bool) {
    if asked.is_empty() {
        return;
    }
    println!();
    println!("Neighbours are asking for:");
    let mut last: Option<&str> = None;
    for wish in asked {
        // Grouped by the project being asked, like the questions above, so
        // that one product's orders read as one list.
        let name = match (one_project, last == Some(wish.project.as_str())) {
            (true, _) | (_, true) => String::new(),
            _ => wish.project.clone(),
        };
        last = Some(&wish.project);
        println!("{name:<12} [{:>3}] {}  {} — {}", wish.id, wish.date, wish.said.subject, wish.asked_by);
    }
    println!();
    println!("Sort one with: rigger resolve <id>");
}

/// What moved lately, per project.
pub(crate) fn digest(project: Option<&str>, since: &str, md: Option<&Path>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let days = parse_days(since)?;
    let from = day_before(days);

    let projects = match project {
        Some(name) => vec![open_project(&db, name)?],
        None => db.projects()?,
    };

    let mut reports = Vec::new();
    for project in &projects {
        let facts = db.digest(project.id, &from)?;
        let next = db
            .plan_now(project.id)?
            .next_out()
            .map(|s| crate::context::named(&s.version, s.title.as_deref()));
        let quiet = db.last_event_at(project.id)?.as_deref().and_then(days_since_utc);
        let lines = owner::digest_lines(&facts, next.as_deref(), quiet);
        reports.push((project.name.clone(), facts, next, lines));
    }

    let mut written = None;
    if let Some(path) = md {
        let listed: Vec<(String, Vec<String>)> = reports
            .iter()
            .filter(|(_, facts, _, _)| project.is_some() || !facts.shipped.is_empty() || facts.decisions + facts.findings + facts.changes > 0)
            .map(|(name, _, _, lines)| (name.clone(), lines.clone()))
            .collect();
        let quiet: Vec<String> = match project {
            Some(_) => Vec::new(),
            None => reports
                .iter()
                .filter(|(name, _, _, _)| !listed.iter().any(|(listed, _)| listed == name))
                .map(|(name, _, _, _)| name.clone())
                .collect(),
        };
        let block = owner::digest_markdown(&from, &listed, &quiet);
        let change = owner::write_block(path, &block)?;
        if !json {
            match change {
                db::Change::Added => println!("Added the digest since {from} to {}", path.display()),
                db::Change::Updated => println!("Replaced the digest in {} with the one since {from}", path.display()),
                db::Change::Unchanged => println!("{} already holds this digest", path.display()),
            }
            return Ok(());
        }
        written = Some(serde_json::json!({ "path": path, "changed": change != db::Change::Unchanged }));
    }

    if json {
        let payload: Vec<_> = reports
            .iter()
            .map(|(name, facts, next, lines)| serde_json::json!({ "project": name, "facts": facts, "next": next, "lines": lines }))
            .collect();
        let mut answer = serde_json::json!({ "since": from, "projects": payload });
        // The note written, when the digest went into one.
        if let Some(note) = written {
            answer["note"] = note;
        }
        println!("{}", serde_json::to_string_pretty(&answer)?);
        return Ok(());
    }

    println!(
        "Since {from}
"
    );

    // A project with nothing but its next stage to report has not moved:
    // naming it in one line beats five lines that say nothing happened.
    //
    let (moved, still): (Vec<_>, Vec<_>) = reports
        .iter()
        .partition(|(_, facts, _, _)| !facts.shipped.is_empty() || facts.decisions + facts.findings + facts.changes > 0);

    let listed = if project.is_some() {
        reports.iter().collect::<Vec<_>>()
    } else {
        moved.clone()
    };
    for (name, _, _, lines) in &listed {
        println!("{name}");
        for line in lines.iter() {
            println!("  {line}");
        }
    }
    if listed.is_empty() {
        println!("Nothing moved.");
    }
    if project.is_none() && !still.is_empty() {
        let names: Vec<&str> = still.iter().map(|(name, _, _, _)| name.as_str()).collect();
        println!(
            "
Quiet: {}",
            names.join(", ")
        );
    }
    Ok(())
}

/// `7d`, `30d`, or a bare number of days.
fn parse_days(since: &str) -> Result<i64> {
    let digits = since.trim().trim_end_matches(['d', 'D']);
    digits
        .parse::<i64>()
        .ok()
        .filter(|d| *d >= 0)
        .with_context(|| format!("{since:?} is not a number of days; write it as `7d` or `30`"))
}

/// The day `days` before today, in UTC.
fn day_before(days: i64) -> String {
    let seconds = jiff::Timestamp::now().as_second() - days * 86_400;
    jiff::Timestamp::from_second(seconds)
        .map(|t| t.to_string().split('T').next().unwrap_or_default().to_string())
        .unwrap_or_default()
}
