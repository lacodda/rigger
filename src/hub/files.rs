//! What lies in a hub's folder beside the files the record writes: documents,
//! and files that are no texts.

use std::path::{Path, PathBuf};

use super::lines::{heading, trailing_date};
use super::{ATTACHMENT_LIMIT, AttachmentFile, DOCUMENT_FILES, Document, FILES, RESEARCH_DIR, Reading, WISHES_FILE};

/// The files at the top of a hub that are read for what they are, not as
/// documents or as files kept whole: the parts of the record, the wishes
/// file, and the decisions journal, whose entries are events.
pub fn is_reserved(rel: &str) -> bool {
    FILES.contains(&rel) || rel == WISHES_FILE
}

/// Whether a path lies in the hub's research: under `Исследования/`, or
/// under `_Исследования/` - the line's own, named to sort above the
/// projects it lies beside.
pub fn is_research(rel: &str) -> bool {
    rel.split_once('/').is_some_and(|(top, _)| top.trim_start_matches('_') == RESEARCH_DIR)
}

/// The handwritten texts of a hub: the vision, the rituals, the preamble of
/// the decisions journal, every research note - and every other `.md` the
/// hub holds, as a document of the kind `other`.
///
/// Every other one, because a hub kept texts nobody had named a kind for:
/// a mock-up of a web screen, a list of stands, the format a novella is
/// written in. Read only by name, those lived in the vault alone, and the
/// record could not promise that deleting `Projects/` would lose nothing.
///
/// A missing one is not a warning the way a missing `План.md` is: most
/// projects have no rituals file and several have no research at all.
///
/// And every file that is not one of these texts, as the bytes it is: the
/// record promises that deleting the hub loses nothing, and a hub keeps
/// sounds, scrapes and scripts beside its notes. A file too large to keep
/// is left where it is, and said.
pub(super) fn read_documents(dir: &Path, reading: &Reading) -> (Vec<Document>, Vec<AttachmentFile>, Vec<String>) {
    let mut out = Vec::new();
    let mut attachments = Vec::new();
    let mut warnings = Vec::new();
    for (file, kind) in DOCUMENT_FILES {
        if let Ok(text) = std::fs::read_to_string(dir.join(file))
            && !text.trim().is_empty()
        {
            out.push(document_from(kind, kind, &text, file));
        }
    }
    // The prose above the first entry of the decisions journal: how the
    // journal is kept, which is a document, while the entries below it are
    // events the record already holds. A place with no record files has no
    // journal: a file of that name there is a text like any other.
    if !reading.all_texts
        && let Ok(text) = std::fs::read_to_string(dir.join("Решения.md"))
    {
        let preamble = decisions_preamble(&text);
        if !preamble.trim().is_empty() {
            out.push(document_from("decisions", "decisions", &preamble, "Решения.md"));
        }
    }

    // Every file under the hub, by its path within it, sorted - which for
    // research notes is by the date their names begin with.
    let all = files(dir, &reading.skip);
    let (markdown, other): (Vec<String>, Vec<String>) = all.into_iter().partition(|rel| rel.ends_with(".md"));
    let (research, rest): (Vec<String>, Vec<String>) = markdown.into_iter().partition(|rel| is_research(rel));
    // Addresses handed out so far, so that no two texts share one.
    let mut seen: Vec<String> = out.iter().map(|d| d.slug.clone()).collect();
    // The markdown files that hold no text to read: kept whole, below.
    let mut unread: Vec<String> = Vec::new();

    // Research first, as it always was read, so that what follows cannot
    // move a note to another address.
    for rel in research {
        let Some(text) = handwritten(dir, &rel) else {
            unread.push(rel);
            continue;
        };
        let name = rel.rsplit('/').next().unwrap_or(&rel);
        let stem = name.strip_suffix(".md").unwrap_or(name);
        // `2026-09-04 — Инструмент проектов` slugs to `2026-09-04`:
        // slugify keeps only ASCII, and these titles are Russian after
        // the date. Two notes from one day would then share an address
        // and the second would overwrite the first - a research note
        // lost without a word. The date is kept because it is what
        // these sort by, and a number after it keeps them apart.
        let slug = unique_slug(crate::db::slugify(stem), "research", &mut seen);
        out.push(document_from("research", &slug, &text, &rel));
    }
    for rel in rest {
        // The files the hub is read from and the wishes file are read for
        // what they are, above, and so is a named text at the top that
        // holds one.
        if !reading.all_texts && is_reserved(&rel) {
            continue;
        }
        let named = DOCUMENT_FILES.iter().any(|(name, _)| *name == rel);
        let Some(text) = handwritten(dir, &rel) else {
            unread.push(rel);
            continue;
        };
        if named {
            continue;
        }
        let slug = unique_slug(path_slug(&rel), "other", &mut seen);
        out.push(document_from("other", &slug, &text, &rel));
    }

    // What is left is kept as it is: every file that is not markdown, and
    // the markdown that holds nothing to read - an empty note, or a view
    // the record wrote, copied somewhere it does not write. A file nobody
    // can read back as a text is still a file the hub would lose.
    let mut whole: Vec<String> = other.into_iter().chain(unread).collect();
    whole.sort();
    for rel in whole {
        let path = dir.join(&rel);
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if size > ATTACHMENT_LIMIT {
            warnings.push(format!(
                "{rel} is {} MB, more than the record keeps ({} MB); it stays in the hub alone",
                size / (1024 * 1024),
                ATTACHMENT_LIMIT / (1024 * 1024)
            ));
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) => attachments.push(AttachmentFile {
                digest: crate::export::digest_bytes(&bytes),
                path: rel,
                bytes,
            }),
            // A file that cannot be read is said, not skipped in silence:
            // the hub would keep it, and the record would not know.
            Err(e) => warnings.push(format!("{rel} cannot be read ({e}); the record does not keep it")),
        }
    }
    (out, attachments, warnings)
}

