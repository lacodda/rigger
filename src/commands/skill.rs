//! `rigger skill`: the line's one skill, written from a template and the record.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::card;
use crate::commands::{plural, print_json};
use crate::db::Db;
use crate::profile;
use crate::repo;
use crate::skill;

/// What a skill command did, as `--json` prints it.
fn print_skill_json(action: &str, text: &str, places: &[Installed]) -> Result<()> {
    print_json(&serde_json::json!({ "action": action, "text": text, "places": places }))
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
            return print_skill_json("template", skill::built_in()?, &[]);
        }
        print!("{}", skill::built_in()?);
        return Ok(());
    }
    let db = Db::current()?;
    if !install {
        let (text, ..) = render(&db, template)?;
        if json {
            return print_skill_json("printed", &text, &[]);
        }
        print!("{text}");
        return Ok(());
    }
    let folders = match dir {
        Some(dir) => vec![dir.to_path_buf()],
        None => skill::places()?,
    };
    let rendered = render(&db, template)?;
    // Refused before anything is written: half of it done is harder to tell
    // from all of it than none.
    let line = profile::Config::load()?.current_name();
    for folder in folders.iter().filter(|_| !replace) {
        refuse_handwritten(&folder.join(&line).join("SKILL.md"))?;
    }
    let mut places = Vec::new();
    for folder in &folders {
        places.push(put(&db, &rendered, folder, replace)?);
    }
    if json {
        return print_skill_json("installed", &rendered.0, &places);
    }
    for place in &places {
        println!("{}", place.line);
        if let Some(gone) = taken_away(&place.removed) {
            println!("{gone}");
        }
    }
    Ok(())
}

/// The skill, as it was put in one place.
#[derive(serde::Serialize)]
pub(crate) struct Installed {
    pub(crate) path: PathBuf,
    /// `wrote`, `rewrote` or `unchanged`.
    pub(crate) action: &'static str,
    /// The skills of single projects it took the place of.
    pub(crate) removed: Vec<PathBuf>,
    /// The same for a person.
    #[serde(skip)]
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

/// Whether a person wrote the skill that is there.
fn refuse_handwritten(path: &Path) -> Result<()> {
    let before = std::fs::read_to_string(path).unwrap_or_default();
    if !before.is_empty() && !skill::is_generated(&before) {
        bail!(
            "{} was written by hand and rigger has not written it before.
Move what it says into the record, then run again with `--replace`.",
            path.display()
        );
    }
    Ok(())
}

/// Puts the skill into a folder an assistant reads, unless a person wrote the
/// one that is there.
pub(crate) fn install_skill(db: &Db, skills: &Path) -> Result<Installed> {
    put(db, &render(db, None)?, skills, false)
}

/// Puts the skill into a folder, and takes away the ones rigger wrote there for
/// single projects.
fn put(db: &Db, (text, source, listed): &(String, skill::Source, usize), skills: &Path, replace: bool) -> Result<Installed> {
    let line = profile::Config::load()?.current_name();
    let dir = skills.join(&line);
    let path = dir.join("SKILL.md");
    if !replace {
        refuse_handwritten(&path)?;
    }
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    let (action, said) = if before == *text {
        ("unchanged", format!("{} is already what the template says.", path.display()))
    } else {
        std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        std::fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
        let (action, what) = if before.is_empty() { ("wrote", "Wrote") } else { ("rewrote", "Rewrote") };
        let listed = plural(*listed, "project", "projects");
        (action, format!("{what} {} from {source}: {listed}.", path.display()))
    };
    Ok(Installed {
        path,
        action,
        removed: take_away_single(db, skills, &line)?,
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
    let (template, source) = skill::load_template(db, template)?;
    let listed = listed_projects(db)?;
    let keys = profile::at_a_desk()?.then(|| key_beginnings(db)).transpose()?;
    Ok((skill::render(&template, &line, &listed, keys.as_deref())?, source, listed.len()))
}

/// How the keys of the tickets begin, the most used first. One of the record's
/// own is no name of a tracker's.
fn key_beginnings(db: &Db) -> Result<Vec<String>> {
    let mut counted: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for card in db.cards(None)? {
        if let [key] = card::ticket_ids(&card.key).as_slice()
            && let Some((beginning, _)) = key.rsplit_once('-')
        {
            *counted.entry(format!("{beginning}-")).or_default() += 1;
        }
    }
    let mut all: Vec<(String, usize)> = counted.into_iter().collect();
    all.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
    Ok(all.into_iter().take(KEYS_NAMED).map(|(beginning, _)| beginning).collect())
}

/// How many beginnings of keys a description names.
const KEYS_NAMED: usize = 6;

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
    for folder in skill::known_places()? {
        let path = folder.join(&line).join("SKILL.md");
        let before = match std::fs::read_to_string(&path) {
            Ok(text) if skill::is_generated(&text) => text,
            _ => continue,
        };
        let (text, _, listed) = render(db, None)?;
        if text == before {
            continue;
        }
        std::fs::write(&path, &text).with_context(|| format!("cannot write {}", path.display()))?;
        if say {
            println!("  {} now lists {}", path.display(), plural(listed, "project", "projects"));
        }
    }
    Ok(())
}
