//! `rigger version`: one version whole, and stages added to the plan or moved in it.

use super::plan_one;
use std::fmt::Write as _;

use anyhow::{Context, Result, bail};

use crate::commands::milestone::condition_state;
use crate::commands::{open_project, plural, print_json, project_here, working_project};
use crate::context;
use crate::db;
use crate::db::{Db, VersionCard};
use crate::delivery;
use crate::fit;
use crate::lessons;
use crate::show::trim_to;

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

/// The whole plan of a project.
pub(crate) fn version_list(project: Option<&str>, all: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = project_here(&db, project)?;
    let (lines, skipped) = plan_lines(&db, project.id, all)?;
    let later = db.later(project.id)?;
    if json {
        return print_json(&serde_json::json!({ "project": project.name, "versions": lines, "skipped": skipped, "later": later_lines(&later) }));
    }
    let mut out = String::new();
    if lines.is_empty() {
        writeln!(out, "Nothing is planned for {}.", project.name)?;
        let shipped = db.count_versions(project.id, "shipped")?;
        if let Some((newest, on)) = db.last_shipped_version(project.id)? {
            writeln!(
                out,
                "{} shipped, the newest {newest} on {on}; `rigger version list {} --all` lists them",
                plural(shipped as usize, "version", "versions"),
                project.name
            )?;
        } else {
            writeln!(out, "{}", plan_one(&project.name))?;
        }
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
            ("shipped", Some(on)) => match &line.shipped_in {
                Some(carrier) => format!("shipped {on} in {carrier}"),
                None => format!("shipped {on}"),
            },
            ("shipped", None) => "shipped".to_string(),
            _ if line.assembled => "waits for release".to_string(),
            _ => format!("{} open of {}", line.open_themes, plural(line.themes, "theme", "themes")),
        };
        writeln!(out, "{mark} {:<width$}  {state:<20}  {title}", line.version)?;
    }
    if !skipped.is_empty() {
        writeln!(out, "\nSkipped in the numbering: {}", skipped.join(", "))?;
        if !all {
            writeln!(out, "  `rigger version renumber {}` closes the gap", project.name)?;
        }
    }
    if !later.is_empty() {
        writeln!(out, "\nLater, with no place in the order (`rigger later list {}`):", project.name)?;
        for one in &later {
            writeln!(out, "  {:<9}  {:<15}  {}", one.kind, plural(one.open(), "task", "tasks"), one.title)?;
        }
    }
    print!("{}", fit::list(&out));
    Ok(())
}

/// What waits outside a plan, a line each: `later list` has the whole of it.
fn later_lines(later: &[db::Later]) -> Vec<serde_json::Value> {
    later
        .iter()
        .map(|one| serde_json::json!({ "id": one.id, "kind": one.kind, "title": one.title, "open": one.open() }))
        .collect()
}

/// What `version add` puts into the plan.
pub(crate) struct NewVersion<'a> {
    /// Its number; the next free one when nobody names it.
    pub version: Option<&'a str>,
    /// The number is to be a milestone's.
    pub milestone: bool,
    pub title: Option<&'a str>,
    /// What there is to know about it beyond its tasks.
    pub notes: Option<&'a str>,
    pub theme: Option<&'a str>,
    pub tasks: &'a [String],
}

