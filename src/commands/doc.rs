//! `rigger doc` and `rigger rules`: a project's handwritten texts, and how the work is done.

use anyhow::{Context, Result, bail};

use crate::commands::{days_since_utc, first_line, open_project, plural, print_json, working_project};
use crate::db;
use crate::db::Db;
use crate::doc;
use crate::paths;
use crate::profile;

/// A body given on the command line, or read from standard input when it
/// is `-`: a document is prose, and prose arrives from a pipe as often as
/// from a keyboard.
pub(crate) fn body_argument(body: &str) -> Result<String> {
    if body != "-" {
        return Ok(body.to_string());
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).context("cannot read the body from standard input")?;
    Ok(text)
}

/// Opens `seed` in the editor and gives back what was saved.
///
/// The scratch file is removed afterwards whatever happened: it holds the
/// owner's prose, and leaving copies of that in the temporary directory is
/// not something a record tool should do.
fn body_from_editor(project: &str, slug: &str, seed: &str) -> Result<String> {
    let path = doc::scratch_path(project, slug);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
    }
    std::fs::write(&path, seed).with_context(|| format!("cannot write {}", path.display()))?;
    let edited = doc::edit_file(&path).and_then(|()| std::fs::read_to_string(&path).with_context(|| format!("cannot read back {}", path.display())));
    let _ = std::fs::remove_file(&path);
    // The directory is this process's, so it goes with the file it held.
    let _ = std::fs::remove_dir(doc::scratch_dir());
    edited
}

/// The body for a new or edited document: what was passed, or what the
/// editor was left with.
fn body_for(project: &str, slug: &str, body: Option<&str>, seed: &str) -> Result<String> {
    match body {
        Some(body) => body_argument(body),
        None => body_from_editor(project, slug, seed),
    }
}

pub(crate) fn doc_list(project: &str, kind: Option<&str>, json: bool) -> Result<()> {
    if let Some(kind) = kind {
        doc::check_kind(kind)?;
    }
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    let docs = db.documents(project.id, kind)?;
    if json {
        // Without the bodies: a listing is for finding a document, and the
        // vision of a mature project is longer than the rest of the screen.
        println!(
            "{}",
            serde_json::to_string_pretty(
                &docs
                    .iter()
                    .map(|d| serde_json::json!({
                        "slug": d.slug,
                        "kind": d.kind,
                        "title": d.title,
                        "updated_at": d.updated_at,
                        "bytes": d.body.len(),
                        "file": d.source_file,
                    }))
                    .collect::<Vec<_>>()
            )?
        );
        return Ok(());
    }
    if docs.is_empty() {
        println!("{} has no documents yet.", project.name);
        println!("Write one with: rigger doc add {} \"Vision\" --kind vision", project.name);
        return Ok(());
    }
    println!("{}:", plural(docs.len(), "document", "documents"));
    // The addresses set the column, so one long slug pushes the rest along
    // rather than stepping out of a fixed width and bending the whole table.
    let width = docs.iter().map(|d| d.slug.chars().count()).max().unwrap_or(0).max(12);
    for d in &docs {
        let when = days_since_utc(&d.updated_at)
            .map(|days| match days {
                0 => "today".to_string(),
                1 => "yesterday".to_string(),
                d => format!("{d} days ago"),
            })
            .unwrap_or_else(|| "unknown".to_string());
        println!("  {:<width$} {:<10} {:<12} {}", d.slug, d.kind, when, first_line(&d.title));
    }
    Ok(())
}

pub(crate) fn doc_show(project: &str, slug: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    let doc = open_document(&db, &project, slug)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&doc)?);
        return Ok(());
    }
    // The body alone, so that `rigger doc show x vision > vision.md` gives
    // back a file rather than a screen with a header glued to the top.
    println!("{}", doc.body.trim_end());
    Ok(())
}

