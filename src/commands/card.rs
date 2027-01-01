//! A task card's screen: what it is, what moved on it, what its tray holds - shared by `task show`, `task context` and the MCP server.

use anyhow::Result;

use crate::activity;
use crate::card;
use crate::commands::plural;
use crate::context;
use crate::copies;
use crate::db;
use crate::db::Db;
use crate::handoff;
use crate::kasl;
use crate::tray;

/// A tray in half a line: the form, what waits, what was sorted.
pub(crate) fn tray_state(tray: &tray::Tray) -> String {
    let mut parts = vec![if tray.form.filled { "the form filled" } else { "the form blank" }.to_string()];
    parts.push(match tray.files.len() {
        0 => "nothing waiting".to_string(),
        n => format!("{} waiting", plural(n, "file", "files")),
    });
    if let Some(last) = tray.sorted.last() {
        parts.push(format!("sorted {}", last.day));
    }
    parts.join(", ")
}

/// Whole days since a card last moved in any repository: the newest of its
/// commits and branch tips. `None` when git has said nothing about it.
pub(crate) fn idle_days(activity: &[card::Activity]) -> Option<i64> {
    activity
        .iter()
        .filter_map(|a| a.last_commit.as_ref())
        .map(|c| c.at.as_str())
        .max()
        .and_then(activity::days_since)
}

pub(crate) fn describe_idle(days: i64) -> String {
    match days {
        0 => "moved today".to_string(),
        1 => "1 day without movement".to_string(),
        n => format!("{n} days without movement"),
    }
}

/// A card's activity, a line per repository and one per branch.
pub(crate) fn activity_lines(activity: &[card::Activity]) -> Vec<String> {
    let mut out = Vec::new();
    for a in activity {
        let mut line = a.project.clone();
        if a.commits > 0 {
            let plural = if a.commits == 1 { "commit names" } else { "commits name" };
            line.push_str(&format!(" - {} {plural} it", a.commits));
        }
        if let Some(last) = &a.last_commit {
            let short: String = last.hash.chars().take(8).collect();
            line.push_str(&format!("; last {} {short} {}", crate::db::day_of(&last.at), last.subject));
        }
        out.push(line);
        for b in &a.branches {
            let place = b.remote.as_deref().map(|r| format!(" (only on {r})")).unwrap_or_default();
            let tip = match b.empty {
                true => "nothing of its own yet".to_string(),
                false => format!("tip {}", crate::db::day_of(&b.tip_at)),
            };
            out.push(format!("  branch {}{place}, {tip}", b.name));
        }
    }
    out
}

