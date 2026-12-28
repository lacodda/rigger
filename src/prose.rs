//! The prose of a hub's own files, read and written by its address.
//!
//! Four files of a hub are written out of the record: the plan, the
//! changelog, the diary and the README. What stands in them between the
//! versions and the sittings - a preamble, a map of the majors, the headings
//! that group versions into blocks, the sections of a README - is a person's
//! prose, and the record has held it since a hub could be exported. But
//! nothing could change it: the files say that edits to them are
//! overwritten, the texts `doc` listed were other files, and a preamble went
//! on stating a rule repealed twelve versions before, because the only way
//! to correct it was the one the files forbid.
//!
//! A piece is addressed by what it stands under, the way a note links to a
//! heading: `План.md` is the opening of the plan, `План.md#Мажорная карта`
//! the section of that name. Not by its number: a number moves when anything
//! is written above it, and an edit sent to the old number would land on
//! somebody else's section, where a heading either finds its own or refuses.
//!
//! A piece is not a document, though it is read and written like one. It has
//! a place, and the versions of its file have places among the pieces; so an
//! edit replaces one piece with whatever pieces its text holds, and the
//! versions below move with it. What the edit made is then read back the way
//! an import reads a hub, before it is kept: a text the file could not hold,
//! because the version above would swallow it or a version would land in
//! another block, is refused, not written and found out later.

use anyhow::{Context, Result, bail};

use crate::db::{self, ComposedTexts, Db, FoundDoc, Narrow, Project, ProseFrom};
use crate::hub::{self, DiaryEntry, Prose, Stage};
use crate::{export, hubfile};

/// What `doc` calls a piece in the place of a document's kind.
pub const KIND: &str = "prose";

/// One piece of the prose in a hub's own files.
#[derive(Debug, Clone)]
pub struct Piece {
    /// The file it stands in, one of `export::GENERATED`.
    pub file: &'static str,
    /// What addresses it: the file for its opening, the file and the
    /// heading for everything below.
    pub address: String,
    /// The words of its heading, or the name of the file when it has none.
    pub title: String,
    /// The piece as its file holds it, the heading with it. Empty for the
    /// opening of a file nobody has written one for.
    pub text: String,
    /// The moment the text last changed, as far as the record knows: nothing
    /// for a piece that has not changed since the record began to keep it,
    /// or since its hub was first read.
    pub updated_at: Option<String>,
    /// Where it stands among the pieces of its file.
    position: usize,
    /// The run the record holds; none when there is nothing there yet.
    run: Option<Prose>,
}

impl Piece {
    /// Whether the record holds anything at this address.
    pub fn is_written(&self) -> bool {
        self.run.is_some()
    }

    /// The words a search reads: the text without the mark that stands for
    /// the open questions. The mark is rigger's own line, and a search for
    /// a word of it would answer with the plan of every project.
    fn words(&self) -> String {
        self.text.replace(export::QUESTIONS_HERE, "")
    }

    /// The heading's words, and none when the piece has no heading: the name
    /// of the file, which `title` gives then, is nothing anybody wrote.
    fn heading(&self) -> &str {
        self.run
            .as_ref()
            .and_then(|run| run.heading.as_deref())
            .map(hub::heading_text)
            .unwrap_or_default()
    }

    /// The piece in the shape `doc` prints a document in. What a piece does
    /// not have - an id of its own, the day it was begun - is null, and so
    /// is the day it changed while the record does not know it.
    pub fn as_document(&self, project_id: i64) -> serde_json::Value {
        serde_json::json!({
            "id": null,
            "project_id": project_id,
            "kind": KIND,
            "slug": self.address,
            "title": self.title,
            "body": self.text,
            "created_at": null,
            "updated_at": self.updated_at,
            "source_file": self.file,
            "written_by": null,
        })
    }

