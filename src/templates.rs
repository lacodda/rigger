//! The templates a line writes for itself: what its skill is made from, and
//! the skeletons its documents start from.
//!
//! Each is a document of the record, kept with the line's own texts: it goes
//! with every copy of the record, it is changed the way any text is, and what
//! it said before can be read. Until v0.64.0 they were files beside the
//! database, in no copy of it.

use anyhow::{Context, Result};

use crate::db::{DOC_KINDS, Db, Document, NewText, Writer};

/// The kind of document a template is.
pub const KIND: &str = "template";

/// The address of the one the skill is made from.
pub const SKILL: &str = "skill";

/// The address of a kind's skeleton.
pub fn skeleton(kind: &str) -> String {
    format!("skeleton-{kind}")
}

/// The template at an address, if the line has written one.
pub fn written(db: &Db, slug: &str) -> Result<Option<Document>> {
    take_in(db)?;
    let Some(line) = db.service_project()? else { return Ok(None) };
    Ok(db.document(line.id, slug)?.filter(|doc| doc.kind == KIND && !doc.body.trim().is_empty()))
}

/// Writes a template into the record.
pub fn write(db: &Db, slug: &str, body: &str) -> Result<Document> {
    let line = db.profile_project()?;
    let title = match slug.strip_prefix("skeleton-") {
        Some(kind) => format!("Skeleton of a document: {kind}"),
        None => "Template of the skill".to_string(),
    };
    db.write_document(
        line.id,
        &NewText {
            kind: KIND,
            slug,
            title: &title,
            body,
            source: None,
            by: Writer::of_command(),
        },
    )
}

/// Takes in the files templates used to be, once: a file whose text the record
/// has now is given another name, so that nobody edits what is read no more.
pub fn take_in(db: &Db) -> Result<()> {
    let files =
        std::iter::once((SKILL.to_string(), "skill.line.md".to_string())).chain(DOC_KINDS.iter().map(|kind| (skeleton(kind), format!("doc.{kind}.md"))));
    for (slug, name) in files {
        // The profile's own first: it was the one that won.
        for dir in [crate::profile::current_dir()?, crate::paths::data_dir()?] {
            let file = dir.join(&name);
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            if text.trim().is_empty() {
                continue;
            }
            let there = match db.service_project()? {
                Some(line) => db.document(line.id, &slug)?.is_some(),
                None => false,
            };
            // Said either way: a file put there later is one somebody meant.
            let file_name = file.display();
            if there {
                eprintln!("note: {file_name} is not read: the record keeps this template");
            } else {
                write(db, &slug, &text)?;
                eprintln!("note: {file_name} is in the record now");
            }
            eprintln!("      `rigger doc edit {} {slug}` changes it", db.profile_project()?.name);
            std::fs::rename(&file, dir.join(format!("{name}.taken-in"))).with_context(|| format!("cannot rename {}", file.display()))?;
        }
    }
    Ok(())
}
