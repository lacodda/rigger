//! `rigger doc` and `rigger rules`: a project's handwritten texts, and how the work is done.

use std::fmt::Write as _;

use anyhow::{Context, Result, bail};

use crate::commands::{days_since_utc, first_line, open_project, plural, print_json, project_here, working_project};
use crate::db;
use crate::db::{Db, NewText, Writer};
use crate::doc;
use crate::fit;
use crate::history::{self, Edit, How};
use crate::passage;
use crate::profile;
use crate::prose;
use crate::templates;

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

/// What an event says, given on the command line or - as `-` - read from
/// standard input, the way every other text is.
///
/// A dash taken for the text itself was recorded as one: a decision of
/// several paragraphs sent down a pipe left a decision saying `-`.
pub(crate) fn event_text(text: &str) -> Result<String> {
    let text = answer_text(text)?;
    says_something(&text)?;
    Ok(text)
}

/// What a question is answered with: a `+` to it is an answer, while by itself
/// it would say nothing.
pub(crate) fn answer_text(text: &str) -> Result<String> {
    let text = body_argument(text)?;
    let text = text.trim();
    if text.is_empty() {
        bail!("there is nothing to record: the text is empty");
    }
    Ok(text.to_string())
}

/// What there is to know about a stage: an empty text takes away what was there.
pub(crate) fn notes_text(text: &str) -> Result<String> {
    let text = body_argument(text)?;
    if !text.trim().is_empty() {
        says_something(&text)?;
    }
    Ok(text.trim().to_string())
}