    /// A name for the file a piece is edited through: a heading holds what a
    /// filesystem refuses, and the number is enough to tell two tabs apart.
    pub fn scratch_name(&self) -> String {
        format!("{}-{}", self.file.trim_end_matches(".md"), self.position + 1)
    }
}

/// The generated file an address names, and the heading in it.
///
/// Nothing for an address of any other shape: it is a document's, and a
/// document is looked for first.
fn parts(address: &str) -> Option<(&'static str, Option<&str>)> {
    let (file, heading) = match address.split_once('#') {
        Some((file, heading)) => (file, Some(heading)),
        None => (address, None),
    };
    let file = export::GENERATED.into_iter().find(|name| *name == file.trim())?;
    Some((file, heading.map(hub::heading_text)))
}

/// Whether an address is one a piece of prose could have in this project.
///
/// The line's own place has no plan and no changelog: a `README.md` in it
/// is a document like any other.
pub fn is_address(project: &Project, address: &str) -> bool {
    hubfile::has_record_files(project) && parts(address).is_some()
}

/// Every piece of prose in the files the record writes for a project, in
/// the order of the files and of the pieces in each.
pub fn pieces(db: &Db, project: &Project) -> Result<Vec<Piece>> {
    let mut out = Vec::new();
    if !hubfile::has_record_files(project) {
        return Ok(out);
    }
    for file in export::GENERATED {
        out.extend(pieces_of(db, project, file)?);
    }
    Ok(out)
}

fn pieces_of(db: &Db, project: &Project, file: &'static str) -> Result<Vec<Piece>> {
    let lists = hubfile::lists(db, project, file)?;
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (position, (run, updated_at)) in db.hub_prose_dated(project.id, file)?.into_iter().enumerate() {
        let title = run.heading.as_deref().map(hub::heading_text).unwrap_or_default().to_string();
        let before = seen.iter().filter(|t| **t == title).count();
        seen.push(title.clone());
        let address = match (position, before) {
            (0, _) => file.to_string(),
            (_, 0) => format!("{file}#{title}"),
            // The second section of one name: rare, and still has to be
            // reachable.
            (_, n) => format!("{file}#{title}~{}", n + 1),
        };
        out.push(Piece {
            file,
            address,
            title: if title.is_empty() { file.to_string() } else { title },
            text: export::piece(&run, file, &lists),
            updated_at,
            position,
            run: Some(run),
        });
    }
    Ok(out)
}

/// What a search of the prose turned up.
#[derive(Default)]
pub struct Matches {
    /// The pieces, best first, in the shape a document is found in.
    pub found: Vec<FoundDoc>,
    /// How many more matched and were left out by a day to read from,
    /// because the record does not know theirs.
    pub undated: usize,
}

/// The prose of every project or of one, made ready to be searched.
///
/// Searched as it is composed now, and not where it is kept. The rows
/// of the prose hold a copy of the lists the record writes among it - the
/// questions, the state lines - as the last import read them, and an index
/// over the rows would go on finding a question answered a year before. An
/// index over the composed text would have to be told of every question
/// asked and every state line written, and be wrong wherever that was
/// forgotten. The pieces are few: three hundred of them, half a megabyte over
/// twenty projects, took FTS5 some sixty milliseconds to index - once for
/// however many queries one question turns into.
pub struct Index {
    pieces: Vec<(String, Piece)>,
    texts: ComposedTexts,
    /// Whether a day was asked for, which some of the pieces do not know.
    since: bool,
}

impl Index {
    pub fn of(db: &Db, narrow: &Narrow) -> Result<Index> {
        let mut all: Vec<(String, Piece)> = Vec::new();
        for project in db.all_projects()? {
            if narrow.project.is_none_or(|name| name == project.name) {
                all.extend(pieces(db, &project)?.into_iter().map(|piece| (project.name.clone(), piece)));
            }
        }
        if let Some(since) = narrow.since {
            all.retain(|(_, piece)| piece.updated_at.as_deref().is_none_or(|at| crate::db::day_of(at).as_str() >= since));
        }
        let words: Vec<String> = all.iter().map(|(_, piece)| piece.words()).collect();
        let texts = ComposedTexts::index(all.iter().map(|(_, piece)| piece.heading()).zip(words.iter().map(String::as_str)))?;
        Ok(Index {
            pieces: all,
            texts,
            since: narrow.since.is_some(),
        })
    }

