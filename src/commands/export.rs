//! `rigger export`: hubs and the line's registry written back out of the record.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::commands::doctor::{Drift, HubDrift, hub_drift, hubs_with_wishes, one_hub_drift};
use crate::commands::import::recorded_hub;
use crate::commands::{open_project, plural, print_json};
use crate::db;
use crate::db::Db;
use crate::export;
use crate::hub;
use crate::hubfile;
use crate::line;
use crate::profile;
use crate::repo;

/// How many files that stand in the way of forgetting are named one by one.
const LEFT_SHOWN: usize = 12;

/// Writes the line's public registry.
pub(crate) fn export_line(to: Option<&Path>, check: bool, json_out: bool) -> Result<()> {
    let db = Db::current()?;
    let (registry, left_out) = line::build(&db, repo::about)?;
    // Before the file is written, every time. The one mistake this command
    // can make is publishing something private, and that one cannot be
    // taken back.
    line::check_public(&registry)?;
    let json = format!(
        "{}
",
        serde_json::to_string_pretty(&registry)?
    );

    // Beside the registry and not in it: the names are nobody's but the owner's.
    if !json_out || to.is_none() {
        for left in &left_out {
            eprintln!("{} is left out: {}", left.project, left.why.describe());
        }
    }
    let Some(path) = to else {
        print!("{json}");
        return Ok(());
    };
    let before = std::fs::read_to_string(path).unwrap_or_default();
    let answer = |changed: bool, written: bool| {
        print_json(&serde_json::json!({
            "path": path,
            "product_count": registry.products.len(),
            "left_out": left_out,
            "changed": changed,
            "written": written,
        }))
    };
    if before == json {
        if json_out {
            return answer(false, false);
        }
        println!("{} is already what the record says.", path.display());
        return Ok(());
    }
    if check {
        if json_out {
            return answer(true, false);
        }
        println!("{} would change: {} products", path.display(), registry.products.len());
        return Ok(());
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    std::fs::write(path, &json).with_context(|| format!("cannot write {}", path.display()))?;
    if json_out {
        return answer(true, true);
    }
    let what = if before.is_empty() { "Wrote" } else { "Rewrote" };
    println!("{what} {} - {} products", path.display(), registry.products.len());
    Ok(())
}

/// Writes a hub back out of the record.
///
/// The point at which the hub stops being where work is written down and
/// becomes a view of what was written down somewhere else. The generated
/// files are always written; the handwritten texts only with `--docs`.
pub(crate) fn export_hub(project: &str, hub_dir: Option<&Path>, moved: bool, check: bool, adopt: bool, docs: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = open_project(&db, project)?;
    // A directory named on the command line has to be there: a mistyped one
    // would become the project's hub. The one the record knows is made when
    // it is gone - that is the hub being written back, which is the point.
    let hub_dir = match hub_dir {
        Some(dir) if !dir.is_dir() => bail!("{} is not a directory", dir.display()),
        Some(dir) => dir.to_path_buf(),
        None => recorded_hub(&project)?,
    };
    if !check {
        ensure_not_the_originals(&db, &hub_dir)?;
    }
    if !moved && !check {
        ensure_its_hub(&project, &hub_dir)?;
    }
    if !adopt && !check {
        let by_hand = hubfile::by_hand(&db, &project, &hub_dir)?;
        if let Some(first) = by_hand.first() {
            bail!(
                "{} was written by hand and the record does not own it yet.
Check what would change with `--check`, then hand it over with `--adopt`.",
                hub_dir.join(first).display()
            );
        }
    }
    let wrote = write_hub(&db, &project, &hub_dir, Keeps::Hub, check, docs)?;
    say_written(&project, &wrote, check, json)
}

/// Writes a project's files into a directory of their own, the hub and what
/// the record knows of it left as they are: something to read, hand over or
/// try on, never written over what is already there.
pub(crate) fn export_copy(project: &str, to: &Path, check: bool, docs: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let project = open_project(&db, project)?;
    if to.exists() && !to.read_dir().is_ok_and(|mut inside| inside.next().is_none()) {
        bail!("{} is not an empty directory; a copy goes into a new one", to.display());
    }
    let wrote = write_hub(&db, &project, to, Keeps::Copy, check, docs)?;
    say_written(&project, &wrote, check, json)
}

fn say_written(project: &db::Project, wrote: &HubWritten, check: bool, json: bool) -> Result<()> {
    let HubWritten { dir: hub_dir, written, diffs } = wrote;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "project": project.name, "files": written }))?
        );
        return Ok(());
    }

    let changed = written.iter().filter(|w| !w.unchanged).count();
    for file in written {
        let state = match (file.unchanged, check) {
            (true, _) => "unchanged",
            (false, true) => "would change",
            (false, false) => "written",
        };
        println!("  {:<14} {state:<12} {} bytes", file.file, file.bytes);
    }
    for (file, lines) in diffs {
        if lines.is_empty() {
            continue;
        }
        println!("\n{file}:");
        for line in lines {
            println!("  {line}");
        }
    }
    match (changed, check) {
        (0, _) => println!("\n{} is already what the record says.", hub_dir.display()),
        (n, true) => println!("\n{} of {} files differ from the record.", n, written.len()),
        (n, false) => println!("\n{} wrote {} of {} files.", project.name, n, written.len()),
    }
    Ok(())
}