/// Whether a text is one: a dash or a full stop alone is what was left when the
/// words were lost on the way, and the record keeps it for good.
pub(crate) fn says_something(text: &str) -> Result<()> {
    if !text.chars().any(char::is_alphanumeric) {
        bail!("there is nothing to record: '{text}' has no words in it");
    }
    Ok(())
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

pub(crate) fn doc_list(project: Option<&str>, kind: Option<&str>, json: bool) -> Result<()> {
    // A piece of prose is not a kind of document - none can be added with
    // it - but it is a kind of text, and a listing is of texts.
    let prose_alone = kind == Some(prose::KIND);
    if let Some(kind) = kind.filter(|_| !prose_alone)
        && let Err(e) = doc::check_kind(kind)
    {
        bail!("{e}, and {} in a list", prose::KIND);
    }
    let db = Db::current()?;
    let project = project_here(&db, project)?;
    let docs = match prose_alone {
        true => Vec::new(),
        false => db.documents(project.id, kind)?,
    };
    let pieces = match kind {
        Some(_) if !prose_alone => Vec::new(),
        _ => prose::pieces(&db, &project)?,
    };
    if json {
        // Without the bodies: a listing is for finding a document, and the
        // vision of a mature project is longer than the rest of the screen.
        let mut rows: Vec<serde_json::Value> = docs
            .iter()
            .map(|d| {
                serde_json::json!({
                    "slug": d.slug,
                    "kind": d.kind,
                    "title": d.title,
                    "updated_at": d.updated_at,
                    "bytes": d.body.len(),
                    "file": d.source_file,
                })
            })
            .collect();
        rows.extend(pieces.iter().map(|p| {
            serde_json::json!({
                "slug": p.address,
                "kind": prose::KIND,
                "title": p.title,
                "updated_at": p.updated_at,
                "bytes": p.text.len(),
                "file": p.file,
            })
        }));
        return print_json(&rows);
    }
    let mut out = String::new();
    if docs.is_empty() && !prose_alone {
        writeln!(out, "{} has no documents yet.", project.name)?;
        writeln!(out, "Write one with: rigger doc add {} \"Vision\" --kind vision", project.name)?;
    }
    if !docs.is_empty() {
        list_documents(&mut out, &docs)?;
    }
    if prose_alone && pieces.is_empty() {
        writeln!(out, "{} has no prose in the files its hub is written from.", project.name)?;
    }
    if !pieces.is_empty() {
        if !prose_alone {
            writeln!(out)?;
        }
        writeln!(out, "{} in the hub's own files:", plural(pieces.len(), "piece of prose", "pieces of prose"))?;
        for p in &pieces {
            writeln!(
                out,
                "  {:>9}  {:<12} {}",
                size_of(p.text.len() as u64),
                last_changed(p.updated_at.as_deref()),
                p.address
            )?;
        }
        if pieces.iter().any(|p| p.updated_at.is_none()) {
            writeln!(
                out,
                "(day unknown: not changed since the record began to keep the day, or since its hub was first read)"
            )?;
        }
    }
    print!("{}", fit::list(&out));
    Ok(())
}

fn list_documents(out: &mut String, docs: &[db::Document]) -> Result<()> {
    writeln!(out, "{}:", plural(docs.len(), "document", "documents"))?;
    // The addresses set the column, so one long slug pushes the rest along
    // rather than stepping out of a fixed width and bending the whole table.
    let width = docs.iter().map(|d| d.slug.chars().count()).max().unwrap_or(0).max(12);
    for d in docs {
        let when = last_changed(Some(&d.updated_at));
        writeln!(out, "  {:<width$} {:<10} {:<12} {}", d.slug, d.kind, when, first_line(&d.title))?;
    }
    Ok(())
}

/// How long ago a text last changed, in a word or two: what tells a preamble
/// kept up from one nobody has looked at for a year.
fn last_changed(moment: Option<&str>) -> String {
    match moment.and_then(days_since_utc) {
        Some(0) => "today".to_string(),
        Some(1) => "yesterday".to_string(),
        Some(days) => format!("{days} days ago"),
        None => "day unknown".to_string(),
    }
}

/// What a text says of something, or the whole of it when nothing is named.
pub(crate) fn narrowed(text: String, about: &[String]) -> String {
    match about.iter().all(|word| word.trim().is_empty()) {
        true => text,
        false => passage::about(&text, about),
    }
}

/// The documents a text sends its reader to, by the command that opens each:
/// `rigger doc show <project> <slug>`. In the order they are named, once each,
/// with the project of each; a command of something the record does not have
/// names nothing.
fn texts_named_in<'a>(db: &Db, texts: impl Iterator<Item = &'a db::Document>) -> Result<Vec<(String, db::Document)>> {
    let mut found: Vec<(String, db::Document)> = Vec::new();
    for text in texts {
        for named in text.body.split("rigger doc show ").skip(1) {
            let mut words = named.split(|c: char| c.is_whitespace() || c == '`');
            let (Some(whose), Some(slug)) = (words.next(), words.next()) else { continue };
            let Some(project) = db.project_by_name(whose)? else { continue };
            let Some(doc) = db.document(project.id, slug)? else { continue };
            if doc.kind != db::RULES_KIND && found.iter().all(|(_, had)| had.id != doc.id) {
                found.push((project.name, doc));
            }
        }
    }
    Ok(found)
}

/// A text without a word of what it was asked about, as a refusal: an empty
/// answer reads like a text that is not there.
fn says_nothing(whose: &str, about: &[String], whole: &str) -> anyhow::Error {
    anyhow::anyhow!("{whose} says nothing of '{}'; `{whole}` prints it whole", about.join(" "))
}

pub(crate) fn doc_show(project: &str, slug: &str, about: &[String], at: Option<usize>, part: Option<usize>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = open_project(&db, project)?;
    let whole = format!("rigger doc show {} {slug}", project.name);
    let asked = match at {
        Some(number) => asked_for(&format!("{whole} --at {number}"), about),
        None => asked_for(&whole, about),
    };
    if let Some(mut piece) = open_piece(&db, &project, slug)? {
        if at.is_some() {
            bail!("{NO_HISTORY}");
        }
        if !piece.is_written() {
            bail!(
                "{} has no prose in {} yet; `rigger doc edit {} {}` writes its opening",
                project.name,
                piece.file,
                project.name,
                piece.file
            );
        }
        piece.text = narrowed(piece.text, about);
        if piece.text.is_empty() {
            return Err(says_nothing(&piece.address, about, &whole));
        }
        if json {
            return print_json(&piece.as_document(project.id));
        }
        return print_text(&piece.text, part, &asked);
    }
    let mut doc = open_document(&db, &project, slug)?;
    if let Some(number) = at {
        let then = open_edit(&db, &project, &doc, number)?;
        doc.title = then.edit.title;
        doc.body = then.body;
        doc.updated_at = then.edit.at;
        doc.written_by = then.edit.by;
    }
    doc.body = narrowed(doc.body, about);
    if doc.body.is_empty() && !about.is_empty() {
        return Err(says_nothing(&doc.slug, about, &whole));
    }
    if json {
        return print_json(&doc);
    }
    // The body alone, so that `rigger doc show x vision > vision.md` gives
    // back a file rather than a screen with a header glued to the top.
    print_text(&doc.body, part, &asked)
}

