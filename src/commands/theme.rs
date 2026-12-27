//! `rigger theme`: which lines of a plan make up one coherent thing.

use anyhow::Result;

use super::{plural, print_json};
use crate::db::{Db, Theme, theme_names};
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

pub(crate) fn theme_mockup_wanted(ids: &[i64], json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let themes = db.want_mockup(ids)?;
    if json {
        return print_mockup(&themes, None);
    }
    for theme in &themes {
        println!("{}", theme.marked());
    }
    Ok(())
}

pub(crate) fn theme_mockup_shown(ids: &[i64], url: &str, text: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let (themes, question) = db.show_mockup(ids, url, text)?;
    if json {
        return print_mockup(&themes, Some(question));
    }
    println!("{}", shown_line(&themes, question));
    Ok(())
}

pub(crate) fn theme_mockup_approved(ids: &[i64], url: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let themes = db.approve_mockup(ids, url)?;
    if json {
        return print_mockup(&themes, None);
    }
    println!("The mockup of {} is approved; the work may begin", theme_names(&themes));
    Ok(())
}

pub(crate) fn theme_mockup_none(ids: &[i64], json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let themes = db.forget_mockup(ids)?;
    if json {
        return print_mockup(&themes, None);
    }
    println!("No mockup is needed for {}", theme_names(&themes));
    Ok(())
}

fn print_mockup(themes: &[Theme], question: Option<i64>) -> Result<()> {
    print_json(&serde_json::json!({ "themes": themes, "question": question }))
}

/// What showing a mockup did, the same words for a person and an assistant.
pub(crate) fn shown_line(themes: &[Theme], question: i64) -> String {
    format!(
        "The mockup of {} waits in the owner's inbox [{question}]; its code waits for their word",
        theme_names(themes)
    )
}
