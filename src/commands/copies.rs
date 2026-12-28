//! `rigger backup` and `rigger restore`: the copies of the record.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::commands::{days_since_utc, plural, print_json};
use crate::copies::{self, Taken};
use crate::db::{self, Db, Tally};
use crate::paths;

pub(crate) fn backup(keep: usize, list: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    if list {
        return backup_list(&db, json);
    }
    let taken = copies::take(&db, keep)?;
    if json {
        return print_json(&taken);
    }
    println!("Copied to {}", taken.backup.display());
    say_elsewhere(&taken);
    if !taken.removed.is_empty() {
        println!(
            "Deleted {}: the {} stay, one of each day for a week and one of each week for two months.",
            plural(taken.removed.len(), "older copy", "older copies"),
            plural(keep.max(1), "newest", "newest")
        );
    }
    Ok(())
}

/// What came of the second place, on a line of its own.
pub(crate) fn say_elsewhere(taken: &Taken) {
    let Some(elsewhere) = &taken.elsewhere else { return };
    match (&elsewhere.path, &elsewhere.error) {
        (Some(path), _) => println!("and to    {}", path.display()),
        (None, Some(why)) => eprintln!("note: no copy went to the second place: {why}"),
        (None, None) => {}
    }
}

fn backup_list(db: &Db, json: bool) -> Result<()> {
    let here = db.backups()?;
    let elsewhere = copies::second_place(db)?.map(|folder| (db::copies_in(&folder, &db.stem()), folder));
    if json {
        let rows = |copies: &[PathBuf]| -> Vec<serde_json::Value> {
            let row = |path: &PathBuf| serde_json::json!({ "path": path, "taken_at": copies::taken_at(path) });
            copies.iter().map(row).collect()
        };
        return print_json(&serde_json::json!({
            "backups": rows(&here),
            "elsewhere": elsewhere.as_ref().map(|(copies, folder)| {
                serde_json::json!({ "folder": folder, "reachable": folder.is_dir(), "backups": rows(copies) })
            }),
        }));
    }
    let print = |copies: &[PathBuf]| {
        for path in copies {
            println!("  {:<44} {}", path.file_name().unwrap_or_default().to_string_lossy(), age_of(path));
        }
    };
    match here.len() {
        0 => println!("No copies yet. Take one with: rigger backup"),
        n => println!("{} beside the record, newest first:", plural(n, "copy", "copies")),
    }
    print(&here);
    match &elsewhere {
        None => println!("\nNo second place: `rigger profile set --copies <DIR>` names one, on another disk or in a folder a cloud takes away."),
        Some((_, folder)) if !folder.is_dir() => println!("\n{} is out of reach, or no copy has gone there yet.", folder.display()),
        Some((copies, folder)) => {
            println!("\n{} in {}:", plural(copies.len(), "copy", "copies"), folder.display());
            print(copies);
        }
    }
    Ok(())
}

fn age_of(copy: &Path) -> String {
    match copies::taken_at(copy).and_then(|at| days_since_utc(&at)) {
        None => "unknown".to_string(),
        Some(0) => "today".to_string(),
        Some(1) => "yesterday".to_string(),
        Some(days) => format!("{days} days ago"),
    }
}

/// Finds the copy meant: a file, a folder of copies - its newest - or the name
/// of one in either place.
fn copy_meant(asked: &str) -> Result<PathBuf> {
    let path = PathBuf::from(asked);
    if path.is_file() {
        return Ok(path);
    }
    if path.is_dir() {
        let newest = db::copies_in(&path, "rigger").into_iter().next();
        return newest.with_context(|| format!("no copy of a record in {}", path.display()));
    }
    // Asked by its name, it is looked for where the copies of this record are.
    let folder = paths::db_path()?.parent().map(Path::to_path_buf);
    let second = Db::current().ok().and_then(|db| copies::second_place(&db).ok().flatten());
    for place in folder.into_iter().chain(second) {
        if place.join(asked).is_file() {
            return Ok(place.join(asked));
        }
    }
    bail!("no copy at {asked}; `rigger backup --list` names those there are")
}

