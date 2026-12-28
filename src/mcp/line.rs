//! The line: whose turn it is, and what its projects are to each other.

use anyhow::{Result, bail};

use super::call::Call;

pub(super) fn queue(call: &Call) -> Result<String> {
    if crate::profile::at_a_desk()? {
        return Ok(crate::desk::render(&crate::desk::now(call.db)?));
    }
    Ok(crate::queue::render(&crate::queue::now(call.db)?))
}

pub(super) fn set_priority(call: &Call) -> Result<String> {
    crate::commands::queue::projects_have_turns()?;
    let db = call.db;
    let mut project = call.working()?;
    let Some(change) = call.word("change") else {
        bail!("give `change`: `up`, `down`, or a weight");
    };
    project.weight = crate::queue::changed_weight(project.weight, change)?;
    db.set_weight(project.id, project.weight)?;
    Ok(format!("{} now has weight {}.", project.name, project.weight))
}

pub(super) fn raise_idea(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.working()?;
    db.record_event(project.id, "idea", call.text()?, &crate::db::now(), "assistant")?;
    Ok(format!("Raised a big idea for {}: it waits for the next questionnaire.", project.name))
}

pub(super) fn refactor_done(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.working()?;
    crate::refactor::done(db, &project, call.text()?)?;
    Ok(format!("{} starts counting again.", project.name))
}

pub(super) fn tail_done(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.working()?;
    db.record_event(project.id, "tail", call.text()?, &crate::db::now(), "assistant")?;
    Ok(format!("{}: {}", project.name, crate::tail::of(db, &project)?.line()))
}

pub(super) fn move_first(call: &Call) -> Result<String> {
    crate::commands::queue::projects_have_turns()?;
    let db = call.db;
    let project = call.working()?;
    let why = call.word("why").unwrap_or("the owner put it first");
    db.record_event(project.id, "moved", why, &crate::db::now(), "owner")?;
    Ok(format!("{} comes first until its next release: {why}", project.name))
}

pub(super) fn link(call: &Call) -> Result<String> {
    let db = call.db;
    let side = |key: &str| -> Result<(String, Option<String>)> {
        let Some(text) = call.said(key) else {
            bail!("this tool needs `{key}`: a project, or `project@version`");
        };
        let (project, version) = crate::commands::link::link_side(text);
        Ok((project.to_string(), version.map(str::to_string)))
    };
    let (from_name, from_version) = side("from")?;
    let (to_name, to_version) = side("to")?;
    let kind = match call.said("kind") {
        Some(text) => crate::link::Kind::parse(text).ok_or_else(|| anyhow::anyhow!("a link is a pair, a consumer or a donor; '{text}' is none of them"))?,
        None => crate::link::Kind::Pair,
    };
    let from = db.project_named(&from_name)?;
    let to = db.project_named(&to_name)?;
    from.ensure_working()?;
    to.ensure_working()?;
    if from.id == to.id {
        bail!("a link joins two projects; {} is one", from.name);
    }
    let note = call.word("note");
    let typed: Vec<String> = call.words("reads");
    let areas = crate::commands::link::link_areas(&typed)?;
    let waits = call.flag("waits");
    let said = !areas.is_empty() || waits;
    if said {
        crate::commands::link::check_reading(kind, (&from_name, from_version.as_deref()), (&to_name, to_version.as_deref()), waits)?;
    }
    let (id, change, anchored) = db.add_link(&crate::db::NewLink {
        kind,
        from_project: from.id,
        from_version: from_version.as_deref(),
        to_project: to.id,
        to_version: to_version.as_deref(),
        note,
    })?;
    let reading = if said { Some(db.set_link_reads(id, &areas, waits)?) } else { None };
    let arrow = if kind.symmetric() { "<->" } else { "->" };
    let side = |name: &str, version: Option<&String>| match version {
        Some(v) => format!("{name} {v}"),
        None => name.to_string(),
    };
    let both = format!(
        "{} {arrow} {} ({kind})",
        side(&from_name, anchored.from.as_ref()),
        side(&to_name, anchored.to.as_ref())
    );
    let links = db.links_of(from.id)?;
    let alike = links.iter().find(|l| l.id == id).map(|l| crate::link::alike(&links, l)).unwrap_or_default();
    let mut head = match change {
        crate::db::Change::Added => format!("[{id}] {both}"),
        _ => format!("[{id}] already recorded: {both}"),
    };
    if let Some(reading) = &reading {
        head.push_str(&format!("\n  {}", crate::commands::link::reading_line(reading)));
    }
    Ok(format!("{head}\n{}", crate::commands::link::render_alike(&alike)).trim_end().to_string())
}

pub(super) fn links(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.project()?;
    let links = db.links_of(project.id)?;
    let asked = db.asked_wishes(project.id)?;
    let uses: Vec<crate::queue::Use> = crate::queue::uses(db)?
        .into_iter()
        .filter(|u| u.consumer == project.name || u.supplier == project.name)
        .collect();
    if links.is_empty() && asked.is_empty() && uses.is_empty() {
        return Ok(format!("{} is tied to nothing in the record.", project.name));
    }
    let mut out = String::new();
    for found in &links {
        out.push_str(&crate::commands::link::render_link(found));
        out.push('\n');
    }
    for item in &uses {
        out.push_str(&crate::queue::use_line(item));
        out.push('\n');
    }
    for wish in &asked {
        let first = wish.body.lines().next().unwrap_or("").trim();
        out.push_str(&format!("[{}] asks     {} — {}\n", wish.id, wish.asked_by, first));
    }
    Ok(out)
}