    /// The pieces that match a query.
    pub fn search(&self, query: &str, limit: u32) -> Result<Matches> {
        let mut out = Matches { found: Vec::new(), undated: 0 };
        for at in self.texts.matching(query)? {
            let (project, piece) = &self.pieces[at];
            if self.since && piece.updated_at.is_none() {
                out.undated += 1;
            } else if out.found.len() < limit as usize {
                out.found.push(FoundDoc {
                    project: project.clone(),
                    kind: KIND.to_string(),
                    slug: piece.address.clone(),
                    title: piece.title.clone(),
                    updated_at: piece.updated_at.clone(),
                    snippet: self.texts.around(query, at)?,
                });
            }
        }
        Ok(out)
    }
}

/// The piece at an address.
///
/// The start of a heading is enough when only one begins that way: the
/// headings of these hubs carry the date and the author of a decision, and
/// nobody types `Мажорная карта (2026-08-13, решение владельца)` twice. The
/// opening of a file with no prose at all is an address too, with nothing
/// there yet: it is how a plan begun in the record gets its first words.
pub fn find(db: &Db, project: &Project, address: &str) -> Result<Piece> {
    let (file, heading) = parts(address).with_context(|| format!("'{address}' names no file the record writes"))?;
    let pieces = pieces_of(db, project, file)?;
    let Some(heading) = heading else {
        return Ok(pieces.into_iter().next().unwrap_or_else(|| Piece {
            file,
            address: file.to_string(),
            title: file.to_string(),
            text: String::new(),
            updated_at: None,
            position: 0,
            run: None,
        }));
    };
    let whole = format!("{file}#{heading}");
    let wanted = heading.to_lowercase();
    let exact = pieces
        .iter()
        .position(|p| p.address == whole)
        .or_else(|| pieces.iter().position(|p| p.title.to_lowercase() == wanted));
    let found = match exact {
        Some(at) => vec![at],
        None => (0..pieces.len())
            .filter(|at| !wanted.is_empty() && pieces[*at].title.to_lowercase().starts_with(&wanted))
            .collect(),
    };
    match found.as_slice() {
        [at] => Ok(pieces[*at].clone()),
        [] if pieces.is_empty() => bail!(
            "{} has no prose in {file} yet; `rigger doc edit {} {file}` writes its opening",
            project.name,
            project.name
        ),
        [] => bail!("{} has nothing at '{address}'; {file} has\n{}", project.name, listed(&pieces)),
        many => {
            let many: Vec<Piece> = many.iter().map(|at| pieces[*at].clone()).collect();
            bail!("'{address}' begins more than one heading:\n{}", listed(&many))
        }
    }
}

fn listed(pieces: &[Piece]) -> String {
    pieces.iter().map(|p| format!("  {}", p.address)).collect::<Vec<_>>().join("\n")
}

/// What an edit left in the place of one piece.
#[derive(Debug)]
pub struct Written {
    pub changed: bool,
    /// The pieces the text holds now: one, unless it brought headings of
    /// its own.
    pub pieces: Vec<Piece>,
}

