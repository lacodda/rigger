//! `rigger version`: one version whole, and stages added to the plan or moved in it.

use anyhow::{Result, bail};

use crate::commands::{open_project, plural, print_json, working_project};
use crate::context;
use crate::db;
use crate::db::Db;
use crate::delivery;
use crate::paths;

/// One version, whole.
///
/// The JSON is a contract, not a convenience: a release engine reads it to
/// learn which number goes out on Friday and under what title, so every
/// field is named on the reference page and a test holds the two together.
/// Adds a stage to the plan, or tasks to a stage already there.
///
/// The plan was something only a hub could hold: a stage came from a
/// heading in a markdown file and nowhere else, so a person with no hub -
/// anyone but the line it was built in - had no way to say what comes next.
/// Numbers skipped between one version and the next planned one: after 1.0 comes
/// 1.1, not 1.2. Only the minor is counted: patches come and go, and a new major
/// starts its own count.
fn skipped_versions(lines: &[db::VersionLine]) -> Vec<String> {
    let parts = |version: &str| -> Option<(u64, u64)> {
        let mut numbers = version.trim_start_matches('v').split('.');
        Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
    };
    let mut out = Vec::new();
    for pair in lines.windows(2) {
        if let (Some((major, minor)), Some((next_major, next_minor))) = (parts(&pair[0].version), parts(&pair[1].version))
            && major == next_major
            && next_minor > minor + 1
        {
            out.extend((minor + 1..next_minor).map(|skipped| format!("v{major}.{skipped}")));
        }
    }
    out
}

/// The whole plan of a project.
/// A project's plan as `version list` reads it, and what its numbering skips.
fn plan_lines(db: &Db, project_id: i64, all: bool) -> Result<(Vec<db::VersionLine>, Vec<String>)> {
    let plan = db.plan_now(project_id)?;
    let is = |stage: Option<&db::CurrentStage>, line: &db::VersionLine| stage.is_some_and(|stage| stage.version == line.version);
    let mut lines = db.version_lines(project_id)?;
    for line in &mut lines {
        line.current = is(plan.current.as_ref(), line);
        line.alpha = is(plan.alpha.as_ref(), line);
        line.assembled = plan.assembled.iter().any(|stage| stage.version == line.version);
    }
    if !all {
        lines.retain(|line| line.status != "shipped");
    }
    let skipped = skipped_versions(&lines);
    Ok((lines, skipped))
}

pub(crate) fn version_list(project: &str, all: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    let (lines, skipped) = plan_lines(&db, project.id, all)?;
    if json {
        return print_json(&serde_json::json!({ "project": project.name, "versions": lines, "skipped": skipped }));
    }
    if lines.is_empty() {
        println!("Nothing is planned for {}.", project.name);
        return Ok(());
    }
    let width = lines.iter().map(|line| line.version.chars().count()).max().unwrap_or(0);
    for line in &lines {
        let mark = match (line.current, line.alpha) {
            (true, _) => ">",
            (_, true) => "a",
            _ => " ",
        };
        let title = line.title.as_deref().unwrap_or("");
        let state = match (line.status.as_str(), &line.shipped_at) {
            ("shipped", Some(on)) => format!("shipped {on}"),
            ("shipped", None) => "shipped".to_string(),
            _ if line.assembled => "waits for release".to_string(),
            _ => format!("{} open of {}", line.open_themes, plural(line.themes, "theme", "themes")),
        };
        println!("{mark} {:<width$}  {state:<20}  {title}", line.version);
    }
    if !skipped.is_empty() {
        println!("\nSkipped in the numbering: {}", skipped.join(", "));
    }
    Ok(())
}

pub(crate) fn version_add(project: &str, version: &str, title: Option<&str>, theme: Option<&str>, tasks: &[String], json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    if !names_a_version(version) {
        bail!("'{version}' is not a version; write it as a tag would be, such as v0.3.0");
    }
    refuse_early(version)?;
    let title = title.map(str::trim).filter(|t| !t.is_empty());
    let (version_id, name, change) = db.add_version(project.id, version, title)?;
    let mut added = 0;
    let mut named = Vec::new();
    for task in tasks.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        let (id, change) = db.add_plan_task(project.id, version_id, task)?;
        added += usize::from(change == db::Change::Added);
        named.push(id);
    }
    if let Some(theme) = theme {
        db.put_under_theme(theme, &named)?;
    }
    if json {
        return version_show(&project.name, Some(&name), true);
    }
    let tasks = plural(added, "task", "tasks");
    match change {
        db::Change::Added => println!("Added {name} to {}, with {tasks}", project.name),
        db::Change::Updated => println!("{name} is now called {}; {tasks} added", title.unwrap_or_default()),
        db::Change::Unchanged => println!("{name} was in the plan already; {tasks} added"),
    }
    Ok(())
}

pub(crate) fn version_move(project: &str, from: &str, to: &str, shift: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;
    if !names_a_version(to) {
        bail!("'{to}' is not a version; write it as a tag would be, such as v0.3.0");
    }
    refuse_early(to)?;
    let moved = db.move_version(project.id, from, to, shift)?;
    if json {
        let (versions, skipped) = plan_lines(&db, project.id, false)?;
        return print_json(&serde_json::json!({ "project": project.name, "moved": moved, "versions": versions, "skipped": skipped }));
    }
    if moved.is_empty() {
        println!("{from} is {to} already; nothing moved");
    }
    for step in &moved {
        println!("{} is now {}", step.from, step.to);
    }
    Ok(())
}