/// Refuses to write a project's hub into another directory than its own.
///
/// What is written is the project's hub from then on, and the one before goes
/// stale without a word: an export into a folder made to look at the files left
/// the notes vault behind by a week. Where its own is gone, moved by hand, the
/// directory named is the answer and not a question.
fn ensure_its_hub(project: &db::Project, named: &Path) -> Result<()> {
    let Some(own) = project.hub_path.as_deref().map(Path::new).filter(|own| own.is_dir()) else {
        return Ok(());
    };
    let spelt = |dir: &Path| dunce::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if spelt(own) == spelt(named) {
        return Ok(());
    }
    bail!(
        "the hub of {} is {}.
`--move` makes {} its hub from now on; `--to` in place of `--hub` writes a copy and leaves the hub where it is.",
        project.name,
        own.display(),
        named.display()
    )
}

/// Refuses a copy of a record the hubs of the one it was copied from.
fn ensure_not_the_originals(db: &Db, hub_dir: &Path) -> Result<()> {
    let Some(original) = db.whose_hub(hub_dir)? else { return Ok(()) };
    bail!(
        "this record is a copy of {}, and {} is that one's hub.
`--to <DIR>` writes the files apart; `--hub <DIR> --move` gives the copy a hub of its own.",
        original.display(),
        hub_dir.display()
    )
}

/// What the files written are to the record.
#[derive(Clone, Copy, PartialEq)]
enum Keeps {
    /// The project's hub, noted as such and each file by what it says.
    Hub,
    /// A copy, of which nothing is noted.
    Copy,
}

/// What writing one hub did.
struct HubWritten {
    /// Where it was written, spelt the way the platform spells it.
    dir: PathBuf,
    written: Vec<export::Written>,
    /// For `--check`, the lines each text would change.
    diffs: Vec<(String, Vec<String>)>,
}

/// Writes one hub out of the record: the generated files always, the
/// handwritten texts and the kept files with `docs`. Makes the directory
/// when it is gone - unless only asked what would change.
///
/// A file kept by hand is the caller's to refuse before this runs: `--all`
/// refuses for every hub before it writes into any.
fn write_hub(db: &Db, project: &db::Project, hub_dir: &Path, keeps: Keeps, check: bool, docs: bool) -> Result<HubWritten> {
    if !check && !hub_dir.is_dir() {
        std::fs::create_dir_all(hub_dir).with_context(|| format!("cannot make {}", hub_dir.display()))?;
    }
    // Spelt the way the platform spells it, the way import records it.
    let hub_dir = dunce::canonicalize(hub_dir).unwrap_or_else(|_| hub_dir.to_path_buf());
    let noted = keeps == Keeps::Hub && !check;
    // A text without a file of its own is named after the one in the hub that
    // says the same, and a copy names it alike.
    let beside = match keeps {
        Keeps::Hub => hub_dir.is_dir().then(|| hub_dir.clone()),
        Keeps::Copy => hubfile::dir_of(project),
    };

    // The handwritten texts are planned always and written only when asked
    // for. Off by default because they are a cache and nothing reads them
    // back: the record is where they live now, and writing them every time
    // would put more files in every diff of every hub for no one's benefit.
    // Planned all the same, so that one already saying what the record says
    // is noted as such - an edit to it later is then told apart from a file
    // of unknown history.
    let planned = hubfile::planned(db, project, true, beside.as_deref())?;
    if noted {
        db.set_hub_path(project.id, &hub_dir)?;
    }

    let mut written = Vec::new();
    let mut diffs: Vec<(String, Vec<String>)> = Vec::new();
    for file in &planned {
        let path = hub_dir.join(&file.name);
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        if !file.generated && !docs {
            if noted && !before.is_empty() && db::lf(&before) == file.text.as_str() {
                hubfile::account(db, project.id, file, &before)?;
            }
            continue;
        }
        // Written in the ending the file already used. Every hub of this
        // line is CRLF, and a generated file in LF would differ from its
        // source on every line - which is not a diff anybody reads.
        let text = export::with_line_ending(&file.text, export::line_ending(&before));
        let unchanged = before == text;
        match keeps {
            _ if check => {}
            Keeps::Hub => {
                hubfile::write(db, project.id, &hub_dir, file)?;
            }
            Keeps::Copy => {
                hubfile::put(&hub_dir, file)?;
            }
        }
        // What would change, not just which file: the question `--check`
        // answers is whether a hand-written line is about to be lost.
        if check && !unchanged {
            diffs.push((file.name.clone(), export::diff(&before, &text, 2)));
        }
        written.push(export::Written {
            file: file.name.clone(),
            bytes: text.len(),
            unchanged,
        });
    }
    // The files the record keeps whole, byte for byte, with the texts: a
    // cache like them, and asked for the same way.
    if docs {
        for attachment in db.attachments(project.id)? {
            let unchanged = hubfile::attachment_state(&attachment, &hub_dir) == hubfile::State::Current;
            if !check && !unchanged {
                hubfile::write_attachment(db, project.id, &hub_dir, &attachment)?;
            }
            written.push(export::Written {
                file: attachment.path,
                bytes: usize::try_from(attachment.bytes).unwrap_or(usize::MAX),
                unchanged,
            });
        }
    }
    Ok(HubWritten { dir: hub_dir, written, diffs })
}

