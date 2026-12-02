//! `rigger project` and `rigger gate`: adding, setting and retiring projects, and running a project's gate.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

use crate::commands::skill::refresh_line_skill;
use crate::commands::{as_it_stands, open_project, plural, print_json, print_project_json, project_here};
use crate::db;
use crate::db::Db;
use crate::line;
use crate::paths;
use crate::releasefile;
use crate::repo;
use crate::skill;

pub(crate) fn project_add(path: PathBuf, name: Option<String>, json: bool) -> Result<()> {
    let root = dunce::canonicalize(&path).with_context(|| format!("{} is not a directory rigger can read", path.display()))?;
    if !root.is_dir() {
        bail!("{} is not a directory", root.display());
    }
    let db = Db::open(&paths::db_path()?)?;
    let kind = db::Kind::of_directory(&root);
    let remote = repo::detect_remote(&root);
    // A folder recorded before git arrived in it. The path is the project,
    // so adding it again is how the record learns what the disk now says -
    // rather than a flag that could set a kind the directory does not have.
    if let Some(existing) = db.project_by_path(&root.to_string_lossy())?
        && existing.kind == db::Kind::Folder
        && kind == db::Kind::Repo
        && name.as_deref().is_none_or(|n| n == existing.name)
    {
        existing.ensure_working()?;
        db.set_kind(existing.id, kind, remote.as_deref())?;
        if json {
            refresh_line_skill(&db, false)?;
            return print_project_json(&db, &existing.name);
        }
        println!("'{}' has a repository now: recorded as one, and sync reads it from here on", existing.name);
        if let Some(url) = &remote {
            println!("  remote: {url}");
        }
        refresh_line_skill(&db, true)?;
        return Ok(());
    }
    let name = name.unwrap_or_else(|| repo::detect_name(&root));
    let project = db.add_project(&name, &root.to_string_lossy(), remote.as_deref(), kind)?;
    if json {
        refresh_line_skill(&db, false)?;
        return print_project_json(&db, &project.name);
    }
    println!("Recorded '{}' at {}", project.name, project.path);
    match (project.kind, &project.remote) {
        (db::Kind::Folder, _) => {
            println!("  no repository: a folder of work, and sync will not ask git about it");
            if repo::about(&project).is_none() {
                println!(
                    "  nothing says what it is; give it a line with `rigger project set {} --about \"<text>\"`",
                    project.name
                );
            }
        }
        (_, Some(url)) => println!("  remote: {url}"),
        (_, None) => println!("  remote: none (no origin in .git/config)"),
    }
    refresh_line_skill(&db, true)?;
    Ok(())
}

/// Records a place the record keeps for itself.
///
/// A retro looks across every project and has to leave its summary
/// somewhere that is not one of them. That place has no repository and
/// never will, so it is recorded as what it is: `sync` does not ask git
/// about it and `doctor` does not list it as waiting to be synced.
pub(crate) fn project_service(name: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    // The path is a name, not a location: the column is unique and every
    // other project fills it with a directory, so a marker keeps the two
    // apart without pretending there is a directory to look in.
    let path = format!("service:{name}");
    let project = db.add_project(name, &path, None, db::Kind::Service)?;
    if json {
        return print_project_json(&db, &project.name);
    }
    println!("Recorded '{}' as a place the record keeps for itself", project.name);
    println!("  no repository: sync will not ask git about it");
    Ok(())
}

/// Every project recorded, the retired among them: this is the index of
/// the record, and a project taken out of the work is still in it.
pub(crate) fn project_list(json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let projects = db.all_projects()?;
    if json {
        let projects: Vec<db::Project> = projects.into_iter().map(as_it_stands).collect();
        println!("{}", serde_json::to_string_pretty(&projects)?);
        return Ok(());
    }
    if projects.is_empty() {
        println!("No projects yet. Add one with: rigger project add <path>");
        return Ok(());
    }
    let width = projects.iter().map(|p| p.name.len()).max().unwrap_or(0);
    for p in &projects {
        match p.retired_at.as_deref().and_then(|at| at.split('T').next()) {
            Some(day) => println!("{:width$}  {}  (retired {day})", p.name, where_it_lives(p)),
            None => println!("{:width$}  {}", p.name, where_it_lives(p)),
        }
    }
    Ok(())
}

