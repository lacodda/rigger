//! `rigger tray`: the material that arrives for a task, and where it goes once sorted.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::card;
use crate::commands::task::card_or_in_hand;
use crate::commands::{plural, print_json};
use crate::db::Db;
use crate::doc;
use crate::paths;
use crate::recording;
use crate::tray;

pub(crate) fn tray_rules(max_mb: u64, video: bool) -> tray::Rules {
    tray::Rules {
        max_bytes: max_mb.saturating_mul(1024 * 1024),
        video,
    }
}

/// The card, and its tray made if it is not there yet.
fn open_tray(task: Option<&str>, command: &str) -> Result<(card::Card, PathBuf, bool)> {
    let db = Db::open(&paths::db_path()?)?;
    let card = card_or_in_hand(&db, task, command)?;
    let dir = tray::locate(&tray::root()?, &card)?;
    let made = tray::ensure(&dir, &card)?;
    Ok((card, dir, made))
}

pub(crate) fn tray_show(task: Option<&str>, json: bool) -> Result<()> {
    let (card, dir, made) = open_tray(task, "tray show")?;
    let tray = tray::read(&dir)?.context("the tray just made is not there")?;
    if json {
        let mut value = serde_json::to_value(&tray)?;
        value["card"] = serde_json::json!({ "key": card.key, "title": card.title });
        value["made"] = serde_json::Value::Bool(made);
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    println!("{} · {}", card.key, card.title);
    if made {
        println!("  made the tray, with a blank form to fill in");
    }
    println!("  tray:  {}", tray.path);
    println!("  form:  {} ({})", tray.form.path, if tray.form.filled { "filled" } else { "blank" });
    if tray.files.is_empty() {
        println!("  nothing waits in it");
    } else {
        println!("  {} waiting:", plural(tray.files.len(), "file", "files"));
        let width = tray.files.iter().map(|f| f.path.chars().count()).max().unwrap_or(0);
        for f in &tray.files {
            let when = f.modified.as_deref().map(tray::local_minute).unwrap_or_default();
            println!("    {:width$}  {:>9}  {when}", f.path, tray::size(f.bytes));
        }
    }
    if !tray.sorted.is_empty() {
        let rounds: Vec<String> = tray
            .sorted
            .iter()
            .map(|r| format!("{} ({})", r.day, plural(r.files, "file", "files")))
            .collect();
        println!("  sorted before: {}", rounds.join(", "));
    }
    Ok(())
}

pub(crate) fn tray_edit(task: Option<&str>, json: bool) -> Result<()> {
    let (card, dir, _) = open_tray(task, "tray edit")?;
    let form = dir.join(tray::FORM);
    doc::edit_file(&form)?;
    if json {
        return tray_show(Some(&card.key), true);
    }
    let filled = std::fs::read_to_string(&form).map(|t| tray::is_filled(&t)).unwrap_or(false);
    println!("The form of {} is {}: {}", card.key, if filled { "filled" } else { "blank" }, form.display());
    Ok(())
}

pub(crate) fn tray_fetch(task: Option<&str>, from: &[PathBuf], rules: tray::Rules, json: bool) -> Result<()> {
    let (card, dir, _) = open_tray(task, "tray fetch")?;
    let sources = match from.is_empty() {
        false => from.to_vec(),
        true => {
            let form = dir.join(tray::FORM);
            let linked = tray::linked_sources(&std::fs::read_to_string(&form).unwrap_or_default());
            if linked.is_empty() {
                bail!(
                    "nothing to fetch from: give --from <PATH>, or list the folders under \"Links to files\" in the form\n  {}",
                    form.display()
                );
            }
            linked
        }
    };
    if !json {
        println!(
            "Into the tray of {} from {}:",
            card.key,
            sources.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        );
    }
    let taken = tray::fetch(&dir, &sources, rules, &mut |item| print_taken(item, json))?;
    report_taken(&card, &dir, &taken, json)
}

pub(crate) fn tray_intake(task: Option<&str>, since: &str, rules: tray::Rules, json: bool) -> Result<()> {
    let seconds = tray::parse_window(since)?;
    let (card, dir, _) = open_tray(task, "tray intake")?;
    let folders = tray::intake_dirs();
    if folders.is_empty() {
        bail!("no folders to take from: the platform names none, and {} is not set", tray::INTAKE_ENV);
    }
    if !json {
        println!(
            "Into the tray of {}, what was written in the last {since} in {}:",
            card.key,
            folders.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        );
    }
    let taken = tray::intake(&dir, seconds, rules, &mut |item| print_taken(item, json))?;
    report_taken(&card, &dir, &taken, json)
}

/// A file as it lands, so a slow copy from a share is seen to be moving.
fn print_taken(item: &tray::Item, json: bool) {
    if !json {
        println!("  took {}  {}", item.path, tray::size(item.bytes));
    }
}

fn report_taken(card: &card::Card, dir: &Path, taken: &tray::Taken, json: bool) -> Result<()> {
    if json {
        let mut value = serde_json::to_value(taken)?;
        value["card"] = serde_json::Value::String(card.key.clone());
        value["path"] = serde_json::Value::String(dir.display().to_string());
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    // What was already there is the quiet case - a second fetch of the same
    // folder - and is counted rather than listed.
    let present = taken.skipped.iter().filter(|s| s.why == tray::Why::Present).count();
    for s in taken.skipped.iter().filter(|s| s.why != tray::Why::Present) {
        println!("  left {} ({}): {}", s.path, tray::size(s.bytes), s.why.describe());
    }
    let bytes: u64 = taken.taken.iter().map(|i| i.bytes).sum();
    let mut line = match taken.taken.len() {
        0 => "Took nothing".to_string(),
        n => format!("Took {} ({})", plural(n, "file", "files"), tray::size(bytes)),
    };
    if present > 0 {
        line.push_str(&format!("; {} already in the tray", plural(present, "was", "were")));
    }
    let left = taken.skipped.len() - present;
    if left > 0 {
        line.push_str(&format!(
            "; left {} where {}",
            plural(left, "file", "files"),
            if left == 1 { "it is" } else { "they are" }
        ));
    }
    println!("{line}\n  tray: {}", dir.display());
    Ok(())
}

pub(crate) fn tray_video(file: &Path, task: Option<&str>, at: &[f64], json: bool) -> Result<()> {
    let (card, dir, _) = open_tray(task, "tray video")?;
    let given = if file.exists() { file.to_path_buf() } else { dir.join(file) };
    if !given.is_file() {
        bail!("there is no recording {}, here or in the tray of {}", file.display(), card.key);
    }
    let path = dunce::canonicalize(&given).with_context(|| format!("cannot read {}", given.display()))?;
    let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let length = recording::length(&path)?;
    if let Some(past) = at.iter().find(|moment| **moment >= length) {
        bail!(
            "{} is {} long; there is nothing at {}",
            path.display(),
            recording::spoken(length),
            recording::spoken(*past)
        );
    }
    let mut pictures = Vec::new();
    if at.is_empty() {
        let moments = recording::moments(length);
        let kept = tray::keep_frames(&dir, &format!("{name}.jpg"), |to| recording::sheet(&path, &moments, to))?;
        pictures.push((kept, moments));
    }
    for moment in at {
        let named = format!("{name} {}.jpg", recording::spoken(*moment).replace(':', "-"));
        let kept = tray::keep_frames(&dir, &named, |to| recording::frame(&path, *moment, to))?;
        pictures.push((kept, vec![*moment]));
    }
    let said = |moments: &[f64]| moments.iter().map(|moment| recording::spoken(*moment)).collect::<Vec<_>>();
    if json {
        let pictures: Vec<_> = pictures
            .iter()
            .map(|(kept, moments)| serde_json::json!({ "path": kept.path, "bytes": kept.bytes, "moments": said(moments) }))
            .collect();
        return print_json(&serde_json::json!({
            "card": card.key,
            "path": dir.display().to_string(),
            "recording": path.display().to_string(),
            "seconds": length,
            "pictures": pictures,
        }));
    }
    println!("{} is {} long", path.display(), recording::spoken(length));
    for (kept, moments) in &pictures {
        println!("  {}  {}", kept.path, tray::size(kept.bytes));
        for row in said(moments).chunks(recording::SIDE).filter(|_| at.is_empty()) {
            println!("    {}", row.iter().map(|moment| format!("{moment:<9}")).collect::<String>().trim_end());
        }
    }
    if at.is_empty() {
        println!("--at <MOMENT> takes one of them whole");
    }
    println!("  tray: {}", dir.display());
    Ok(())
}

pub(crate) fn tray_done(task: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let card = card_or_in_hand(&db, task, "tray done")?;
    let dir = tray::locate(&tray::root()?, &card)?;
    let Some(before) = tray::read(&dir)? else {
        bail!("{} has no tray; `rigger tray show {}` makes one", card.key, card.key);
    };
    if !before.holds_anything() {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({ "card": card.key, "moved": 0, "archive": null, "form": false }))?
            );
        } else {
            println!("Nothing waits in the tray of {}; nothing to sort", card.key);
        }
        return Ok(());
    }
    let done = tray::done(&dir, &card, &jiff::ZonedDateTime::now().date().to_string())?;
    if json {
        let mut value = serde_json::to_value(&done)?;
        value["card"] = serde_json::Value::String(card.key.clone());
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    let form = if done.form {
        "; the filled form went with them, and the tray's is blank again"
    } else {
        ""
    };
    println!(
        "Sorted the tray of {}: {} moved to {}{form}",
        card.key,
        plural(done.moved, "entry", "entries"),
        done.archive
    );
    Ok(())
}