/// The command as it was asked, words and all, to name a part of its answer.
fn asked_for(command: &str, about: &[String]) -> String {
    match about.join(" ") {
        words if words.is_empty() => command.to_string(),
        words => format!("{command} {words}"),
    }
}

/// A text of the record, or a part of it. Never less than was asked for: what
/// is printed whole is saved, edited and written back, and a part of a text
/// written back would be the loss of the rest.
fn print_text(text: &str, part: Option<usize>, command: &str) -> Result<()> {
    if part.is_none() {
        fit::warn_if_cut(text, command);
        println!("{}", text.trim_end());
        return Ok(());
    }
    println!("{}", fit::in_parts(text, part, command)?);
    Ok(())
}

/// The words of a document or a piece of prose, by its address.
pub(crate) fn text_at(db: &Db, project: &str, slug: &str) -> Result<String> {
    let project = open_project(db, project)?;
    match open_piece(db, &project, slug)? {
        Some(piece) => Ok(piece.text),
        None => Ok(open_document(db, &project, slug)?.body),
    }
}

/// Why a piece of prose is asked for its history in vain.
const NO_HISTORY: &str = "the record keeps the earlier texts of documents, and not of the prose in the hub's own files";

pub(crate) fn doc_history(project: &str, slug: &str, number: Option<usize>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = open_project(&db, project)?;
    if open_piece(&db, &project, slug)?.is_some() {
        bail!("{NO_HISTORY}");
    }
    let doc = open_document(&db, &project, slug)?;
    let Some(number) = number else {
        let edits = history::edits(&db, &doc)?;
        if json {
            return print_json(&edits);
        }
        println!("{}, {}:", doc.title, plural(edits.len(), "edit", "edits"));
        for edit in &edits {
            println!(
                "  {:>3}  {}  {:<9}  {}",
                edit.number,
                crate::db::day_of(&edit.at),
                writer(edit),
                what_changed(edit)
            );
        }
        return Ok(());
    };
    let whole = open_edit(&db, &project, &doc, number)?;
    if json {
        return print_json(&whole);
    }
    let edit = &whole.edit;
    println!(
        "Edit {number} of {}, {} by {}: {}",
        doc.title,
        crate::db::day_of(&edit.at),
        writer(edit),
        what_changed(edit)
    );
    for section in &whole.changes {
        println!("\n{}", section.heading.as_deref().unwrap_or("(above the first heading)"));
        for line in &section.lines {
            match line.how {
                How::Added => println!("+ {}", line.text),
                How::Removed => println!("- {}", line.text),
            }
        }
    }
    Ok(())
}

/// An edit by its number, with the numbers there are when it is not one.
fn open_edit(db: &Db, project: &db::Project, doc: &db::Document, number: usize) -> Result<history::Whole> {
    history::edit(db, doc, number)?.with_context(|| {
        format!(
            "{} has no edit {number}; `rigger doc history {} {}` lists them",
            doc.slug, project.name, doc.slug
        )
    })
}

fn writer(edit: &Edit) -> &'static str {
    edit.by.map_or("unknown", Writer::word)
}

/// What an edit changed, in a line: the sections, and how much of them.
fn what_changed(edit: &Edit) -> String {
    if edit.number == 1 {
        return "the text it begins with".to_string();
    }
    let mut said = Vec::new();
    if edit.renamed {
        said.push(format!("called \"{}\"", edit.title));
    }
    if !edit.sections.is_empty() {
        let sections: Vec<&str> = edit.sections.iter().map(|heading| heading.as_deref().unwrap_or("the opening")).collect();
        said.push(format!("{} (+{} -{})", sections.join(", "), edit.added, edit.removed));
    }
    match said.is_empty() {
        true => "blank lines alone".to_string(),
        false => said.join("; "),
    }
}