/// Adds a stage to the plan, or tasks to a stage already there.
///
/// The plan was something only a hub could hold: a stage came from a
/// heading in a markdown file and nowhere else, so a person with no hub -
/// anyone but the line it was built in - had no way to say what comes next.
pub(crate) fn version_add(project: &str, new: &NewVersion, json: bool) -> Result<()> {
    let NewVersion { theme, tasks, .. } = *new;
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let title = new.title.map(str::trim).filter(|t| !t.is_empty());
    let version = match (new.version, title) {
        (Some(version), _) => version.to_string(),
        // A version nobody numbered is known by its title, so the same title
        // again is the same version and not a second one.
        (None, Some(title)) => match db.planned_as(project.id, title)? {
            Some(planned) => planned,
            None => db.free_number(project.id, new.milestone)?,
        },
        (None, None) => bail!("name the version by its number, such as v0.3.0, or by a `--title`: the number is then the next free one"),
    };
    let version = named(&version)?;
    refuse_early(&version)?;
    let (version_id, name, change) = db.add_version(project.id, &version, title)?;
    if let Some(notes) = new.notes {
        db.note_version(version_id, notes)?;
    }
    let mut added = Vec::new();
    let mut named = Vec::new();
    for task in tasks.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        let (id, change) = db.add_plan_task(project.id, version_id, task)?;
        if change == db::Change::Added {
            added.push((id, task));
        }
        named.push(id);
    }
    if let Some(theme) = theme {
        db.put_under_theme(theme, &named)?;
    }
    if json {
        return version_show(&project.name, &[name], true);
    }
    let tasks = plural(added.len(), "task", "tasks");
    match change {
        db::Change::Added => println!("Added {name} to {}, with {tasks}", project.name),
        db::Change::Updated => println!("{name} is now called {}; {tasks} added", title.unwrap_or_default()),
        db::Change::Unchanged => println!("{name} was in the plan already; {tasks} added"),
    }
    let known = lessons::about_tasks(&db, &project.name, &added, Some(&db::today()))?;
    if !known.is_empty() {
        println!("Known about them already; `rigger event <id>` reads one whole:");
        known.iter().for_each(|one| println!("  {}", one.line()));
    }
    Ok(())
}

/// Gives a stage of the plan another number.
pub(crate) fn version_move(project: &str, from: &str, to: &str, shift: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let to = &named(to)?;
    refuse_early(to)?;
    let moved = db.move_version(project.id, from, to, shift)?;
    if json {
        // A number given by hand is the one change that can leave a gap.
        let (_, skipped) = plan_lines(&db, project.id, false)?;
        let more = serde_json::Map::from_iter([("skipped".to_string(), serde_json::to_value(skipped)?)]);
        return renumbered_json(&db, &project, &moved, more);
    }
    if moved.is_empty() {
        println!("{from} is {to} already; nothing moved");
    }
    say_renumbered(&moved);
    Ok(())
}

/// Closes the gaps in the numbers of a plan.
pub(crate) fn version_renumber(project: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let moved = db.close_ranks(project.id)?;
    if json {
        return renumbered_json(&db, &project, &moved, serde_json::Map::new());
    }
    if moved.is_empty() {
        println!("The numbers of {} follow one another already.", project.name);
    }
    say_renumbered(&moved);
    Ok(())
}

/// Says that versions went out in another's release, or will.
pub(crate) fn version_fold(project: &str, versions: &[String], into: &str, title: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let mut folded = Vec::new();
    for version in versions {
        folded.push(db.fold_version(project.id, version, into)?);
    }
    if let Some(title) = title.map(str::trim).filter(|t| !t.is_empty()) {
        db.add_version(project.id, into, Some(title))?;
    }
    let moved = match folded.iter().all(|one| one.went_out) {
        true => Vec::new(),
        false => db.close_ranks(project.id)?,
    };
    if json {
        let mut more = serde_json::Map::new();
        more.insert("into".to_string(), into.into());
        more.insert("folded".to_string(), serde_json::to_value(&folded)?);
        return renumbered_json(&db, &project, &moved, more);
    }
    for one in &folded {
        let named = one.title.as_deref().map(|t| format!(" · {t}")).unwrap_or_default();
        match one.went_out {
            true => println!("{}{named} went out in {into}", one.version),
            false => println!("{}{named} is part of {into} now, with {}", one.version, plural(one.tasks, "task", "tasks")),
        }
    }
    say_renumbered(&moved);
    Ok(())
}

/// Brings themes into a version, and to their place in it.
pub(crate) fn version_take(project: &str, version: &str, tasks: &[i64], at: Option<u32>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let (version, taken) = db.take_into(project.id, version, tasks, at.map(|at| at as usize))?;
    let card = db.version_card(project.id, Some(&version))?;
    let themes = db::by_theme(card.iter().flat_map(|card| &card.tasks));
    if json {
        return print_json(&serde_json::json!({
            "project": project.name,
            "version": version,
            "taken": taken,
            "tasks": card.iter().flat_map(|card| &card.tasks).map(|task| task.id).collect::<Vec<_>>(),
        }));
    }
    for (at, (theme, lines)) in themes
        .iter()
        .enumerate()
        .filter(|(_, (_, lines))| lines.iter().any(|line| taken.contains(&line.id)))
    {
        let title = theme.map_or(lines[0].title.as_str(), |theme| &theme.title);
        println!("{version} {} of {}: {}", at + 1, themes.len(), trim_to(title, 96));
    }
    Ok(())
}

