//! The plan: what is open in it, and the tools that move it on.

use anyhow::{Result, bail};

use super::call::Call;

pub(super) fn plan(call: &Call) -> Result<String> {
    Ok(crate::commands::plan::Plan::of(call.db, &call.project()?)?.text())
}

pub(super) fn task_find(call: &Call) -> Result<String> {
    let db = call.db;
    let Some(query) = call.word("query") else {
        bail!("this tool needs a `query`: the task as it was handed over");
    };
    let parsed = crate::card::parse(query);
    let cards = db.cards(None)?;
    let (hits, verdict) = crate::card::find(&parsed, &cards, 8);
    let mut out = match verdict {
        crate::card::Verdict::Take => format!("take {}: it is the one.\n", hits[0].key),
        crate::card::Verdict::Ask => "ask: show these and let the owner pick, or say it is new.\n".to_string(),
        crate::card::Verdict::New => "new: nothing is close; make a card with `rigger task new`.\n".to_string(),
    };
    for h in &hits {
        out.push_str(&format!("{:>3}  {}  {}  {}  ({})\n", h.score, h.key, h.status, h.title, h.why));
    }
    let shown: Vec<String> = hits.iter().map(|h| h.key.clone()).collect();
    for needle in parsed.ids.iter().chain(parsed.numbers.iter()) {
        for (key, title) in db.cards_mentioning(needle, &shown)? {
            out.push_str(&format!("mentioned {needle}: {key} - {title}\n"));
        }
    }
    Ok(out)
}

pub(super) fn task_context(call: &Call) -> Result<String> {
    let db = call.db;
    let Some(task) = call.named_task() else {
        bail!("this tool needs a `task`: a card's key, alias or id, or the id of a line of a plan")
    };
    if let Some(line) = crate::commands::why::line_of_a_plan(db, &task)? {
        let why = crate::why::of_task(db, line.project(), line.id)?;
        return Ok(format!(
            "A line of a plan: what the record knows of it. Record against it with the `task` argument of `record_decision`, \
             `record_finding`, `record_pitfall` and `record_change`, and close it with `close_task`.\n\n{}",
            crate::commands::why::render_task(&why)
        ));
    }
    card_packet(call, &task)
}

/// Where a card stands, with what to do about it.
pub(super) fn card_packet(call: &Call, task: &str) -> Result<String> {
    let Some(card) = call.db.card_by_ref(task)? else {
        bail!("no card named '{task}', and no line of a plan; `task_find` looks a card up, `plan` lists the lines by id")
    };
    let first = "This is where the task stands, from rigger. Pick up from the next step; record against it with the `task` argument \
         of `record_decision`, `record_finding`, `record_pitfall`, `record_plan` and `record_change`, and leave the next line \
         with `set_next_step`.\n\n";
    Ok(first.to_string() + &crate::commands::card::render_card(call.db, &card, call.budget())?)
}

pub(super) fn set_task_status(call: &Call) -> Result<String> {
    let Some(status) = call.said("status") else {
        bail!("this tool needs a `status`: one of {}", crate::db::TASK_STATUSES.join(", "));
    };
    give(call, status)
}

pub(super) fn close_task(call: &Call) -> Result<String> {
    let Some(theme) = call.number("theme") else {
        return give(call, "done");
    };
    let project = call.project()?;
    let (theme, closed) = call.db.close_theme(project.id, theme)?;
    Ok(crate::commands::theme::closed_line(&theme, &closed))
}

/// Gives the tasks a call names a status, all of them or none. The project is
/// part of the lookup: an id is one digit away from another project's, and
/// one of those is refused rather than closed for somebody else.
fn give(call: &Call, status: &str) -> Result<String> {
    let project = call.project()?;
    let tasks: Vec<i64> = call.number("task").into_iter().chain(call.numbers("tasks")).collect();
    if tasks.is_empty() {
        bail!("this tool needs a `task` id, or several of them as `tasks`; `plan` lists them");
    }
    let found: Vec<(i64, i64)> = tasks.iter().map(|task| (project.id, *task)).collect();
    let given = call.db.set_task_statuses(&found, status)?;
    let lines = tasks.iter().zip(&given);
    let lines = lines.map(|(task, (title, was))| crate::commands::task::status_line(task, title, was, status));
    Ok(lines.collect::<Vec<_>>().join("\n"))
}
