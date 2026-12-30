//! `rigger init` and `profile`: where the record lives.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::commands::print_json;
use crate::db::{self, Db};
use crate::paths;
use crate::profile;
use crate::rescue::{Found, Places};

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
    let created = !db::is_there(&path)?;
    if created {
        begin_record(&path)?;
    }
    Ok(Made {
        config,
        config_created,
        created,
    })
}

/// Begins a record where none is known to have been. One begun beside the
/// copies of another that is gone would stand empty in its place, and nobody
/// would think to look for what is lost.
fn begin_record(path: &Path) -> Result<()> {
    let lost = Places::of(path).beside;
    if !lost.copies.is_empty() {
        bail!(
            "{}. To begin a new one instead, move the copies out of {}",
            Found::at(path)?.trouble(),
            lost.folder.display()
        );
    }
    found_record(path)
}

/// Begins a record at `path`, where there is none.
pub(crate) fn found_record(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    Db::create(path).map(drop)
}

pub(crate) fn init(json: bool) -> Result<()> {
    let Made {
        config,
        config_created,
        created,
    } = make_record()?;
    let db = Db::current()?;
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
    if let Some(copies) = &p.copies {
        println!("  copies:    {}", copies.display());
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
    if !db::is_there(&path)? {
        begin_record(&path)?;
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
pub(crate) fn profile_set(
    name: Option<&str>,
    roots: Vec<PathBuf>,
    hubs: Option<PathBuf>,
    trays: Option<PathBuf>,
    copies: Option<PathBuf>,
    json: bool,
) -> Result<()> {
    let mut config = profile::Config::load()?;
    let name = name.map(str::to_string).unwrap_or_else(|| config.current_name());
    let Some(p) = config.profiles.get_mut(&name) else {
        bail!("no profile named '{name}'; see `rigger profile list`");
    };
    if roots.is_empty() && hubs.is_none() && trays.is_none() && copies.is_none() {
        bail!("nothing to set; give --root, --hubs, --trays or --copies");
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
    if let Some(copies) = copies {
        // Said now, while the one who named it is here, and not at the end of
        // the first sitting that would have used it.
        if !copies.is_dir() {
            bail!("no folder at {}; make it first, so that a mistyped name does not become one", copies.display());
        }
        p.copies = Some(std::path::absolute(copies)?);
    }
    config.save()?;
    if json {
        return profile_show(Some(&name), true);
    }
    println!("Profile '{name}' updated");
    profile_show(Some(&name), false)
}
