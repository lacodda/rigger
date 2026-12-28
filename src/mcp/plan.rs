//! The plan: what is open in it, and the tools that move it on.

use anyhow::{Result, bail};

use super::call::Call;
use crate::db::{Db, Project};

pub(super) fn plan(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.project()?;
    render_plan(db, &project)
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
    give(call, "done")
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

pub(super) fn snooze_task(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.project()?;
    let Some(task) = call.number("task") else {
        bail!("this tool needs a `task` id; `plan` lists them");
    };
    let today = crate::db::today();
    let day = match call.word("until") {
        Some(text) => {
            let day = crate::db::parse_day(text, &today)?;
            if day <= today {
                bail!("{day} is not after today; a task sleeps until a day still to come");
            }
            Some(day)
        }
        None => None,
    };
    let (title, _, was) = db.set_snooze(project.id, task, day.as_deref())?;
    Ok(match (day, was) {
        (Some(day), _) => format!("Task {task} sleeps until {day}: {title}"),
        (None, Some(was)) => format!("Task {task} is awake (it slept until {was}): {title}"),
        (None, None) => format!("Task {task} was not asleep: {title}"),
    })
}

pub(super) fn theme_mockup(call: &Call) -> Result<String> {
    let db = call.db;
    let themes: Vec<i64> = call.numbers("themes");
    Ok(match call.word("url") {
        Some(url) => {
            let (themes, question) = db.show_mockup(&themes, url, call.word("text"))?;
            format!("{}.", crate::commands::theme::shown_line(&themes, question))
        }
        None => {
            let themes = db.want_mockup(&themes)?;
            themes.iter().map(crate::db::Theme::marked).collect::<Vec<_>>().join("\n")
        }
    })
}

pub(super) fn close_theme(call: &Call) -> Result<String> {
    let db = call.db;
    let Some(theme) = call.number("theme") else {
        bail!("this tool needs a `theme` id; `plan` lists them");
    };
    let (theme, closed) = db.close_theme(theme)?;
    Ok(crate::commands::theme::closed_line(&theme, &closed))
}

pub(super) fn meet_condition(call: &Call) -> Result<String> {
    let db = call.db;
    let Some(id) = call.number("condition") else {
        bail!("this tool needs a `condition` id; `plan` lists them");
    };
    let not = call.flag("not");
    let (condition, news) = db.meet_condition(id, !not)?;
    Ok(crate::commands::milestone::met_line(&condition, news))
}

/// The stage and its tasks, with the ids `close_task` takes.
fn render_plan(db: &Db, project: &Project) -> Result<String> {
    let plan = db.plan_now(project.id)?;
    let assembled: Vec<crate::context::Assembled> = plan.assembled.into_iter().map(Into::into).collect();
    let mut out = String::new();
    match &plan.current {
        Some(stage) => out.push_str(&render_stage(&project.name, stage)),
        None => out.push_str(&format!("{}: no stage is planned.\n", project.name)),
    }
    if let Some(alpha) = &plan.alpha {
        out.push_str(&format!("\nBeside it, the alpha: {}", render_stage(&project.name, alpha)));
    }
    if !assembled.is_empty() {
        out.push_str(&format!("\n{}", crate::context::assembled_line(&assembled)));
    }
    Ok(out)
}

/// One stage with the ids of all that is open in it.
fn render_stage(project: &str, stage: &crate::db::CurrentStage) -> String {
    let mut out = format!("{project} · {}\n", crate::context::named(&stage.version, stage.title.as_deref()));
    if let Some(milestone) = &stage.milestone {
        for condition in milestone.conditions.iter().filter(|c| c.met_at.is_none()) {
            out.push_str(&format!("Not met yet: {} [condition {}]\n", condition.text, condition.id));
        }
    }
    if stage.tasks.is_empty() && stage.asleep.is_empty() {
        out.push_str("Every task of this stage is done.\n");
    }
    // The plan names the sleeping tasks with their ids, where the packet
    // only counts them: this is where the id to wake one comes from.
    let mut tasks: Vec<&crate::db::Task> = stage.tasks.iter().chain(&stage.asleep).collect();
    // A sleeping line stands with the theme it belongs to.
    let first_of = |task: &crate::db::Task| task.theme.as_ref().and_then(|own| tasks.iter().position(|t| t.theme.as_ref() == Some(own)));
    let places: Vec<usize> = tasks.iter().enumerate().map(|(at, t)| first_of(t).unwrap_or(at)).collect();
    let mut placed: Vec<(usize, &crate::db::Task)> = places.into_iter().zip(tasks.iter().copied()).collect();
    placed.sort_by_key(|(place, _)| *place);
    tasks = placed.into_iter().map(|(_, task)| task).collect();
    for (theme, tasks) in crate::db::by_theme(tasks) {
        if let Some(theme) = theme {
            let mark = theme.mockup_mark().map(|mark| format!(" ({mark})")).unwrap_or_default();
            out.push_str(&format!("- {} [theme {}]{mark}\n", theme.title, theme.id));
        }
        let indent = if theme.is_some() { "  " } else { "" };
        for task in tasks {
            let mut marks = Vec::new();
            if task.status != "new" {
                marks.push(task.status.clone());
            }
            if let Some(day) = &task.snoozed_until {
                marks.push(format!("asleep until {day}"));
            }
            if task.woke.is_some() {
                marks.push(crate::context::BACK.to_string());
            }
            let marks = match marks.is_empty() {
                true => String::new(),
                false => format!(" ({})", marks.join(", ")),
            };
            out.push_str(&format!("{indent}- [{}] {}{marks}\n", task.id, task.title));
        }
    }
    for line in crate::context::put_down_lines(&[], &stage.set_aside) {
        out.push_str(&format!("({line})\n"));
    }
    out
}
