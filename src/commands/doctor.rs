//! `rigger doctor`: the database, its counts, and where the record and the hubs disagree.

use anyhow::{Result, bail};
use serde::Serialize;
use std::path::{Path, PathBuf};

use crate::assistant::{Assistant, Standing};
use crate::commands::connect::ourselves;
use crate::commands::profile::backup_state;
use crate::commands::{days_since_utc, plural, print_json};
use crate::context;
use crate::db::{Db, Project};
use crate::hub;
use crate::hubfile;
use crate::mcp;
use crate::paths;
use crate::profile::{self, Misread};
use crate::rescue::{Found, State};

/// One file of a hub that `doctor --hubs` has something to say about.
#[derive(Debug, Serialize)]
pub(crate) struct Drift {
    pub(crate) project: String,
    pub(crate) file: String,
    state: &'static str,
    pub(crate) why: &'static str,
}

impl Drift {
    /// Whether deleting the hub would lose it: everything named, except a hub
    /// that is gone already.
    pub(crate) fn at_stake(&self) -> bool {
        self.state != "hub-missing"
    }
}

/// How the hubs stand against the record.
#[derive(Default)]
pub(crate) struct HubDrift {
    /// The files it cannot vouch for.
    pub(crate) drift: Vec<Drift>,
    /// The files that are only behind it, by project and name.
    behind: Vec<(String, String)>,
    /// The working projects that keep none.
    without: Vec<String>,
    /// The directory the profile keeps its hubs in, when it names one.
    root: Option<PathBuf>,
}

impl HubDrift {
    /// How many files deleting the hubs would lose.
    fn at_stake(&self) -> usize {
        self.drift.iter().filter(|d| d.at_stake()).count()
    }
}

/// How the hubs stand against the record: the files it cannot vouch for,
/// and the files that are only behind it.
///
/// Two lists, because they ask opposite things of the owner. A file that
/// holds an edit is a decision to make - take the edit in, or let the
/// export discard it. A file the record wrote and has since moved past is
/// no decision at all: writing it again loses nothing, and the end of the
/// project's next session does exactly that. Reported in one list, the
/// second kind buried the first: 64 of the 66 files `doctor` once named on
/// the line's hubs were only behind, and the two edits were lost in them.
pub(crate) fn hub_drift(db: &Db) -> Result<HubDrift> {
    let mut found = HubDrift::default();
    // Every project with a hub, the retired among them: a retired project's
    // hub is as much in the vault as a working one's, and it was the one
    // nobody checked.
    for project in db.all_projects()? {
        match &project.hub_path {
            Some(dir) => one_hub_drift(db, &project, Path::new(dir), &mut found)?,
            // Said and not passed over: a check that skips what it cannot find
            // reads like one that looked and found nothing wrong.
            None if project.kind.has_a_place() && project.retired_at.is_none() => found.without.push(project.name),
            None => {}
        }
    }
    let HubDrift { drift, root: kept_in, .. } = &mut found;

    // The directory the hubs lie in holds files of the line's own - its
    // marks, its research, its calendar - and until the line's place is
    // given that directory as its hub, those are in nobody's record.
    let root = profile::Config::load()?
        .current()?
        .1
        .hubs
        .clone()
        .filter(|dir| dir.is_dir())
        .map(|dir| hub::canonical(&dir));
    if let Some(root) = &root {
        let projects = db.all_projects()?;
        let line_has_it = projects
            .iter()
            .any(|p| p.hub_path.as_deref().is_some_and(|h| hub::canonical(Path::new(h)) == *root));
        if !line_has_it {
            let line = profile::Config::load()?.current_name();
            let recorded: Vec<PathBuf> = projects
                .iter()
                .filter_map(|p| p.hub_path.as_deref())
                .map(|h| hub::canonical(Path::new(h)))
                .filter(|h| h != root && h.starts_with(root))
                .collect();
            let strays = hubfile::unrecorded_hubs(root, &recorded);
            let skip: Vec<PathBuf> = recorded.iter().chain(&strays).cloned().collect();
            for rel in hub::files(root, &skip) {
                drift.push(Drift {
                    project: line.clone(),
                    file: rel,
                    state: "not-held",
                    why: "the line's own, in no project's hub; `rigger import <profile>` takes it in",
                });
            }
            for stray in strays {
                drift.push(Drift {
                    project: line.clone(),
                    file: stray.strip_prefix(root).unwrap_or(&stray).to_string_lossy().replace('\\', "/"),
                    state: "unrecorded-hub",
                    why: "a hub no project of the record names; `rigger import <project> --hub <dir>` reads it",
                });
            }
        }
    }
    *kept_in = root;
    Ok(found)
}