/// Writes a piece: its text replaced, its heading with it.
///
/// The text is read the way an import reads a hub, so a heading inside it
/// starts a piece of its own - which is how a section is added.
pub fn write(db: &Db, project: &Project, piece: &Piece, text: &str) -> Result<Written> {
    let text = db::lf(text);
    let text = text.trim();
    if text == piece.text {
        return Ok(Written {
            changed: false,
            pieces: vec![piece.clone()],
        });
    }
    if text.is_empty() {
        bail!(
            "the text was left empty; nothing was written. Remove the piece with `rigger doc remove {} \"{}\"`",
            project.name,
            piece.address
        );
    }
    if let Some(heading) = hub::entry_heading(text, piece.file) {
        bail!(
            "`{}` opens {}, which is not prose: {}",
            heading.trim(),
            match piece.file {
                "Дневник.md" => "a sitting",
                _ => "a version",
            },
            match piece.file {
                "Дневник.md" => "`rigger session end` writes a sitting into the diary".to_string(),
                _ => format!("`rigger version add {}` puts one in the plan", project.name),
            }
        );
    }
    let new = hub::parse_prose(text, piece.file);
    // The heading is part of the text, and part of the address: sent back
    // without it, a section would run into whatever stands above it, and an
    // opening would lose the title of its file.
    if let Some(heading) = piece.run.as_ref().and_then(|run| run.heading.as_deref())
        && new.first().is_some_and(|run| run.heading.is_none())
    {
        bail!("the text has to open with its heading, `{}`; send the two together", heading.trim());
    }
    let count = new.len();
    replace(db, project, piece, new)?;
    let pieces = pieces_of(db, project, piece.file)?.into_iter().skip(piece.position).take(count).collect();
    Ok(Written { changed: true, pieces })
}

/// Takes a piece out of its file. The versions that stood under it come to
/// stand under the piece above.
pub fn remove(db: &Db, project: &Project, piece: &Piece) -> Result<()> {
    if !piece.is_written() {
        bail!("{} has no prose in {} to remove", project.name, piece.file);
    }
    replace(db, project, piece, Vec::new())
}

/// Puts `new` in the place of one piece, and keeps it only if the file the
/// record would write now reads back as what was asked for.
fn replace(db: &Db, project: &Project, piece: &Piece, mut new: Vec<Prose>) -> Result<()> {
    let file = piece.file;
    let at = piece.position;
    let taken = usize::from(piece.is_written());
    let mut runs = db.hub_prose(project.id, file)?;
    let state = lists_kept(project, piece, &runs, &mut new)?;

    // The blank lines after a piece are the file's way of parting it from
    // the next, and stay as they were; a piece that had no text under its
    // heading had none of its own.
    let gap = match &piece.run {
        Some(run) if !run.body.trim().is_empty() => run.gap_after,
        _ => 1,
    };
    if let Some(last) = new.last_mut() {
        last.gap_after = if last.body.is_empty() { 0 } else { gap };
    }

    db.all_or_nothing(|db| {
        let before = Reading::of(&hubfile::generate(db, project, file)?, file);
        // What follows a piece taken out follows the one above it now, at
        // the distance the file kept there: taking out a section that was
        // added leaves the file as it was before.
        if new.is_empty()
            && let Some(gone) = piece.run.as_ref().filter(|run| !run.body.is_empty())
            && let Some(above) = at.checked_sub(1).and_then(|n| runs.get_mut(n)).filter(|run| !run.body.is_empty())
            && !before.stages.iter().any(|stage| stage.after_prose == at)
        {
            above.gap_after = gone.gap_after;
        }
        runs.splice(at..at + taken, new.iter().cloned());
        for (position, run) in runs.iter_mut().enumerate() {
            run.position = position;
        }
        db.set_hub_prose(project.id, file, &runs, ProseFrom::Record)?;
        if let Some(state) = &state {
            db.set_state_lines(project.id, state)?;
        }
        let by = new.len() as i64 - taken as i64;
        if by != 0 && (file == export::GENERATED[0] || file == export::GENERATED[1]) {
            db.shift_stages(project.id, file == export::GENERATED[1], at + taken, by)?;
        }

        let after = Reading::of(&hubfile::generate(db, project, file)?, file);
        let gap = reads_back(piece, &before, &after, &new)?;
        // A file ends in one newline whatever its last piece asked for, and
        // a reading of it says so: kept as it reads, an import of the file
        // finds nothing to change.
        if let (Some(gap), Some(last)) = (gap, runs.get_mut((at + new.len()).wrapping_sub(1)))
            && last.gap_after != gap
        {
            last.gap_after = gap;
            db.set_hub_prose(project.id, file, &runs, ProseFrom::Record)?;
        }
        Ok(())
    })
}

