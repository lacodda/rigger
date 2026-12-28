//! `rigger why`: what led to a version, to a task, or to a project as it is.

use anyhow::{Result, bail};

use crate::commands::note::{About, about};
use crate::commands::{open_project, plural, print_json};
use crate::db::{Db, Found, Project, TaskFacts, VersionFacts};
use crate::search;
use crate::show::trim_to;
use crate::why::{self, OfTask};

/// What `why` was asked about.
pub(crate) struct Asked<'a> {
    /// A project, or a task by its id or a card's key.
    pub(crate) of: Option<&'a str>,
    pub(crate) version: Option<&'a str>,
    /// All of a project's decisions, and not the latest.
    pub(crate) all: bool,
    pub(crate) principle: Option<&'a str>,
    pub(crate) principles: bool,
}

pub(crate) fn why(asked: &Asked, json: bool) -> Result<()> {
    if asked.principles {
        return list_principles(json);
    }
    if let Some(principle) = asked.principle {
        return why_principle(principle, asked.of, json);
    }
    let Some(of) = asked.of else {
        bail!("`why` wants a project, a project and a version, a task's id, or `--principle <name>`; `rigger why --principles` lists the names")
    };
    let db = Db::current()?;
    if let Some(version) = asked.version {
        return why_version(&db, &open_project(&db, of)?, version, json);
    }
    match db.project_by_name(of)? {
        Some(project) => why_project(&db, &project, asked.all, json),
        None => match about(&db, of) {
            Ok(task) => why_task(&db, task.project(), task.id, json),
            Err(_) => {
                let known = db.all_projects()?;
                let known: Vec<&str> = known.iter().map(|project| project.name.as_str()).collect();
                match crate::nearest::did_you_mean(of, &known).as_str() {
                    "" => bail!(
                        "'{of}' is neither a project nor a task; `rigger project list` names the projects, `rigger version show <project>` the tasks by id"
                    ),
                    meant => bail!("'{of}' is neither a project nor a task{meant}"),
                }
            }
        },
    }
}

/// The work that went into one version.
fn why_version(db: &Db, project: &Project, version: &str, json: bool) -> Result<()> {
    let why = why::of_version(db, project, version)?;
    if json {
        return print_json(&why);
    }
    println!("{}", heading(&why.version));
    match &why.after {
        Some(before) => println!("the work after {} ({})", before.name, before.shipped_at.as_deref().unwrap_or("undated")),
        None => println!("the work from the start of the record"),
    }
    println!();

    if why.events.is_empty() {
        println!("Nothing was recorded in that window.");
        // Two releases can share a moment - a tag points at a commit, and
        // this line sometimes tags two of them in the same second. Saying so
        // is better than an empty answer that looks like a missing record.
        if let Some(before) = &why.after
            && before.shipped_ts.is_some()
            && before.shipped_ts == why.version.shipped_ts
        {
            println!(
                "{} and {} were tagged in the same second, so no work falls between them.",
                before.name, why.version.name
            );
        }
        return Ok(());
    }
    list(&why.events);
    println!("{}", search::read_whole());
    Ok(())
}

fn heading(version: &VersionFacts) -> String {
    let named = crate::context::named(&version.name, version.title.as_deref());
    match &version.shipped_at {
        Some(on) => format!("{named} — shipped {on}"),
        None => format!("{named} — being built"),
    }
}

fn list(events: &[Found]) {
    for event in events {
        print!("{}", search::render_event(event, false));
    }
}

/// Where one task came from and what was said on the way.
fn why_task(db: &Db, project: &Project, task: i64, json: bool) -> Result<()> {
    let why = why::of_task(db, project, task)?;
    if json {
        return print_json(&why);
    }
    print!("{}", render_task(&why));
    Ok(())
}

/// Answers for a card's command that was given a line of a plan: there is no
/// card to show, and what the record knows of the line is what was asked.
/// Whether it was one.
pub(crate) fn answer_for_a_line(db: &Db, task: &str, json: bool) -> Result<bool> {
    match line_of_a_plan(db, task)? {
        Some(line) => why_task(db, line.project(), line.id, json).map(|()| true),
        None => Ok(false),
    }
}

/// The line of a plan a reference names, when it names no card.
pub(crate) fn line_of_a_plan(db: &Db, task: &str) -> Result<Option<About>> {
    Ok(about(db, task).ok().filter(|named| !named.is_card()))
}

/// A line of a plan as the screen and the assistant read it.
pub(crate) fn render_task(why: &OfTask) -> String {
    let OfTask {
        project,
        task,
        beside,
        named,
        about,
        meanwhile,
        after,
    } = why;
    let mut place = vec![project.clone()];
    place.push(task.version.clone().unwrap_or_else(|| "outside the plan".to_string()));
    place.extend(task.theme.as_ref().map(|theme| format!("theme \"{}\"", theme.title)));
    let mut out = format!("{}\n{}\n", task_line(task), place.join(" · "));
    for line in beside {
        out.push_str(&format!("  beside {}\n", task_line(line)));
    }
    let mut parts: Vec<(String, &[Found])> = vec![("What its words name".to_string(), named), ("Written about it".to_string(), about)];
    if let Some(after) = after {
        let since = after.closed_at.as_deref().map(crate::db::day_of).unwrap_or_default();
        parts.push((
            format!("Written while it was being done, after [{}] was closed on {since}", after.id),
            meanwhile,
        ));
    }
    parts.retain(|(_, events)| !events.is_empty());
    if parts.is_empty() {
        out.push_str(&format!(
            "\nThe record says nothing more of it. `rigger task note {} <text> --kind decision` writes about it.\n",
            task.id
        ));
        return out;
    }
    for (title, events) in parts {
        out.push_str(&format!("\n{title}\n"));
        out.extend(events.iter().map(|event| search::render_event(event, false)));
    }
    out.push_str(search::read_whole());
    out.push('\n');
    out
}