/// The text of a hub file worth keeping as a document: not empty, and not
/// one the record generated - a generated file in an unexpected place is
/// still a view of the record, and reading it back would make one.
fn handwritten(dir: &Path, rel: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(rel)).ok()?;
    (!text.trim().is_empty() && !crate::export::is_generated(&text)).then_some(text)
}

/// Every `.md` file under a hub, as sorted paths relative to it.
pub fn markdown_files(dir: &Path, skip: &[PathBuf]) -> Vec<String> {
    files(dir, skip).into_iter().filter(|rel| rel.ends_with(".md")).collect()
}

/// Every file under a hub, as sorted paths relative to it, leaving out the
/// directories in `skip` - the hubs of other projects that lie inside it.
pub fn files(dir: &Path, skip: &[PathBuf]) -> Vec<String> {
    let skip: Vec<PathBuf> = skip.iter().map(|p| canonical(p)).collect();
    let mut files = Vec::new();
    files_under(dir, "", &skip, &mut files);
    files.sort();
    files
}

/// Collects the files under a directory as paths relative to the hub,
/// written with `/` whatever the platform: the path is how the file is
/// found again, so it has to read the same on every machine.
///
/// A name starting with a dot is a tool's, not the owner's - an editor's
/// settings, a sync client's trash.
fn files_under(root: &Path, prefix: &str, skip: &[PathBuf], out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(root.join(prefix)) else { return };
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let rel = match prefix {
            "" => name.clone(),
            _ => format!("{prefix}/{name}"),
        };
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if skip.is_empty() || !skip.contains(&canonical(&entry.path())) {
                files_under(root, &rel, skip, out);
            }
        } else if kind.is_file() {
            out.push(rel);
        }
    }
}

/// A path as the platform spells it: the record keeps a hub's path
/// canonical, and a walk meets a directory as it lies.
pub fn canonical(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// An address made from a path within the hub: its letters and digits in
/// any script, lowercased, and one hyphen for everything between them.
///
/// Not `slugify`, which keeps ASCII alone: every one of these files is
/// named in Russian, and `Макет веб-морды.md` would have had no address at
/// all. The path rather than the title, because the path is unique within
/// a hub and a title need not be.
pub(super) fn path_slug(rel: &str) -> String {
    let stem = rel.strip_suffix(".md").unwrap_or(rel);
    let mut out = String::with_capacity(stem.len());
    for ch in stem.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// A slug no other text of this hub has taken: the base, or the base with
/// the first free number after it. An empty base becomes the fallback.
pub(super) fn unique_slug(base: String, fallback: &str, seen: &mut Vec<String>) -> String {
    let base = if base.is_empty() { fallback.to_string() } else { base };
    let mut slug = base.clone();
    for n in 2.. {
        if !seen.contains(&slug) {
            break;
        }
        slug = format!("{base}-{n}");
    }
    seen.push(slug.clone());
    slug
}

/// The prose above the first entry of a decisions journal.
///
/// Entries open with a heading that carries a date; everything before the
/// first of them is how the journal is kept.
///
/// The first dated heading, not the first `## `: a journal that opens with
/// a section of its own - how entries are written, say - had everything
/// between that heading and the first entry read by neither half, and
/// lost.
pub(super) fn decisions_preamble(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if heading(line).is_some_and(|(_, head)| trailing_date(head).is_some()) {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    // A horizontal rule separating the preamble from the entries is part of
    // the file's furniture, not of what it says.
    out.trim().trim_end_matches('-').trim_end().to_string()
}

/// A document from a file: its first heading is the title, and the whole
/// text is the body - a hub file is edited as a whole.
fn document_from(kind: &str, slug: &str, text: &str, source_file: &str) -> Document {
    // Without a heading a text is called what its file is called - which
    // for a text of no kind is the only name it has; the others keep the
    // address they were always given.
    let fallback = match kind {
        "other" => {
            let name = source_file.rsplit('/').next().unwrap_or(source_file);
            name.strip_suffix(".md").unwrap_or(name).to_string()
        }
        _ => slug.to_string(),
    };
    let title = text
        .lines()
        .find(|l| l.starts_with("# "))
        .map(|l| l.trim_start_matches('#').trim().to_string())
        .unwrap_or(fallback);
    Document {
        kind: kind.to_string(),
        slug: slug.to_string(),
        title,
        // In the endings the record keeps: the file's own are put back on
        // the way out.
        body: crate::db::lf(text.trim_end()).into_owned(),
        source_file: source_file.to_string(),
        digest: crate::export::digest(text),
    }
}
