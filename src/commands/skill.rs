//! `rigger skill`: a project's thin skill, and the line's, written from a template and the record.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::commands::{open_project, plural, print_json, working_project};
use crate::db::Db;
use crate::paths;
use crate::profile;
use crate::repo;
use crate::skill;

/// Writes a project's skill from the template and the record.
///
/// Printed unless asked to install, so the first run shows what a skill
/// will say before anything is overwritten. A file somebody wrote by hand
/// is not replaced without `--replace`: what it holds may belong in the hub
/// first, and the mark is how the next run knows the file is rigger's.
/// What a skill command did, as `--json` prints it.
fn print_skill_json(path: Option<&Path>, action: &str, text: &str) -> Result<()> {
    print_json(&serde_json::json!({ "path": path, "action": action, "text": text }))
}

pub(crate) fn write_skill(
    project: Option<&str>,
    install: bool,
    dir: Option<&Path>,
    replace: bool,
    template: Option<&Path>,
    print_template: bool,
    json: bool,
) -> Result<()> {
    if print_template {
        // The template of the kind the named project is; a repository's when
        // none is named, since that is what most of a line is.
        let built_in = match project {
            Some(name) => skill::built_in(open_project(&Db::open(&paths::db_path()?)?, name)?.kind)?,
            None => skill::DEFAULT_TEMPLATE,
        };
        if json {
            return print_skill_json(None, "template", built_in);
        }
        print!("{built_in}");
        return Ok(());
    }
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project.unwrap_or_default())?;
    let (template, source) = skill::load_template(template, project.kind)?;
    let about = repo::about(&project);
    let fields = skill::Fields {
        name: &project.name,
        path: &project.path,
        remote: project.remote.as_deref(),
        hub: project.hub_path.as_deref().map(Path::new),
        about: about.as_deref(),
    };
    let rendered = skill::render(&template, &fields)?;
    for note in &rendered.notes {
        eprintln!("note: {note}");
    }
    if !install {
        if json {
            return print_skill_json(None, "printed", &rendered.text);
        }
        print!("{}", rendered.text);
        return Ok(());
    }

    let dir = match dir {
        Some(dir) => dir.to_path_buf(),
        None => skill::skills_dir()?,
    }
    .join(&project.name);
    let path = dir.join("SKILL.md");
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    if !before.is_empty() && !skill::is_generated(&before) && !replace {
        bail!(
            "{} was written by hand and rigger has not written it before.
Move what it says that only this project can say into the hub, then run again with `--replace`.",
            path.display()
        );
    }
    if before == rendered.text {
        if json {
            return print_skill_json(Some(&path), "unchanged", &rendered.text);
        }
        println!("{} is already what the template says.", path.display());
        return Ok(());
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    std::fs::write(&path, &rendered.text).with_context(|| format!("cannot write {}", path.display()))?;
    if json {
        return print_skill_json(Some(&path), if before.is_empty() { "wrote" } else { "rewrote" }, &rendered.text);
    }
    let what = if before.is_empty() { "Wrote" } else { "Rewrote" };
    println!("{what} {} from {source}.", path.display());
    Ok(())
}

/// One skill for the whole line, instead of one per project.
///
/// Seventeen near-identical skills were seventeen copies of the same
/// instructions, and a change to the ritual was seventeen rewrites - or,
/// as it usually went, one rewrite and sixteen files quietly stale. What
/// differs between them is the project's name, and a name is an argument,
/// not a file.
///
/// The name of the skill is the profile's: a line of products and a ticket
/// desk are different ways of working and should not answer to one skill.
pub(crate) fn write_line_skill(install: bool, dir: Option<&Path>, replace: bool, template: Option<&Path>, print_template: bool, json: bool) -> Result<()> {
    if print_template {
        if json {
            return print_skill_json(None, "template", skill::DEFAULT_LINE_TEMPLATE);
        }
        print!("{}", skill::DEFAULT_LINE_TEMPLATE);
        return Ok(());
    }
    let db = Db::open(&paths::db_path()?)?;
    if !install {
        let (rendered, ..) = render_line(&db, template)?;
        if json {
            return print_skill_json(None, "printed", &rendered);
        }
        print!("{rendered}");
        return Ok(());
    }
    let written = install_line(&db, template, dir, replace)?;
    if json {
        return print_skill_json(Some(&written.path), written.action, &written.text);
    }
    println!("{}", written.line);
    Ok(())
}