/// Strikes a version nobody will build.
pub(crate) fn version_drop(project: &str, version: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let (dropped, tasks) = db.drop_version(project.id, version)?;
    let moved = db.close_ranks(project.id)?;
    if json {
        let mut more = serde_json::Map::new();
        more.insert("dropped".to_string(), dropped.into());
        more.insert("tasks".to_string(), tasks.into());
        return renumbered_json(&db, &project, &moved, more);
    }
    println!("Dropped {dropped} from the plan of {}, with {}", project.name, plural(tasks, "task", "tasks"));
    say_renumbered(&moved);
    Ok(())
}

/// What is to be done with lines a release left open.
pub(crate) enum Leftover<'a> {
    Done,
    Drop,
    To(&'a str),
}

/// Lists the lines releases left open, or settles them in one go.
pub(crate) fn version_leftovers(project: Option<&str>, versions: &[String], verdict: Option<&Leftover>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let projects = match project {
        Some(name) => vec![open_project(&db, name)?],
        None => db.projects()?,
    };
    let mut found = Vec::new();
    for project in projects {
        let mut left = db.leftovers(project.id)?;
        for version in versions {
            db::named_order(version)?;
            if !left.iter().any(|one| db::version_order(&one.version) == db::version_order(version)) {
                bail!(
                    "{} left nothing open in {version}; `rigger version leftovers {}` lists what it did",
                    project.name,
                    project.name
                );
            }
        }
        left.retain(|one| versions.is_empty() || versions.iter().any(|v| db::version_order(v) == db::version_order(&one.version)));
        if !left.is_empty() {
            found.push((project, left));
        }
    }
    let total: usize = found.iter().flat_map(|(_, left)| left).map(|one| one.tasks.len()).sum();
    for (project, left) in found.iter().filter(|_| verdict.is_some()) {
        project.ensure_working()?;
        let ids: Vec<i64> = left.iter().flat_map(|one| &one.tasks).map(|task| task.id).collect();
        match verdict {
            Some(Leftover::Done) => db.settle_leftovers(&ids, true)?,
            Some(Leftover::Drop) => db.settle_leftovers(&ids, false)?,
            Some(Leftover::To(version)) => {
                let to = db.version_id_of(project.id, version)?;
                db.carry_over(&ids, to)?;
            }
            None => {}
        }
    }
    let settled = verdict.map(|verdict| match verdict {
        Leftover::Done => "done".to_string(),
        Leftover::Drop => "dropped".to_string(),
        Leftover::To(version) => version.to_string(),
    });
    if json {
        let projects: Vec<_> = found
            .iter()
            .map(|(project, left)| serde_json::json!({ "project": project.name, "versions": left }))
            .collect();
        return print_json(&serde_json::json!({ "projects": projects, "tasks": total, "settled": settled }));
    }
    if found.is_empty() {
        println!("No release left a task open.");
        return Ok(());
    }
    match verdict {
        Some(Leftover::Done) => println!("{} closed, each on the day its version went out", plural(total, "task", "tasks")),
        Some(Leftover::Drop) => println!("{} struck", plural(total, "task", "tasks")),
        Some(Leftover::To(version)) => println!("{} carried over to {version}", plural(total, "task", "tasks")),
        None => list_leftovers(&found, total),
    }
    Ok(())
}

