//! Reading a notes hub: the plan, the changelog and the decision log.
//!
//! The hub is markdown written by hand over months, so the parser is
//! deliberately forgiving. It recognises what the files of a hub actually
//! look like rather than a format someone promised to keep:
//!
//! - a stage heading is any heading whose first word is a version (`v0.4.0`),
//!   at whatever heading level, with the title after a separator;
//! - a closed stage in the changelog carries a date somewhere in its heading,
//!   in any of the shapes the hubs use;
//! - a checkbox line under a stage is one of its tasks;
//! - a decision is a dated heading in the decision log.
//!
//! What it cannot read it reports; nothing is skipped silently.

mod diary;
mod files;
mod lines;
mod plan;
mod prose;
mod waiting;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub use diary::{journal, parse_diary, parse_state};
pub use files::{canonical, files, is_reserved, markdown_files};
pub use lines::heading_text;
pub use plan::parse_stages;
pub use prose::{entry_heading, parse_prose};
pub use waiting::{parse_wishes, says_nothing_waits};

use crate::db::LaterKind;
use diary::parse_decisions;
use files::read_documents;
use waiting::parse_questions;

/// A stage: one version, its tasks, and whether the hub says it shipped.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stage {
    /// Its number; none for a thing that waits outside the plan.
    pub version: String,
    pub title: Option<String>,
    /// What it waits as, when it has no place in the plan.
    pub later: Option<LaterKind>,
    pub shipped_on: Option<String>,
    /// What a milestone will be: the quoted line under its heading.
    pub promise: Option<String>,
    /// When a milestone is ready: the numbered boxes before its tasks.
    pub conditions: Vec<Condition>,
    pub tasks: Vec<Task>,
    /// Everything written under the heading that is not a task.
    ///
    /// Kept because the record has to hold it before a hub can be generated
    /// from the record: measured on this project's own changelog, 88% of it
    /// is this prose, and an export that did not know it would delete it.
    pub notes: String,
    /// How deep its heading sat (`##` is 2). A hub nests stages under block
    /// headings, and writing them all back at one level would flatten the
    /// document into a list.
    pub depth: usize,
    /// The prose written after the tasks, when there was any.
    ///
    /// A stage is explained before its list and concluded after it, and
    /// 123 of the stages in this line's hubs do both - more than do only
    /// the first. One field and a flag for which side it fell on could
    /// hold either half but not both, so the closing line of every such
    /// stage was moved above its own list on the way back out.
    pub notes_after: String,
    /// The heading exactly as it was written, after the `#` marks.
    ///
    /// An export cannot compose this. One hub writes `— выпущен 2026-09-03`
    /// and the next `— выпущена`, because the word agrees with whatever
    /// noun the owner had in mind; recomposing it rewrote three headings of
    /// a real hub on the first live run. What the record can do is keep the
    /// line and put it back.
    pub heading: String,
    /// How many runs of prose stood before this stage in its file.
    ///
    /// A plan groups its stages under block headings, and the blocks are
    /// prose. Without this the export had nowhere to put a stage but after
    /// all the prose, which piled every stage of a real plan below every
    /// block heading and lost the grouping entirely.
    pub after_prose: usize,
    /// How many blank lines stood between the stage and what followed it.
    ///
    /// A hub separates its stages with a rule, and the blank lines after
    /// that rule are the hub's own: most write one, one writes two, and one
    /// puts the next heading straight under the rule. Writing one for
    /// everybody moved every line below the first stage that disagreed.
    pub gap_after: usize,
    /// Where the stage stood among the stages of its file: first is 0.
    ///
    /// `after_prose` says which block a stage belongs to, and a block holds
    /// several: every stage of one hub's changelog sits after the same
    /// single run, so that number alone cannot tell seven of them apart.
    /// Without a place inside the block the export fell back on the order
    /// the rows came out of the table, which is not an order at all - it
    /// wrote that changelog oldest-first.
    ///
    /// A rank and not the line it sat on: an export writes the generated
    /// marker above everything, which moves every line of the file down by
    /// two, and a record that kept line numbers would drift on every run.
    pub rank: usize,
}

/// One thing that has to be true for a milestone to go out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    pub text: String,
    pub met: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub title: String,
    pub done: bool,
    /// The theme it is written under: a bold line of the list with its tasks
    /// indented beneath.
    pub theme: Option<String>,
}

/// A dated entry of the decision log, kept whole: the body is prose the
/// owner wrote, and rigger stores it rather than re-interpreting it.
#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub date: String,
    pub title: String,
    pub body: String,
}