pub(crate) fn restore(asked: &str, check: bool, json: bool) -> Result<()> {
    let copy = copy_meant(asked)?;
    let holds = db::look_into(&copy)?;
    let path = paths::db_path()?;
    // Counted before anything is touched: it is what the copy does not have.
    let current = match path.exists() {
        true => Some(Db::current().and_then(|db| Ok((db.tally()?, db))).map_err(|e| format!("{e:#}"))),
        false => None,
    };
    if check {
        let now = current.as_ref().and_then(|current| current.as_ref().ok()).map(|(counts, _)| counts);
        if json {
            return print_json(&serde_json::json!({
                "copy": copy, "taken_at": copies::taken_at(&copy), "holds": holds, "was": now, "aside": null, "restored": false,
                "settings": null, "absent": [],
            }));
        }
        println!("{} is sound: {}.", copy.display(), when(&copy));
        print_tally(now, &holds);
        println!("Nothing was changed. `rigger restore` without --check puts it in place of the record.");
        return Ok(());
    }
    // What is there now is never lost: a copy of it, or, when it is too
    // damaged to be copied, the file itself under another name.
    let (was, aside) = match current {
        None => {
            crate::commands::profile::make_record()?;
            (None, None)
        }
        Some(Ok((counts, db))) => (Some(counts), Some(db.backup()?)),
        Some(Err(why)) => {
            let aside = set_aside(&path)?;
            eprintln!("note: the record as it was could not be read: {why}");
            Db::create(&path)?;
            (None, Some(aside))
        }
    };
    let mut db = Db::current()?;
    db.take_from(&copy)?;
    let holds = db.tally()?;
    // The record is back by now, so what is wrong with the settings is said
    // and is no failure of it.
    let settings = copies::take_settings(&db).unwrap_or_else(|e| {
        eprintln!("note: {e:#}");
        None
    });
    let absent = absent(&db)?;
    if json {
        return print_json(&serde_json::json!({
            "copy": copy, "taken_at": copies::taken_at(&copy), "holds": holds, "was": was, "aside": aside, "restored": true,
            "settings": settings, "absent": absent,
        }));
    }
    println!("The record is as it was {}.", when(&copy));
    print_tally(was.as_ref(), &holds);
    if let Some(aside) = aside {
        println!("What stood here until now is kept in {}", aside.display());
    }
    if settings.is_some() {
        println!("The profile takes the settings it had then: `rigger profile show`.");
    }
    if !absent.is_empty() {
        println!(
            "{} of its projects have no folder at the path it knows. If they lie elsewhere now: `rigger project moved <FROM> <TO>`; `rigger doctor` names them.",
            absent.len()
        );
    }
    Ok(())
}

/// A project whose folder is not where the record says.
#[derive(serde::Serialize)]
pub(crate) struct Absent {
    pub(crate) project: String,
    pub(crate) path: String,
    pub(crate) remote: Option<String>,
}

/// The projects in the work whose folders are not on this machine.
pub(crate) fn absent(db: &Db) -> Result<Vec<Absent>> {
    let gone = db
        .projects()?
        .into_iter()
        .filter(|project| project.kind.has_a_place() && !Path::new(&project.path).is_dir());
    Ok(gone
        .map(|project| Absent {
            project: project.name,
            path: project.path,
            remote: project.remote,
        })
        .collect())
}

/// Moves a file that cannot be read out of the way, under a name of its own.
fn set_aside(path: &Path) -> Result<PathBuf> {
    let stamp = db::now().replace([':', '-'], "").replace('T', "-").replace('Z', "");
    let aside = path.with_file_name(format!("rigger.damaged-{stamp}.db"));
    std::fs::rename(path, &aside).with_context(|| format!("cannot move {} aside; close what has it open", path.display()))?;
    Ok(aside)
}

fn when(copy: &Path) -> String {
    match copies::taken_at(copy) {
        Some(at) => format!("on {} at {} UTC, {}", &at[..10], &at[11..16], age_of(copy)),
        None => "when that copy was taken".to_string(),
    }
}

fn print_tally(was: Option<&Tally>, holds: &Tally) {
    let rows = |counts: &Tally| [counts.projects, counts.versions, counts.tasks, counts.sessions, counts.events];
    let names = ["projects", "versions", "tasks", "sessions", "events"];
    let was = was.map(rows);
    if was.is_some() {
        println!("  {:<10} {:>8} {:>8}", "", "record", "copy");
    }
    for (at, (name, holds)) in names.iter().zip(rows(holds)).enumerate() {
        match was {
            Some(was) => println!("  {name:<10} {:>8} {holds:>8}", was[at]),
            None => println!("  {name:<10} {holds:>8}"),
        }
    }
}