pub(crate) fn doc_add(project: &str, title: &str, kind: &str, slug: Option<&str>, body: Option<&str>, json: bool) -> Result<()> {
    doc::check_kind(kind)?;
    let db = Db::open(&paths::db_path()?)?;
    let project = working_project(&db, project)?;

    // A vision written twice is a vision nobody reads, so the second one is
    // refused by name rather than made: the fix is to edit the first.
    if doc::is_singular(kind)
        && let Some(existing) = db.documents(project.id, Some(kind))?.first()
    {
        bail!(
            "{} already has a {kind}: '{}'; edit it with `rigger doc edit {} {}`",
            project.name,
            existing.slug,
            project.name,
            existing.slug
        );
    }

    let slug = match slug {
        Some(slug) => slug.to_string(),
        // A title with no ASCII in it - the owner's hub is in Russian -
        // slugs to nothing, and an empty address is no address: the kind
        // plus a number is one that can at least be typed.
        None => match db::slugify(title) {
            slug if !slug.is_empty() => slug,
            _ => next_slug(&db, project.id, kind)?,
        },
    };
    if db.document(project.id, &slug)?.is_some() {
        bail!(
            "{} already has a document at '{slug}'; give another with --slug, or edit that one",
            project.name
        );
    }

    let text = body_for(&project.name, &slug, body, &doc::template(kind, title))?;
    if text.trim().is_empty() {
        if json {
            return print_json(&serde_json::json!({ "document": null, "changed": false }));
        }
        println!("Nothing was written; no document was made.");
        return Ok(());
    }
    let written = db.write_document(project.id, kind, &slug, title, &text)?;
    if json {
        return print_json(&serde_json::json!({ "document": written, "changed": true }));
    }
    println!(
        "Wrote {} ({kind}, {}) to {}",
        written.slug,
        plural(written.body.len(), "byte", "bytes"),
        project.name
    );
    Ok(())
}

pub(crate) fn doc_edit(project: &str, slug: &str, title: Option<&str>, body: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    let doc = open_document(&db, &project, slug)?;

    // A title change alone must not open an editor: it was asked for on the
    // command line and is answered there.
    let text = match (title, body) {
        (Some(_), None) => doc.body.clone(),
        _ => body_for(&project.name, &doc.slug, body, &doc.body)?,
    };
    let title = title.unwrap_or(&doc.title);
    if text == doc.body && title == doc.title {
        if json {
            return print_json(&serde_json::json!({ "document": doc, "changed": false }));
        }
        println!("{} is unchanged.", doc.slug);
        return Ok(());
    }
    if text.trim().is_empty() {
        bail!(
            "the document was left empty; nothing was written. Remove it with `rigger doc remove {} {}`",
            project.name,
            doc.slug
        );
    }
    let written = db.write_document(project.id, &doc.kind, &doc.slug, title, &text)?;
    if json {
        return print_json(&serde_json::json!({ "document": written, "changed": true }));
    }
    println!("Wrote {} ({}, {})", written.slug, written.kind, plural(written.body.len(), "byte", "bytes"));
    Ok(())
}

pub(crate) fn doc_remove(project: &str, slug: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    // A kept file is named by its path, which no address can be: an
    // address has no `/` and no extension of a file that is not a text.
    // Tried when no document answers, so a document always wins its name.
    if db.document(project.id, slug)?.is_none() && db.delete_attachment(project.id, slug)? {
        if json {
            return print_json(&serde_json::json!({ "removed": { "project": project.name, "file": slug } }));
        }
        println!(
            "Removed the file {slug} from {}; while the hub still has it, the next import takes it in again",
            project.name
        );
        return Ok(());
    }
    let doc = open_document(&db, &project, slug)?;
    db.delete_document(project.id, &doc.slug)?;
    if json {
        return print_json(&serde_json::json!({ "removed": { "project": project.name, "slug": doc.slug, "kind": doc.kind } }));
    }
    println!("Removed {} ({}) from {}", doc.slug, doc.kind, project.name);
    Ok(())
}

/// The files a hub keeps that are not texts, as the record holds them.
pub(crate) fn doc_files(project: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    let files = db.attachments(project.id)?;
    if json {
        return print_json(&serde_json::json!({ "project": project.name, "files": files }));
    }
    if files.is_empty() {
        println!("{} keeps no files besides its texts.", project.name);
        return Ok(());
    }
    let total: u64 = files.iter().map(|f| f.bytes).sum();
    println!("{}, {}:", plural(files.len(), "file", "files"), size_of(total));
    let width = files.iter().map(|f| f.path.chars().count()).max().unwrap_or(0);
    for f in &files {
        println!(
            "  {:<width$}  {:>9}  {}",
            f.path,
            size_of(f.bytes),
            f.updated_at.split('T').next().unwrap_or(&f.updated_at)
        );
    }
    println!("`rigger export {} --docs` writes them back into the hub", project.name);
    Ok(())
}

/// A size for a person: bytes, then kilobytes, then megabytes.
pub(crate) fn size_of(bytes: u64) -> String {
    match bytes {
        b if b < 1024 => plural(usize::try_from(b).unwrap_or(usize::MAX), "byte", "bytes"),
        b if b < 1024 * 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
    }
}