/// Settles the lists that stand in the prose but are the record's: the
/// questions, which are not edited here, and the state lines, which are.
/// Gives back the state lines when the text brought them.
fn lists_kept(project: &Project, piece: &Piece, runs: &[Prose], new: &mut [Prose]) -> Result<Option<Vec<hub::StateLine>>> {
    type Holds = fn(&Prose) -> bool;
    let (holds, what): (Holds, &str) = match piece.file {
        "План.md" => (export::holds_questions, "the open questions"),
        "README.md" => (export::holds_state, "the state lines"),
        _ => return Ok(None),
    };
    let held = piece.run.as_ref().filter(|run| holds(run));
    let elsewhere = runs.iter().enumerate().any(|(n, run)| n != piece.position && holds(run));
    let brought = new.iter().filter(|run| holds(run)).count();
    if let Some(run) = held
        && brought == 0
    {
        bail!(
            "the record writes {what} under `{}`; without the heading they would leave {}",
            run.heading.as_deref().unwrap_or_default().trim(),
            piece.file
        );
    }
    if brought > 1 || (brought == 1 && elsewhere) {
        bail!("{} already has a section for {what}, and two would say everything twice", piece.file);
    }
    let Some(run) = new.iter_mut().find(|run| holds(run)) else {
        return Ok(None);
    };
    if piece.file == "План.md" {
        run.body = around_questions(project, &run.body, held.map(|run| run.body.as_str()))?;
        return Ok(None);
    }
    let text = format!("{}\n\n{}", run.heading.as_deref().unwrap_or_default(), run.body);
    let lines = hub::parse_state(&text);
    if !lines.is_empty() && !export::lists_state(&run.body) {
        bail!("a line of the state block is one line, `- **2026-12-10** — what happened`, with nothing between two of them");
    }
    Ok(Some(lines))
}