/// Writes every hub the record knows, each where the record says it lies.
///
/// What makes the hubs a cache rather than a second copy: deleted, every
/// one comes back from the record - the retired projects' and the line's
/// own place among them - and the directory of one that is gone is made.
pub(crate) fn export_all(check: bool, adopt: bool, docs: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let projects: Vec<db::Project> = db.all_projects()?.into_iter().filter(|p| p.hub_path.is_some()).collect();
    // Refused for every hub before any is written: half a line written and
    // half refused is a state nobody asked for.
    if !adopt && !check {
        let mut by_hand = Vec::new();
        for project in &projects {
            let dir = recorded_hub(project)?;
            for file in hubfile::by_hand(&db, project, &dir)? {
                by_hand.push(format!("{}: {file}", project.name));
            }
        }
        if !by_hand.is_empty() {
            bail!(
                "these files were written by hand and the record does not own them yet: {}.
Check what would change with `--check`, then hand them over with `--adopt`.",
                by_hand.join("; ")
            );
        }
    }
    // Which were gone, asked before any is written: one hub lies inside
    // another - every project's inside the line's own place - and making
    // the first would make the second look as if it had been there.
    let mut planned = Vec::new();
    for project in &projects {
        let dir = recorded_hub(project)?;
        if !check {
            ensure_not_the_originals(&db, &dir)?;
        }
        let gone = !dir.is_dir();
        planned.push((project, dir, gone));
    }
    let mut hubs = Vec::new();
    for (project, dir, gone) in planned {
        let out = write_hub(&db, project, &dir, Keeps::Hub, check, docs)?;
        hubs.push((project.name.clone(), out, gone));
    }

    if json {
        let hubs: Vec<serde_json::Value> = hubs
            .iter()
            .map(|(name, out, gone)| {
                serde_json::json!({
                    "project": name,
                    "hub": out.dir,
                    "made": *gone && !check,
                    "files": out.written,
                })
            })
            .collect();
        return print_json(&serde_json::json!({ "hubs": hubs }));
    }
    let width = hubs.iter().map(|(name, _, _)| name.len()).max().unwrap_or(0).max(8);
    let mut changed_total = 0;
    for (name, out, gone) in &hubs {
        let changed = out.written.iter().filter(|w| !w.unchanged).count();
        changed_total += changed;
        let what = match (changed, check) {
            (0, _) => "already what the record says".to_string(),
            (n, true) => format!("{} of {} would change", n, plural(out.written.len(), "file", "files")),
            (n, false) => format!("wrote {} of {}", n, plural(out.written.len(), "file", "files")),
        };
        let made = match (gone, check) {
            (true, true) => " - the directory is gone and would be made",
            (true, false) => " - the directory was gone and is made again",
            _ => "",
        };
        println!("  {name:<width$} {what}{made}");
    }
    match (changed_total, check) {
        (0, _) => println!("\nEvery hub is already what the record says."),
        (n, true) => println!("\n{} would change across {}.", plural(n, "file", "files"), plural(hubs.len(), "hub", "hubs")),
        (n, false) => println!("\nWrote {} across {}.", plural(n, "file", "files"), plural(hubs.len(), "hub", "hubs")),
    }
    Ok(())
}

