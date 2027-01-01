//! `rigger today`: the morning of the line on one screen.

use super::NO_PROJECT;
use anyhow::Result;
use serde::Serialize;

use crate::checks::{self, Standing};
use crate::commands::desk::morning;
use crate::commands::{plural, print_json};
use crate::copies::{self, Missed};
use crate::db::{self, Db};
use crate::profile;
use crate::queue;
use crate::show::trim_to;
use crate::today::{self, Out, Release, Row, Step, Stretch, Turn};

/// How many turns ahead are named: a day of work seldom takes more.
const TURNS: usize = 5;

/// The document `today --json` prints.
#[derive(Debug, Serialize)]
struct Today {
    date: String,
    projects: Vec<Row>,
    next: Vec<Turn>,
    /// The places the day's copy of the record did not get to.
    copies_missed: Vec<Missed>,
    /// The desk of a profile whose work is told by tickets; `null` elsewhere.
    desk: Option<()>,
}

pub(crate) fn today_across_the_line(json: bool) -> Result<()> {
    if profile::at_a_desk()? {
        return morning(json);
    }
    let db = Db::current()?;
    if !json && std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        eprintln!("Asking GitHub and reading git across the line...");
    }
    let found = db.read_through(|db| {
        checks::look(db, &db.projects()?, jiff::SignedDuration::from_mins(1))?;
        // The turns first: git may say something the rows then have to know.
        let next = today::next(db, TURNS)?;
        Ok(Today {
            date: db::today(),
            projects: today::rows(db)?,
            next,
            copies_missed: copies::missed(db)?,
            desk: None,
        })
    })?;
    if json {
        return print_json(&found);
    }
    print!("{}", render(&found));
    Ok(())
}

fn render(found: &Today) -> String {
    if found.projects.is_empty() {
        return format!("{NO_PROJECT}\n");
    }
    let mut parts = vec![found.date.clone()];
    // What there is to lose comes before what there is to do.
    let mut now: Vec<(&str, String)> = found.copies_missed.iter().map(|missed| ("no copy", missed.line())).collect();
    for row in &found.projects {
        now.extend(
            row.release
                .iter()
                .map(|release| ("on its way", format!("{} {}", row.project, on_its_way(release)))),
        );
    }
    for row in &found.projects {
        now.extend(row.checks.iter().filter(|checks| checks.call_for_work()).map(|checks| {
            (
                if checks.standing == Standing::Red { "red" } else { "cut short" },
                format!("{}: {}", row.project, checks.line()),
            )
        }));
    }
    for row in found.projects.iter().filter(|row| !row.assembled.is_empty()) {
        let limit = match row.gap_limit {
            0 => String::new(),
            limit => format!(", {} of {limit}", row.assembled.len()),
        };
        now.push(("waits", format!("{}: {} for the release{limit}", row.project, row.assembled.join(", "))));
    }
    if !now.is_empty() {
        parts.push(now.iter().map(|(what, line)| format!("{what:<10}  {line}")).collect::<Vec<_>>().join("\n"));
    }

    let out: Vec<(&str, &Out)> = found
        .projects
        .iter()
        .flat_map(|row| row.lately.iter().map(|out| (row.project.as_str(), out)))
        .collect();
    if !out.is_empty() {
        parts.push(format!("Went out in the last seven days\n{}", went_out(out)));
    }
    if !found.next.is_empty() {
        let turns: Vec<String> = found.next.iter().enumerate().map(|(at, turn)| turn_line(at + 1, turn)).collect();
        parts.push(format!("Next\n{}", turns.join("\n")));
    }
    parts.push(format!("The line\n{}", table(&found.projects)));
    parts.join("\n\n") + "\n"
}

fn on_its_way(release: &Release) -> String {
    let step = match release.step {
        Step::Checking => "is being checked before its tag",
        Step::Publishing => "is being published",
    };
    match (release.done, release.total) {
        (Some(done), Some(total)) => format!("{} {step}, {done} of {} done", release.version, plural(total, "check", "checks")),
        _ => format!("{} {step}", release.version),
    }
}

/// Releases by day, the newest first; several of one project on one day are one
/// line.
fn went_out(mut out: Vec<(&str, &Out)>) -> String {
    out.sort_by(|a, b| b.1.date.cmp(&a.1.date));
    let mut lines: Vec<(&str, &str, Vec<&Out>)> = Vec::new();
    for (project, one) in out {
        match lines.iter_mut().find(|(date, of, _)| *date == one.date && *of == project) {
            Some((.., versions)) => versions.push(one),
            None => lines.push((&one.date, project, vec![one])),
        }
    }
    let width = lines.iter().map(|(_, project, _)| project.chars().count()).max().unwrap_or(0);
    let line = |(date, project, versions): &(&str, &str, Vec<&Out>)| {
        let what = match versions.as_slice() {
            [one] => crate::context::named(&one.version, one.title.as_deref()),
            [_, _] | [_, _, _] => versions.iter().map(|one| one.version.as_str()).collect::<Vec<_>>().join(", "),
            many => format!("{} releases, up to {}", many.len(), many[0].version),
        };
        format!("  {date}  {project:<width$}  {what}")
    };
    lines.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn turn_line(number: usize, turn: &Turn) -> String {
    let candidate = &turn.candidate;
    let about = match &turn.theme {
        Some(theme) => format!("{} - {} ({} of {})", candidate.version, trim_to(&theme.title, 96), theme.place, theme.of),
        None if candidate.refactor => "a refactoring".to_string(),
        None if candidate.assembled > 0 => format!("{} - its release", candidate.version),
        None => crate::context::named(&candidate.version, candidate.title.as_deref()),
    };
    format!("  {number}  {}  {about}\n     {}", candidate.project, queue::why(candidate))
}

/// The whole line, a project to a row.
fn table(rows: &[Row]) -> String {
    let stretch = |stretch: &Option<Stretch>| match stretch {
        None => "-".to_string(),
        // With every theme done, what is left of a milestone is its conditions.
        Some(s) => match &s.conditions {
            Some(conditions) if s.done == s.themes => format!("{} {}/{} conditions", s.version, conditions.met, conditions.of),
            _ => format!("{} {}/{}", s.version, s.done, s.themes),
        },
    };
    let mut cells = vec![["project", "out", "built now", "alpha", "waits for you", ""].map(str::to_string)];
    cells.extend(rows.iter().map(|row| {
        [
            row.project.clone(),
            row.shipped.as_ref().map_or("-".to_string(), |out| out.version.clone()),
            stretch(&row.stable),
            stretch(&row.alpha),
            match row.waiting.len() {
                0 => "-".to_string(),
                n => n.to_string(),
            },
            row.stable.as_ref().and_then(|s| s.title.clone()).unwrap_or_default(),
        ]
    }));
    let mut widths = [0; 6];
    for row in &cells {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let line = |row: &[String; 6]| {
        let row: Vec<String> = row.iter().zip(widths).map(|(cell, width)| format!("{cell:<width$}")).collect();
        format!("  {}", row.join("  ").trim_end())
    };
    cells.iter().map(line).collect::<Vec<_>>().join("\n")
}