pub(crate) fn doc_add(project: &str, title: &str, kind: &str, slug: Option<&str>, body: Option<&str>, json: bool) -> Result<()> {
    doc::check_kind(kind)?;
    let db = Db::current()?;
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
    if prose::is_address(&project, &slug) {
        bail!(
            "'{slug}' is where the prose of the hub's own file is addressed; `rigger doc edit {} \"{slug}\"` writes there",
            project.name
        );
    }
    if db.document(project.id, &slug)?.is_some() {
        bail!(
            "{} already has a document at '{slug}'; give another with --slug, or edit that one",
            project.name
        );
    }

    let text = body_for(&project.name, &slug, body, &doc::template(&db, kind, title)?)?;
    if text.trim().is_empty() {
        if json {
            return print_json(&serde_json::json!({ "document": null, "changed": false }));
        }
        println!("Nothing was written; no document was made.");
        return Ok(());
    }
    let written = db.write_document(
        project.id,
        &NewText {
            kind,
            slug: &slug,
            title,
            body: &text,
            source: None,
            by: Writer::of_command(),
        },
    )?;
    if json {
        return print_json(&serde_json::json!({ "document": written, "changed": true }));
    }
    println!(
        "Wrote {} ({kind}, {}) to {}",
        written.slug,
        plural(written.body.len(), "byte", "bytes"),
        project.name
    );
    say_outgrown(&db, &project, kind)
}

pub(crate) fn doc_edit(project: &str, slug: &str, title: Option<&str>, body: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = open_project(&db, project)?;
    if let Some(piece) = open_piece(&db, &project, slug)? {
        if title.is_some() {
            bail!("a piece of prose is called by its heading, and the heading is in its text: edit it there");
        }
        return edit_piece(&db, &project, &piece, body, json);
    }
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
    let written = db.write_document(
        project.id,
        &NewText {
            kind: &doc.kind,
            slug: &doc.slug,
            title,
            body: &text,
            source: None,
            by: Writer::of_command(),
        },
    )?;
    if json {
        return print_json(&serde_json::json!({ "document": written, "changed": true }));
    }
    println!("Wrote {} ({}, {})", written.slug, written.kind, plural(written.body.len(), "byte", "bytes"));
    if written.kind == templates::KIND && written.slug == templates::SKILL {
        return crate::commands::skill::refresh_skill(&db, true);
    }
    say_outgrown(&db, &project, &written.kind)
}

/// Said to whoever has just written rules that no longer arrive in one answer.
/// They are read at the start of every sitting, so a rule added costs every
/// one of them, and its writer is the only one placed to shorten the rest.
fn say_outgrown(db: &Db, project: &db::Project, kind: &str) -> Result<()> {
    if kind != db::RULES_KIND {
        return Ok(());
    }
    if let Some(long) = long_rules(db, project)? {
        println!(
            "note: `rigger rules {}` runs to {} KB and reaches an assistant in {} answers; under {} KB it is read in one",
            long.project,
            long.bytes / 1000,
            long.answers,
            fit::SHOWN / 1000
        );
    }
    Ok(())
}

/// Rules that take more than one answer to read.
#[derive(Debug, serde::Serialize)]
pub(crate) struct LongRules {
    pub project: String,
    pub bytes: usize,
    pub answers: usize,
}

/// What `rules` gives of a project - the line's text and its own - when that is
/// more than reaches an assistant at once.
pub(crate) fn long_rules(db: &Db, project: &db::Project) -> Result<Option<LongRules>> {
    let line = db.service_project()?.filter(|line| line.id != project.id);
    let mut texts = Vec::new();
    for whose in line.iter().chain([project]) {
        texts.extend(db.singular_document(whose.id, db::RULES_KIND)?.map(|doc| doc.body.trim_end().to_string()));
    }
    let text = texts.join("\n\n");
    let answers = fit::answers(&text);
    Ok((answers > 1).then(|| LongRules {
        project: project.name.clone(),
        bytes: text.len(),
        answers,
    }))
}

