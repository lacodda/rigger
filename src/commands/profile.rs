//! `rigger init`, `profile` and `backup`: where the record lives, and the copies taken of it.

use anyhow::{Context, Result, bail};
use std::path::PathBuf;

use crate::commands::{days_since_utc, plural, print_json};
use crate::db;
use crate::db::Db;
use crate::paths;
use crate::profile;

/// How many copies `backup` keeps when nothing else is asked.
///
/// Enough that a fault noticed a few sittings late still has a copy from
/// before it, few enough that a database of a few megabytes does not turn
/// its own directory into a disk problem.
pub(crate) const KEEP_BACKUPS: usize = 10;

/// When `doctor` starts saying the insurance is old, and when it says it is
/// a problem. A day is one sitting's worth of work at risk; a week is the
/// point where the copy no longer resembles the record.
pub(crate) const BACKUP_STALE_DAYS: i64 = 1;

const BACKUP_OLD_DAYS: i64 = 7;

/// How `doctor` judges the age of the newest copy: fresh, stale, old, or
/// none at all. One function so the JSON and the printed line cannot drift.
pub(crate) fn backup_state(age_days: Option<i64>) -> &'static str {
    match age_days {
        None => "none",
        Some(d) if d >= BACKUP_OLD_DAYS => "old",
        Some(d) if d >= BACKUP_STALE_DAYS => "stale",
        Some(_) => "fresh",
    }
}

pub(crate) fn backup(keep: usize, list: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    if list {
        let copies = db.backups()?;
        if json {
            let rows: Vec<serde_json::Value> = copies
                .iter()
                .map(|path| {
                    let taken_at = path.file_name().and_then(|n| db::stamp_of(&n.to_string_lossy()));
                    serde_json::json!({ "path": path, "taken_at": taken_at })
                })
                .collect();
            return print_json(&serde_json::json!({ "backups": rows }));
        }
        if copies.is_empty() {
            println!("No copies yet. Take one with: rigger backup");
            return Ok(());
        }
        println!("{} newest first:", plural(copies.len(), "copy", "copies"));
        for path in &copies {
            let age = path
                .file_name()
                .and_then(|n| db::stamp_of(&n.to_string_lossy()))
                .and_then(|at| days_since_utc(&at))
                .map(|d| match d {
                    0 => "today".to_string(),
                    1 => "yesterday".to_string(),
                    d => format!("{d} days ago"),
                })
                .unwrap_or_else(|| "unknown".to_string());
            println!("  {:<40} {age}", path.file_name().unwrap_or_default().to_string_lossy());
        }
        return Ok(());
    }
    let target = db.backup()?;
    let removed = db.prune_backups(keep)?;
    if json {
        return print_json(&serde_json::json!({ "backup": target, "removed": removed }));
    }
    println!("Copied to {}", target.display());
    if !removed.is_empty() {
        println!("Kept the {keep} newest, deleted {}.", plural(removed.len(), "older copy", "older copies"));
    }
    Ok(())
}

/// What was there of a record, and what had to be made.
pub(crate) struct Made {
    config: std::path::PathBuf,
    config_created: bool,
    /// The database itself is new.
    pub(crate) created: bool,
}

/// Makes the record, or as much of it as is not there yet.
pub(crate) fn make_record() -> Result<Made> {
    // The config first, so that a fresh install has a profile to speak of
    // and the file a person can edit is where `doctor` says it is.
    let config = profile::Config::path()?;
    let config_created = !config.exists();
    if config_created {
        profile::Config::default().save()?;
    }
    let path = paths::db_path()?;
    let created = !path.exists();
    if created {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        Db::create(&path)?;
    }
    Ok(Made {
        config,
        config_created,
        created,
    })
}

pub(crate) fn init(json: bool) -> Result<()> {
    let Made {
        config,
        config_created,
        created,
    } = make_record()?;
    let db = Db::open(&paths::db_path()?)?;
    if json {
        return print_json(&serde_json::json!({
            "config": config,
            "config_created": config_created,
            "profile": profile::Config::load()?.current_name(),
            "database": db.path(),
            "created": created,
            "schema": db.schema_version()?,
        }));
    }
    if config_created {
        println!("Created {} with the '{}' profile", config.display(), profile::DEFAULT);
    }
    if !created {
        println!("Already initialised: {}", db.path().display());
        return Ok(());
    }
    println!("Created {} (schema version {})", db.path().display(), db.schema_version()?);
    println!("Next: rigger project add <path>");
    Ok(())
}