/// What to show where a project's location goes.
///
/// A place the record keeps for itself has no location, and the marker its
/// path column holds is bookkeeping - showing it reads as a broken path.
fn where_it_lives(project: &db::Project) -> String {
    match project.kind {
        db::Kind::Repo => project.path.clone(),
        db::Kind::Folder => format!("{} (a folder, no repository)", project.path),
        db::Kind::Service => "(no repository - a place the record keeps for itself)".to_string(),
    }
}

pub(crate) fn project_show(name: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let Some(project) = db.project_by_name(name)? else {
        bail!("no project named '{name}'; see `rigger project list`");
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&as_it_stands(project))?);
        return Ok(());
    }
    println!("{}", project.name);
    match project.kind {
        db::Kind::Repo => {
            println!("  path:    {}", project.path);
            println!("  remote:  {}", project.remote.as_deref().unwrap_or("none"));
        }
        db::Kind::Folder => {
            println!("  path:    {}", project.path);
            println!("  kind:    a folder with no repository; git is never asked about it");
        }
        db::Kind::Service => println!("  kind:    a place the record keeps for itself; no repository"),
    }
    if let Some(about) = &project.about {
        println!("  about:   {about}");
    }
    println!("  since:   {}", project.created_at);
    if let Some(at) = &project.retired_at {
        match project.retired_by {
            Some(id) => println!("  retired: {at} - why in [{id}], `rigger event {} {id}`", project.name),
            None => println!("  retired: {at}"),
        }
    }
    if let Some(gate) = crate::gate::stated(&project) {
        println!("  gate:    {}", gate.described());
    }
    Ok(())
}

/// Sets what the record keeps about a project, beyond what git can tell it.
///
/// The gate is the first of these: the command CI runs, so that "green
/// before a commit" has one spelling per project instead of a copy in the
/// skill file, the README and whatever an assistant remembers.
pub(crate) fn project_set(name: &str, set: &Settings, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, name)?;
    if json {
        // Checked and written exactly as below, then answered as the project
        // now stands rather than line by line.
        project_set_quietly(&db, &project, set)?;
        return print_project_json(&db, &project.name);
    }
    let Settings {
        gate,
        no_gate,
        on_session_end,
        no_on_session_end,
        about,
        no_about,
    } = *set;

    if !no_gate && gate.is_none() && !no_on_session_end && on_session_end.is_none() && !no_about && about.is_none() {
        // Nothing asked for is a question, not a no-op: a command that
        // silently did nothing would look like it had worked.
        match crate::gate::of(&project)? {
            Some(gate) if gate.by_file => println!("{}: gate is `{}`, from {}", project.name, gate.command, releasefile::FILE),
            Some(gate) => println!("{}: gate is `{}`", project.name, gate.command),
            None => println!("{} has no gate; set one with --gate \"<command>\"", project.name),
        }
        match &project.on_session_end {
            Some(hook) => println!("{}: a closing session runs `{hook}`", project.name),
            None => println!(
                "{} runs nothing when a session closes; set it with --on-session-end \"<command>\"",
                project.name
            ),
        }
        match (&project.about, repo::about(&project)) {
            (Some(about), _) => println!("{}: the record says it is \"{about}\"", project.name),
            (None, Some(about)) => println!("{}: its manifest says it is \"{about}\"", project.name),
            (None, None) => println!("{} says nothing about itself; set a line with --about \"<text>\"", project.name),
        }
        return Ok(());
    }

    if no_gate {
        db.set_gate(project.id, None)?;
        match crate::gate::of(&project)? {
            Some(gate) if gate.by_file => println!(
                "The record holds no gate for {} now; `{}` from {} stays in force.",
                project.name,
                gate.command,
                releasefile::FILE
            ),
            _ => println!("{} has no gate now.", project.name),
        }
    } else if let Some(gate) = gate {
        let gate = checked_gate(&project, gate)?;
        db.set_gate(project.id, Some(&gate))?;
        println!("{}: gate is `{gate}`", project.name);
        println!("Run it with: rigger gate {}", project.name);
    }

    if no_on_session_end {
        db.set_on_session_end(project.id, None)?;
        println!("{} runs nothing when a session closes now.", project.name);
    } else if let Some(hook) = on_session_end {
        let hook = hook.trim();
        if hook.is_empty() {
            bail!("an empty command is not a command; use --no-on-session-end to take it off");
        }
        db.set_on_session_end(project.id, Some(hook))?;
        println!("{}: a closing session runs `{hook}`", project.name);
        println!("It runs after the sitting is written down, and its outcome is recorded.");
    }

    if no_about {
        db.set_about(project.id, None)?;
        println!("{} has no line about it in the record now.", project.name);
    } else if let Some(about) = about {
        let about = checked_about(&project, about)?;
        db.set_about(project.id, Some(&about))?;
        println!("{}: \"{about}\"", project.name);
        refresh_line_skill(&db, true)?;
    }
    Ok(())
}

