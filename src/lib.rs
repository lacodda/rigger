//! rigger - one seat for all your projects and tasks.
//!
//! A program, not a library for others: it is one so that everything rigger
//! has a face on - the command line, the window - works on the record through
//! the same code. What is public here changes whenever the program needs it to.
//!
//! This file hands each command to the code that does it (`run`). What is
//! typed is in `cli`; what each family of commands does is in `commands`; the
//! record itself, and what is read from git, hubs and neighbours, is in the
//! modules below.

mod activity;
mod adopt;
mod alike;
mod answers;
mod asked;
mod assistant;
mod blocker;
mod card;
mod checks;
mod cli;
mod commands;
mod commit;
mod config;
mod context;
mod copies;
mod db;
mod delivery;
mod deps;
mod desk;
#[allow(dead_code)]
mod doc;
mod export;
mod fit;
mod gate;
mod git;
mod github;
mod go;
mod handoff;
mod history;
mod hold;
mod hook;
mod hub;
mod hubfile;
mod import;
mod installer;
mod kasl;
mod lessons;
mod line;
mod link;
mod mcp;
mod migrations;
mod nearest;
mod neighbour;
mod nooma;
mod open;
mod owner;
mod paint;
mod passage;
mod paths;
mod profile;
mod prose;
mod queue;
mod recording;
mod refactor;
mod releasefile;
pub mod releases;
mod repo;
mod report;
mod rescue;
mod rewritten;
mod search;
mod session;
mod settings;
mod show;
mod skill;
#[cfg(test)]
mod surface;
mod sync;
mod tags;
mod tail;
mod templates;
mod today;
mod tray;
mod why;
pub mod window;
mod words;

use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::FromArgMatches;

use crate::cli::{
    Cli, Command, DocCommand, IdeasCommand, LaterCommand, LinkCommand, MilestoneCommand, NoteKind, ProfileCommand, ProjectCommand, QueueCommand,
    RefactorCommand, SessionCommand, TailCommand, TaskCommand, ThemeCommand, TrayCommand, VersionCommand, command_line, full_command_line,
};
use crate::commands::ask::ask;
use crate::commands::connect::connect;
use crate::commands::copies::{backup, restore};
use crate::commands::doc::{
    answer_text, doc_add, doc_edit, doc_files, doc_history, doc_list, doc_remove, doc_show, doc_template, event_text, notes_text, rules,
};
use crate::commands::doctor::doctor;
use crate::commands::export::{export_all, export_copy, export_hub, export_line, forget_hubs};
use crate::commands::find::{find, met_again};
use crate::commands::import::{adopt_root, import_answers, import_hub};
use crate::commands::inbox::{digest, inbox};
use crate::commands::later::{later_add, later_end, later_list, later_move, later_plan, later_put};
use crate::commands::link::{link_add, link_drift, link_list, link_reads, link_remove, link_uses};
use crate::commands::milestone::{milestone_alpha, milestone_drop, milestone_met, milestone_set};
use crate::commands::moved::project_moved;
use crate::commands::note::{ask_within, correct, note, note_blocker, note_on_task, note_shipped, put_off, resolve, show_events, still_blocked, wish};
use crate::commands::plan::plan;
use crate::commands::print_json;
use crate::commands::profile::{init, profile_add, profile_list, profile_set, profile_show, profile_use};
use crate::commands::project::{
    Settings, gate, project_add, project_list, project_mark, project_retire, project_service, project_set, project_show, project_unretire,
};
use crate::commands::queue::{
    bare, config_command, go_on, idea_add, idea_answer, ideas_asked, priority, queue_back, queue_first, refactor_done, show_ahead, show_ideas, show_queue,
    show_refactor, show_tail, tail_done, tail_ritual,
};
use crate::commands::report::{session_recall, session_report};
use crate::commands::session::{session_draft, session_end, session_start};
use crate::commands::show::{show_context, show_project};
use crate::commands::skill::write_skill;
use crate::commands::sync::sync_projects;
use crate::commands::task::{
    task_active, task_alias, task_close, task_context, task_find, task_freeze, task_handoff, task_incoming, task_link, task_list, task_new, task_open,
    task_rename, task_show, task_snooze, task_status, task_summary, task_take,
};
use crate::commands::theme::{
    theme_clear, theme_close, theme_mockup_approved, theme_mockup_none, theme_mockup_shown, theme_mockup_wanted, theme_rename, theme_set,
};
use crate::commands::today::today_across_the_line;
use crate::commands::tray::{tray_done, tray_edit, tray_fetch, tray_intake, tray_list, tray_rules, tray_show, tray_video};
use crate::commands::update::update;
use crate::commands::version::{
    Leftover, NewVersion, version_add, version_drop, version_fold, version_leftovers, version_list, version_move, version_renumber, version_show, version_take,
};
use crate::commands::why::{Asked, why};
use crate::hook::Closing;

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