/// Shows the skeleton a kind starts from, or writes it out to be edited.
///
/// Without this the override is a filename in a doc page: the way to change
/// what a vision asks you should be to run the command that shows it.
pub(crate) fn doc_template(kind: &str, write: bool, json: bool) -> Result<()> {
    doc::check_kind(kind)?;
    if !write {
        let paths = doc::template_paths(kind)?;
        let from = paths.iter().find(|p| p.is_file());
        if json {
            return print_json(&serde_json::json!({
                "kind": kind,
                "template": doc::template(kind, doc::TITLE_PLACEHOLDER),
                "from": from,
                "written": null,
            }));
        }
        println!("{}", doc::template(kind, doc::TITLE_PLACEHOLDER).trim_end());
        println!();
        match from {
            Some(path) => println!("(from {})", path.display()),
            None => println!("(the built-in skeleton; `rigger doc template {kind} --write` to make it yours)"),
        }
        return Ok(());
    }
    let path = doc::template_paths(kind)?
        .into_iter()
        .next()
        .context("the profile has no directory to write a skeleton into")?;
    if path.exists() {
        bail!("{} already exists; edit it, or delete it to go back to the built-in one", path.display());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
    }
    // Written with the placeholder in it, so the first edit does not have to
    // discover that the title is substituted.
    std::fs::write(&path, doc::template(kind, doc::TITLE_PLACEHOLDER)).with_context(|| format!("cannot write {}", path.display()))?;
    if json {
        return print_json(&serde_json::json!({
            "kind": kind,
            "template": doc::template(kind, doc::TITLE_PLACEHOLDER),
            "from": null,
            "written": path,
        }));
    }
    println!("Wrote {}", path.display());
    println!("Edit it; `{}` in it becomes the document's title.", doc::TITLE_PLACEHOLDER);
    Ok(())
}

/// Prints how the work is done: the rituals of the line, then those of one
/// project.
///
/// Both are documents, and the split is the point. What every project does
/// the same way (a stage ends in a tag, English is what ships, the gate is
/// green before a commit) is written once, against the profile; what only
/// this project can say about itself is written against the project.
/// Before this, the two were glued together into every skill file, so a
/// change to the line's rituals was seventeen edits, and the copies
/// drifted.
///
/// Read by an assistant at the start of a sitting, which is why it prints
/// a document and nothing around it: no counts, no timestamps, no advice.
pub(crate) fn rules(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let line = db.service_project()?;
    let line_rules = match &line {
        Some(p) => db.singular_document(p.id, db::RULES_KIND)?,
        None => None,
    };
    let project = project.map(|name| open_project(&db, name)).transpose()?;
    let project_rules = match &project {
        Some(p) => db.singular_document(p.id, db::RULES_KIND)?,
        None => None,
    };

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "line": line_rules.as_ref().map(|d| &d.body),
                "project": project.as_ref().map(|p| &p.name),
                "project_rules": project_rules.as_ref().map(|d| &d.body),
            }))?
        );
        return Ok(());
    }

    let mut printed = false;
    if let Some(doc) = &line_rules {
        println!("{}", doc.body.trim_end());
        printed = true;
    }
    if let Some(doc) = &project_rules {
        if printed {
            println!();
        }
        println!("{}", doc.body.trim_end());
        printed = true;
    }
    if printed {
        return Ok(());
    }

    // Nothing written yet is a state to get out of, so the way out is the
    // whole message.
    let profile = profile::Config::load()?.current_name();
    match &project {
        Some(p) => println!("Neither the line nor {} has written down how the work is done.", p.name),
        None => println!("The line has not written down how the work is done."),
    }
    println!("Write the line's with:    rigger doc add {profile} \"Rituals\" --kind rituals");
    if let Some(p) = &project {
        println!("And what only {} says:   rigger doc add {} \"Rituals\" --kind rituals", p.name, p.name);
    }
    Ok(())
}

/// A document by its address, with the list of what there is when it is
/// not one: a wrong address is nearly always a typo for a right one.
fn open_document(db: &Db, project: &db::Project, slug: &str) -> Result<db::Document> {
    if let Some(doc) = db.document(project.id, slug)? {
        return Ok(doc);
    }
    let known = db.documents(project.id, None)?;
    if known.is_empty() {
        bail!("{} has no document at '{slug}', and none at all yet", project.name);
    }
    bail!(
        "{} has no document at '{slug}'; it has {}",
        project.name,
        known.iter().map(|d| d.slug.as_str()).collect::<Vec<_>>().join(", ")
    );
}

/// An address for a document whose title gives none: the kind, then the
/// first free number after it.
fn next_slug(db: &Db, project_id: i64, kind: &str) -> Result<String> {
    if db.document(project_id, kind)?.is_none() {
        return Ok(kind.to_string());
    }
    for n in 2.. {
        let candidate = format!("{kind}-{n}");
        if db.document(project_id, &candidate)?.is_none() {
            return Ok(candidate);
        }
    }
    unreachable!("the loop returns on the first free number")
}