/// What `project set` was asked to change.
#[derive(Clone, Copy)]
pub(crate) struct Settings<'a> {
    pub(crate) gate: Option<&'a str>,
    pub(crate) no_gate: bool,
    pub(crate) on_session_end: Option<&'a str>,
    pub(crate) no_on_session_end: bool,
    pub(crate) about: Option<&'a str>,
    pub(crate) no_about: bool,
}

/// A gate as the record may hold it. Refused where `release.toml` states one, as
/// a line about a project is refused where its manifest says one: the record's
/// would change nothing and read as if it had.
fn checked_gate(project: &db::Project, gate: &str) -> Result<String> {
    let gate = gate.trim();
    if gate.is_empty() {
        bail!("an empty gate is not a gate; use --no-gate to take it off");
    }
    if let Some(stated) = crate::gate::of(project)?.filter(|stated| stated.by_file) {
        bail!(
            "{} states its gate in {}: `{}`\nChange it there; a second line in the record would be a second truth.",
            project.name,
            releasefile::FILE,
            stated.command
        );
    }
    Ok(gate.to_string())
}

/// A line about a project, as the record may hold it.
///
/// Refused where the manifest already says one: the manifest is what the
/// registry publishes, and a second line in the record would be a second
/// truth that the first edit to either makes disagree. And refused where
/// it would break what reads it - a skill's description is one line in a
/// catalogue an assistant parses, and angle brackets break that catalogue
/// for every skill around it.
fn checked_about(project: &db::Project, about: &str) -> Result<String> {
    let about = about.trim();
    if about.is_empty() {
        bail!("an empty line says nothing; use --no-about to take it off");
    }
    if about.contains('\n') {
        bail!("the line about a project is one line: it is what a skill's description and the line's table say");
    }
    if let Some(c) = about.chars().find(|c| skill::FORBIDDEN_IN_DESCRIPTION.contains(c)) {
        bail!("the line contains `{c}`, which breaks the catalogue of skills an assistant parses");
    }
    if project.kind.has_a_place()
        && let Some(manifest) = repo::detect_about(Path::new(&project.path))
    {
        bail!(
            "{} is described by its manifest: \"{manifest}\"\nChange the description there; a second line in the record would be a second truth.",
            project.name
        );
    }
    Ok(about.to_string())
}