pub(crate) fn tray_list(json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let root = tray::root()?;
    let mut rows = Vec::new();
    for (name, tray) in tray::all(&root)? {
        if !tray.holds_anything() {
            continue;
        }
        let card = db.card_by_ref(&name)?;
        rows.push((name, card, tray));
    }
    if json {
        let out: Vec<serde_json::Value> = rows
            .iter()
            .map(|(name, card, tray)| {
                serde_json::json!({
                    "key": name,
                    "title": card.as_ref().map(|c| &c.title),
                    "status": card.as_ref().map(|c| &c.status),
                    "path": tray.path,
                    "files": tray.files.len(),
                    "form_filled": tray.form.filled,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    if rows.is_empty() {
        println!("Nothing waits in any tray ({})", root.display());
        return Ok(());
    }
    let width = rows.iter().map(|(n, _, _)| n.len()).max().unwrap_or(0);
    for (name, card, tray) in &rows {
        let mut what = Vec::new();
        if !tray.files.is_empty() {
            what.push(plural(tray.files.len(), "file", "files"));
        }
        if tray.form.filled {
            what.push("the form filled".to_string());
        }
        let title = card.as_ref().map(|c| c.title.as_str()).unwrap_or("(no card of that name)");
        println!("{name:width$}  {:<24} {title}", what.join(", "));
    }
    Ok(())
}