/// Stops writing the hub of a project, or of every one: the record keeps
/// everything itself, and a view of it that nobody reads is work at the end
/// of every session.
///
/// Refused while a hub holds anything the record does not. A hub that is
/// forgotten is not looked at again, so an edit left in it would be lost
/// without a word - and with every hub asked for, one that is refused stops
/// them all: half a line in the vault is a state nobody asked for.
///
/// The files stay where they are. They are the person's to delete, and with
/// them goes nothing.
pub(crate) fn forget_hubs(project: Option<&str>, check: bool, json: bool) -> Result<()> {
    let db = Db::current()?;
    let projects = match project {
        Some(name) => vec![open_project(&db, name)?],
        None => db.all_projects()?,
    };
    let hubs: Vec<(&db::Project, &Path)> = projects
        .iter()
        .filter_map(|project| Some((project, Path::new(project.hub_path.as_deref()?))))
        .collect();
    let found = match project {
        Some(_) => {
            let mut found = HubDrift::default();
            for (project, dir) in &hubs {
                one_hub_drift(&db, project, dir, &mut found)?;
            }
            found
        }
        // With the files in the directory the hubs lie in, which are nobody's.
        None => hub_drift(&db)?,
    };
    let mut left: Vec<(String, String, String)> = found
        .drift
        .into_iter()
        .filter(Drift::at_stake)
        .map(|drift| (drift.project, drift.file, drift.why.to_string()))
        .collect();
    for (name, wishes) in hubs_with_wishes(&db)? {
        if hubs.iter().any(|(project, _)| project.name == name) {
            let why = format!("{} the record does not hold; `rigger import` takes them in", plural(wishes, "wish", "wishes"));
            left.push((name, hub::WISHES_FILE.to_string(), why));
        }
    }
    if !left.is_empty() && !check {
        let mut said: Vec<String> = left
            .iter()
            .take(LEFT_SHOWN)
            .map(|(project, file, why)| format!("  {project}: {file} - {why}"))
            .collect();
        if left.len() > LEFT_SHOWN {
            said.push(format!("  and {} more; `rigger doctor --hubs` names them", left.len() - LEFT_SHOWN));
        }
        bail!("the record does not hold all of it yet, so nothing was forgotten:\n{}", said.join("\n"));
    }
    if !check {
        for (project, _) in &hubs {
            db.forget_hub(project.id)?;
        }
        // Else the directory is taken for the line's own files that nobody
        // holds, for as long as it is there.
        if project.is_none() {
            let mut config = profile::Config::load()?;
            let name = config.current_name();
            if let Some(profile) = config.profiles.get_mut(&name)
                && profile.hubs.take().is_some()
            {
                config.save()?;
            }
        }
    }
    if json {
        let hubs: Vec<_> = hubs
            .iter()
            .map(|(project, dir)| serde_json::json!({ "project": project.name, "hub": dir, "forgotten": !check }))
            .collect();
        let left: Vec<_> = left
            .iter()
            .map(|(project, file, why)| serde_json::json!({ "project": project, "file": file, "why": why }))
            .collect();
        return print_json(&serde_json::json!({ "hubs": hubs, "left": left }));
    }
    if hubs.is_empty() {
        match project {
            Some(name) => println!("{name} keeps no hub: nothing is written anywhere but into the record."),
            None => println!("No project keeps a hub: nothing is written anywhere but into the record."),
        }
        return Ok(());
    }
    for (project, dir) in &hubs {
        println!("  {:<14} {}", project.name, dir.display());
    }
    if !left.is_empty() {
        println!("\nThe record does not hold all of it yet:");
        for (project, file, why) in &left {
            println!("  {project}: {file} - {why}");
        }
    } else if check {
        println!(
            "\nThe record holds every file there: forgetting {} loses nothing.",
            plural(hubs.len(), "hub", "hubs")
        );
    } else {
        println!("\nForgot {}: nothing is written there any more.", plural(hubs.len(), "hub", "hubs"));
        println!("The record holds every file, so the directories are yours to delete; `rigger export <project> --hub <dir>` begins one again.");
    }
    Ok(())
}
