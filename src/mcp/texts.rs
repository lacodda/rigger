//! The texts of a project: its documents, and the prose of its hub.

use anyhow::{Result, bail};

use super::call::Call;
use crate::db::{NewText, Writer};
use crate::prose;

pub(super) fn doc_show(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.project()?;
    let Some(slug) = call.said("slug") else {
        let docs = db.documents(project.id, None)?;
        let pieces = prose::pieces(db, &project)?;
        if docs.is_empty() && pieces.is_empty() {
            return Ok(format!("{} has no documents yet.", project.name));
        }
        let mut out = String::new();
        // The day beside each: a text that states a rule is read
        // differently when nobody has touched it for a year.
        let changed = |at: Option<&str>| match at {
            Some(at) => format!("changed {}", crate::db::day_of(at)),
            None => "day of the last change unknown".to_string(),
        };
        for d in &docs {
            out.push_str(&format!("{} ({}) - {}; {}\n", d.slug, d.kind, d.title, changed(Some(&d.updated_at))));
        }
        for p in &pieces {
            out.push_str(&format!(
                "{} ({}, {} bytes); {}\n",
                p.address,
                prose::KIND,
                p.text.len(),
                changed(p.updated_at.as_deref())
            ));
        }
        return Ok(out);
    };
    let words: Vec<String> = call.said("about").into_iter().map(str::to_string).collect();
    let narrowed = |text: String| match crate::commands::doc::narrowed(text, &words) {
        said if said.is_empty() && !words.is_empty() => {
            bail!(
                "'{slug}' of {} says nothing of '{}'; without `about` it is read whole",
                project.name,
                words.concat()
            )
        }
        said => Ok(said),
    };
    if prose::is_address(&project, slug) && db.document(project.id, slug)?.is_none() {
        let piece = prose::find(db, &project, slug)?;
        return match piece.is_written() {
            true => narrowed(piece.text),
            false => Ok(format!(
                "{} has no prose in {} yet; `doc_write` there writes its opening",
                project.name, piece.file
            )),
        };
    }
    let Some(doc) = db.document(project.id, slug)? else {
        let known = db.documents(project.id, None)?;
        let known: Vec<&str> = known.iter().map(|d| d.slug.as_str()).collect();
        match crate::nearest::did_you_mean(slug, &known).as_str() {
            "" => bail!("{} has no document at '{slug}'; it has {}", project.name, known.join(", ")),
            meant => bail!("{} has no document at '{slug}'{meant}", project.name),
        }
    };
    narrowed(doc.body)
}

pub(super) fn doc_write(call: &Call) -> Result<String> {
    let db = call.db;
    let project = call.project()?;
    let Some(slug) = call.said("slug") else {
        bail!("this tool needs a `slug`; `doc_show` lists them");
    };
    let Some(body) = call.said("body") else {
        bail!("this tool needs a `body`: the whole text of the document");
    };
    if body.trim().is_empty() {
        bail!("the body is empty; a document is removed with `rigger doc remove`, not by emptying it");
    }
    let existing = db.document(project.id, slug)?;
    // The prose of the hub's own files, which no document is made
    // for: an address that finds nothing there is a mistake.
    if existing.is_none() && prose::is_address(&project, slug) {
        let piece = prose::find(db, &project, slug)?;
        if !piece.is_written() {
            project.ensure_working()?;
        }
        let written = prose::write(db, &project, &piece, body)?;
        if !written.changed {
            return Ok(format!("{} already said that", piece.address));
        }
        let wrote: Vec<String> = written
            .pieces
            .iter()
            .map(|p| format!("{} ({}, {} bytes)", p.address, prose::KIND, p.text.len()))
            .collect();
        return Ok(format!("Wrote {}", wrote.join(", ")));
    }
    // A retired project's texts can be corrected, but it takes no
    // new ones.
    if existing.is_none() {
        project.ensure_working()?;
    }
    // A rewrite keeps what it was not told to change, so an
    // assistant correcting a vision cannot silently retitle it or
    // turn it into a research note.
    let kind = call
        .said("kind")
        .map(str::to_string)
        .or_else(|| existing.as_ref().map(|d| d.kind.clone()))
        .unwrap_or_else(|| "other".to_string());
    let title = call
        .said("title")
        .map(str::to_string)
        .or_else(|| existing.as_ref().map(|d| d.title.clone()))
        .unwrap_or_else(|| slug.to_string());
    crate::doc::check_kind(&kind)?;
    let written = db.write_document(
        project.id,
        &NewText {
            kind: &kind,
            slug,
            title: &title,
            body,
            source: None,
            by: Writer::Assistant,
        },
    )?;
    Ok(match existing {
        Some(_) => format!("Rewrote {} ({}), {} bytes", written.slug, written.kind, written.body.len()),
        None => format!("Wrote {} ({}), {} bytes", written.slug, written.kind, written.body.len()),
    })
}
