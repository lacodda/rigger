//! `rigger link`: ties between projects, what one reads of another, and where they drift.

use anyhow::{Result, bail};

use crate::cli::LinkKind;
use crate::commands::{open_project, plural, print_json, working_project};
use crate::db;
use crate::db::Db;
use crate::link;
use crate::paths;
use crate::queue;

/// One side of a link as it is written on a command line: `sample@v1.13.0`,
/// or just `sample`.
pub(crate) fn link_side(text: &str) -> (&str, Option<&str>) {
    match text.split_once('@') {
        Some((project, version)) if !version.is_empty() => (project, Some(version)),
        _ => (text, None),
    }
}

/// The areas typed on a command line or sent by a tool, as the record keeps
/// them; the first that cannot be kept says why.
pub(crate) fn link_areas<S: AsRef<str>>(typed: &[S]) -> Result<Vec<String>> {
    typed.iter().map(|t| link::area(t.as_ref()).map_err(|why| anyhow::anyhow!(why))).collect()
}

/// What `link add` may say about a tie's reading, checked before the tie is
/// written, so that a refusal leaves nothing half recorded: a pair reads
/// nothing, and a reading that comes with an anchored version of the
/// consumer waits for that version already.
pub(crate) fn check_reading(kind: link::Kind, from: (&str, Option<&str>), to: (&str, Option<&str>), waits: bool) -> Result<()> {
    let (consumer, version) = match kind {
        link::Kind::Pair => bail!(
            "{} and {} are a pair, two halves of one capability, and neither reads the other: what is read is said of a consumer",
            from.0,
            to.0
        ),
        link::Kind::Consumer => from,
        link::Kind::Donor => to,
    };
    if waits && let Some(version) = version {
        bail!(
            "the reading comes with {consumer} {version}, which is anchored, and waits until that version is out: waiting is said of a reading no version names yet"
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn link_add(from: &str, to: &str, kind: LinkKind, note: Option<&str>, reads: &[String], waits: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let (from_name, from_version) = link_side(from);
    let (to_name, to_version) = link_side(to);
    let from_project = working_project(&db, from_name)?;
    let to_project = working_project(&db, to_name)?;
    if from_project.id == to_project.id {
        bail!("a link joins two projects; {} is one", from_project.name);
    }
    let kind = kind.to_domain();
    let areas = link_areas(reads)?;
    let said = !areas.is_empty() || waits;
    if said {
        check_reading(kind, (from_name, from_version), (to_name, to_version), waits)?;
    }
    let (id, change, anchored) = db.add_link(&db::NewLink {
        kind,
        from_project: from_project.id,
        from_version,
        to_project: to_project.id,
        to_version,
        note,
    })?;
    // Read back from the consumer's end, whichever end was typed first.
    let reading = if said { Some(db.set_link_reads(id, &areas, waits)?) } else { None };
    let links = db.links_of(from_project.id)?;
    let link = links.iter().find(|l| l.id == id);
    let alike = link.map(|l| link::alike(&links, l)).unwrap_or_default();
    if json {
        return print_json(&serde_json::json!({ "link": link, "changed": change == db::Change::Added, "alike": alike }));
    }
    let side = |name: &str, version: Option<&String>| match version {
        Some(v) => format!("{name} {v}"),
        None => name.to_string(),
    };
    let arrow = if kind.symmetric() { "<->" } else { "->" };
    let both = format!(
        "{} {arrow} {} ({kind})",
        side(&from_project.name, anchored.from.as_ref()),
        side(&to_project.name, anchored.to.as_ref())
    );
    match change {
        db::Change::Added => println!("[{id}] {both}"),
        _ => println!("[{id}] already recorded: {both}"),
    }
    if let Some(reading) = &reading {
        println!("  {}", reading_line(reading));
    }
    print!("{}", render_alike(&alike));
    Ok(())
}

/// Says what the consumer of a tie reads, and so what moves it.
pub(crate) fn link_reads(id: i64, areas: &[String], waits: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let areas = link_areas(areas)?;
    let link = db.set_link_reads(id, &areas, waits)?;
    if json {
        return print_json(&serde_json::json!({ "link": link }));
    }
    println!("[{id}] {} -> {}", link.near.project, link.far.project);
    println!("  {}", reading_line(&link));
    Ok(())
}

/// What a tie's reading means for its consumer, in a sentence; `link` is
/// read from the consumer's end, as `set_link_reads` gives it.
pub(crate) fn reading_line(link: &link::Link) -> String {
    let consumer = &link.near.project;
    let supplier = &link.far.project;
    let areas = link.reads.join(", ");
    let anchored = link.near.version.as_ref().filter(|_| link.near.shipped == Some(false));
    match (link.waits, anchored, link.reads.is_empty()) {
        (true, Some(version), _) => {
            let what = if link.reads.is_empty() { String::new() } else { format!(" of {areas}") };
            format!("waits for {consumer} {version}, which brings the reading{what}: no breaking release of {supplier} moves it until that version is out")
        }
        (true, None, true) => format!(
            "waits: it reads none of {supplier} yet, so no breaking release of {supplier} moves it; `rigger link reads {}` once it does",
            link.id
        ),
        (true, None, false) => format!(
            "will read {areas}, and waits: no breaking release of {supplier} moves it until `rigger link reads {} {}` says it reads them",
            link.id,
            link.reads.join(" ")
        ),
        (false, _, true) => format!("reads all of {supplier}: any breaking release of it moves {consumer}"),
        (false, _, false) => format!("reads {areas}: a breaking release of {supplier} moves {consumer} when it reaches one of them"),
    }
}

/// The links that state the same tie with other anchors, said after a link is
/// recorded: both stand, and which one is meant is the person's to say.
pub(crate) fn render_alike(alike: &[link::Link]) -> String {
    let Some(first) = alike.first() else {
        return String::new();
    };
    let mut out = format!("  {} and {} are tied this way already:\n", first.near.project, first.far.project);
    for found in alike {
        let side = |end: &link::End| match &end.version {
            Some(version) => format!("{} {version}", end.project),
            None => end.project.clone(),
        };
        let arrow = if found.kind.symmetric() { "<->" } else { "->" };
        let bare = if found.near.version.is_none() && found.far.version.is_none() {
            ", without versions"
        } else {
            ""
        };
        out.push_str(&format!("    [{}] {} {arrow} {}{bare}\n", found.id, side(&found.near), side(&found.far)));
    }
    out.push_str("  Both are kept; `rigger link remove <ID>` forgets the one that is not meant.\n");
    out
}

pub(crate) fn link_list(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let links = match project {
        Some(name) => {
            let project = open_project(&db, name)?;
            db.links_of(project.id)?
        }
        None => {
            // The line as it is worked: a tie with a retired end is part of
            // that project's history, read by naming it.
            let working = db.projects()?;
            let mut all: Vec<link::Link> = Vec::new();
            for project in &working {
                for found in db.links_of(project.id)? {
                    if !working.iter().any(|p| p.name == found.far.project) {
                        continue;
                    }
                    // Each link is found from both of its ends; keep the
                    // first sighting so the list is of links, not of ends.
                    if !all.iter().any(|seen| seen.id == found.id) {
                        all.push(found);
                    }
                }
            }
            all.sort_by(|a, b| a.near.project.cmp(&b.near.project).then_with(|| a.id.cmp(&b.id)));
            all
        }
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&links)?);
        return Ok(());
    }
    if links.is_empty() {
        match project {
            Some(name) => println!("{name} is tied to nothing in the record."),
            None => println!("The record holds no links yet."),
        }
        println!("`rigger link add <project>[@version] <project>[@version]` records one.");
        return Ok(());
    }
    for found in &links {
        println!("{}", render_link(found));
    }
    Ok(())
}

/// One link on one line, read from the near end.
pub(crate) fn render_link(found: &link::Link) -> String {
    let side = |end: &link::End| match &end.version {
        Some(version) => format!("{} {version}", end.project),
        None => end.project.clone(),
    };
    let arrow = if found.kind.symmetric() { "<->" } else { "->" };
    let note = found.note.as_deref().map(|n| format!("  {n}")).unwrap_or_default();
    let reading = match (found.waits, found.reads.is_empty()) {
        (false, true) => String::new(),
        (false, false) => format!("  [reads {}]", found.reads.join(", ")),
        (true, true) => "  [waits]".to_string(),
        (true, false) => format!("  [waits; reads {}]", found.reads.join(", ")),
    };
    format!(
        "[{}] {:<9} {} {arrow} {}{reading}{note}",
        found.id,
        found.kind,
        side(&found.near),
        side(&found.far)
    )
}

pub(crate) fn link_remove(id: i64, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    match db.remove_link(id)? {
        true if json => print_json(&serde_json::json!({ "removed": id }))?,
        true => println!("Forgot link [{id}]"),
        false => bail!("the record has no link [{id}]; `rigger link list` prints the ids"),
    }
    Ok(())
}

/// What the projects build against, from their manifests and the record's ties.
pub(crate) fn link_uses(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    if let Some(name) = project {
        open_project(&db, name)?;
    }
    let found: Vec<queue::Use> = queue::uses(&db)?
        .into_iter()
        .filter(|u| project.is_none_or(|name| u.consumer == name || u.supplier == name))
        .collect();
    if json {
        return print_json(&serde_json::json!({ "uses": found }));
    }
    if found.is_empty() {
        println!("Nothing is drawn on: no manifest names a neighbour's package, and no tie says so.");
        return Ok(());
    }
    for item in &found {
        println!("{}", queue::use_line(item));
    }
    Ok(())
}

pub(crate) fn link_drift(json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let parted = link::parted(&db.pairs()?);
    if json {
        println!("{}", serde_json::to_string_pretty(&parted)?);
        return Ok(());
    }
    if parted.is_empty() {
        println!("Every pair in the record has both halves in step.");
        return Ok(());
    }
    for item in &parted {
        println!("{}", drift_line(item));
    }
    Ok(())
}

/// What a parted pair says, in one line.
pub(crate) fn drift_line(item: &link::Parted) -> String {
    fn version(end: &link::End) -> &str {
        end.version.as_deref().unwrap_or("its half")
    }
    let note = item.note.as_deref().map(|n| format!(" — {n}")).unwrap_or_default();
    match item.drift {
        link::Drift::ShippedAlone => format!(
            "{} {} shipped without {} {}{note}",
            item.ahead.project,
            version(&item.ahead),
            item.behind.project,
            version(&item.behind),
        ),
        link::Drift::RunAhead => format!(
            "{} is {} ahead of {}, which is still at {}{note}",
            item.ahead.project,
            plural(item.versions.unwrap_or(0) as usize, "version", "versions"),
            item.behind.project,
            version(&item.behind),
        ),
    }
}