impl Decision {
    /// The moment the record files it under: the hub dates decisions by day.
    pub fn at(&self) -> String {
        format!("{}T00:00:00Z", self.date)
    }

    /// The text of the event it becomes: its heading's title, then its body.
    ///
    /// One place, because the import writes it and `doctor` looks for it,
    /// and two spellings would make every journal look half lost.
    pub fn event_body(&self) -> String {
        match self.body.is_empty() {
            true => self.title.clone(),
            false => format!("{}\n\n{}", self.title, self.body),
        }
    }
}

/// A decisions journal as a hub keeps it: the prose above its entries, and
/// the entries.
pub struct Journal {
    pub preamble: String,
    pub decisions: Vec<Decision>,
}

/// A run of prose in a hub file that belongs to no stage: a preamble, a
/// map, a heading that groups stages into blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Prose {
    pub file: String,
    /// Where it sat among the file's other runs, so it can be put back.
    pub position: usize,
    /// The heading it came under, kept whole (`## Блок «Владелец»`).
    pub heading: Option<String>,
    pub body: String,
    /// How many blank lines stood between the run and what followed it.
    ///
    /// A hub separates its blocks with a rule, and the blank lines around
    /// that rule are the hub's own: most write one, one writes two, and two
    /// put the next heading straight under the rule. Writing one for
    /// everybody moved every line below the first run that disagreed.
    pub gap_after: usize,
}

/// A diary entry: one sitting as the hub records it.
#[derive(Debug, Clone, PartialEq)]
pub struct DiaryEntry {
    pub date: String,
    /// The heading exactly as it was written, after the `##`.
    ///
    /// Not "the part after the date": a hub writes
    /// `2026-09-03 (ночь, позже) · v0.2.2`, where the parenthetical follows
    /// the date with a space and the title with a separator. Splitting it
    /// and putting it back together inserted a separator that was never
    /// there, on every entry of a busy day.
    pub heading: Option<String>,
    pub body: String,
    /// Whether a horizontal rule stood between this entry and the next. A
    /// hub that writes one writes it before every entry but the first.
    pub followed_by_rule: bool,
    /// How many blank lines stood after that rule, before the next entry.
    ///
    /// Not a constant, and not a habit of a hub: one diary writes one blank
    /// line after most of its rules and two after four of them, and two
    /// others write none at all. Writing one for everybody moved every line
    /// below the first entry that disagreed.
    pub gap_after: usize,
    /// Where the entry stood among the entries of its diary: newest is 0.
    ///
    /// A date is not an order. Several sittings share a day - a diary of
    /// this line writes three on one date - and ordering by date alone left
    /// them to the order the rows came out of the table, which moved one
    /// entry of a real diary past its neighbour.
    pub rank: usize,
}

/// One line of a README's "Состояние" block: a date and what happened.
///
/// The date is kept whole, mark and all - a hub writes `2026-09-05 (ночь)`
/// to tell three sittings of one day apart, and splitting it to put it back
/// together would lose the mark.
#[derive(Debug, Clone, PartialEq)]
pub struct StateLine {
    /// The date and its mark, or nothing at all: a hub may close the block
    /// with a line that carries no date - "founded, sign and repository,
    /// see the changelog" - and dropping it lost the line every run.
    pub stamp: Option<String>,
    pub body: String,
    /// Blank lines between this line and the next. Its own count, because a
    /// hub need not be consistent: one of this line spaces its three newest
    /// entries and packs the fifty-three below them.
    pub gap_after: usize,
}

