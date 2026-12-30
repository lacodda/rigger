//! `rigger backup` and `rigger restore`: the copies of the record.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use crate::commands::{plural, print_json};
use crate::copies::{self, Taken};
use crate::db::{self, Db, Salvaged, Tally};
use crate::paths;
use crate::rescue::{Found, Places, State};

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
            println!("  {:<44} {}", path.file_name().unwrap_or_default().to_string_lossy(), copies::age_of(path));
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

/// Finds the copy meant: a file, a folder of copies - its newest - or the name
/// of one in either place.
fn copy_meant(asked: &str, places: &Places) -> Result<PathBuf> {
    let path = PathBuf::from(asked);
    if path.is_file() {
        return Ok(path);
    }
    if path.is_dir() {
        let newest = db::copies_in(&path, "rigger").into_iter().next();
        return newest.with_context(|| format!("no copy of a record in {}", path.display()));
    }
    places
        .named(asked)
        .with_context(|| format!("no copy at {asked}; `rigger restore` lists those there are"))
}

/// One copy of a list, and what is in it.
#[derive(serde::Serialize)]
struct Listed {
    path: PathBuf,
    taken_at: Option<String>,
    holds: Option<Tally>,
    /// Why it says nothing of what it holds.
    error: Option<String>,
}

/// Every copy there is, with what each holds beside what the record does: which
/// one to go back to is told by the day and by the numbers.
fn restore_list(record: &Found, places: &Places, path: &Path, json: bool) -> Result<()> {
    let now = db::tally_of(path);
    let look = |copy: &PathBuf| {
        let held = db::glance_into(copy);
        Listed {
            path: copy.clone(),
            taken_at: copies::taken_at(copy),
            error: held.as_ref().err().map(|e| format!("{e:#}")),
            holds: held.ok().map(|held| held.holds),
        }
    };
    let folders = std::iter::once(&places.beside).chain(&places.elsewhere);
    if json {
        let copies: Vec<Listed> = folders.flat_map(|place| &place.copies).map(look).collect();
        return print_json(&serde_json::json!({ "record": { "state": record.state, "holds": now }, "copies": copies }));
    }
    if places.count() == 0 {
        println!("No copies yet. Take one with: rigger backup");
        return Ok(());
    }
    let columns = |holds: &Tally| {
        let holds = [holds.projects, holds.versions, holds.tasks, holds.sessions, holds.events];
        holds.map(|n| format!("{n:>9}")).concat()
    };
    println!(
        "  {:<44} {:<12}{}",
        "",
        "taken",
        ["projects", "versions", "tasks", "sessions", "events"]
            .map(|name| format!("{name:>9}"))
            .concat()
    );
    match (&now, record.state) {
        (_, State::Missing | State::Empty) => {}
        (Some(holds), state) => println!(
            "  {:<44} {:<12}{}",
            if state == State::Damaged { "the record, damaged" } else { "the record" },
            "",
            columns(holds)
        ),
        (None, _) => println!("  the record, damaged past counting"),
    }
    for place in folders.filter(|place| !place.copies.is_empty()) {
        if place.folder != places.beside.folder {
            println!("in {}", place.folder.display());
        }
        for copy in &place.copies {
            let name = copy.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let found = look(copy);
            match found.holds {
                Some(holds) => println!("  {name:<44} {:<12}{}", copies::age_of(copy), columns(&holds)),
                None => println!("  {name:<44} {:<12} damaged", copies::age_of(copy)),
            }
        }
    }
    println!("`rigger restore <COPY>` puts one in place of the record, which is kept aside; with --check it only looks.");
    Ok(())
}