/// Runs a project's gate and records how it went.
///
/// Exits non-zero when the gate is red, so that it composes: a hook, a
/// script, or a shell can act on it without reading the text. The output of
/// the gate goes straight to the terminal, because a gate is watched while
/// it runs; what the record keeps is the verdict and how long it took.
pub(crate) fn gate(project: Option<&str>, check: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = project_here(&db, project)?;
    // Refused before the command runs rather than after: a gate is a run
    // and a record of it, and the record would be refused anyway.
    project.ensure_working()?;
    let Some(crate::gate::Stated { command, .. }) = crate::gate::of(&project).with_context(|| format!("{} cannot say what its gate is", project.name))? else {
        bail!(
            "{} has no gate. State it under [gate] in {}, or set it on the project:
  rigger project set {} --gate \"cargo fmt --all --check\"",
            project.name,
            releasefile::FILE,
            project.name
        );
    };

    let dir = Path::new(&project.path);
    if !dir.is_dir() {
        bail!("{} is recorded at {}, which is not there", project.name, project.path);
    }

    if check {
        if json {
            return print_json(&serde_json::json!({ "project": project.name, "command": command, "dir": project.path }));
        }
        println!("{} would run, in {}:", project.name, project.path);
        println!("  {command}");
        return Ok(());
    }

    let run = crate::gate::run(&command, dir, json).with_context(|| format!("cannot run the gate of {}", project.name))?;
    let body = run.event_body(&command);
    db.record_event(project.id, "gate", &body, &db::now(), "assistant")?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "project": project.name,
                "command": command,
                "passed": run.passed(),
                "exit_code": run.code,
                "seconds": run.seconds,
            }))?
        );
    } else {
        println!();
        println!("{}: {body}", project.name);
    }

    if !run.passed() {
        // Said by the exit code rather than by an error, because the gate has
        // already printed why it is red and an anyhow message on top would
        // bury it under a second account of the same failure.
        std::process::exit(1);
    }
    Ok(())
}

/// Records how a product looks from outside.
/// `given` holds what the command line named; a field left `None` keeps
/// what the project had.
pub(crate) fn project_mark(name: &str, given: db::Mark, clear: bool, json: bool) -> Result<()> {
    let (code, accent, accent2, form, docs) = (
        given.code.as_deref(),
        given.accent.as_deref(),
        given.accent2.as_deref(),
        given.form.as_deref(),
        given.docs_url.as_deref(),
    );
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, name)?;

    if clear {
        db.set_mark(project.id, &db::Mark::default())?;
        if json {
            return print_project_json(&db, &project.name);
        }
        println!("{} has no mark recorded now.", project.name);
        return Ok(());
    }

    if code.is_none() && accent.is_none() && accent2.is_none() && form.is_none() && docs.is_none() {
        if json {
            return print_project_json(&db, &project.name);
        }
        // Nothing asked for is a question, not a no-op.
        match (&project.mark_code, &project.accent) {
            (None, None) => println!("{} has no mark recorded; `--code` and `--accent` start one", project.name),
            _ => {
                println!("{}:", project.name);
                for (label, value) in [
                    ("code", &project.mark_code),
                    ("accent", &project.accent),
                    ("accent 2", &project.accent2),
                    ("form", &project.form),
                    ("docs", &project.docs_url),
                ] {
                    if let Some(value) = value {
                        println!("  {label:<8} {value}");
                    }
                }
            }
        }
        return Ok(());
    }

    // What was given is checked before anything is written, so a command
    // that refuses one field does not leave the other four changed.
    if let Some(code) = code {
        line::check_code(code)?;
    }
    for accent in [accent, accent2].into_iter().flatten() {
        line::check_accent(accent)?;
    }
    if let Some(form) = form {
        line::check_form(form)?;
    }

    // What is not named keeps what it had: `--form cli` states the form,
    // not the whole mark. `--clear` is how a mark is taken off.
    let mark = db::Mark {
        code: code.map(str::to_string).or(project.mark_code),
        accent: accent.map(str::to_string).or(project.accent),
        accent2: accent2.map(str::to_string).or(project.accent2),
        form: form.map(str::to_string).or(project.form),
        docs_url: docs.map(str::to_string).or(project.docs_url),
    };
    db.set_mark(project.id, &mark)
        .with_context(|| format!("cannot record the mark of {}", project.name))?;
    if json {
        return print_project_json(&db, &project.name);
    }
    println!("{}: mark recorded.", project.name);
    for (label, value) in [
        ("code", &mark.code),
        ("accent", &mark.accent),
        ("accent 2", &mark.accent2),
        ("form", &mark.form),
        ("docs", &mark.docs_url),
    ] {
        if let Some(value) = value {
            println!("  {label:<8} {value}");
        }
    }
    Ok(())
}

