//! rigger - one seat for all your projects and tasks.
//!
//! The command surface grows one release at a time; this release brings the
//! database, projects and `doctor`.

mod activity;
mod adopt;
mod answers;
mod card;
mod cli;
mod commands;
mod commit;
mod config;
mod context;
mod db;
mod delivery;
mod deps;
#[allow(dead_code)]
mod doc;
mod export;
mod gate;
mod git;
mod go;
mod handoff;
mod hold;
mod hook;
mod hub;
mod hubfile;
mod import;
mod kasl;
mod line;
mod link;
mod mcp;
mod migrations;
mod open;
mod owner;
mod paint;
mod paths;
mod profile;
mod queue;
mod refactor;
mod releasefile;
mod repo;
mod search;
mod session;
mod show;
mod skill;
mod sync;
mod tail;
mod tray;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::FromArgMatches;

use crate::cli::{
    Cli, Command, DocCommand, IdeasCommand, LinkCommand, NoteKind, ProfileCommand, ProjectCommand, QueueCommand, RefactorCommand, SessionCommand, TailCommand,
    TaskCommand, TrayCommand, VersionCommand, command_line, full_command_line,
};
use crate::commands::doc::{doc_add, doc_edit, doc_files, doc_list, doc_remove, doc_show, doc_template, rules};
use crate::commands::find::{find, why};
use crate::commands::import::{adopt_root, import_answers, import_hub, recorded_hub};
use crate::commands::inbox::{digest, inbox};
use crate::commands::link::{link_add, link_drift, link_list, link_reads, link_remove, link_uses};
use crate::commands::note::{note, note_on_card, note_shipped, resolve, show_event, wish};
use crate::commands::profile::{backup, backup_state, init, profile_add, profile_list, profile_set, profile_show, profile_use};
use crate::commands::project::{
    Settings, gate, project_add, project_list, project_mark, project_retire, project_service, project_set, project_show, project_unretire,
};
use crate::commands::queue::{
    bare, config_command, go_on, idea_add, idea_answer, ideas_asked, priority, queue_back, queue_first, refactor_done, show_ahead, show_ideas, show_queue,
    show_refactor, show_tail, tail_done,
};
use crate::commands::session::{session_draft, session_end, session_start};
use crate::commands::show::{show_context, show_project};
use crate::commands::skill::{write_line_skill, write_skill};
use crate::commands::sync::sync_projects;
use crate::commands::task::{
    task_active, task_alias, task_close, task_context, task_find, task_freeze, task_handoff, task_incoming, task_link, task_list, task_new, task_open,
    task_rename, task_show, task_snooze, task_status, task_summary, task_take,
};
use crate::commands::tray::{tray_done, tray_edit, tray_fetch, tray_intake, tray_list, tray_rules, tray_show};
use crate::commands::version::{version_add, version_list, version_move, version_show};
use crate::commands::{days_since_utc, open_project, plural, print_json};
use crate::db::Db;

/// The stack the work runs on.
///
/// Windows gives the main thread 1 MB, and clap's derived parser walks the
/// command tree with one frame per level. Unoptimised frames are several
/// times fatter than optimised ones, so a tree this size overflowed that
/// megabyte in debug builds while release was fine - `rigger --version`
/// died before reaching any code of ours. Tests run debug binaries, so
/// this was every test, not a corner.
///
/// Asking for the stack rather than flattening the commands: the tree is
/// the product's surface, and it should be free to grow.
const STACK: usize = 16 * 1024 * 1024;

fn main() -> ExitCode {
    quiet_on_a_closed_pipe();
    // The default thread stack is what `main` gets; a spawned one takes
    // the size it is given, on every platform rigger ships to.
    match std::thread::Builder::new().stack_size(STACK).spawn(work).map(std::thread::JoinHandle::join) {
        Ok(Ok(code)) => code,
        // A panic has already printed itself; exiting with the code a
        // panicking process uses keeps that unchanged.
        Ok(Err(_)) => ExitCode::from(101),
        Err(e) => {
            eprintln!("error: cannot start the working thread: {e}");
            ExitCode::FAILURE
        }
    }
}