/// The same for the hub of one project.
pub(crate) fn one_hub_drift(db: &Db, project: &Project, dir: &Path, found: &mut HubDrift) -> Result<()> {
    let HubDrift { drift, behind, .. } = found;
    let mut say = |file: String, state: &'static str, why: &'static str| {
        drift.push(Drift {
            project: project.name.clone(),
            file,
            state,
            why,
        })
    };
    if !dir.is_dir() {
        say(
            "-".to_string(),
            "hub-missing",
            "the hub is not where the record says; `rigger export` writes it back, with `--forget` the record keeps none",
        );
        return Ok(());
    }
    let mut by_hand = Vec::new();
    for file in hubfile::planned(db, project, true, Some(dir))? {
        let on_disk = std::fs::read_to_string(dir.join(&file.name)).ok();
        match hubfile::state(db, project.id, &file, on_disk.as_deref())? {
            hubfile::State::Missing | hubfile::State::Current => {}
            hubfile::State::Behind => behind.push((project.name.clone(), file.name)),
            hubfile::State::Edited => say(file.name, "edited", "edited since the record wrote it; `rigger import` takes the edit in"),
            hubfile::State::Parted => say(
                file.name,
                "parted",
                "changed here and in the record since the two agreed; `rigger import` leaves both and says how to settle it",
            ),
            hubfile::State::Unaccounted => say(
                file.name,
                "unaccounted",
                "differs, and the record has no note of writing it; `rigger export --check` shows how",
            ),
            hubfile::State::ByHand => by_hand.push(file.name),
        }
    }
    // A hub still kept by hand is one the record cannot vouch for
    // either - and the one thing "every project through rigger" has
    // left to do. Named as such, so the list says how far along the
    // line is rather than staying silent about the files it skipped.
    if !by_hand.is_empty() {
        say(by_hand.join(", "), "by-hand", "kept by hand; `rigger export --adopt` hands it over");
    }
    // A file the record keeps whole that differs from the one there:
    // one of the two is newer, and only a person knows which.
    for attachment in db.attachments(project.id)? {
        if hubfile::attachment_state(&attachment, dir) == hubfile::State::Edited {
            say(
                attachment.path,
                "edited",
                "differs from the file the record keeps; `rigger import` takes it in, `rigger export --docs` puts the record's back",
            );
        }
    }
    // And what the record does not hold at all: deleting the hub would
    // lose exactly these.
    for missing in hubfile::not_held(db, project, dir)? {
        say(missing.file, missing.state, missing.why);
    }
    Ok(())
}