/// The packet a task starts from: what it is, where it is worked, and
/// everything written against it, by kind, newest first.
pub(crate) fn render_card(db: &Db, card: &card::Card, budget: usize) -> Result<String> {
    let links = db.card_links(card.id)?;
    let events = db.task_events(card.id)?;
    let mut out = format!("# {} · {}\n\n", card.key, card.title);
    out.push_str(&format!("Status: {}", card.status));
    if let Some(day) = &card.snoozed_until {
        out.push_str(&format!(" · asleep until {day}"));
    }
    if card.woke.is_some() {
        out.push_str(&format!(" · {}", context::BACK));
    }
    if !card.aliases.is_empty() {
        out.push_str(&format!(" · also {}", card.aliases.join(", ")));
    }
    out.push('\n');
    for missed in copies::missed(db)? {
        out.push_str(&format!("No copy {}\n", missed.line()));
    }
    if let Some(summary) = &card.summary {
        out.push_str(&format!("\n{summary}\n"));
    }
    if let Some(ticket) = kasl::ticket_of(card, &kasl::inbox()) {
        out.push_str("\n## Ticket\n");
        let facts = ticket.facts();
        if !facts.is_empty() {
            out.push_str(&format!("{facts}\n"));
        }
        if let Some(url) = &ticket.url {
            out.push_str(&format!("{url}\n"));
        }
    }
    if !links.is_empty() {
        out.push_str("\n## Worked in\n");
        for link in &links {
            let branch = link.branch.as_deref().map(|b| format!(" on `{b}`")).unwrap_or_default();
            let role = link.role.as_deref().map(|r| format!(" - {r}")).unwrap_or_default();
            out.push_str(&format!("- {} ({}){branch}{role}\n", link.project, link.path));
        }
    }
    let activity = db.card_activity(card.id)?;
    if !activity.is_empty() {
        out.push_str("\n## In git\n");
        for line in activity_lines(&activity) {
            let depth = line.len() - line.trim_start().len();
            out.push_str(&format!("{:depth$}- {}\n", "", line.trim_start()));
        }
        if let Some(days) = idle_days(&activity) {
            out.push_str(&format!("- {}\n", describe_idle(days)));
        }
    }
    let tray_dir = tray::locate(&tray::root()?, card)?;
    if let Some(tray) = tray::read(&tray_dir)? {
        out.push_str(&tray_section(&tray));
    }
    let handoffs = handoff_lines(&handoff::list(&tray_dir)?);
    if !handoffs.is_empty() {
        out.push_str("\n## Handed over\n");
        for line in handoffs {
            out.push_str(&format!("- {line}\n"));
        }
    }
    if let Some(next) = events.iter().rev().find(|e| e.kind == "next") {
        out.push_str(&format!("\n## Next step\n{}\n", next.body.trim()));
    }
    // Newest first within a kind, and the kinds in the order a session
    // reads them: what was decided, what was found, what bit, what is
    // planned, what changed.
    let sections = [
        ("decision", "Decisions"),
        ("finding", "Findings"),
        ("pitfall", "Pitfalls"),
        ("plan", "Plan"),
        ("change", "Changes"),
        ("question", "Waiting for the owner"),
    ];
    let mut left_out = 0usize;
    for (kind, heading) in sections {
        let mut items: Vec<&db::RecentEvent> = events.iter().filter(|e| e.kind == kind).collect();
        items.reverse();
        if items.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {heading}\n"));
        for item in items {
            // A question is answered by its id.
            let id = if kind == "question" { format!("[{}] ", item.id) } else { String::new() };
            let line = format!("- {id}{} · {}\n", item.date, item.body.trim());
            if context::estimate_tokens(&out) + context::estimate_tokens(&line) > budget {
                left_out += 1;
                continue;
            }
            out.push_str(&line);
        }
    }
    if left_out > 0 {
        out.push_str(&format!("\n({left_out} older events left out by the budget)\n"));
    }
    Ok(out)
}

/// A card's handoffs, a line each: to whom, when, and whether the texts
/// were made or the form is still being written.
pub(crate) fn handoff_lines(handoffs: &[handoff::Handed]) -> Vec<String> {
    handoffs
        .iter()
        .map(|h| match (&h.title, h.sent) {
            (Some(title), true) => format!("to {} on {}: {title} ({})", h.to, h.day, h.path),
            _ => format!("to {}: the form begun {}, not made into texts yet ({})", h.to, h.day, h.path),
        })
        .collect()
}

/// How many of a tray's files the packet names; the rest are counted.
const TRAY_FILES_NAMED: usize = 10;

/// The tray in a card's packet: where it is, whether the form says
/// anything, and what waits - the material a sitting starts by reading.
fn tray_section(tray: &tray::Tray) -> String {
    let mut out = format!("\n## Tray\n{}\n", tray.path);
    match tray.form.filled {
        true => out.push_str(&format!("- the form is filled; read it first: {}\n", tray.form.path)),
        false => out.push_str("- the form is blank\n"),
    }
    if !tray.files.is_empty() {
        let mut named: Vec<String> = tray
            .files
            .iter()
            .take(TRAY_FILES_NAMED)
            .map(|f| format!("{} ({})", f.path, tray::size(f.bytes)))
            .collect();
        if tray.files.len() > TRAY_FILES_NAMED {
            named.push(format!("and {} more", tray.files.len() - TRAY_FILES_NAMED));
        }
        out.push_str(&format!("- {} waiting: {}\n", plural(tray.files.len(), "file", "files"), named.join(", ")));
    }
    if !tray.sorted.is_empty() {
        let rounds: Vec<String> = tray
            .sorted
            .iter()
            .map(|r| format!("{} ({})", r.day, plural(r.files, "file", "files")))
            .collect();
        out.push_str(&format!("- sorted before: {}\n", rounds.join(", ")));
    }
    out
}