/// The body of the questions' section, with the mark that stood for them
/// turned back into the list the file is written from.
///
/// The questions themselves come from the record at every export. What the
/// body keeps is how the hub writes them - numbers or bullets, packed or
/// spaced, its own words for an empty queue - so the old list goes back
/// where the mark stands.
fn around_questions(project: &Project, body: &str, old: Option<&str>) -> Result<String> {
    let mark = export::QUESTIONS_HERE;
    let lines: Vec<&str> = body.lines().collect();
    let marks: Vec<usize> = (0..lines.len()).filter(|n| lines[*n].trim() == mark).collect();
    let [at] = marks.as_slice() else {
        bail!("the open questions are written into this section: keep one line `{mark}` where they stand");
    };
    let before = lines[..*at].join("\n");
    let after = lines[at + 1..].join("\n");
    if export::has_items(&before) || export::has_items(&after) {
        bail!(
            "a list in this section reads as questions: ask one with `rigger ask {}`, answer one with `rigger resolve`",
            project.name
        );
    }
    let list = match old.map(export::list_of).unwrap_or_default() {
        // Prose above the list is told from prose below it by the list.
        list if list.is_empty() && !before.trim().is_empty() => export::EMPTY_QUEUE.to_string(),
        list => list,
    };
    let parts = [before.trim(), list.trim(), after.trim()];
    Ok(parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n"))
}

/// A generated file as an import reads it.
struct Reading {
    runs: Vec<Prose>,
    stages: Vec<Stage>,
    diary: Vec<DiaryEntry>,
}

impl Reading {
    fn of(text: &str, file: &str) -> Reading {
        Reading {
            runs: hub::parse_prose(text, file),
            stages: match file {
                "План.md" | "Изменения.md" => hub::parse_stages(text),
                _ => Vec::new(),
            },
            diary: match file {
                "Дневник.md" => hub::parse_diary(text),
                _ => Vec::new(),
            },
        }
    }
}

/// Refuses an edit the file would not read back as: nothing but the piece
/// may have changed, and the piece has to be there as it was written. Gives
/// back the blank lines the file leaves after it.
fn reads_back(piece: &Piece, before: &Reading, after: &Reading, new: &[Prose]) -> Result<Option<usize>> {
    let file = piece.file;
    let heading = |run: &Prose| run.heading.clone();
    // Where the piece stood in the file as it reads, which is where the
    // record has it unless the two had already parted.
    let at = match &piece.run {
        None => 0,
        Some(run) => match before.runs.get(piece.position).is_some_and(|r| r.heading == run.heading) {
            true => piece.position,
            false => before.runs.iter().position(|r| r.heading == run.heading).with_context(|| {
                format!(
                    "{} does not read back out of {file} as it stands; `rigger doctor --hubs` says how the two differ",
                    piece.address
                )
            })?,
        },
    };
    let taken = usize::from(piece.is_written());

    // First what stands around the piece: a version or a sitting that reads
    // differently has taken the text for its own. Not the blank lines after
    // it, which end with the file when the last section under it goes.
    let same = |a: &Stage, b: &Stage| {
        *a == Stage {
            after_prose: a.after_prose,
            gap_after: a.gap_after,
            ..b.clone()
        }
    };
    let alike = |a: &DiaryEntry, b: &DiaryEntry| {
        *a == DiaryEntry {
            gap_after: a.gap_after,
            ..b.clone()
        }
    };
    let swallowed = before
        .stages
        .iter()
        .zip(&after.stages)
        .find(|(a, b)| !same(a, b))
        .map(|(a, _)| a.version.clone())
        .or_else(|| before.diary.iter().zip(&after.diary).find(|(a, b)| !alike(a, b)).map(|(a, _)| a.date.clone()));
    if swallowed.is_some() || before.stages.len() != after.stages.len() || before.diary.len() != after.diary.len() {
        bail!(
            "written like this, the text would read as part of {}: below an entry, a heading of no more `#` than the entry's own begins prose",
            swallowed.as_deref().unwrap_or("what stands above it")
        );
    }

    // Then the pieces, in their order. The bodies of the two lists are not
    // compared: the file says what the record holds, not what was sent.
    let mut headings: Vec<Option<String>> = before.runs.iter().map(heading).collect();
    headings.splice(at..at + taken, new.iter().map(heading));
    let live = |run: &Prose| (file == "План.md" && export::holds_questions(run)) || (file == "README.md" && export::holds_state(run));
    let there = after.runs.iter().map(heading).eq(headings)
        && new
            .iter()
            .zip(after.runs.iter().skip(at))
            .all(|(sent, read)| live(sent) || sent.body.trim() == read.body.trim());
    if !there {
        bail!("{file} would not read back as it was written; a code fence left open, or a text with no heading under an entry, does that");
    }

    // And last the versions, each in the block it stood in.
    let by = new.len() as i64 - taken as i64;
    let moved = before.stages.iter().zip(&after.stages).any(|(a, b)| {
        let expected = match a.after_prose >= at + taken {
            true => a.after_prose as i64 + by,
            false => a.after_prose as i64,
        };
        b.after_prose as i64 != expected
    });
    if moved {
        bail!("the versions of {file} would move to another block; `rigger doc edit` can change this piece, but it cannot go");
    }
    Ok(match new.len() {
        0 => None,
        n => after.runs.get(at + n - 1).map(|run| run.gap_after),
    })
}