/// Hubs whose wishes file still holds something.
///
/// The file stopped being read at every session in v0.20.0: a wish now
/// arrives through `rigger wish` or the assistant's tool, and lives in the
/// record like everything else. Which means a wish written into the file
/// after that is a wish nobody will ever read - so the one thing the record
/// owes the file is to say when it is not empty.
///
/// Cheap enough to run unasked: one small file per project with a hub.
pub(crate) fn hubs_with_wishes(db: &Db) -> Result<Vec<(String, usize)>> {
    let mut out = Vec::new();
    for project in db.all_projects()? {
        // The line's own place has no wishes file: a file of that name in
        // the directory every hub lies in is a text of its own.
        if !hubfile::has_record_files(&project) {
            continue;
        }
        let Some(hub) = &project.hub_path else { continue };
        let path = Path::new(hub).join(hub::WISHES_FILE);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        // Only what the record does not hold yet: right after an import
        // took them in, the file still has them, and telling the owner to
        // import what was just imported sent them round in a circle.
        let mut left = 0;
        for wish in hub::parse_wishes(&text) {
            if !db.holds_wish(project.id, &wish)? {
                left += 1;
            }
        }
        if left > 0 {
            out.push((project.name, left));
        }
    }
    Ok(out)
}

/// How many faults are shown whole; the rest are counted, and in `--json`.
const SHOWN: usize = 3;

/// What is said of a record that cannot be worked on: what is wrong with it,
/// and which copy to go back to. Everything else `doctor` says is read out of
/// the record, and would be said of what is left of it.
fn unfit(profile_name: &str, path: &Path, record: &Found, settings: &serde_json::Value, json: bool) -> Result<()> {
    // A computer rigger has only come to: nothing is lost there.
    let new_here = record.state == State::Missing && record.copies() == 0;
    if json {
        print_json(&serde_json::json!({
            "profile": profile_name, "database": path, "settings": settings, "initialised": record.state == State::Damaged, "record": record,
        }))?;
    } else if new_here {
        println!("database:  {} (missing - run `rigger init`)", path.display());
    } else {
        println!("database:  {}", path.display());
        match record.state {
            State::Missing => println!("record:    missing"),
            State::Empty => println!("record:    empty"),
            _ => println!("record:    damaged, {}", record.how_many()),
        }
        for fault in record.faults.iter().take(SHOWN) {
            println!("  {fault}");
        }
        if record.faults.len() > SHOWN {
            println!("  ...");
        }
        let whole = match &record.newest_whole_copy {
            Some(copy) => format!("the newest whole one taken {}", crate::copies::when(copy)),
            None => "none of them whole".to_string(),
        };
        match record.copies() {
            0 => println!("backup:    none"),
            n => println!("backup:    {} kept, {whole}", plural(n, "copy", "copies")),
        }
    }
    match new_here {
        true => Ok(()),
        false => bail!(record.trouble()),
    }
}

pub(crate) fn doctor(hubs: bool, json: bool) -> Result<()> {
    // The settings before all else, for they say which record it is.
    let misread = profile::Config::as_far_as_it_reads()?;
    look_over(&misread, hubs, json)?;
    match misread.first() {
        None => Ok(()),
        Some(first) => bail!(
            "{} does not read ({}); until it is put right, every command but this one stops at it",
            profile::Config::path()?.display(),
            first.told()
        ),
    }
}