/// The writes of `project set`, without a word: what `--json` runs before
/// it prints the project.
fn project_set_quietly(db: &Db, project: &db::Project, set: &Settings) -> Result<()> {
    let Settings {
        gate,
        no_gate,
        on_session_end,
        no_on_session_end,
        about,
        no_about,
    } = *set;
    if no_gate {
        db.set_gate(project.id, None)?;
    } else if let Some(gate) = gate {
        db.set_gate(project.id, Some(&checked_gate(project, gate)?))?;
    }
    if no_on_session_end {
        db.set_on_session_end(project.id, None)?;
    } else if let Some(hook) = on_session_end {
        let hook = hook.trim();
        if hook.is_empty() {
            bail!("an empty command is not a command; use --no-on-session-end to take it off");
        }
        db.set_on_session_end(project.id, Some(hook))?;
    }
    if no_about {
        db.set_about(project.id, None)?;
    } else if let Some(about) = about {
        db.set_about(project.id, Some(&checked_about(project, about)?))?;
        refresh_line_skill(db, false)?;
    }
    Ok(())
}

/// Takes a project out of the work for good, keeping its history.
///
/// Weight 0 is the nearest thing and is not this: it is "worked
/// on when asked", so the line's skill goes on offering the project. A retired
/// project leaves every list that looks ahead - the line's skill, the registry,
/// the queue, the inbox, `sync` - and stays readable by name in every one that
/// looks back.
///
/// What it leaves open is left as it was and counted, not closed on its
/// behalf: a wish nobody sorted is part of the history too.
pub(crate) fn project_retire(name: &str, why: &str, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, name)?;
    let why = why.trim();
    if why.is_empty() {
        bail!("say why with --why: a retirement is a decision, and the record keeps why it was taken");
    }
    if project.kind == db::Kind::Service {
        bail!(
            "{} is a place the record keeps for itself, not a project in the work; there is nothing to retire it from",
            project.name
        );
    }
    // The close of a sitting may record what it ran, and a retired project
    // takes nothing new; so the sitting is closed first, by the person who
    // opened it, rather than left open with no way to end it cleanly.
    if let Some(open) = db.open_session(project.id)? {
        bail!(
            "a sitting on {} has been open since {}; close it first with `rigger session end {}`",
            project.name,
            open.started_at,
            project.name
        );
    }
    let change = db.retire(project.id, why)?;
    if json {
        refresh_line_skill(&db, false)?;
        return print_project_json(&db, &project.name);
    }
    let project = db.project_by_name(&project.name)?.context("the project just retired is not in the record")?;
    let day = project.retired_at.as_deref().and_then(|at| at.split('T').next()).unwrap_or_default();
    if change == db::Change::Unchanged {
        println!("{} was retired already, on {day}", project.name);
        println!("  `rigger project unretire {}` brings it back", project.name);
        return Ok(());
    }
    println!("{} is retired, as of {day}: {why}", project.name);
    let questions = db.count_open_events(project.id, "question")?;
    let wishes = db.count_open_events(project.id, "wish")?;
    let tasks = db.count_open_tasks(project.id)?;
    if questions + wishes > 0 || tasks > 0 {
        println!(
            "  left as they were: {}, {}, {} - kept in its history, gone from the inbox and the plan",
            plural(questions as usize, "question", "questions"),
            plural(wishes as usize, "wish", "wishes"),
            plural(tasks as usize, "open task", "open tasks")
        );
    }
    println!("  gone from the line's skill, the registry, the calendar, the rotation, the inbox and sync");
    println!("  `rigger show {}` still reads it; nothing new is recorded against it", project.name);
    println!("  `rigger project unretire {}` brings it back", project.name);
    refresh_line_skill(&db, true)?;
    Ok(())
}

/// Brings a retired project back into the work: the lists that left it
/// out take it in again, with the weight it had.
pub(crate) fn project_unretire(name: &str, why: Option<&str>, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, name)?;
    let why = why.map(str::trim).filter(|w| !w.is_empty());
    let change = db.unretire(project.id, why)?;
    if json {
        refresh_line_skill(&db, false)?;
        return print_project_json(&db, &project.name);
    }
    if change == db::Change::Unchanged {
        println!("{} is not retired; it is in the work already", project.name);
        return Ok(());
    }
    println!("{} is back in the work", project.name);
    println!("  its weight is {}, as it was; `rigger priority` changes it", project.weight);
    refresh_line_skill(&db, true)?;
    Ok(())
}