/// Edits a piece of the prose in a hub's own files.
fn edit_piece(db: &Db, project: &db::Project, piece: &prose::Piece, body: Option<&str>, json: bool) -> Result<()> {
    if !piece.is_written() {
        project.ensure_working()?;
    }
    let text = body_for(&project.name, &piece.scratch_name(), body, &piece.text)?;
    let written = prose::write(db, project, piece, &text)?;
    let first = written.pieces.first().unwrap_or(piece);
    if json {
        return print_json(&serde_json::json!({ "document": first.as_document(project.id), "changed": written.changed }));
    }
    if !written.changed {
        println!("{} is unchanged.", piece.address);
        return Ok(());
    }
    for p in &written.pieces {
        println!("Wrote {} ({}, {})", p.address, prose::KIND, plural(p.text.len(), "byte", "bytes"));
    }
    println!("`rigger export {}` writes it into the hub", project.name);
    Ok(())
}

pub(crate) fn doc_remove(project: &str, slug: &str, json: bool) -> Result<()> {
    let db = Db::current()?;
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
    if let Some(piece) = open_piece(&db, &project, slug)? {
        prose::remove(&db, &project, &piece)?;
        if json {
            return print_json(&serde_json::json!({ "removed": { "project": project.name, "slug": piece.address, "kind": prose::KIND } }));
        }
        println!("Removed {} ({}) from {}", piece.address, prose::KIND, project.name);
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
    let db = Db::current()?;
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
        println!("  {:<width$}  {:>9}  {}", f.path, size_of(f.bytes), crate::db::day_of(&f.updated_at));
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

/// Shows a template - the skeleton a kind of document starts from, or `skill`,
/// what the skill is made from - or puts it into the record to be edited.
///
/// Without this the way to change what a vision asks you would be a name in a
/// doc page: it should be the command that shows it.
pub(crate) fn doc_template(kind: &str, write: bool, json: bool) -> Result<()> {
    let slug = match kind {
        templates::SKILL => templates::SKILL.to_string(),
        kind => {
            doc::check_kind(kind)?;
            templates::skeleton(kind)
        }
    };
    let db = Db::current()?;
    let own = templates::written(&db, &slug)?;
    let line = |db: &Db| Ok::<_, anyhow::Error>(db.profile_project()?.name);
    let text = match &own {
        Some(own) => own.body.clone(),
        None if kind == templates::SKILL => crate::skill::DEFAULT_TEMPLATE.to_string(),
        None => doc::built_in_template(kind, doc::TITLE_PLACEHOLDER),
    };
    if !write {
        if json {
            return print_json(&serde_json::json!({ "kind": kind, "template": text, "from": own.map(|own| own.slug), "written": null }));
        }
        println!("{}", text.trim_end());
        println!();
        match own {
            Some(own) => println!("(from the record; `rigger doc edit {} {}` changes it)", line(&db)?, own.slug),
            None => println!("(the built-in one; `rigger doc template {kind} --write` to make it yours)"),
        }
        return Ok(());
    }
    if let Some(own) = own {
        let line = line(&db)?;
        bail!(
            "the record has one already: `rigger doc edit {line} {0}` changes it, and `rigger doc remove {line} {0}` goes back to the built-in one",
            own.slug
        );
    }
    // Written with the placeholder in it, so the first edit does not have to
    // discover that the title is substituted.
    let written = templates::write(&db, &slug, &text)?;
    if json {
        return print_json(&serde_json::json!({ "kind": kind, "template": text, "from": null, "written": written.slug }));
    }
    println!("Wrote it into the record; `rigger doc edit {} {}` changes it.", line(&db)?, written.slug);
    if kind != templates::SKILL {
        println!("`{}` in it becomes the document's title.", doc::TITLE_PLACEHOLDER);
    }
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
pub(crate) fn rules(project: Option<&str>, about: &[String], part: Option<usize>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let line = db.service_project()?;
    let line_rules = match &line {
        Some(p) => db.singular_document(p.id, db::RULES_KIND)?,
        None => None,
    };
    let project = project.map(|name| open_project(&db, name)).transpose()?;
    // The line keeps its text against a project of its own, and asked of that
    // one by name it is still one text.
    let project_rules = match &project {
        Some(p) if line.as_ref().is_none_or(|line| line.id != p.id) => db.singular_document(p.id, db::RULES_KIND)?,
        _ => None,
    };

    let written = line_rules.is_some() || project_rules.is_some();
    // Asked for one thing, the rules answer with the texts they send to as
    // well: a rule moved out to be read before its own task is still a rule.
    let mut sent_to = Vec::new();
    if !about.is_empty() {
        for (whose, mut doc) in texts_named_in(&db, [&line_rules, &project_rules].into_iter().flatten())? {
            doc.body = narrowed(doc.body, about);
            if !doc.body.is_empty() {
                sent_to.push((whose, doc));
            }
        }
    }
    let of_it = |rules: Option<db::Document>| {
        let mut doc = rules?;
        doc.body = narrowed(doc.body, about);
        (about.is_empty() || !doc.body.is_empty()).then_some(doc)
    };
    let (line_rules, project_rules) = (of_it(line_rules), of_it(project_rules));
    if written && line_rules.is_none() && project_rules.is_none() && sent_to.is_empty() {
        let (whose, whole) = match &project {
            Some(p) => (format!("what is written down for {}", p.name), format!("rigger rules {}", p.name)),
            None => ("what the line has written down".to_string(), "rigger rules".to_string()),
        };
        return Err(says_nothing(&whose, about, &whole));
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "line": line_rules.as_ref().map(|d| &d.body),
                "project": project.as_ref().map(|p| &p.name),
                "project_rules": project_rules.as_ref().map(|d| &d.body),
                "sent_to": sent_to
                    .iter()
                    .map(|(whose, doc)| serde_json::json!({ "project": whose, "slug": doc.slug, "body": doc.body }))
                    .collect::<Vec<_>>(),
            }))?
        );
        return Ok(());
    }

    let mut texts: Vec<String> = [&line_rules, &project_rules]
        .into_iter()
        .flatten()
        .map(|doc| doc.body.trim_end().to_string())
        .collect();
    texts.extend(
        sent_to
            .iter()
            .map(|(whose, doc)| format!("{}\n\n(from `rigger doc show {whose} {}`)", doc.body.trim_end(), doc.slug)),
    );
    if !texts.is_empty() {
        let command = match &project {
            Some(p) => format!("rigger rules {}", p.name),
            None => "rigger rules".to_string(),
        };
        println!("{}", fit::in_parts(&texts.join("\n\n"), part, &asked_for(&command, about))?);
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

/// The piece of prose an address names, unless a document answers to it: a
/// document always wins its name.
fn open_piece(db: &Db, project: &db::Project, slug: &str) -> Result<Option<prose::Piece>> {
    if !prose::is_address(project, slug) || db.document(project.id, slug)?.is_some() {
        return Ok(None);
    }
    prose::find(db, project, slug).map(Some)
}

/// A document by its address, with the list of what there is when it is
/// not one: a wrong address is nearly always a typo for a right one.
fn open_document(db: &Db, project: &db::Project, slug: &str) -> Result<db::Document> {
    if let Some(doc) = db.document(project.id, slug)? {
        return Ok(doc);
    }
    let known = db.documents(project.id, None)?;
    let prose = match prose::pieces(db, project)?.is_empty() {
        true => String::new(),
        false => format!(
            "; `rigger doc list {} --kind {}` lists the prose of its hub's own files",
            project.name,
            prose::KIND
        ),
    };
    if known.is_empty() {
        bail!("{} has no document at '{slug}', and none at all yet{prose}", project.name);
    }
    let known: Vec<&str> = known.iter().map(|d| d.slug.as_str()).collect();
    match crate::nearest::did_you_mean(slug, &known).as_str() {
        "" => bail!("{} has no document at '{slug}'; it has {}{prose}", project.name, known.join(", ")),
        meant => bail!("{} has no document at '{slug}'{meant}", project.name),
    }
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