pub(crate) fn profile_list(json: bool) -> Result<()> {
    let config = profile::Config::load()?;
    let current = config.current_name();
    if json {
        let rows: Vec<serde_json::Value> = config
            .profiles
            .iter()
            .map(|(name, p)| serde_json::json!({ "name": name, "current": *name == current, "profile": p }))
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    let width = config.profiles.keys().map(String::len).max().unwrap_or(0);
    for (name, p) in &config.profiles {
        let mark = if *name == current { "*" } else { " " };
        println!("{mark} {name:width$}  {}  {}", p.kind.as_str(), profile::db_path_for(name)?.display());
    }
    Ok(())
}

pub(crate) fn profile_show(name: Option<&str>, json: bool) -> Result<()> {
    let config = profile::Config::load()?;
    let name = name.map(str::to_string).unwrap_or_else(|| config.current_name());
    let Some(p) = config.profiles.get(&name) else {
        bail!("no profile named '{name}'; see `rigger profile list`");
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "name": name, "profile": p }))?);
        return Ok(());
    }
    println!("{name}");
    println!("  kind:      {}", p.kind.as_str());
    println!("  database:  {}", profile::db_path_for(&name)?.display());
    if !p.roots.is_empty() {
        println!(
            "  roots:     {}",
            p.roots.iter().map(|r| r.display().to_string()).collect::<Vec<_>>().join(", ")
        );
    }
    if let Some(hubs) = &p.hubs {
        println!("  hubs:      {}", hubs.display());
    }
    match &p.trays {
        Some(trays) => println!("  trays:     {}", trays.display()),
        None => println!("  trays:     {}", profile::dir(&name)?.join("trays").display()),
    }
    println!("  config:    {}", profile::Config::path()?.display());
    Ok(())
}

pub(crate) fn profile_use(name: &str, json: bool) -> Result<()> {
    let mut config = profile::Config::load()?;
    if !config.profiles.contains_key(name) {
        bail!("no profile named '{name}'; see `rigger profile list`");
    }
    config.current = name.to_string();
    config.save()?;
    if json {
        return profile_show(Some(name), true);
    }
    println!("Every command now uses the '{name}' profile");
    if std::env::var_os(profile::PROFILE_ENV).is_some() {
        println!("  note: {} is set and overrides this while it is", profile::PROFILE_ENV);
    }
    Ok(())
}

/// Adds a profile and its database. The database is created here rather
/// than on first use, so that `profile list` can point at a file that is
/// there.
pub(crate) fn profile_add(name: &str, p: profile::Profile, use_it: bool, json: bool) -> Result<()> {
    if name.trim().is_empty() || name.contains(['/', '\\', ' ']) {
        bail!("a profile name is one word, without slashes: '{name}' is not");
    }
    let mut config = profile::Config::load()?;
    if config.profiles.contains_key(name) {
        bail!("a profile named '{name}' already exists; see `rigger profile show {name}`");
    }
    let path = profile::db_path_for(name)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    if !path.exists() {
        Db::create(&path)?;
    }
    config.profiles.insert(name.to_string(), p.clone());
    if use_it {
        config.current = name.to_string();
    }
    config.save()?;
    if json {
        return profile_show(Some(name), true);
    }
    println!("Added the '{name}' profile ({}) with its database at {}", p.kind.as_str(), path.display());
    match use_it {
        true => println!("Every command now uses it"),
        false => println!("Switch to it with: rigger profile use {name}"),
    }
    Ok(())
}

/// Changes what a profile says about itself. Only the fields given change;
/// the roots given replace the roots it had, because a list appended to
/// can never be shortened.
pub(crate) fn profile_set(name: Option<&str>, roots: Vec<PathBuf>, hubs: Option<PathBuf>, trays: Option<PathBuf>, json: bool) -> Result<()> {
    let mut config = profile::Config::load()?;
    let name = name.map(str::to_string).unwrap_or_else(|| config.current_name());
    let Some(p) = config.profiles.get_mut(&name) else {
        bail!("no profile named '{name}'; see `rigger profile list`");
    };
    if roots.is_empty() && hubs.is_none() && trays.is_none() {
        bail!("nothing to set; give --root, --hubs or --trays");
    }
    if !roots.is_empty() {
        p.roots = roots;
    }
    if let Some(hubs) = hubs {
        p.hubs = Some(hubs);
    }
    if let Some(trays) = trays {
        p.trays = Some(trays);
    }
    config.save()?;
    if json {
        return profile_show(Some(&name), true);
    }
    println!("Profile '{name}' updated");
    profile_show(Some(&name), false)
}
