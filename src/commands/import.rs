//! `rigger import` and `rigger adopt`: hubs, answers and directories of repositories read into the record.

use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

use crate::adopt;
use crate::answers;
use crate::commands::{first_line, open_project, plural, print_json, working_project};
use crate::db;
use crate::db::Db;
use crate::hub;
use crate::hubfile;
use crate::import;
use crate::profile;

/// Reads a questionnaire the owner answered into the record.
///
/// The page that produced it is where these answers otherwise stay, and a
/// plan made from them says what was decided without saying what it was
/// decided against - which is the half that answers "why this and not that"
/// a year later.
pub(crate) fn import_answers(project: &str, path: &Path, check: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = working_project(&db, project)?;
    let answers = answers::read(path)?;
    let entries = answers.entries();
    let at = answers.at().unwrap_or_else(db::now);

    if check {
        if json {
            let entries: Vec<serde_json::Value> = entries.iter().map(|e| serde_json::json!({ "kind": e.kind, "body": e.body })).collect();
            return print_json(&serde_json::json!({ "project": project.name, "would_take": entries }));
        }
        println!(
            "{} would take {} from {}:",
            project.name,
            plural(entries.len(), "event", "events"),
            path.display()
        );
        for entry in &entries {
            println!("  {:<9} {}", entry.kind, first_line(&entry.body));
        }
        return Ok(());
    }

    let mut added = 0usize;
    let mut already = 0usize;
    for entry in &entries {
        match db.record_event(project.id, entry.kind, &entry.body, &at, "owner")? {
            db::Change::Unchanged => already += 1,
            _ => added += 1,
        }
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "project": project.name,
                "added": added,
                "already_recorded": already,
            }))?
        );
        return Ok(());
    }
    println!("{}:", project.name);
    println!("  {:<10} {added} added", "answers");
    if already > 0 {
        // Reading the same page twice is ordinary - it is how a correction
        // to it is applied - and saying so is how that stays ordinary.
        println!("  {:<10} {already} already recorded", "");
    }
    Ok(())
}

/// The hub a command reads or writes when none is named: the one the record
/// knows, or - for the line's own place - the directory the profile keeps
/// every hub in, which is where the line's own files lie.
pub(crate) fn recorded_hub(project: &db::Project) -> Result<PathBuf> {
    if let Some(dir) = &project.hub_path {
        return Ok(PathBuf::from(dir));
    }
    if !hubfile::has_record_files(project) {
        let config = profile::Config::load()?;
        if project.name == config.current_name()
            && let Some(hubs) = config.current()?.1.hubs.clone()
        {
            return Ok(hubs);
        }
    }
    bail!("the record knows no hub for {}; name one with --hub", project.name)
}