/// What a hub yielded, plus what it could not.
#[derive(Debug, Default)]
pub struct Hub {
    pub open_stages: Vec<Stage>,
    /// What waits outside the plan, each a stage with no number.
    pub later: Vec<Stage>,
    pub closed_stages: Vec<Stage>,
    pub decisions: Vec<Decision>,
    pub questions: Vec<String>,
    pub diary: Vec<DiaryEntry>,
    pub prose: Vec<Prose>,
    pub state: Vec<StateLine>,
    pub warnings: Vec<String>,
    /// The handwritten files: the vision, the prose preamble of the
    /// decisions journal, the rituals, and every research note. These are
    /// the files a hub kept that the record could not rebuild - the reason
    /// a hub had to exist at all.
    pub documents: Vec<Document>,
    /// What the owner dropped into the wishes file, one per block.
    ///
    /// Read once, so that the file can stop being a place the record has to
    /// be told about: from here on a wish arrives through `rigger wish` or
    /// the assistant's tool, and `doctor` says so if the file fills up
    /// again.
    pub wishes: Vec<String>,
    /// Whether the plan was written by the record rather than by hand.
    ///
    /// A generated file says so at the top, and one that does cannot
    /// overrule the record it came from: its boxes are a picture of the
    /// record as it stood at the last export, not a decision about it.
    pub plan_is_generated: bool,
    /// The files of `FILES` that were there to read, each with the digest
    /// of the text it held.
    ///
    /// A file that is missing is not a file that is empty. Read as one, a
    /// hub without its plan said "no stage is planned" and the import
    /// struck every planned stage; one without its README said "no state
    /// lines" and the import wiped them. What a file can strike or replace
    /// it does only when it was read - and the digest lets the import skip
    /// a generated file the record wrote and nobody has touched since.
    pub read: Vec<(String, String)>,
    /// Every other file of the hub: a sound, a scrape, a script, a picture,
    /// and the odd markdown file that holds nothing to read - each kept as
    /// the bytes it is.
    pub attachments: Vec<AttachmentFile>,
}

/// A file of a hub that is not a text, on its way into the record.
#[derive(Debug, Clone)]
pub struct AttachmentFile {
    /// Where it lies, relative to the hub, with `/` between directories.
    pub path: String,
    pub bytes: Vec<u8>,
    pub digest: String,
}

/// The largest file the record keeps for a hub.
///
/// Every file of the line's hubs together came to 6.4 MB when this was
/// written, the largest a 3.5 MB scrape; a video dropped into a hub by
/// mistake would make one record of every backup copy. A file above this
/// is left where it is and named - by the import that passed it over, and
/// by `doctor`, which then cannot say the hubs may go.
pub const ATTACHMENT_LIMIT: u64 = 64 * 1024 * 1024;

/// How a hub is read.
#[derive(Debug, Default, Clone)]
pub struct Reading {
    /// Its texts and files alone: no plan, changelog, diary, decisions or
    /// wishes. How a retired project is read - its history is closed, and
    /// what is left to take is what it wrote - and the line's own place,
    /// which has no plan to read.
    pub texts_only: bool,
    /// Whether every file is a text or a file whatever it is called: no
    /// name at the top is a part of the record. The line's own place has
    /// no plan, and a `README.md` in it is the owner's prose.
    pub all_texts: bool,
    /// Directories under the hub that are not part of it: the hubs of other
    /// projects. The line keeps its own files in the directory every
    /// project's hub lies in, and reading that directory whole would file
    /// every project's texts under the line.
    pub skip: Vec<PathBuf>,
}

impl Hub {
    /// The digest of the text a file held when it was read.
    pub fn digest_of(&self, file: &str) -> Option<&str> {
        self.read.iter().find(|(name, _)| name == file).map(|(_, digest)| digest.as_str())
    }
}

/// A handwritten text read from a hub, on its way into the record.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub kind: String,
    pub slug: String,
    pub title: String,
    pub body: String,
    /// The file it was read from, relative to the hub.
    pub source_file: String,
    /// The digest of that file as it stood when it was read, so the record
    /// can say later whether anybody has written in it since.
    pub digest: String,
}

/// The files a hub is read from.
pub const FILES: [&str; 5] = ["План.md", "Изменения.md", "README.md", "Решения.md", "Дневник.md"];

/// The handwritten files, and the kind of document each becomes.
///
/// `Решения.md` is not here: its prose preamble is a document but its
/// entries are events, so it is read by the decisions parser and its
/// preamble taken separately. Every other `.md` of a hub that none of these
/// names is a document too, of the kind `other` - see `read_documents`.
pub const DOCUMENT_FILES: [(&str, &str); 2] = [("Видение.md", "vision"), ("Ритуалы.md", "rituals")];

/// The directory a hub keeps its research notes in.
pub const RESEARCH_DIR: &str = "Исследования";

/// The file the owner used to drop wishes into.
pub const WISHES_FILE: &str = "Хотелки.md";

/// Whether a directory holds any of the files a hub is read from.
///
/// A directory with the right name and none of them is not a hub, and
/// reading it would say five files were missing from something that was
/// never meant to have them.
pub fn looks_like_a_hub(dir: &Path) -> bool {
    FILES.iter().any(|name| dir.join(name).is_file())
        // A hub whose generated files have not been written yet is still a
        // hub: the handwritten texts are what a hub exists for, and one
        // holding only a vision and its research must not be refused as if
        // it were a mistyped path.
        || DOCUMENT_FILES.iter().any(|(name, _)| dir.join(name).is_file())
        || dir.join(RESEARCH_DIR).is_dir()
}