/// A stage is a version, never an early build of one: by its numbers the early
/// build is that version, and a stage asked for under its name was that stage.
fn refuse_early(version: &str) -> Result<()> {
    if db::is_early(version) {
        let (numbers, _) = version.split_once('-').unwrap_or((version, ""));
        bail!("{version} is an early build, not a stage: plan {numbers}, and its early builds are read from their tags");
    }
    Ok(())
}

/// Whether text names a version the way a tag does: `v` and then a digit.
pub(crate) fn names_a_version(text: &str) -> bool {
    text.strip_prefix('v').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

pub(crate) fn version_show(project: &str, version: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    let Some(card) = db.version_card(project.id, version)? else {
        // Only reachable without a version named: a named one that is not
        // in the record is refused by the lookup itself.
        match json {
            true => println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({ "project": project.name, "version": null }))?
            ),
            false => println!("{} has no stage being built; every version in the record has shipped.", project.name),
        }
        return Ok(());
    };
    let open: Vec<&db::Task> = card.tasks.iter().filter(|t| db::is_open_status(&t.status)).collect();
    let themes = db::by_theme(&card.tasks);
    let open_themes = themes.iter().filter(|(_, tasks)| tasks.iter().any(|t| db::is_open_status(&t.status))).count();
    // Only the newest version can owe anything: see `delivery::owed`.
    let newest = db.latest_delivery(project.id)?.is_some_and(|newest| newest.version == card.version);
    let owed = match newest {
        true => delivery::owed(&project, card.installed_at.as_deref(), card.deployed_at.as_deref()),
        false => Vec::new(),
    };

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "project": project.name,
                "version": card.version,
                "title": card.title,
                "status": card.status,
                "shipped_at": card.shipped_at,
                "delivery": card.delivery,
                "registries": card.registries,
                "installed_at": card.installed_at,
                "deployed_at": card.deployed_at,
                "early": card.early,
                "milestone": card.milestone,
                "alpha": card.alpha,
                "owed": owed,
                "tasks": card.tasks,
                "open_tasks": open.len(),
                "themes": themes.len(),
                "open_themes": open_themes,
            }))?
        );
        return Ok(());
    }

    match &card.title {
        Some(title) => println!("{} {} · {title}", project.name, card.version),
        None => println!("{} {}", project.name, card.version),
    }
    println!();
    if card.status == "shipped" {
        let on = card.shipped_at.as_deref().unwrap_or("an unknown day");
        match card.delivery {
            Some(delivery) => println!("shipped    on {on} - {}", delivery.describe()),
            None => println!("shipped    on {on}"),
        }
        if !card.registries.is_empty() {
            println!("reached    {}", card.registries.join(", "));
        }
        for (what, at, debt) in [
            ("installed", &card.installed_at, delivery::Owed::Install),
            ("deployed", &card.deployed_at, delivery::Owed::Deploy),
        ] {
            match at.as_deref().and_then(|at| at.split('T').next()) {
                Some(day) => println!("{what:<10} on {day}"),
                None if owed.contains(&debt) => println!("{what:<10} not yet"),
                None => {}
            }
        }
    }
    if let Some(newest) = card.early.last() {
        let before = match card.early.len() - 1 {
            0 => String::new(),
            n => format!(", {n} before it"),
        };
        println!("early      {} on {}{before}", newest.version, newest.shipped_at);
    }
    if card.alpha {
        println!("the alpha, built beside the stable line");
    }
    if let Some(milestone) = &card.milestone {
        if let Some(promise) = &milestone.promise {
            println!("promise    {promise}");
        }
        if !milestone.conditions.is_empty() {
            let met = milestone.conditions.len() - milestone.unmet();
            println!(
                "ready when {met} of {} met",
                plural(milestone.conditions.len(), "condition is", "conditions are")
            );
        }
        for condition in &milestone.conditions {
            let day = condition.met_at.as_deref().and_then(|at| at.split('T').next());
            let met = day.map_or("not yet".to_string(), |day| format!("met on {day}"));
            println!("  [{}] {met:<17} {}", condition.id, condition.text);
        }
    }
    // Without a theme named, themes and tasks are the same count.
    if themes.iter().any(|(theme, _)| theme.is_some()) {
        println!("themes     {open_themes} open of {}", themes.len());
    }
    println!("tasks      {} open of {}", open.len(), card.tasks.len());
    for (theme, tasks) in &themes {
        if let Some(theme) = theme {
            println!("  {} [theme {}]", theme.title, theme.id);
        }
        let indent = if theme.is_some() { "  " } else { "" };
        for task in tasks {
            let back = if task.woke.is_some() {
                format!("  ({})", context::BACK)
            } else {
                String::new()
            };
            println!("  {indent}[{}] {:<7} {}{back}", task.id, task.status, task.title);
        }
    }
    Ok(())
}