pub(crate) fn import_hub(project: &str, hub_dir: Option<&Path>, check: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = open_project(&db, project)?;
    let hub_dir = match hub_dir {
        Some(dir) => dir.to_path_buf(),
        None => recorded_hub(&project)?,
    };
    // A retired project is read for its texts and files alone: its history
    // is closed, and the schema refuses new stages, sittings and events for
    // it - but what it wrote is not new history, it is the history kept.
    // The line's own place, the same: it has no plan to read.
    let reading = hubfile::reading_for(&db, &project, &hub_dir)?;
    let hub = hub::read_with(&hub_dir, &reading)?;
    // Where the hub is, so a later check can find it. Not guessed from the
    // repository path: the hubs of this line live in a notes vault. Spelt
    // the way the platform spells it, not the way the shell happened to.
    let hub_dir = &dunce::canonicalize(&hub_dir).unwrap_or(hub_dir);
    let run = |db: &Db| {
        // Only when the record knows no hub yet. Reading a directory is not
        // moving the hub there: an import from a scratch copy, or from a
        // folder holding one file to take in, made that folder the
        // project's hub until the next export, and every later check read
        // the wrong place.
        if project.hub_path.is_none() {
            db.set_hub_path(project.id, hub_dir)?;
        }
        import::import(db, project.id, &hub)
    };
    let mut report = match check {
        true => db.rehearse(run)?,
        false => run(&db)?,
    };
    report.texts_only = reading.texts_only;
    // A hub inside this one that no project names is left out of it, and
    // said: it is somebody's hub, not this place's texts.
    if !hubfile::has_record_files(&project) {
        for stray in hubfile::unrecorded_hubs(hub_dir, &hubfile::recorded_inside(&db, &project, hub_dir)?) {
            report.warnings.push(format!(
                "{} holds a plan or a changelog and no project names it as its hub; left out - `rigger import <project> --hub {}` reads it",
                stray.display(),
                stray.display()
            ));
        }
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if reading.texts_only {
        match &project.retired_at {
            Some(at) => println!(
                "note: {} is retired since {}: only its texts and files were read",
                project.name,
                crate::db::day_of(at)
            ),
            None => println!("note: {} is the line's own place: only its texts and files were read", project.name),
        }
    }
    for warning in &report.warnings {
        println!("note: {warning}");
    }
    if !report.untouched.is_empty() {
        println!("note: not read back, still what the record wrote: {}", report.untouched.join(", "));
    }
    if !report.changed() {
        println!("{}: nothing changed", project.name);
        return Ok(());
    }
    match check {
        true => println!("{} - what an import would change; nothing was written:", project.name),
        false => println!("{}:", project.name),
    }
    let line = |label: &str, added: u32, updated: u32| {
        if added + updated > 0 {
            println!("  {label:<10} {added} added, {updated} updated");
        }
    };
    line("versions", report.versions_added, report.versions_updated);
    line("tasks", report.tasks_added, report.tasks_updated);
    if report.tasks_moved > 0 {
        println!(
            "  {:<10} {} to the stage that now lists them",
            "moved",
            plural(report.tasks_moved as usize, "task", "tasks")
        );
    }
    if report.versions_dropped + report.tasks_dropped > 0 {
        println!(
            "  {:<10} {} and {} struck from the hub",
            "dropped",
            plural(report.versions_dropped as usize, "version", "versions"),
            plural(report.tasks_dropped as usize, "task", "tasks")
        );
    }
    if report.questions_withdrawn > 0 {
        println!(
            "  {:<10} {} struck from the hub",
            "withdrawn",
            plural(report.questions_withdrawn as usize, "question", "questions")
        );
    }
    if report.decisions_added > 0 {
        println!("  {:<10} {} added", "decisions", report.decisions_added);
    }
    if report.questions_added > 0 {
        println!("  {:<10} {} added", "questions", report.questions_added);
    }
    if report.wishes_added > 0 {
        println!("  {:<10} {} taken out of {}", "wishes", report.wishes_added, hub::WISHES_FILE);
    }
    line("diary", report.diary_added, report.diary_updated);
    line("documents", report.documents_added, report.documents_updated);
    line("files", report.files_added, report.files_updated);
    Ok(())
}

/// Records every checkout under a directory, and reads each one's hub and
/// tags - the three commands a project used to take, once for the line.
///
/// Told nothing, it walks the roots the profile names, with the profile's
/// hubs: a line that has said once where it keeps things need not say so
/// again every time it has grown.
pub(crate) fn adopt_root(root: Option<&Path>, hubs: Option<&Path>, check: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let config = profile::Config::load()?;
    let (name, current) = config.current()?;
    let roots: Vec<PathBuf> = match root {
        Some(root) => vec![root.to_path_buf()],
        None if current.roots.is_empty() => {
            bail!("profile '{name}' names no roots; give a directory, or set one with `rigger profile set {name} --root <dir>`")
        }
        None => current.roots.clone(),
    };
    let hubs = hubs.or(current.hubs.as_deref());
    let mut adopted = Vec::new();
    for root in &roots {
        adopted.extend(adopt::adopt(&db, root, hubs, check)?);
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&adopted)?);
        return Ok(());
    }
    let width = adopted.iter().map(|a| a.name.len()).max().unwrap_or(0);
    let mut recorded = 0;
    let mut known = 0;
    let mut without = 0;
    let mut skipped = 0;
    let mut hubs_read = 0;
    for a in &adopted {
        let status = match (&a.status, check) {
            (adopt::Status::Recorded, true) => "would record",
            (adopt::Status::Recorded, false) => "recorded",
            (adopt::Status::Known, _) => "known",
            (adopt::Status::NoHub, _) => "no hub",
            (adopt::Status::Skipped(_), _) => "skipped",
        };
        match &a.status {
            adopt::Status::Recorded => recorded += 1,
            adopt::Status::Known => known += 1,
            adopt::Status::NoHub => without += 1,
            adopt::Status::Skipped(_) => skipped += 1,
        }
        let hub = match (&a.hub, &a.status, check) {
            (_, adopt::Status::NoHub, _) => String::new(),
            (None, _, _) => "hub: none".to_string(),
            (Some(_), adopt::Status::Skipped(_), _) | (Some(_), _, true) => "hub: found".to_string(),
            (Some(_), _, false) => {
                hubs_read += 1;
                a.hub_summary()
            }
        };
        let git = match (&a.status, check) {
            (adopt::Status::Skipped(_) | adopt::Status::NoHub, _) | (_, true) => String::new(),
            _ if a.shipped + a.changes_read == 0 => "   git: nothing new".to_string(),
            _ => format!(
                "   git: {} shipped, {} read",
                plural(a.shipped as usize, "version", "versions"),
                plural(a.changes_read as usize, "change", "changes")
            ),
        };
        println!("{:width$}  {status:<12} {hub}{git}", a.name);
        if let adopt::Status::Skipped(reason) = &a.status {
            println!("{:width$}  {reason}", "");
        }
        if a.foreign {
            println!(
                "{:width$}  nothing in it is by you: {} out of the queue; `rigger priority {} 1` brings it in",
                "",
                if check { "it would stay" } else { "it stays" },
                a.name
            );
        }
        for warning in &a.warnings {
            println!("{:width$}  note: {warning}", "");
        }
    }
    let total = adopted.len();
    let verb = if check { "would be recorded" } else { "recorded" };
    let without = match without {
        0 => String::new(),
        n => format!(", {n} without a hub"),
    };
    println!(
        "\n{}: {recorded} {verb}, {known} known{without}, {skipped} skipped; {} read.",
        plural(total, "repository", "repositories"),
        plural(hubs_read, "hub", "hubs")
    );
    if check {
        println!("Nothing was written. Run again without --check to record them.");
    }
    Ok(())
}