pub(crate) fn restore(asked: Option<&str>, check: bool, json: bool) -> Result<()> {
    let path = paths::db_path()?;
    let mut record = Found::at(&path)?;
    let places = record.places.take().unwrap_or_else(|| Places::of(&path));
    let Some(asked) = asked else {
        return restore_list(&record, &places, &path, json);
    };
    let copy = copy_meant(asked, &places)?;
    let holds = db::look_into(&copy)?;
    // Counted before anything is touched: it is what the copy does not have.
    let was = db::tally_of(&path).filter(|_| matches!(record.state, State::Sound | State::Damaged));
    if check {
        if json {
            return print_json(&serde_json::json!({
                "copy": copy, "taken_at": copies::taken_at(&copy), "holds": holds, "was": was, "aside": null, "restored": false,
                "salvaged": null, "settings": null, "absent": [],
            }));
        }
        println!("{} is sound: {}.", copy.display(), copies::when(&copy));
        print_tally(was.as_ref(), &holds, "copy");
        match record.state {
            State::Damaged => {
                println!("Nothing was changed. `rigger restore` without --check puts it in place of the record, which is damaged, with what was written since.")
            }
            _ => println!("Nothing was changed. `rigger restore` without --check puts it in place of the record."),
        }
        return Ok(());
    }
    // What is there now is never lost: a copy of it, or, when it is damaged and
    // a copy would not be one, the file itself under another name.
    let (db, aside, salvaged) = match record.state {
        State::Missing | State::Empty => {
            crate::commands::profile::found_record(&path)?;
            (put_back(&path, &copy)?, None, None)
        }
        State::Sound => match Db::open(&path) {
            Ok(db) => {
                let aside = db.backup()?;
                (put_back(&path, &copy)?, Some(aside), None)
            }
            // Whole, and not to be worked on: a newer rigger wrote it.
            Err(why) => {
                let aside = db::lay_aside(&path)?;
                eprintln!("note: the record as it was could not be read: {why:#}");
                std::fs::remove_file(&path).with_context(|| format!("cannot put another in place of {}; close what has it open", path.display()))?;
                Db::create(&path)?;
                (put_back(&path, &copy)?, Some(aside), None)
            }
        },
        State::Damaged => {
            let aside = db::lay_aside(&path)?;
            let (db, salvaged) = Db::over_the_damaged(&path, &copy, &aside)?;
            let salvaged = salvaged.map_err(|why| eprintln!("note: nothing could be taken out of the damaged record: {why:#}"));
            (db, Some(aside), salvaged.ok())
        }
    };
    copies::forget(&db);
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
            "salvaged": salvaged, "settings": settings, "absent": absent,
        }));
    }
    match &salvaged {
        Some(_) => println!("The record is back: the copy taken {}, and what was written after it.", copies::when(&copy)),
        None => println!("The record is as it was {}.", copies::when(&copy)),
    }
    print_tally(was.as_ref(), &holds, "now");
    if let Some(salvaged) = &salvaged {
        say_salvaged(salvaged);
    }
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

fn put_back(path: &Path, copy: &Path) -> Result<Db> {
    let mut db = Db::open(path)?;
    db.take_from(copy)?;
    Ok(db)
}

/// What came out of a damaged record besides the copy, and what did not.
fn say_salvaged(salvaged: &Salvaged) {
    let count = |n: u64, one: &str, many: &str| (n > 0).then(|| plural(n as usize, one, many));
    let new = &salvaged.written;
    let written: Vec<String> = [
        count(new.projects, "project", "projects"),
        count(new.versions, "version", "versions"),
        count(new.tasks, "task", "tasks"),
        count(new.sessions, "session", "sessions"),
        count(new.events, "event", "events"),
        count(salvaged.others, "other row", "other rows"),
    ]
    .into_iter()
    .flatten()
    .collect();
    match (written.is_empty(), salvaged.changed) {
        (true, 0) => println!("The damaged record held nothing the copy has not."),
        (true, n) => println!("Taken from the damaged record: {} changed since the copy.", plural(n as usize, "row", "rows")),
        (false, 0) => println!("Taken from the damaged record, written after the copy: {}.", written.join(", ")),
        (false, n) => println!(
            "Taken from the damaged record, written after the copy: {}; and {} changed since.",
            written.join(", "),
            plural(n as usize, "row", "rows")
        ),
    }
    if salvaged.gone > 0 {
        println!(
            "{} written after the copy could not be read, and {} gone.",
            plural(salvaged.gone as usize, "row", "rows"),
            if salvaged.gone == 1 { "is" } else { "are" }
        );
    }
    if !salvaged.cut_short.is_empty() {
        println!(
            "The end of {} could not be read: what was written there last may be gone, and nothing says how much.",
            salvaged.cut_short.join(", ")
        );
    }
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

fn print_tally(was: Option<&Tally>, holds: &Tally, second: &str) {
    let rows = |counts: &Tally| [counts.projects, counts.versions, counts.tasks, counts.sessions, counts.events];
    let names = ["projects", "versions", "tasks", "sessions", "events"];
    let was = was.map(rows);
    if was.is_some() {
        println!("  {:<10} {:>8} {second:>8}", "", if second == "now" { "before" } else { "record" });
    }
    for (at, (name, holds)) in names.iter().zip(rows(holds)).enumerate() {
        match was {
            Some(was) => println!("  {name:<10} {:>8} {holds:>8}", was[at]),
            None => println!("  {name:<10} {holds:>8}"),
        }
    }
}
