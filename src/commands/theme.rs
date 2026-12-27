//! `rigger theme`: which lines of a plan make up one coherent thing.

use anyhow::Result;

use super::{plural, print_json};
use crate::db::{Db, Theme};
use crate::paths;

pub(crate) fn theme_set(title: &str, tasks: &[i64], json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let theme = db.put_under_theme(title, tasks)?;
    if json {
        return print_json(&serde_json::json!({ "theme": theme, "tasks": tasks }));
    }
    println!("{} [theme {}]: {}", theme.title, theme.id, plural(tasks.len(), "task", "tasks"));
    Ok(())
}

pub(crate) fn theme_clear(tasks: &[i64], json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let taken = db.take_out_of_theme(tasks)?;
    if json {
        return print_json(&serde_json::json!({ "tasks": tasks, "taken_out": taken }));
    }
    match taken {
        0 => println!("None of these was in a theme"),
        n => println!("{} out of a theme", plural(n, "task", "tasks")),
    }
    Ok(())
}

pub(crate) fn theme_rename(id: i64, title: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let was = db.rename_theme(id, title)?;
    let theme = db.theme(id)?;
    if json {
        return print_json(&serde_json::json!({ "theme": theme, "was": was }));
    }
    println!("{was} is now {}", theme.title);
    Ok(())
}

pub(crate) fn theme_close(id: i64, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let (theme, closed) = db.close_theme(id)?;
    if json {
        return print_json(&serde_json::json!({ "theme": theme, "closed": closed }));
    }
    println!("{}", closed_line(&theme, &closed));
    Ok(())
}

/// What closing a theme did, the same words for a person and an assistant.
pub(crate) fn closed_line(theme: &Theme, closed: &[i64]) -> String {
    match closed.len() {
        0 => format!("Nothing was open in {}", theme.title),
        n => format!("Closed {}: {}", theme.title, plural(n, "task", "tasks")),
    }
}