fn list_leftovers(found: &[(db::Project, Vec<db::Leftovers>)], total: usize) {
    for (at, (project, left)) in found.iter().enumerate() {
        if at > 0 {
            println!();
        }
        println!("{}", project.name);
        for one in left {
            let named = one.title.as_deref().map(|t| format!(" · {t}")).unwrap_or_default();
            println!("  {}{named}", one.version);
            for task in &one.tasks {
                println!("    [{}] {:<7} {}", task.id, task.status, context::headline(&task.title));
            }
        }
    }
    println!(
        "\n{} open in what went out: --done closes them, --drop strikes them, --to <VERSION> carries them over",
        plural(total, "task is", "tasks are")
    );
}

fn say_renumbered(moved: &[db::Renumbered]) {
    for step in moved {
        println!("{} is now {}", step.from, step.to);
    }
}

/// The plan after its numbers changed, with what changed them.
fn renumbered_json(db: &Db, project: &db::Project, moved: &[db::Renumbered], mut out: serde_json::Map<String, serde_json::Value>) -> Result<()> {
    let (versions, _) = plan_lines(db, project.id, false)?;
    out.insert("project".to_string(), project.name.clone().into());
    out.insert("moved".to_string(), serde_json::to_value(moved)?);
    out.insert("versions".to_string(), serde_json::to_value(versions)?);
    print_json(&serde_json::Value::Object(out))
}

/// A stage is a version, never an early build of one: by its numbers the early
/// build is that version, and a stage asked for under its name was that stage.
fn refuse_early(version: &str) -> Result<()> {
    if db::is_early(version) {
        bail!(
            "{version} is an early build, not a stage: plan {}, and its early builds are read from their tags",
            db::leads_to(version)
        );
    }
    Ok(())
}

/// The version a person typed, as the record names it.
pub(crate) fn named(typed: &str) -> Result<String> {
    crate::tags::named(typed).with_context(|| format!("'{typed}' is not a version; write it as a tag would be, such as v0.3.0"))
}

/// One version, whole.
///
/// The JSON is a contract, not a convenience: a release engine reads it to
/// learn which number goes out on Friday and under what title, so every
/// field is named on the reference page and a test holds the two together.
pub(crate) fn version_show(project: &str, versions: &[String], json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = open_project(&db, project)?;
    let named: Vec<Option<&str>> = match versions {
        [] => vec![None],
        several => several.iter().map(|version| Some(version.as_str())).collect(),
    };
    let mut cards = Vec::new();
    for version in named {
        let Some(card) = db.version_card(project.id, version)? else {
            // Only reachable without a version named: a named one that is not
            // in the record is refused by the lookup itself.
            match json {
                true => print_json(&serde_json::json!({ "project": project.name, "version": null }))?,
                false => println!("{} has no stage being built; every version in the record has shipped.", project.name),
            }
            return Ok(());
        };
        cards.push(card);
    }
    // Only the newest version can owe anything: see `delivery::owed`.
    let newest = db.latest_delivery(project.id)?.map(|newest| newest.version);
    let owed = |card: &VersionCard| match newest.as_deref() == Some(&card.version) {
        true => delivery::owed(&project, card.installed_at.as_deref(), card.deployed_at.as_deref()),
        false => Vec::new(),
    };
    if json {
        let mut whole: Vec<serde_json::Value> = cards.iter().map(|card| version_json(&project, card, &owed(card))).collect();
        return print_json(&match whole.len() {
            1 => whole.remove(0),
            _ => serde_json::json!({ "versions": whole }),
        });
    }
    let texts = cards
        .iter()
        .map(|card| version_text(&project, card, &owed(card)))
        .collect::<Result<Vec<_>, _>>()?;
    let rest = |shown: usize| {
        let left: Vec<&str> = cards[shown..].iter().map(|card| card.version.as_str()).collect();
        format!("rigger version show {} {}", project.name, left.join(" "))
    };
    print!("{}", fit::several(&texts, "\n", rest));
    Ok(())
}

/// How many of these themes have work left in them.
fn open_themes(themes: &[(Option<&db::Theme>, Vec<&db::Task>)]) -> usize {
    themes.iter().filter(|(_, tasks)| tasks.iter().any(|t| db::is_open_status(&t.status))).count()
}