/// A reader that stops reading is not a failure of the writer.
///
/// `rigger doctor | head -3` closes the pipe after three lines, and the next
/// `println!` panics on it - "failed printing to stdout ... os error 232" on
/// Windows, a broken pipe elsewhere - so a command that did all its work
/// ended in a panic and code 101. git and coreutils go quiet and exit 0
/// there, and so does rigger: once, for the whole binary, in the panic
/// hook, rather than in each of the hundreds of places that print.
fn quiet_on_a_closed_pipe() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or_default();
        if is_a_closed_pipe(message) {
            std::process::exit(0);
        }
        report(info);
    }));
}

/// Whether a panic is the standard library failing to print into a pipe
/// whose reader has gone. Told by the error's number, never its words: the
/// words are the system's and come in its language ("Канал был закрыт" on a
/// Russian Windows). EPIPE is 32 on Unix; on Windows a closed pipe is 109,
/// one being closed 232, and one with nobody at the other end 233.
fn is_a_closed_pipe(message: &str) -> bool {
    message.starts_with("failed printing to stdout")
        && ["(os error 32)", "(os error 109)", "(os error 232)", "(os error 233)"]
            .iter()
            .any(|code| message.ends_with(code))
}

fn work() -> ExitCode {
    // Only as `rigger --help --all`: `--all` means other things to the commands
    // that take it.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.len() == 2 && args.iter().any(|a| a == "--all") && args.iter().any(|a| a == "--help" || a == "-h") {
        return match full_command_line().print_help() {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    let cli = match command_line().try_get_matches().and_then(|matches| Cli::from_arg_matches(&matches)) {
        Ok(cli) => cli,
        Err(err) => return usage_error(err),
    };
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

/// Prints what clap wants to say, and chooses the exit code.
///
/// `--help` and `--version` are successes; a usage error is a failure. What
/// matters is *which* failure: clap's own code is 2, and 2 is the code an
/// assistant's Stop hook uses to refuse the stop and hold the turn open. A
/// hook is a command line written once in a settings file and never seen
/// again - a typo in it, or an older rigger on the PATH without the
/// subcommand, would wedge every session it fired in. Found by installing
/// the hook and running it: the rigger on PATH was a release behind, and
/// `rigger session end --remind` exited 2.
///
/// So rigger never exits 2. A usage error is exit 1 like every other
/// failure, and a hook that cannot be understood is simply ignored.
fn usage_error(err: clap::Error) -> ExitCode {
    let _ = err.print();
    match err.use_stderr() {
        true => ExitCode::FAILURE,
        false => ExitCode::SUCCESS,
    }
}

fn run(cli: Cli) -> Result<()> {
    let json = cli.json;
    let Some(command) = cli.command else {
        return bare(json);
    };
    match command {
        Command::Init => init(json),
        Command::Project { command } => match command {
            ProjectCommand::Add { path, name } => project_add(path, name, json),
            ProjectCommand::Service { name } => project_service(&name, json),
            ProjectCommand::List {} => project_list(json),
            ProjectCommand::Show { name } => project_show(&name, json),
            ProjectCommand::Set {
                name,
                gate,
                no_gate,
                on_session_end,
                no_on_session_end,
                about,
                no_about,
            } => project_set(
                &name,
                &Settings {
                    gate: gate.as_deref(),
                    no_gate,
                    on_session_end: on_session_end.as_deref(),
                    no_on_session_end,
                    about: about.as_deref(),
                    no_about,
                },
                json,
            ),
            ProjectCommand::Mark {
                name,
                code,
                accent,
                accent2,
                form,
                docs,
                clear,
            } => project_mark(
                &name,
                db::Mark {
                    code,
                    accent,
                    accent2,
                    form,
                    docs_url: docs,
                },
                clear,
                json,
            ),
            ProjectCommand::Retire { name, why } => project_retire(&name, &why, json),
            ProjectCommand::Unretire { name, why } => project_unretire(&name, why.as_deref(), json),
        },
        Command::Import { project, hub, answers, check } => match answers {
            Some(answers) => import_answers(&project, &answers, check, json),
            None => import_hub(&project, hub.as_deref(), check, json),
        },
        Command::Profile { command } => match command {
            ProfileCommand::List {} => profile_list(json),
            ProfileCommand::Show { name } => profile_show(name.as_deref(), json),
            ProfileCommand::Use { name } => profile_use(&name, json),
            ProfileCommand::Add {
                name,
                kind,
                roots,
                hubs,
                trays,
                r#use,
            } => profile_add(&name, profile::Profile { kind, roots, hubs, trays }, r#use, json),
            ProfileCommand::Set { name, roots, hubs, trays } => profile_set(name.as_deref(), roots, hubs, trays, json),
        },
        Command::Task { command } => match command {
            TaskCommand::New {
                title,
                key,
                aliases,
                projects,
                branch,
                summary,
            } => task_new(&title, key.as_deref(), &aliases, &projects, branch.as_deref(), summary.as_deref(), json),
            TaskCommand::Find { query } => task_find(&query, json),
            TaskCommand::Open { task } => task_open(&task, json),
            TaskCommand::Active {} => task_active(json),
            TaskCommand::Close { task, status } => task_close(task.as_deref(), &status, json),
            TaskCommand::Show { task } => task_show(&task, json),
            TaskCommand::Context { task, budget } => task_context(&task, budget, json),
            TaskCommand::Link { task, project, branch, role } => task_link(&task, &project, branch.as_deref(), role.as_deref(), json),
            TaskCommand::List { status, snoozed } => task_list(&status, snoozed, json),
            TaskCommand::Rename { task, key } => task_rename(&task, &key, json),
            TaskCommand::Alias { task, alias } => task_alias(&task, &alias, json),
            TaskCommand::Summary { task, text } => task_summary(&task, &text, json),
            TaskCommand::Note { task, text, kind } => note_on_card(&task, kind.as_str(), &text, json),
            TaskCommand::Status { task, status } => task_status(&task, &status, json),
            TaskCommand::Snooze { task, until } => task_snooze(&task, Some(&until), json),
            TaskCommand::Unsnooze { task } => task_snooze(&task, None, json),
            TaskCommand::Freeze { task, why } => task_freeze(&task, why.as_deref(), json),
            TaskCommand::Handoff { task, to } => task_handoff(task.as_deref(), &to, json),
            TaskCommand::Incoming { all } => task_incoming(all, json),
            TaskCommand::Take { key, projects, branch } => task_take(&key, &projects, branch.as_deref(), json),
        },
        Command::Tray { command } => match command {
            TrayCommand::Show { task } => tray_show(task.as_deref(), json),
            TrayCommand::Edit { task } => tray_edit(task.as_deref(), json),
            TrayCommand::Fetch { task, from, max_mb, video } => tray_fetch(task.as_deref(), &from, tray_rules(max_mb, video), json),
            TrayCommand::Intake { task, since, max_mb, video } => tray_intake(task.as_deref(), &since, tray_rules(max_mb, video), json),
            TrayCommand::Done { task } => tray_done(task.as_deref(), json),
            TrayCommand::List {} => tray_list(json),
        },
        Command::Adopt { root, hubs, check } => adopt_root(root.as_deref(), hubs.as_deref(), check, json),
        Command::Skill {
            project,
            install,
            dir,
            replace,
            template,
            print_template,
            line,
            if_record,
        } => {
            if if_record && !paths::db_path()?.is_file() {
                return Ok(());
            }
            let install = install || dir.is_some();
            if line {
                write_line_skill(install, dir.as_deref(), replace, template.as_deref(), print_template, json)
            } else {
                write_skill(project.as_deref(), install, dir.as_deref(), replace, template.as_deref(), print_template, json)
            }
        }
        Command::Show { project } => show_project(&project, json),
        Command::Context { project, explain, budget } => show_context(&project, json, explain, budget),
        Command::Go { project, force } => go_on(project.as_deref(), force, json),
        Command::Note {
            project,
            text,
            kind,
            principle,
            due,
            tag,
            release,
            registries,
            installed,
            deployed,
        } => {
            // The flags that belong to one kind are refused on the others,
            // so that a `--due` on a finding is a mistake said out loud
            // rather than a deadline silently dropped.
            if due.is_some() && kind != NoteKind::Question {
                bail!("--due belongs to a question; this is a {}", kind.as_str());
            }
            if kind != NoteKind::Shipped && (tag.is_some() || release || !registries.is_empty() || installed || deployed) {
                bail!("--tag, --release, --registry, --installed and --deployed describe a release; write --kind shipped");
            }
            match kind {
                NoteKind::Shipped => {
                    let tag = tag.context("a release is recorded by its tag: --tag v0.23.0")?;
                    note_shipped(
                        &project,
                        &delivery::Word {
                            tag: &tag,
                            release,
                            registries: &registries,
                            installed,
                            deployed,
                            text: text.as_deref(),
                        },
                        json,
                    )
                }
                _ => {
                    let text = text.with_context(|| format!("say what the {} is", kind.as_str()))?;
                    note(&project, kind.as_str(), &text, principle.as_deref(), None, due.as_deref(), json)
                }
            }
        }
        Command::Sync { project } => sync_projects(project.as_deref(), json),
        Command::Inbox { project } => inbox(project.as_deref(), json),
        Command::Digest { project, since, md } => digest(project.as_deref(), &since, md.as_deref(), json),
        Command::Find { query, project, kind, limit } => find(&query, project.as_deref(), kind.as_deref(), limit, json),
        Command::Why {
            project,
            version,
            principle,
            principles,
        } => why(project.as_deref(), version.as_deref(), principle.as_deref(), principles, json),
        Command::Version { command } => match command {
            VersionCommand::List { project, all } => version_list(&project, all, json),
            VersionCommand::Show { project, version } => version_show(&project, version.as_deref(), json),
            VersionCommand::Add {
                project,
                version,
                title,
                tasks,
            } => version_add(&project, &version, title.as_deref(), &tasks, json),
            VersionCommand::Move { project, from, to, shift } => version_move(&project, &from, &to, shift, json),
        },
        Command::Queue { command, ahead } => match command {
            None => match ahead {
                Some(turns) => show_ahead(turns, json),
                None => show_queue(json),
            },
            Some(QueueCommand::First { project, why }) => queue_first(&project, why.as_deref(), json),
            Some(QueueCommand::Back { project }) => queue_back(&project, json),
        },
        Command::Priority { project, change } => priority(project.as_deref(), change.as_deref(), json),
        Command::Tail { command, project } => match command {
            None => show_tail(project.as_deref(), json),
            Some(TailCommand::Ritual) if json => print_json(&serde_json::json!({ "ritual": tail::RITUAL })),
            Some(TailCommand::Ritual) => {
                print!("{}", tail::RITUAL);
                Ok(())
            }
            Some(TailCommand::Done { project, text }) => tail_done(&project, &text, json),
        },
        Command::Refactor { command } => match command {
            None => show_refactor(json),
            Some(RefactorCommand::Ritual) if json => print_json(&serde_json::json!({ "ritual": refactor::RITUAL })),
            Some(RefactorCommand::Ritual) => {
                print!("{}", refactor::RITUAL);
                Ok(())
            }
            Some(RefactorCommand::Done { project, text }) => refactor_done(&project, &text, json),
        },
        Command::Ideas { command } => match command {
            None => show_ideas(json),
            Some(IdeasCommand::Add { project, text }) => idea_add(&project, &text, json),
            Some(IdeasCommand::Take { project, id, note }) => idea_answer(&project, id, true, note.as_deref(), json),
            Some(IdeasCommand::Drop { project, id, note }) => idea_answer(&project, id, false, note.as_deref(), json),
            Some(IdeasCommand::Asked) => ideas_asked(json),
        },
        Command::Config { key, value, project, clear } => config_command(key.as_deref(), value, project.as_deref(), clear, json),
        Command::Session { command } => match command {
            SessionCommand::Start { project } => session_start(project.as_deref(), json),
            SessionCommand::End {
                project,
                heading,
                diary,
                entry,
                remind,
            } => {
                // A hook is handed how the turn ended; only a hook is asked.
                let paused = remind && hook::input().is_some_and(|input| hook::paused(&input));
                session_end(project.as_deref(), heading.as_deref(), diary.as_deref(), entry.as_deref(), remind, paused, json)
            }
            SessionCommand::Draft { project, heading } => session_draft(project.as_deref(), heading.as_deref(), json),
        },
        Command::Export {
            project,
            hub,
            all,
            line,
            to,
            check,
            adopt,
            docs,
        } => match (line, all) {
            (true, _) => export_line(to.as_deref(), check, json),
            (false, true) => export_all(check, adopt, docs, json),
            (false, false) => export_hub(
                &project.expect("clap requires a project without --line or --all"),
                hub.as_deref(),
                check,
                adopt,
                docs,
                json,
            ),
        },
        Command::Mcp => mcp::serve(),
        Command::Event { project, id } => show_event(&project, id, json),
        Command::Resolve { project, id, answer, built } => resolve(&project, id, answer.as_deref(), built, json),
        Command::Wish {
            project,
            text,
            from_project,
            waits,
        } => wish(&project, &text, from_project.as_deref(), waits, json),
        Command::Link { command } => match command {
            LinkCommand::Add {
                from,
                to,
                kind,
                note,
                reads,
                waits,
            } => link_add(&from, &to, kind, note.as_deref(), &reads, waits, json),
            LinkCommand::Reads { id, areas, waits } => link_reads(id, &areas, waits, json),
            LinkCommand::List { project } => link_list(project.as_deref(), json),
            LinkCommand::Remove { id } => link_remove(id, json),
            LinkCommand::Drift {} => link_drift(json),
            LinkCommand::Uses { project } => link_uses(project.as_deref(), json),
        },
        Command::Doc { command } => match command {
            DocCommand::List { project, kind } => doc_list(&project, kind.as_deref(), json),
            DocCommand::Show { project, slug } => doc_show(&project, &slug, json),
            DocCommand::Add {
                project,
                title,
                kind,
                slug,
                body,
            } => doc_add(&project, &title, &kind, slug.as_deref(), body.as_deref(), json),
            DocCommand::Edit { project, slug, title, body } => doc_edit(&project, &slug, title.as_deref(), body.as_deref(), json),
            DocCommand::Remove { project, slug } => doc_remove(&project, &slug, json),
            DocCommand::Files { project } => doc_files(&project, json),
            DocCommand::Template { kind, write } => doc_template(&kind, write, json),
        },
        Command::Gate { project, check } => gate(project.as_deref(), check, json),
        Command::Rules { project } => rules(project.as_deref(), json),
        Command::Backup { keep, list } => backup(keep, list, json),
        Command::Doctor { hubs } => doctor(hubs, json),
    }
}

/// Writes the line's public registry.
fn export_line(to: Option<&Path>, check: bool, json_out: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let registry = line::build(&db, repo::about)?;
    // Before the file is written, every time. The one mistake this command
    // can make is publishing something private, and that one cannot be
    // taken back.
    line::check_public(&registry)?;
    let json = format!(
        "{}
",
        serde_json::to_string_pretty(&registry)?
    );

    let Some(path) = to else {
        print!("{json}");
        return Ok(());
    };
    let before = std::fs::read_to_string(path).unwrap_or_default();
    let answer = |changed: bool, written: bool| {
        print_json(&serde_json::json!({
            "path": path,
            "product_count": registry.products.len(),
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
fn export_hub(project: &str, hub_dir: Option<&Path>, check: bool, adopt: bool, docs: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
    let project = open_project(&db, project)?;
    // A directory named on the command line has to be there: a mistyped one
    // would become the project's hub. The one the record knows is made when
    // it is gone - that is the hub being written back, which is the point.
    let hub_dir = match hub_dir {
        Some(dir) if !dir.is_dir() => bail!("{} is not a directory", dir.display()),
        Some(dir) => dir.to_path_buf(),
        None => recorded_hub(&project)?,
    };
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
    let HubWritten { dir: hub_dir, written, diffs } = write_hub(&db, &project, &hub_dir, check, docs)?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "project": project.name, "files": written }))?
        );
        return Ok(());
    }

    let changed = written.iter().filter(|w| !w.unchanged).count();
    for file in &written {
        let state = match (file.unchanged, check) {
            (true, _) => "unchanged",
            (false, true) => "would change",
            (false, false) => "written",
        };
        println!("  {:<14} {state:<12} {} bytes", file.file, file.bytes);
    }
    for (file, lines) in &diffs {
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
fn write_hub(db: &Db, project: &db::Project, hub_dir: &Path, check: bool, docs: bool) -> Result<HubWritten> {
    if !check && !hub_dir.is_dir() {
        std::fs::create_dir_all(hub_dir).with_context(|| format!("cannot make {}", hub_dir.display()))?;
    }
    // Spelt the way the platform spells it, the way import records it.
    let hub_dir = dunce::canonicalize(hub_dir).unwrap_or_else(|_| hub_dir.to_path_buf());
    let present = hub_dir.is_dir();

    // The handwritten texts are planned always and written only when asked
    // for. Off by default because they are a cache and nothing reads them
    // back: the record is where they live now, and writing them every time
    // would put more files in every diff of every hub for no one's benefit.
    // Planned all the same, so that one already saying what the record says
    // is noted as such - an edit to it later is then told apart from a file
    // of unknown history.
    let planned = hubfile::planned(db, project, true, present.then_some(hub_dir.as_path()))?;
    if !check {
        db.set_hub_path(project.id, &hub_dir)?;
    }

    let mut written = Vec::new();
    let mut diffs: Vec<(String, Vec<String>)> = Vec::new();
    for file in &planned {
        let path = hub_dir.join(&file.name);
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        if !file.generated && !docs {
            if !check && !before.is_empty() && db::lf(&before) == file.text.as_str() {
                hubfile::account(db, project.id, file, &before)?;
            }
            continue;
        }
        // Written in the ending the file already used. Every hub of this
        // line is CRLF, and a generated file in LF would differ from its
        // source on every line - which is not a diff anybody reads.
        let text = export::with_line_ending(&file.text, export::line_ending(&before));
        let unchanged = before == text;
        if !check {
            hubfile::write(db, project.id, &hub_dir, file)?;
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
fn export_all(check: bool, adopt: bool, docs: bool, json: bool) -> Result<()> {
    let db = Db::open(&paths::db_path()?)?;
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
        let gone = !dir.is_dir();
        planned.push((project, dir, gone));
    }
    let mut hubs = Vec::new();
    for (project, dir, gone) in planned {
        let out = write_hub(&db, project, &dir, check, docs)?;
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

/// One file of a hub that `doctor --hubs` has something to say about.
struct Drift {
    project: String,
    file: String,
    state: &'static str,
    why: &'static str,
}

/// How the hubs stand against the record.
struct HubDrift {
    /// The files it cannot vouch for.
    drift: Vec<Drift>,
    /// The files that are only behind it, by project and name.
    behind: Vec<(String, String)>,
    /// The directory the profile keeps its hubs in, when it names one.
    root: Option<PathBuf>,
}

impl HubDrift {
    /// The files deleting the hubs would lose: everything named, except a
    /// project with no hub to lose or whose hub is gone already.
    fn at_stake(&self) -> usize {
        self.drift.iter().filter(|d| !matches!(d.state, "no-hub" | "hub-missing")).count()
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
fn hub_drift(db: &Db) -> Result<HubDrift> {
    let mut drift = Vec::new();
    let mut behind = Vec::new();
    // Every project with a hub, the retired among them: a retired project's
    // hub is as much in the vault as a working one's, and it was the one
    // nobody checked.
    for project in db.all_projects()? {
        // A place the record keeps for itself has no hub to vouch for -
        // until it has one: the line's own place keeps its files in the
        // directory the hubs lie in. A folder is worked on like any product.
        if !project.kind.has_a_place() && project.hub_path.is_none() {
            continue;
        }
        let mut say = |file: String, state: &'static str, why: &'static str| {
            drift.push(Drift {
                project: project.name.clone(),
                file,
                state,
                why,
            })
        };
        // Where the record says the hub is. It used to be guessed beside
        // the repository, and every hub of this line lives in a notes vault
        // instead - so the check read no files at all and reported that
        // every generated file matched, on hubs it had never opened.
        let Some(dir) = project.hub_path.as_deref().map(PathBuf::from) else {
            say("-".to_string(), "no-hub", "no hub recorded; import or export one");
            continue;
        };
        if !dir.is_dir() {
            say("-".to_string(), "hub-missing", "the hub is not where the record says");
            continue;
        }
        let mut by_hand = Vec::new();
        for file in hubfile::planned(db, &project, true, Some(&dir))? {
            let on_disk = std::fs::read_to_string(dir.join(&file.name)).ok();
            match hubfile::state(db, project.id, &file, on_disk.as_deref())? {
                hubfile::State::Missing | hubfile::State::Current => {}
                hubfile::State::Behind => behind.push((project.name.clone(), file.name)),
                hubfile::State::Edited => say(file.name, "edited", "edited since the record wrote it; `rigger import` takes the edit in"),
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
            if hubfile::attachment_state(&attachment, &dir) == hubfile::State::Edited {
                say(
                    attachment.path,
                    "edited",
                    "differs from the file the record keeps; `rigger import` takes it in, `rigger export --docs` puts the record's back",
                );
            }
        }
        // And what the record does not hold at all: deleting the hub would
        // lose exactly these.
        for missing in hubfile::not_held(db, &project, &dir)? {
            say(missing.file, missing.state, missing.why);
        }
    }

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
    Ok(HubDrift { drift, behind, root })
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
fn hubs_with_wishes(db: &Db) -> Result<Vec<(String, usize)>> {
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

fn doctor(hubs: bool, json: bool) -> Result<()> {
    let config = profile::Config::load()?;
    let (profile_name, _) = config.current()?;
    let path = paths::db_path()?;
    if !path.exists() {
        if json {
            println!("{}", serde_json::json!({ "profile": profile_name, "database": path, "initialised": false }));
        } else {
            println!("profile:   {profile_name}");
            println!("database:  {} (missing - run `rigger init`)", path.display());
        }
        return Ok(());
    }
    if !json {
        println!("profile:   {profile_name} ({})", profile::Config::path()?.display());
    }
    let db = Db::open(&path)?;
    let schema = db.schema_version()?;
    let counts = db.counts()?;
    // When the record is one file, its age is the one number that says how
    // much work a corrupt file would cost. It is read before the hub checks
    // so that it is printed whether or not those are asked for.
    let newest_backup = db.newest_backup_at()?;
    let backup_age = newest_backup.as_deref().and_then(days_since_utc);

    // Whether the other door opens. An assistant talks to the record over
    // MCP, and a server that does not answer looks from the outside like a
    // record with nothing in it - the failure reads as "this project has no
    // history", which is the most misleading thing rigger could say.
    let server = mcp::self_check(&db);

    // Where the plan and git disagree. Reported, never corrected: the record
    // cannot prove a tag's absence - it may simply not have been fetched -
    // and a silent correction would erase what the owner wrote (ADR 0005).
    let mut mismatches = Vec::new();
    let mut apart = Vec::new();
    let mut unsynced = Vec::new();
    let mut doubled = Vec::new();
    for project in db.projects()? {
        // A plan is a plan whether git answers for it or not.
        for found in db.doubled_tasks(project.id)? {
            doubled.push((project.name.clone(), found));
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
                "initialised": true,
                "schema_version": schema,
                "counts": counts,
                "mcp": match &server {
                    Ok(check) => serde_json::to_value(check)?,
                    Err(e) => serde_json::json!({ "error": format!("{e:#}") }),
                },
                "backup": {
                    "newest_at": newest_backup,
                    "age_days": backup_age,
                    "copies": db.backups()?.len(),
                    "state": backup_state(backup_age),
                },
                "hubs": match &drift {
                    Some(HubDrift { drift, .. }) => serde_json::to_value(
                        drift
                            .iter()
                            .map(|d| serde_json::json!({ "project": d.project, "file": d.file, "state": d.state, "why": d.why }))
                            .collect::<Vec<_>>(),
                    )?,
                    None => serde_json::Value::Null,
                },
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
                    .map(|(project, version)| serde_json::json!({ "project": project, "version": version }))
                    .collect::<Vec<_>>(),
                "one_step_apart": apart
                    .iter()
                    .map(|(project, closed, tagged)| serde_json::json!({ "project": project, "closed": closed, "tagged": tagged }))
                    .collect::<Vec<_>>(),
                "never_synced": unsynced,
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
    match backup_age {
        None => println!("backup:    none - one file, no copy of it; run `rigger backup`"),
        Some(days) => {
            let copies = db.backups()?.len();
            let when = match days {
                0 => "today".to_string(),
                1 => "yesterday".to_string(),
                d => format!("{d} days ago"),
            };
            let verdict = match backup_state(Some(days)) {
                "old" => " - older than a week; run `rigger backup`",
                "stale" => " - older than a day; run `rigger backup`",
                _ => "",
            };
            println!("backup:    {when}, {} kept{verdict}", plural(copies, "copy", "copies"));
        }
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
        for (project, version) in &mismatches {
            println!("  {project:<12} {version}");
        }
        println!("  a tag would settle it; rigger does not change what you wrote");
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
        let HubDrift { drift, behind, root } = found;
        // What lives only in a hub is named by project, a line each: before
        // the line's own place was read, its research alone was 191 files,
        // and a line per file buried every edit beside them.
        let (only_here, vouch): (Vec<&Drift>, Vec<&Drift>) = drift.iter().partition(|d| d.state == "not-held");
        println!();
        // "Every file says what the record says" only when nothing at all is
        // named below it: a file only the hub has does not say it.
        match (vouch.is_empty(), behind.is_empty() && only_here.is_empty()) {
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

#[cfg(test)]
mod tests {
    #[test]
    fn a_closed_pipe_is_told_by_its_number_in_any_language() {
        assert!(super::is_a_closed_pipe("failed printing to stdout: Канал был закрыт. (os error 109)"));
        assert!(super::is_a_closed_pipe("failed printing to stdout: Broken pipe (os error 32)"));
        assert!(super::is_a_closed_pipe("failed printing to stdout: The pipe is being closed. (os error 232)"));
        // Another failure to print is still a failure, and so is a closed
        // pipe somewhere other than stdout.
        assert!(!super::is_a_closed_pipe("failed printing to stdout: Access is denied. (os error 5)"));
        assert!(!super::is_a_closed_pipe("failed printing to stderr: Broken pipe (os error 32)"));
        assert!(!super::is_a_closed_pipe("attempt to divide by zero"));
    }
}
