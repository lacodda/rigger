//! What is open in the plan: the stage being built and the alpha beside it.

use anyhow::Result;
use serde::Serialize;

use super::{plan_one, print_json, project_here};
use crate::context::{Alpha, Assembled, BACK, Stage, assembled_line, named, put_down_lines};
use crate::db::{Db, Milestone, Project, SetAside, Task, by_theme};

/// The part of the plan being worked on, as the packet has it: read again in
/// the middle of a sitting, without the rest of the packet.
#[derive(Serialize)]
pub(crate) struct Plan {
    project: String,
    current: Option<Stage>,
    alpha: Option<Alpha>,
    /// Versions with nothing left but their release, the first to go out first.
    assembled: Vec<Assembled>,
}

pub(crate) fn plan(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let plan = Plan::of(&db, &project_here(&db, project)?)?;
    if json {
        return print_json(&plan);
    }
    print!("{}", plan.text());
    Ok(())
}

impl Plan {
    pub(crate) fn of(db: &Db, project: &Project) -> Result<Plan> {
        let now = db.plan_now(project.id)?;
        Ok(Plan {
            project: project.name.clone(),
            current: now.current.map(Stage::from),
            alpha: now.alpha.map(Alpha::from),
            assembled: now.assembled.into_iter().map(Assembled::from).collect(),
        })
    }

    pub(crate) fn text(&self) -> String {
        let mut out = match &self.current {
            Some(current) => stage(
                &self.project,
                &Open {
                    version: &current.version,
                    title: current.title.as_deref(),
                    milestone: current.milestone.as_ref(),
                    tasks: &current.tasks,
                    asleep: &current.asleep,
                    set_aside: &current.set_aside,
                },
            ),
            None => format!("{}: no stage is planned. {}\n", self.project, plan_one(&self.project)),
        };
        if let Some(alpha) = &self.alpha {
            let open = Open {
                version: &alpha.version,
                title: alpha.title.as_deref(),
                milestone: Some(&alpha.milestone),
                tasks: &alpha.tasks,
                asleep: &alpha.asleep,
                set_aside: &[],
            };
            out.push_str(&format!("\nBeside it, the alpha: {}", stage(&self.project, &open)));
        }
        if !self.assembled.is_empty() {
            out.push_str(&format!("\n{}", assembled_line(&self.assembled)));
        }
        out
    }
}

/// What a stage and an alpha have alike.
struct Open<'a> {
    version: &'a str,
    title: Option<&'a str>,
    milestone: Option<&'a Milestone>,
    tasks: &'a [Task],
    asleep: &'a [Task],
    set_aside: &'a [SetAside],
}

/// One stage with the ids of all that is open in it.
fn stage(project: &str, stage: &Open<'_>) -> String {
    let mut out = format!("{project} · {}\n", named(stage.version, stage.title));
    if let Some(milestone) = stage.milestone {
        for condition in milestone.conditions.iter().filter(|c| c.met_at.is_none()) {
            out.push_str(&format!("Not met yet: {} [condition {}]\n", condition.text, condition.id));
        }
    }
    if stage.tasks.is_empty() && stage.asleep.is_empty() {
        out.push_str("Every task of this stage is done.\n");
    }
    // The plan names the sleeping tasks with their ids, where the packet
    // only counts them: this is where the id to wake one comes from.
    let mut tasks: Vec<&Task> = stage.tasks.iter().chain(stage.asleep).collect();
    // A sleeping line stands with the theme it belongs to.
    let first_of = |task: &Task| task.theme.as_ref().and_then(|own| tasks.iter().position(|t| t.theme.as_ref() == Some(own)));
    let places: Vec<usize> = tasks.iter().enumerate().map(|(at, t)| first_of(t).unwrap_or(at)).collect();
    let mut placed: Vec<(usize, &Task)> = places.into_iter().zip(tasks.iter().copied()).collect();
    placed.sort_by_key(|(place, _)| *place);
    tasks = placed.into_iter().map(|(_, task)| task).collect();
    for (theme, tasks) in by_theme(tasks) {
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
                marks.push(BACK.to_string());
            }
            let marks = match marks.is_empty() {
                true => String::new(),
                false => format!(" ({})", marks.join(", ")),
            };
            out.push_str(&format!("{indent}- [{}] {}{marks}\n", task.id, task.title));
        }
    }
    for line in put_down_lines(&[], stage.set_aside) {
        out.push_str(&format!("({line})\n"));
    }
    out
}