/// The command line, from its arguments to the code it exits with.
pub fn main() -> ExitCode {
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
    let args = cli::as_meant(std::env::args_os().skip(1).collect());
    if args.len() == 2 && args.iter().any(|a| a == "--all") && args.iter().any(|a| a == "--help" || a == "-h") {
        return match full_command_line().print_help() {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    let cli = match command_line()
        .try_get_matches_from(std::iter::once(&"rigger".into()).chain(&args))
        .and_then(|matches| Cli::from_arg_matches(&matches))
    {
        Ok(cli) => cli,
        Err(err) => return usage_error(cli::explained(err, &args)),
    };
    match paths::refuse_misnamed().and_then(|()| run(cli)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {:#}", rescue::explained(err));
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

/// Words typed one after another, as the one text they are.
fn one_text(first: String, more: &[String]) -> String {
    std::iter::once(first).chain(more.iter().cloned()).collect::<Vec<_>>().join(" ")
}

fn run(cli: Cli) -> Result<()> {
    let json = cli.json;
    let Some(command) = cli.command else {
        return bare(json);
    };
    match command {
        Command::Init => init(json),
        Command::Project { command } => match command.unwrap_or(ProjectCommand::List {}) {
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
            ProjectCommand::Moved { from, to } => project_moved(&from, &to, json),
            ProjectCommand::Retire { name, why } => project_retire(&name, &why, json),
            ProjectCommand::Unretire { name, why } => project_unretire(&name, why.as_deref(), json),
        },
        Command::Import { project, hub, answers, check } => match answers {
            Some(answers) => import_answers(&project, &answers, check, json),
            None => import_hub(&project, hub.as_deref(), check, json),
        },
        Command::Profile { command } => match command.unwrap_or(ProfileCommand::List {}) {
            ProfileCommand::List {} => profile_list(json),
            ProfileCommand::Show { name } => profile_show(name.as_deref(), json),
            ProfileCommand::Use { name } => profile_use(&name, json),
            ProfileCommand::Add {
                name,
                kind,
                roots,
                hubs,
                trays,
                copies,
                r#use,
            } => profile_add(
                &name,
                profile::Profile {
                    kind,
                    roots,
                    hubs,
                    trays,
                    copies,
                },
                r#use,
                json,
            ),
            ProfileCommand::Set {
                name,
                roots,
                hubs,
                trays,
                copies,
            } => profile_set(name.as_deref(), roots, hubs, trays, copies, json),
        },
        Command::Task { command } => match command.unwrap_or(TaskCommand::List {
            status: "open".to_string(),
            snoozed: false,
        }) {
            TaskCommand::New {
                title,
                key,
                aliases,
                projects,
                branch,
                summary,
            } => task_new(&title, key.as_deref(), &aliases, &projects, branch.as_deref(), summary.as_deref(), json),
            TaskCommand::Find { query, more } => task_find(&one_text(query, &more), json),
            TaskCommand::Open { task } => task_open(&task, json),
            TaskCommand::Active {} => task_active(json),
            TaskCommand::Close { tasks, status } => task_close(&tasks, &status, json),
            TaskCommand::Show { task } => task_show(&task, json),
            TaskCommand::Context { task, budget } => task_context(&task, budget, json),
            TaskCommand::Link { task, project, branch, role } => task_link(&task, &project, branch.as_deref(), role.as_deref(), json),
            TaskCommand::List { status, snoozed } => task_list(&status, snoozed, json),
            TaskCommand::Rename { task, key } => task_rename(&task, &key, json),
            TaskCommand::Alias { task, alias } => task_alias(&task, &alias, json),
            TaskCommand::Summary { task, text } => task_summary(&task, &text, json),
            TaskCommand::Note { task, text, kind, principle } => note_on_task(&task, kind.as_str(), &event_text(&text)?, principle.as_deref(), json),
            TaskCommand::Status { tasks, status } => task_status(&tasks, &status, json),
            TaskCommand::Snooze { task, until } => task_snooze(&task, Some(&until), json),
            TaskCommand::Unsnooze { task } => task_snooze(&task, None, json),
            TaskCommand::Freeze { task, why } => task_freeze(&task, why.as_deref(), json),
            TaskCommand::Handoff { task, to } => task_handoff(task.as_deref(), &to, json),
            TaskCommand::Incoming { all } => task_incoming(all, json),
            TaskCommand::Take { key, projects, branch } => task_take(&key, &projects, branch.as_deref(), json),
        },
        Command::Tray { command } => match command.unwrap_or(TrayCommand::List {}) {
            TrayCommand::Show { task } => tray_show(task.as_deref(), json),
            TrayCommand::Edit { task } => tray_edit(task.as_deref(), json),
            TrayCommand::Fetch { task, from, max_mb, video } => tray_fetch(task.as_deref(), &from, tray_rules(max_mb, video), json),
            TrayCommand::Intake { task, since, max_mb, video } => tray_intake(task.as_deref(), &since, tray_rules(max_mb, video), json),
            TrayCommand::Video { file, task, at } => tray_video(&file, task.as_deref(), &at, json),
            TrayCommand::Done { task } => tray_done(task.as_deref(), json),
            TrayCommand::List {} => tray_list(json),
        },
        Command::Adopt { root, hubs, check } => adopt_root(root.as_deref(), hubs.as_deref(), check, json),
        Command::Skill {
            install,
            dir,
            replace,
            template,
            print_template,
        } => write_skill(install || dir.is_some(), dir.as_deref(), replace, template.as_deref(), print_template, json),
        Command::Show { project } => show_project(project.as_deref(), json),
        Command::Context { project, explain, budget } => show_context(project.as_deref(), json, explain, budget),
        Command::Plan { project } => plan(project.as_deref(), json),
        Command::Go { project, force } => go_on(project.as_deref(), force, json),
        Command::Note {
            project,
            text,
            kind,
            principle,
            tag,
            release,
            registries,
            installed,
            deployed,
            waits_for,
        } => {
            // The flags that belong to one kind are refused on the others,
            // so that a `--tag` on a finding is a mistake said out loud
            // rather than a release silently dropped.
            if kind != NoteKind::Shipped && (tag.is_some() || release || !registries.is_empty() || installed || deployed) {
                bail!("--tag, --release, --registry, --installed and --deployed describe a release; write --kind shipped");
            }
            if waits_for.is_some() && kind != NoteKind::Blocker {
                bail!("--waits-for belongs to a blocker; this is a {}", kind.as_str());
            }
            match kind {
                NoteKind::Blocker => {
                    let text = text.context("say what the blocker is")?;
                    note_blocker(&project, &event_text(&text)?, waits_for, json)
                }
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
                    note(&project, kind.as_str(), &event_text(&text)?, principle.as_deref(), None, json)
                }
            }
        }
        Command::Sync { project } => sync_projects(project.as_deref(), json),
        Command::Inbox { project, place, md } => inbox(project.as_deref(), place.as_deref(), md.as_deref(), json),
        Command::Today => today_across_the_line(json),
        Command::Update { check, channel } => update(check, channel, json),
        Command::Digest { project, since, md } => digest(project.as_deref(), &since, md.as_deref(), json),
        Command::Find {
            query,
            more,
            project,
            kind,
            since,
            limit,
            whole,
            again,
        } => match again {
            true => met_again(project.as_deref(), &kind, since.as_deref(), limit, json),
            false => find(
                query.map(|first| one_text(first, &more)).as_deref(),
                project.as_deref(),
                &kind,
                since.as_deref(),
                limit,
                whole,
                json,
            ),
        },
        Command::Why {
            project,
            version,
            all,
            principle,
            principles,
        } => why(
            &Asked {
                of: project.as_deref(),
                version: version.as_deref(),
                all,
                principle: principle.as_deref(),
                principles,
            },
            json,
        ),
        Command::Version { command } => match command.unwrap_or(VersionCommand::List { project: None, all: false }) {
            VersionCommand::List { project, all } => version_list(project.as_deref(), all, json),
            VersionCommand::Show { project, versions } => version_show(&project, &versions, json),
            VersionCommand::Add {
                project,
                version,
                milestone,
                title,
                notes,
                tasks,
                theme,
            } => version_add(
                &project,
                &NewVersion {
                    version: version.as_deref(),
                    milestone,
                    title: title.as_deref(),
                    notes: notes.as_deref().map(notes_text).transpose()?.as_deref(),
                    theme: theme.as_deref(),
                    tasks: &tasks,
                },
                json,
            ),
            VersionCommand::Move { project, from, to, shift } => version_move(&project, &from, &to, shift, json),
            VersionCommand::Renumber { project } => version_renumber(&project, json),
            VersionCommand::Fold {
                project,
                versions,
                into,
                title,
            } => version_fold(&project, &versions, &into, title.as_deref(), json),
            VersionCommand::Take { project, version, tasks, at } => version_take(&project, &version, &tasks, at, json),
            VersionCommand::Drop { project, version } => version_drop(&project, &version, json),
            VersionCommand::Leftovers {
                project,
                versions,
                done,
                drop,
                to,
            } => {
                let verdict = match (done, drop, to.as_deref()) {
                    (true, ..) => Some(Leftover::Done),
                    (_, true, _) => Some(Leftover::Drop),
                    (.., Some(version)) => Some(Leftover::To(version)),
                    _ => None,
                };
                version_leftovers(project.as_deref(), &versions, verdict.as_ref(), json)
            }
        },
        Command::Milestone { command } => match command {
            MilestoneCommand::Set {
                project,
                version,
                promise,
                conditions,
            } => milestone_set(&project, &version, promise.as_deref(), &conditions, json),
            MilestoneCommand::Met { id, not } => milestone_met(id, not, json),
            MilestoneCommand::Drop { id } => milestone_drop(id, json),
            MilestoneCommand::Alpha { project, version, off: _ } => milestone_alpha(&project, version.as_deref(), json),
        },
        Command::Later { command } => match command.unwrap_or(LaterCommand::List { project: None, kind: None }) {
            LaterCommand::List { project, kind } => later_list(project.as_deref(), kind, json),
            LaterCommand::Add {
                project,
                title,
                kind,
                notes,
                tasks,
            } => later_add(&project, &title, kind, notes.as_deref().map(notes_text).transpose()?.as_deref(), &tasks, json),
            LaterCommand::Put { project, version, kind, title } => later_put(&project, &version, kind, title.as_deref(), json),
            LaterCommand::Plan { id, into } => later_plan(id, into.as_deref(), json),
            LaterCommand::Move { id, place } => later_move(id, place as usize, json),
            LaterCommand::Done { id } => later_end(id, true, json),
            LaterCommand::Drop { id } => later_end(id, false, json),
        },
        Command::Theme { command } => match command {
            ThemeCommand::Set { title, tasks } => theme_set(&title, &tasks, json),
            ThemeCommand::Clear { tasks } => theme_clear(&tasks, json),
            ThemeCommand::Rename { id, title } => theme_rename(id, &title, json),
            ThemeCommand::Mockup {
                themes,
                url,
                text,
                approved,
                none,
            } => match (none, approved, url) {
                (true, ..) => theme_mockup_none(&themes, json),
                (_, true, url) => theme_mockup_approved(&themes, url.as_deref(), json),
                (_, _, Some(url)) => theme_mockup_shown(&themes, &url, text.as_deref(), json),
                (_, _, None) => theme_mockup_wanted(&themes, json),
            },
            ThemeCommand::Close { id } => theme_close(id, json),
        },
        Command::Queue { command, project, ahead } => match command {
            None => match ahead {
                Some(turns) => show_ahead(turns, json),
                None => show_queue(project.as_deref(), json),
            },
            Some(QueueCommand::First { project, why }) => queue_first(&project, why.as_deref(), json),
            Some(QueueCommand::Back { project }) => queue_back(&project, json),
        },
        Command::Priority { project, change } => priority(project.as_deref(), change.as_deref(), json),
        Command::Tail { command, project } => match command {
            None => show_tail(project.as_deref(), json),
            Some(TailCommand::Ritual { project }) => tail_ritual(project.as_deref(), json),
            Some(TailCommand::Done { project, text }) => tail_done(&project, &event_text(&text)?, json),
        },
        Command::Refactor { command } => match command {
            None => show_refactor(json),
            Some(RefactorCommand::Ritual) if json => print_json(&serde_json::json!({ "ritual": refactor::RITUAL })),
            Some(RefactorCommand::Ritual) => {
                print!("{}", refactor::RITUAL);
                Ok(())
            }
            Some(RefactorCommand::Done { project, text }) => refactor_done(&project, &event_text(&text)?, json),
        },
        Command::Ideas { command, project } => match command {
            None => show_ideas(project.as_deref(), json),
            Some(IdeasCommand::Add { project, text }) => idea_add(&project, &event_text(&text)?, json),
            Some(IdeasCommand::Take { id, note }) => idea_answer(id, true, note.as_deref(), json),
            Some(IdeasCommand::Drop { id, note }) => idea_answer(id, false, note.as_deref(), json),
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
                let handed = remind.then(hook::input).flatten();
                // Codex tells a hook whose it is there, and nowhere else.
                db::hold_conversation(handed.as_deref().and_then(hook::conversation));
                let closing = if remind { Closing::of_a_turn(handed.as_deref()) } else { Closing::Asked };
                session_end(project.as_deref(), heading.as_deref(), diary.as_deref(), entry.as_deref(), closing, json)
            }
            SessionCommand::Draft { project, heading } => session_draft(project.as_deref(), heading.as_deref(), json),
            SessionCommand::Report { project, since, all } => session_report(project.as_deref(), since.as_deref(), all, json),
            // By a hook, which is handed whose conversation it is; by hand it is this one.
            SessionCommand::Recall => session_recall(hook::input().as_deref(), json),
        },
        Command::Export {
            project,
            hub,
            moved,
            all,
            line,
            to,
            check,
            adopt,
            docs,
            forget,
        } => match (line, all) {
            _ if forget => forget_hubs(project.as_deref(), check, json),
            (true, _) => export_line(to.as_deref(), check, json),
            (false, true) => export_all(check, adopt, docs, json),
            (false, false) if to.is_some() => export_copy(
                &project.expect("clap requires a project without --line or --all"),
                &to.expect("asked for above"),
                check,
                docs,
                json,
            ),
            (false, false) => export_hub(
                &project.expect("clap requires a project without --line or --all"),
                hub.as_deref(),
                moved,
                check,
                adopt,
                docs,
                json,
            ),
        },
        Command::Connect { assistants } => connect(&assistants, json),
        Command::Mcp => mcp::serve(),
        Command::Event { ids } => show_events(&ids, json),
        Command::Correct {
            id,
            text,
            kind,
            options,
            advice,
            opens,
            place,
            due,
        } => {
            let text = text.as_deref().map(event_text).transpose()?;
            let shape = db::Asking {
                kind,
                options: &options,
                advice: advice.as_deref(),
                opens: &opens,
                place: place.as_deref(),
                due: due.as_deref(),
            };
            correct(id, text.as_deref(), shape, json)
        }
        Command::Resolve { id, still: true, .. } => still_blocked(id, json),
        Command::Resolve { id, later: Some(day), .. } => put_off(id, &day, json),
        Command::Resolve { id, into: Some(other), .. } => ask_within(id, other, json),
        Command::Resolve {
            id,
            answer,
            built,
            option,
            approve,
            ..
        } => {
            let answer = answer.as_deref().map(answer_text).transpose()?;
            resolve(id, answer.as_deref(), option, approve, built, json)
        }
        Command::Ask {
            project,
            text,
            kind,
            options,
            advice,
            opens,
            place,
            due,
        } => {
            let shape = db::Asking {
                kind,
                options: &options,
                advice: advice.as_deref(),
                opens: &opens,
                place: place.as_deref(),
                due: due.as_deref(),
            };
            ask(&project, &event_text(&text)?, shape, json)
        }
        Command::Wish {
            project,
            text,
            from_project,
            waits,
        } => wish(&project, &event_text(&text)?, from_project.as_deref(), waits, json),
        Command::Link { command } => match command.unwrap_or(LinkCommand::List { project: None }) {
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
        Command::Doc { command } => match command.unwrap_or(DocCommand::List { project: None, kind: None }) {
            DocCommand::List { project, kind } => doc_list(project.as_deref(), kind.as_deref(), json),
            DocCommand::Show {
                project,
                slug,
                about,
                at,
                part,
            } => doc_show(&project, &slug, &about, at, part, json),
            DocCommand::History { project, slug, edit } => doc_history(&project, &slug, edit, json),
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
        Command::Rules { project, about, part } => rules(project.as_deref(), &about, part, json),
        Command::Backup { keep, list } => backup(keep, list, json),
        Command::Restore { copy, check } => restore(copy.as_deref(), check, json),
        Command::Doctor { hubs } => doctor(hubs, json),
    }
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