fn task_line(task: &TaskFacts) -> String {
    let state = match &task.closed_at {
        Some(at) if task.status == "done" => format!("done {}", crate::db::day_of(at)),
        _ => task.status.clone(),
    };
    format!("[{}] {state} · {}", task.id, trim_to(&task.title, 200))
}

/// How many decisions a project's journal prints before it stops at the end of
/// a version: what is asked of a project is how it came to be as it is now, and
/// thirteen hundred lines of it scroll that away.
const LATEST: usize = 30;

/// How many of the versions, the newest first, hold the latest decisions: each
/// whole, and at least one.
fn latest(chapters: &[why::Chapter]) -> usize {
    let mut told = 0;
    let enough = chapters.iter().position(|chapter| {
        told += chapter.themes.iter().map(|decided| decided.decisions.len()).sum::<usize>();
        told >= LATEST
    });
    enough.map_or(chapters.len(), |at| at + 1)
}

/// The decisions of a project, by version and theme.
fn why_project(db: &Db, project: &Project, all: bool, json: bool) -> Result<()> {
    let journal = why::journal(db, project)?;
    if json {
        return print_json(&journal);
    }
    if journal.versions.is_empty() {
        println!(
            "No decision is recorded for {}; `rigger note {} <text> --kind decision` records one",
            journal.project, journal.project
        );
        return Ok(());
    }
    let shown = if all { journal.versions.len() } else { latest(&journal.versions) };
    let (shown, before) = journal.versions.split_at(shown);
    for (at, chapter) in shown.iter().enumerate() {
        if at > 0 {
            println!();
        }
        println!("{}", chapter.version.as_ref().map_or("Outside any version".to_string(), heading));
        for decided in &chapter.themes {
            if let Some(theme) = &decided.theme {
                println!("  {}", trim_to(theme, 120));
            }
            list(&decided.decisions);
        }
    }
    if !before.is_empty() {
        let name = &journal.project;
        println!(
            "\n{} before that: `rigger why {name} --all`, or one of them, `rigger why {name} <version>`",
            plural(before.len(), "version", "versions")
        );
    }
    println!("{}", search::read_whole());
    Ok(())
}

/// The names the record has used for principles, and how often.
///
/// A vocabulary, not a list to maintain: what makes a name a principle of
/// this profile is that a decision was recorded on it. A list kept beside
/// the decisions would be a second truth, and the one that went stale.
fn list_principles(json: bool) -> Result<()> {
    let db = Db::current()?;
    let principles = db.principles()?;
    if json {
        let rows: Vec<serde_json::Value> = principles
            .iter()
            .map(|(name, count)| serde_json::json!({ "principle": name, "decisions": count }))
            .collect();
        return print_json(&rows);
    }
    if principles.is_empty() {
        println!("No decision names a principle yet.");
        println!("`rigger note <project> <text> --kind decision --principle <name>` starts one.");
        return Ok(());
    }
    for (name, count) in &principles {
        println!("{name}  —  {}", plural(*count as usize, "decision", "decisions"));
    }
    Ok(())
}

/// One principle read across the whole line.
///
/// A principle is believed because of what happened, and what happened is
/// spread over eighteen projects: "no users, no compatibility" was arrived
/// at in one product and applied in six. Read one project at a time it
/// looks like six opinions; read as one thread it is something the line
/// learnt, and the thread is what makes it arguable.
fn why_principle(principle: &str, project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    if let Some(name) = project {
        open_project(&db, name)?;
    }
    let mut events = db.on_principle(principle)?;
    if let Some(name) = project {
        events.retain(|e| e.project == name);
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&events)?);
        return Ok(());
    }
    if events.is_empty() {
        println!("Nothing stands on {principle:?} in the record.");
        // A principle nobody has used is far likelier a misspelling than a
        // new one: the names are written by hand, twice, months apart.
        let known = db.principles()?;
        if !known.is_empty() {
            println!();
            println!("The record knows these:");
            for (name, count) in known.iter().take(12) {
                println!("  {name} ({count})");
            }
        }
        return Ok(());
    }
    let projects: std::collections::BTreeSet<&str> = events.iter().map(|e| e.project.as_str()).collect();
    println!("{principle}");
    println!(
        "{} across {}",
        plural(events.len(), "decision", "decisions"),
        plural(projects.len(), "project", "projects")
    );
    println!();
    for event in &events {
        let day = crate::db::day_of(&event.at);
        let version = event.version.as_deref().map(|v| format!(" · {v}")).unwrap_or_default();
        println!("{day} · {}{version}", event.project);
        for line in event.body.lines() {
            println!("  {line}");
        }
        println!();
    }
    Ok(())
}