fn version_json(project: &db::Project, card: &VersionCard, owed: &[delivery::Owed]) -> serde_json::Value {
    let themes = db::by_theme(&card.tasks);
    serde_json::json!({
        "project": project.name,
        "version": card.version,
        "title": card.title,
        "notes": card.notes,
        "status": card.status,
        "shipped_at": card.shipped_at,
        "shipped_in": card.shipped_in,
        "delivery": card.delivery,
        "registries": card.registries,
        "installed_at": card.installed_at,
        "deployed_at": card.deployed_at,
        "early": card.early,
        "milestone": card.milestone,
        "alpha": card.alpha,
        "owed": owed,
        "tasks": card.tasks,
        "open_tasks": card.tasks.iter().filter(|t| db::is_open_status(&t.status)).count(),
        "themes": themes.len(),
        "open_themes": open_themes(&themes),
    })
}

/// One version as it is printed.
fn version_text(project: &db::Project, card: &VersionCard, owed: &[delivery::Owed]) -> Result<String, std::fmt::Error> {
    let mut out = String::new();
    let open = card.tasks.iter().filter(|t| db::is_open_status(&t.status)).count();
    let themes = db::by_theme(&card.tasks);
    match &card.title {
        Some(title) => writeln!(out, "{} {} · {title}", project.name, card.version)?,
        None => writeln!(out, "{} {}", project.name, card.version)?,
    }
    writeln!(out)?;
    if let Some(notes) = &card.notes {
        writeln!(out, "{notes}\n")?;
    }
    if card.status == "shipped" {
        let on = card.shipped_at.as_deref().unwrap_or("an unknown day");
        match card.delivery {
            Some(delivery) => writeln!(out, "shipped    on {on} - {}", delivery.describe())?,
            None => match &card.shipped_in {
                Some(carrier) => writeln!(out, "shipped    on {on}, in {carrier}")?,
                None => writeln!(out, "shipped    on {on}")?,
            },
        }
        if !card.registries.is_empty() {
            writeln!(out, "reached    {}", card.registries.join(", "))?;
        }
        for (what, at, debt) in [
            ("installed", &card.installed_at, delivery::Owed::Install),
            ("deployed", &card.deployed_at, delivery::Owed::Deploy),
        ] {
            match at.as_deref().map(crate::db::day_of) {
                Some(day) => writeln!(out, "{what:<10} on {day}")?,
                None if owed.contains(&debt) => writeln!(out, "{what:<10} not yet")?,
                None => {}
            }
        }
    }
    if let Some(newest) = card.early.last() {
        let before = match card.early.len() - 1 {
            0 => String::new(),
            n => format!(", {n} before it"),
        };
        writeln!(out, "early      {} on {}{before}", newest.version, newest.shipped_at)?;
    }
    if card.alpha {
        writeln!(out, "the alpha, built beside the stable line")?;
    }
    if let Some(milestone) = &card.milestone {
        if let Some(promise) = &milestone.promise {
            writeln!(out, "promise    {promise}")?;
        }
        if !milestone.conditions.is_empty() {
            let met = milestone.conditions.len() - milestone.unmet();
            writeln!(
                out,
                "ready when {met} of {} met",
                plural(milestone.conditions.len(), "condition is", "conditions are")
            )?;
        }
        for condition in &milestone.conditions {
            writeln!(out, "  {}", condition_state(condition))?;
        }
    }
    // Without a theme named, themes and tasks are the same count.
    if themes.iter().any(|(theme, _)| theme.is_some()) {
        writeln!(out, "themes     {} open of {}", open_themes(&themes), themes.len())?;
    }
    writeln!(out, "tasks      {} open of {}", open, card.tasks.len())?;
    for (theme, tasks) in &themes {
        if let Some(theme) = theme {
            let mark = theme.mockup_mark().map(|mark| format!("  ({mark})")).unwrap_or_default();
            writeln!(out, "  {} [theme {}]{mark}", theme.title, theme.id)?;
        }
        let indent = if theme.is_some() { "  " } else { "" };
        for task in tasks {
            let back = if task.woke.is_some() {
                format!("  ({})", context::BACK)
            } else {
                String::new()
            };
            writeln!(out, "  {indent}[{}] {:<7} {}{back}", task.id, task.status, task.title)?;
        }
    }
    Ok(out)
}