pub fn read(dir: &Path) -> Result<Hub> {
    read_with(dir, &Reading::default())
}

pub fn read_with(dir: &Path, reading: &Reading) -> Result<Hub> {
    // A directory that is not there, or holds none of the files a hub is
    // read from, is refused rather than read as an empty one.
    //
    // An empty reading says "no stage is named here", and what no reading
    // names is struck - so a mistyped path or a shell that did not expand a
    // variable arrived as an instruction to strike every version of the
    // project. That is exactly what happened: a loop whose `$p` stayed
    // literal read sixteen directories that did not exist, and each import
    // reported striking dozens of versions and succeeded.
    if !dir.is_dir() {
        bail!("{} is not there; a hub that cannot be read is not an empty hub", dir.display());
    }
    // A reading of texts alone strikes nothing - it reads no plan - so a
    // directory holding none of a hub's files is not a danger to it: the
    // line's own place is exactly such a directory.
    if reading.texts_only {
        let mut hub = Hub::default();
        let (documents, attachments, warnings) = read_documents(dir, reading);
        hub.documents = documents;
        hub.attachments = attachments;
        hub.warnings = warnings;
        return Ok(hub);
    }
    if !looks_like_a_hub(dir) {
        bail!(
            "{} holds nothing a hub is read from - it is not a hub, and reading it as an empty one would strike every stage of the project",
            dir.display()
        );
    }
    let mut hub = Hub::default();
    read_file(dir, "План.md", &mut hub, |text, hub| {
        hub.plan_is_generated = crate::export::is_generated(text);
        hub.questions = parse_questions(text);
        (hub.later, hub.open_stages) = parse_stages(text).into_iter().partition(|stage| stage.later.is_some());
        hub.prose.extend(parse_prose(text, "План.md"));
    })?;
    read_file(dir, "Изменения.md", &mut hub, |text, hub| {
        hub.closed_stages = parse_stages(text).into_iter().filter(|stage| stage.later.is_none()).collect();
        hub.prose.extend(parse_prose(text, "Изменения.md"));
    })?;
    read_file(dir, "README.md", &mut hub, |text, hub| {
        hub.state = parse_state(text);
        hub.prose.extend(parse_prose(text, "README.md"));
    })?;
    warn_about_repeats(&mut hub);
    read_file(dir, "Решения.md", &mut hub, |text, hub| {
        hub.decisions = parse_decisions(text);
    })?;
    read_file(dir, "Дневник.md", &mut hub, |text, hub| {
        hub.diary = parse_diary(text);
        hub.prose.extend(parse_prose(text, "Дневник.md"));
    })?;
    if let Ok(text) = std::fs::read_to_string(dir.join(WISHES_FILE)) {
        hub.wishes = parse_wishes(&text);
    }
    let (documents, attachments, warnings) = read_documents(dir, reading);
    hub.documents = documents;
    hub.attachments = attachments;
    hub.warnings.extend(warnings);
    Ok(hub)
}

fn read_file(dir: &Path, name: &str, hub: &mut Hub, parse: impl FnOnce(&str, &mut Hub)) -> Result<()> {
    let path = dir.join(name);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            hub.read.push((name.to_string(), crate::export::digest(&text)));
            parse(&text, hub);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            hub.warnings.push(format!("{name} is missing from {}", dir.display()));
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// Warns when one version is written up twice in the same file.
///
/// The record holds one row per version, so an export can only write it
/// back once, and the second write-up is lost. That is a hub to mend, not
/// a shape to reproduce - one changelog of this line has two different
/// entries under the same number, and the export could only ever drop one
/// of them. Saying so is the honest answer; inventing a second row for a
/// number that is one release is not.
fn warn_about_repeats(hub: &mut Hub) {
    for (file, stages) in [("План.md", &hub.open_stages), ("Изменения.md", &hub.closed_stages)] {
        let mut seen: Vec<&str> = Vec::new();
        let mut said: Vec<&str> = Vec::new();
        for stage in stages {
            let version = stage.version.as_str();
            if seen.contains(&version) && !said.contains(&version) {
                said.push(version);
            }
            seen.push(version);
        }
        let said: Vec<String> = said.into_iter().map(str::to_string).collect();
        for version in said {
            hub.warnings.push(format!(
                "{file} writes up {version} more than once; the record keeps one entry per version, so an export writes one"
            ));
        }
    }
}