/// The line's skill, as it was put in its place.
pub(crate) struct Installed {
    pub(crate) path: PathBuf,
    /// `wrote`, `rewrote` or `unchanged`.
    pub(crate) action: &'static str,
    text: String,
    /// The same for a person.
    line: String,
}

/// Puts the line's skill where the assistant reads it, unless a person wrote
/// the one that is there.
pub(crate) fn install_line(db: &Db, template: Option<&Path>, dir: Option<&Path>, replace: bool) -> Result<Installed> {
    let (text, source, listed, description) = render_line(db, template)?;
    let dir = match dir {
        Some(dir) => dir.to_path_buf(),
        None => skill::skills_dir()?,
    }
    .join(profile::Config::load()?.current_name());
    let path = dir.join("SKILL.md");
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    if !before.is_empty() && !skill::is_generated(&before) && !replace {
        bail!(
            "{} was written by hand and rigger has not written it before.
Move what it says into the record, then run again with `--replace`.",
            path.display()
        );
    }
    if before == text {
        let line = format!("{} is already what the template says.", path.display());
        return Ok(Installed {
            path,
            action: "unchanged",
            text,
            line,
        });
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    std::fs::write(&path, &text).with_context(|| format!("cannot write {}", path.display()))?;
    let (action, what) = if before.is_empty() { ("wrote", "Wrote") } else { ("rewrote", "Rewrote") };
    let line = format!(
        "{what} {} from {source}: {}, description {description} of {} characters.",
        path.display(),
        plural(listed, "project", "projects"),
        skill::DESCRIPTION_LIMIT
    );
    Ok(Installed { path, action, text, line })
}

/// The line's skill as text, with where its template came from, how many
/// projects it lists and how long its description is.
fn render_line(db: &Db, template: Option<&Path>) -> Result<(String, skill::Source, usize, usize)> {
    let line = profile::Config::load()?.current_name().to_string();
    let (template, source) = skill::load_line_template(template)?;
    let listed = listed_projects(db)?;
    let description = skill::line_description(&line, &listed);
    let rendered = skill::render_line(&template, &line, &description, &listed)?;
    Ok((rendered.text, source, listed.len(), description.chars().count()))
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
            path: p.path,
        })
        .collect();
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(listed)
}

/// Rewrites the line's one skill, when one has been installed.
///
/// The body lists the projects, so a project added after it was written
/// leaves it describing a line that is one short - and an assistant asked
/// to work on the new project reads a skill that has never heard of it.
/// Only when the file is already there: installing a skill is something
/// the owner asks for once, not something `project add` decides.
/// `say` is false under `--json`, where stdout holds one document and the
/// line about the skill would break it.
pub(crate) fn refresh_line_skill(db: &Db, say: bool) -> Result<()> {
    // Only inside the directory this run was pointed at. A run with a
    // record of its own has no business rewriting the skill in the owner's
    // home - and did, until a test's fixture turned up there.
    if !skill::may_refresh_installed() {
        return Ok(());
    }
    let line = profile::Config::load()?.current_name().to_string();
    let path = skill::skills_dir()?.join(&line).join("SKILL.md");
    let before = match std::fs::read_to_string(&path) {
        Ok(text) if skill::is_generated(&text) => text,
        _ => return Ok(()),
    };
    let (text, _, listed, _) = render_line(db, None)?;
    if text == before {
        return Ok(());
    }
    std::fs::write(&path, &text).with_context(|| format!("cannot write {}", path.display()))?;
    if say {
        println!("  {} now lists {}", path.display(), plural(listed, "project", "projects"));
    }
    Ok(())
}
