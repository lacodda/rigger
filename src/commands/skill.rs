//! `rigger skill`: the line's one skill, written from a template and the record.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::commands::{plural, print_json};
use crate::db::Db;
use crate::paths;
use crate::profile;
use crate::repo;
use crate::skill;

/// What a skill command did, as `--json` prints it.
fn print_skill_json(path: Option<&Path>, action: &str, text: &str, removed: &[PathBuf]) -> Result<()> {
    print_json(&serde_json::json!({ "path": path, "action": action, "text": text, "removed": removed }))
}

/// Writes the skill of the line from the template and the record.
///
/// Printed unless asked to install, so the first run shows what a skill
/// will say before anything is overwritten. Its name is the profile's: a line
/// of products and a ticket desk are different ways of working and should not
/// answer to one skill.
pub(crate) fn write_skill(install: bool, dir: Option<&Path>, replace: bool, template: Option<&Path>, print_template: bool, json: bool) -> Result<()> {
    if print_template {
        if json {
            return print_skill_json(None, "template", skill::DEFAULT_TEMPLATE, &[]);
        }
        print!("{}", skill::DEFAULT_TEMPLATE);
        return Ok(());
    }
    let db = Db::open(&paths::db_path()?)?;
    if !install {
        let (text, ..) = render(&db, template)?;
        if json {
            return print_skill_json(None, "printed", &text, &[]);
        }
        print!("{text}");
        return Ok(());
    }
    let written = install_skill(&db, template, dir, replace)?;
    if json {
        return print_skill_json(Some(&written.path), written.action, &written.text, &written.removed);
    }
    println!("{}", written.line);
    if let Some(gone) = taken_away(&written.removed) {
        println!("{gone}");
    }
    Ok(())
}

/// The skill, as it was put in its place.
pub(crate) struct Installed {
    pub(crate) path: PathBuf,
    /// `wrote`, `rewrote` or `unchanged`.
    pub(crate) action: &'static str,
    /// The skills of single projects it took the place of.
    pub(crate) removed: Vec<PathBuf>,
    text: String,
    /// The same for a person.
    line: String,
}

/// The skills that were taken away, for a person; nothing when none were.
pub(crate) fn taken_away(removed: &[PathBuf]) -> Option<String> {
    let names: Vec<_> = removed.iter().filter_map(|dir| dir.file_name()).map(|name| name.to_string_lossy()).collect();
    (!names.is_empty()).then(|| {
        let skills = plural(names.len(), "skill of a single project", "skills of single projects");
        format!("Took away {skills}, which it speaks for: {}.", names.join(", "))
    })
}

/// Puts the skill where the assistant reads it, unless a person wrote the one
/// that is there, and takes away the ones rigger wrote for single projects.
pub(crate) fn install_skill(db: &Db, template: Option<&Path>, dir: Option<&Path>, replace: bool) -> Result<Installed> {
    let (text, source, listed) = render(db, template)?;
    let line = profile::Config::load()?.current_name();
    let skills = match dir {
        Some(dir) => dir.to_path_buf(),
        None => skill::skills_dir()?,
    };
    let dir = skills.join(&line);
    let path = dir.join("SKILL.md");
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    if !before.is_empty() && !skill::is_generated(&before) && !replace {
        bail!(
            "{} was written by hand and rigger has not written it before.
Move what it says into the record, then run again with `--replace`.",
            path.display()
        );
    }
    let (action, said) = if before == text {
        ("unchanged", format!("{} is already what the template says.", path.display()))
    } else {
        std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        std::fs::write(&path, &text).with_context(|| format!("cannot write {}", path.display()))?;
        let (action, what) = if before.is_empty() { ("wrote", "Wrote") } else { ("rewrote", "Rewrote") };
        let listed = plural(listed, "project", "projects");
        (action, format!("{what} {} from {source}: {listed}.", path.display()))
    };
    Ok(Installed {
        path,
        action,
        removed: take_away_single(db, &skills, &line)?,
        text,
        line: said,
    })
}

/// Takes away the skills an older rigger wrote, one to a project: beside the
/// line's they are a second answer to the same request, and nobody writes
/// them anew.
///
/// Only what carries rigger's mark. The folder goes with the file when the
/// file was all it held; anything else in it is a person's and stays.
fn take_away_single(db: &Db, skills: &Path, line: &str) -> Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    for project in db.all_projects()?.into_iter().filter(|project| project.name != line) {
        let dir = skills.join(&project.name);
        let path = dir.join("SKILL.md");
        if !std::fs::read_to_string(&path).is_ok_and(|text| skill::is_generated(&text)) {
            continue;
        }
        std::fs::remove_file(&path).with_context(|| format!("cannot remove {}", path.display()))?;
        // Refused by the system when something else is in it.
        let _ = std::fs::remove_dir(&dir);
        removed.push(dir);
    }
    Ok(removed)
}

/// The skill as text, with where its template came from and how many projects
/// it lists.
fn render(db: &Db, template: Option<&Path>) -> Result<(String, skill::Source, usize)> {
    let line = profile::Config::load()?.current_name();
    let (template, source) = skill::load_template(template)?;
    let listed = listed_projects(db)?;
    Ok((skill::render(&template, &line, &listed)?, source, listed.len()))
}

/// Every project the line's skill lists, in the order it lists them.
///
/// A place the record keeps for itself is left out: it has no directory to
/// work in and no stage to continue, so naming it among the projects would
/// be offering an assistant somewhere it cannot go. A folder with no
/// repository is listed - it is worked on like any product.
fn listed_projects(db: &Db) -> Result<Vec<skill::Listed>> {
    let mut listed: Vec<skill::Listed> = db
        .projects()?
        .into_iter()
        .filter(|p| p.kind.has_a_place())
        .map(|p| skill::Listed {
            about: repo::about(&p),
            name: p.name,
            kind: p.kind,
            path: p.path,
        })
        .collect();
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(listed)
}

/// Rewrites the skill, when one has been installed.
///
/// The body lists the projects, so a project added after it was written
/// leaves it describing a line that is one short - and an assistant asked
/// to work on the new project reads a skill that has never heard of it.
/// Only when the file is already there: installing a skill is something
/// the owner asks for once, not something `project add` decides.
/// `say` is false under `--json`, where stdout holds one document and the
/// line about the skill would break it.
pub(crate) fn refresh_skill(db: &Db, say: bool) -> Result<()> {
    // Only inside the directory this run was pointed at. A run with a
    // record of its own has no business rewriting the skill in the owner's
    // home - and did, until a test's fixture turned up there.
    if !skill::may_refresh_installed() {
        return Ok(());
    }
    let line = profile::Config::load()?.current_name();
    let path = skill::skills_dir()?.join(&line).join("SKILL.md");
    let before = match std::fs::read_to_string(&path) {
        Ok(text) if skill::is_generated(&text) => text,
        _ => return Ok(()),
    };
    let (text, _, listed) = render(db, None)?;
    if text == before {
        return Ok(());
    }
    std::fs::write(&path, &text).with_context(|| format!("cannot write {}", path.display()))?;
    if say {
        println!("  {} now lists {}", path.display(), plural(listed, "project", "projects"));
    }
    Ok(())
}