fn look_over(misread: &[Misread], hubs: bool, json: bool) -> Result<()> {
    let config = profile::Config::load()?;
    let (profile_name, _) = config.current()?;
    let path = paths::db_path()?;
    // The record itself first: everything below is read out of it, and says
    // nothing of the pages it does not come across.
    let record = Found::at(&path)?;
    let settings = profile::Config::path()?;
    if !json {
        match record.state {
            State::Sound => println!("profile:   {profile_name} ({})", settings.display()),
            _ => println!("profile:   {profile_name}"),
        }
        if !misread.is_empty() {
            println!("settings:  {} that cannot be read:", plural(misread.len(), "line", "lines"));
        }
        misread.iter().take(SHOWN).for_each(|one| println!("  {}", one.told()));
        if misread.len() > SHOWN {
            println!("  ...");
        }
    }
    let settings = serde_json::json!({ "path": settings, "misread": misread });
    if record.state != State::Sound {
        return unfit(&profile_name, &path, &record, &settings, json);
    }
    let db = Db::open(&path)?;
    let schema = db.schema_version()?;
    let counts = db.counts()?;
    // When the record is one file, its age is the one number that says how
    // much work a corrupt file would cost. It is read before the hub checks
    // so that it is printed whether or not those are asked for.
    let newest_backup = db.newest_backup_at()?;
    let backup_age = newest_backup.as_deref().and_then(days_since_utc);
    let elsewhere = crate::copies::elsewhere(&db)?;
    let copy_of = db.copied_from()?;
    let missed = crate::copies::missed(&db)?;
    let absent = crate::commands::copies::absent(&db)?;

    // Whether the other door opens. An assistant talks to the record over
    // MCP, and a server that does not answer looks from the outside like a
    // record with nothing in it - the failure reads as "this project has no
    // history", which is the most misleading thing rigger could say.
    let server = mcp::self_check(&db);
    let assistants: Vec<Standing> = Assistant::ALL.into_iter().filter_map(|one| one.standing(&profile_name)).collect();
    let program = ourselves()?;

    // Where the plan and git disagree. Reported, never corrected: the record
    // cannot prove a tag's absence - it may simply not have been fetched -
    // and a silent correction would erase what the owner wrote (ADR 0005).
    let mut mismatches = Vec::new();
    let mut apart = Vec::new();
    let mut unsynced = Vec::new();
    let mut doubled = Vec::new();
    let mut left_open = Vec::new();
    let mut long_rules = Vec::new();
    for project in db.projects()? {
        long_rules.extend(crate::commands::doc::long_rules(&db, &project)?);
        // A plan is a plan whether git answers for it or not.
        for found in db.doubled_tasks(project.id)? {
            doubled.push((project.name.clone(), found));
        }
        let left = db.leftovers(project.id)?;
        if !left.is_empty() {
            left_open.push((project.name.clone(), left.len(), left.iter().map(|one| one.tasks.len()).sum::<usize>()));
        }
        // Never synced is a thing to fix only for a project git can answer
        // for; a service project would sit in that list for ever, being
        // advised a command that cannot help it.
        if !project.kind.reads_git() {
            continue;
        }
        if db.activity(project.id)?.is_none() {
            unsynced.push(project.name.clone());
            continue;
        }
        for version in db.shipped_without_a_tag(project.id)? {
            mismatches.push((project.name.clone(), version));
        }
        for (closed, tagged) in db.one_step_apart(project.id)? {
            apart.push((project.name.clone(), closed, tagged));
        }
    }

    // Versions closed in a row before one tag most likely went out in it: said
    // as the one command that records it, for a person to judge.
    let mut went_out_in: Vec<(String, String, Vec<String>)> = Vec::new();
    for (project, one) in &mismatches {
        let Some(tag) = &one.next_tag else {
            continue;
        };
        match went_out_in.last_mut().filter(|(p, t, _)| p == project && t == tag) {
            Some((.., versions)) => versions.insert(0, one.version.clone()),
            None => went_out_in.push((project.clone(), tag.clone(), vec![one.version.clone()])),
        }
    }

    // Read once, for whichever of the two shapes is printed. Off by
    // default because it reads every hub from disk.
    let drift = match hubs {
        true => Some(hub_drift(&db)?),
        false => None,
    };
    let waiting = hubs_with_wishes(&db)?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "profile": profile_name,
                "database": path,
                "copy_of": copy_of,
                "initialised": true,
                "record": record,
                "settings": settings,
                "schema_version": schema,
                "counts": counts,
                "mcp": match &server {
                    Ok(check) => serde_json::to_value(check)?,
                    Err(e) => serde_json::json!({ "error": format!("{e:#}") }),
                },
                "assistants": assistants,
                "backup": {
                    "newest_at": newest_backup,
                    "age_days": backup_age,
                    "copies": db.backups()?.len(),
                    "state": backup_state(backup_age),
                    "elsewhere": elsewhere,
                    "missed": missed,
                },
                "hubs": match &drift {
                    Some(HubDrift { drift, .. }) => serde_json::to_value(drift)?,
                    None => serde_json::Value::Null,
                },
                "without_a_hub": drift.as_ref().map(|found| &found.without),
                "hubs_behind": match &drift {
                    Some(HubDrift { behind, .. }) => serde_json::to_value(
                        behind
                            .iter()
                            .map(|(project, file)| serde_json::json!({ "project": project, "file": file }))
                            .collect::<Vec<_>>(),
                    )?,
                    None => serde_json::Value::Null,
                },
                "hubs_verdict": match &drift {
                    Some(d) => serde_json::json!({
                        "root": d.root,
                        "loses_nothing": d.at_stake() == 0 && waiting.is_empty(),
                    }),
                    None => serde_json::Value::Null,
                },
                "closed_without_a_tag": mismatches
                    .iter()
                    .map(|(project, one)| serde_json::json!({ "project": project, "version": one.version, "next_tag": one.next_tag }))
                    .collect::<Vec<_>>(),
                "left_open": left_open
                    .iter()
                    .map(|(project, versions, tasks)| serde_json::json!({ "project": project, "versions": versions, "tasks": tasks }))
                    .collect::<Vec<_>>(),
                "one_step_apart": apart
                    .iter()
                    .map(|(project, closed, tagged)| serde_json::json!({ "project": project, "closed": closed, "tagged": tagged }))
                    .collect::<Vec<_>>(),
                "never_synced": unsynced,
                "absent": absent,
                "long_rules": long_rules,
                "doubled_tasks": doubled
                    .iter()
                    .map(|(project, found)| serde_json::json!({ "project": project, "title": found.title, "tasks": found.tasks }))
                    .collect::<Vec<_>>(),
                "wishes_left_in_the_hub": waiting
                    .iter()
                    .map(|(project, count)| serde_json::json!({ "project": project, "wishes": count }))
                    .collect::<Vec<_>>(),
            }))?
        );
        return Ok(());
    }
    println!("database:  {}", path.display());
    if let Some(original) = &copy_of {
        println!(
            "copy of:   {} - its hubs, its second place and the commands that end a sitting are left alone",
            original.display()
        );
    }
    match record.read_only {
        true => println!("record:    sound, and nothing can be written into it: the file, its folder or its disk does not take it"),
        false => println!("record:    sound"),
    }
    println!("schema:    version {schema}");
    match counts.retired {
        0 => println!("projects:  {}", counts.projects),
        retired => println!("projects:  {} ({retired} retired)", counts.projects),
    }
    println!("versions:  {}", counts.versions);
    println!("tasks:     {}", counts.tasks);
    println!("sessions:  {}", counts.sessions);
    println!("events:    {}", counts.events);
    match &server {
        Ok(check) => println!(
            "mcp:       answers - protocol {}, {}, {}",
            check.protocol,
            plural(check.tools, "tool", "tools"),
            plural(check.prompts, "prompt", "prompts")
        ),
        Err(e) => println!("mcp:       does not answer: {e:#}"),
    }
    for one in &assistants {
        println!("{:<10} {}", format!("{}:", one.assistant.command()), one.line(&program));
    }
    match backup_age {
        None => println!("backup:    none - one file, no copy of it; run `rigger backup`"),
        Some(days) => println!(
            "backup:    {}, {} kept{}",
            days_ago(days),
            plural(db.backups()?.len(), "copy", "copies"),
            too_old(days)
        ),
    }
    match &elsewhere {
        None if copy_of.is_some() => {}
        None => println!("elsewhere: nowhere - every copy is on the disk the record is on; `rigger profile set --copies <DIR>` names a second place"),
        Some(place) => match place.age_days {
            Some(days) => println!(
                "elsewhere: {}, {} kept in {}{}",
                days_ago(days),
                plural(place.copies, "copy", "copies"),
                place.folder.display(),
                too_old(days)
            ),
            None if place.reachable => println!("elsewhere: no copy yet in {}; run `rigger backup`", place.folder.display()),
            None => println!("elsewhere: out of reach - {}; run `rigger backup` when it is there", place.folder.display()),
        },
    }
    // How old the last one is has been said; why there is no other has not.
    for one in missed.iter().filter(|one| one.why.is_some()) {
        println!("no copy    {}", one.line());
    }
    if !absent.is_empty() {
        println!("not on this computer ({}):", plural(absent.len(), "project", "projects"));
        let width = absent.iter().map(|one| one.project.len()).max().unwrap_or(0);
        for one in &absent {
            match &one.remote {
                Some(remote) => println!("  {:width$}  git clone {remote} \"{}\"", one.project, one.path),
                None => println!("  {:width$}  {}", one.project, one.path),
            }
        }
        println!("  lying elsewhere, they are named with `rigger project moved <FROM> <TO>`; one no longer worked on, with `rigger project retire`");
    }

    if !long_rules.is_empty() {
        println!("\nrules longer than one answer ({}):", long_rules.len());
        for one in &long_rules {
            println!("  {:<16} {:>3} KB, {} answers", one.project, one.bytes / 1000, one.answers);
        }
        println!(
            "  an assistant is shown {} KB at a time, and reads them at the start of every sitting",
            crate::fit::SHOWN / 1000
        );
    }
    if !unsynced.is_empty() {
        println!(
            "
never synced ({}): {}",
            unsynced.len(),
            unsynced.join(", ")
        );
        println!("  run `rigger sync` to read what git says about them");
    }
    if !mismatches.is_empty() {
        println!(
            "
closed in the plan, no tag in git ({}):",
            mismatches.len()
        );
        for (project, one) in &mismatches {
            println!("  {project:<12} {}", one.version);
        }
        println!("  a tag would settle it; rigger does not change what you wrote");
        for (project, tag, versions) in &went_out_in {
            println!(
                "  if they went out in {tag}: `rigger version fold {project} {} --into {tag}`",
                versions.join(" ")
            );
        }
    }
    if !apart.is_empty() {
        println!(
            "
the plan and the tags look one step apart ({}):",
            apart.len()
        );
        for (project, closed, tagged) in &apart {
            println!("  {project:<12} {closed} closed without a tag, beside {tagged} tagged without a stage");
        }
        println!("  the tags may name the stage before the one the plan gave them; renumber the plan, or tag the stage");
    }
    if !left_open.is_empty() {
        println!();
        println!("open in versions that shipped ({}):", left_open.iter().map(|(.., tasks)| tasks).sum::<usize>());
        for (project, versions, tasks) in &left_open {
            println!(
                "  {project:<12} {} in {}",
                plural(*tasks, "task", "tasks"),
                plural(*versions, "version", "versions")
            );
        }
        println!("  in no plan and in no queue; `rigger version leftovers <project>` lists them, and settles them in one go");
    }
    if !doubled.is_empty() {
        println!(
            "
one task in two open stages ({}):",
            doubled.len()
        );
        for (project, found) in &doubled {
            let stands: Vec<String> = found.tasks.iter().map(|t| format!("{} [{}]", t.version, t.id)).collect();
            println!("  {project:<12} {} - {}", context::headline(&found.title), stands.join(", "));
        }
        println!("  a copy a renumbered plan left behind; `rigger task status <id> dropped` strikes the one not meant");
    }

    if !waiting.is_empty() {
        println!();
        println!("wishes left in {} ({}):", hub::WISHES_FILE, waiting.len());
        for (project, count) in &waiting {
            println!("  {project:<12} {}", plural(*count, "wish", "wishes"));
        }
        println!("  the file is no longer read at every session: `rigger import <project> --hub <dir>` takes them in");
    }

    // A file somebody wrote in has stopped being a view of the record, and
    // the next export would overwrite the edit without saying so.
    if let Some(found) = &drift {
        let HubDrift { drift, behind, without, root } = found;
        let kept = db.all_projects()?.iter().filter(|project| project.hub_path.is_some()).count();
        // What lives only in a hub is named by project, a line each: before
        // the line's own place was read, its research alone was 191 files,
        // and a line per file buried every edit beside them.
        let (only_here, vouch): (Vec<&Drift>, Vec<&Drift>) = drift.iter().partition(|d| d.state == "not-held");
        println!();
        // "Every file says what the record says" only when nothing at all is
        // named below it: a file only the hub has does not say it.
        match (vouch.is_empty(), behind.is_empty() && only_here.is_empty()) {
            _ if kept == 0 && drift.is_empty() => println!("hubs: the record keeps none, and nothing is written anywhere but into it"),
            (true, true) => println!("hubs: every file says what the record says"),
            (true, false) => println!("hubs: nothing written in by hand"),
            _ => {
                println!("hubs the record cannot vouch for ({}):", vouch.len());
                for d in &vouch {
                    println!("  {:<12} {:<14} {}", d.project, d.file, d.why);
                }
                // The advice only fits an edit; a hub the record has never
                // seen needs the other sentence.
                if vouch.iter().any(|d| d.state == "edited") {
                    println!("  edited: `rigger import` takes the edit into the record; `rigger export` discards it");
                }
            }
        }
        if !only_here.is_empty() {
            let mut projects: Vec<&str> = only_here.iter().map(|d| d.project.as_str()).collect();
            projects.dedup();
            println!(
                "only in the hubs, not in the record ({} in {}):",
                plural(only_here.len(), "file", "files"),
                plural(projects.len(), "hub", "hubs")
            );
            for project in &projects {
                let files: Vec<&str> = only_here.iter().filter(|d| d.project == *project).map(|d| d.file.as_str()).collect();
                let shown: Vec<&str> = files.iter().take(3).copied().collect();
                let more = match files.len().saturating_sub(shown.len()) {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                println!("  {project:<12} {}{more}", shown.join(", "));
            }
            println!("  `rigger import <project>` takes them in; `rigger doctor --hubs --json` names every one");
        }
        // Behind is not a fault: the record wrote these and has moved on.
        // Named by project, in one line each, because the list is long on
        // a busy day and says the same thing about every file in it.
        if !behind.is_empty() {
            let mut projects: Vec<&str> = behind.iter().map(|(project, _)| project.as_str()).collect();
            projects.dedup();
            println!(
                "behind the record ({} in {}): {}",
                plural(behind.len(), "file", "files"),
                plural(projects.len(), "hub", "hubs"),
                projects.join(", ")
            );
            println!("  nothing in them is lost: the next session end, or `rigger export`, writes them again");
        }
        if !without.is_empty() && kept > 0 {
            println!("in the record alone, with no hub: {}", without.join(", "));
        }
        if kept == 0 && drift.is_empty() && waiting.is_empty() {
            return Ok(());
        }
        // The question the whole check exists to answer, in one line: can
        // the hubs go. Behind loses nothing; what is named above would.
        let place = match root {
            Some(root) => root.display().to_string(),
            None => "the hubs".to_string(),
        };
        match found.at_stake() + waiting.len() {
            0 => println!("{place}: the record holds every file - deleting it loses nothing; `rigger export --all --docs` writes it back"),
            _ => println!("{place}: deleting it would lose what is named above"),
        }
    }
    Ok(())
}

fn days_ago(days: i64) -> String {
    match days {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        days => format!("{days} days ago"),
    }
}

/// What the age of the newest copy asks for, if anything.
fn too_old(days: i64) -> &'static str {
    match backup_state(Some(days)) {
        "old" => " - older than a week; run `rigger backup`",
        "stale" => " - older than a day; run `rigger backup`",
        _ => "",
    }
}
