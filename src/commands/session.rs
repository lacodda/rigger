//! `rigger session`: opening and closing a sitting, and the diary entry it leaves.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::checks;
use crate::commands::copies::say_elsewhere;
use crate::commands::doc::body_argument;
use crate::commands::place::{self, Place};
use crate::commands::show::show_context;
use crate::commands::task::take_up;
use crate::commands::{first_line, plural, project_here};
use crate::context;
use crate::copies;
use crate::db;
use crate::db::Db;
use crate::export;
use crate::gate;
use crate::hold;
use crate::hook::Closing;
use crate::hub;
use crate::hubfile;
use crate::kasl;
use crate::lessons;
use crate::nooma;
use crate::session;
use crate::sync;

/// The reminder a red gate leaves, if the last run of one was red.
///
/// Read from the last gate event rather than from a flag on the project: a
/// flag would have to be cleared by whoever fixed the gate, and the thing
/// nobody does is clear a flag. The record already holds every run, so the
/// last one is the answer.
///
/// Only this sitting's own runs count, and "this sitting" is the session
/// id, not a moment in time. A gate that went red a week ago and was never
/// run again says nothing about this sitting, and a reminder that fires for
/// ever is a reminder that gets ignored.
/// What a project's closing command came to.
#[derive(Debug, serde::Serialize)]
struct HookRun {
    command: String,
    verdict: String,
    passed: bool,
}

/// Runs the command a project says a closing sitting should run.
///
/// A red result does not fail the close. The session is already over and
/// already written down; refusing to end it would leave the record with a
/// sitting open for ever because a publish step could not reach the
/// network. So the outcome is recorded and said out loud, and the session
/// closes either way - visible, not fatal.
///
/// Recorded as a change, because that is what it is: something happened
/// outside the record because a session ended.
fn run_session_hook(db: &Db, project: &db::Project, json: bool) -> Result<Option<HookRun>> {
    let Some(command) = project.on_session_end.clone() else {
        return Ok(None);
    };
    if let Some(original) = db.copied_from()? {
        eprintln!("`{command}` was not run: this record is a copy of {}", original.display());
        return Ok(None);
    }
    let dir = Path::new(&project.path);
    if !dir.is_dir() {
        // A project whose directory has moved is not a reason to fail a
        // close; saying so beats a shell error nobody can place.
        eprintln!("{} is not a directory, so `{command}` was not run", project.path);
        return Ok(None);
    }
    eprintln!("Running the end-of-session command: {command}");
    let run = match gate::run(&command, dir, json) {
        Ok(run) => run,
        Err(e) => {
            eprintln!("cannot run `{command}`: {e}");
            return Ok(None);
        }
    };
    let verdict = run.event_body(&command);
    // Stamped at the moment it finished, not with the day: two runs on one
    // day that came back the same would otherwise be one row, and the
    // second - the one that says the publish worked on the retry - would
    // vanish into the first.
    db.record_event(project.id, "change", &format!("end of session: {verdict}"), &db::now(), "rigger")?;
    Ok(Some(HookRun {
        command,
        passed: run.passed(),
        verdict,
    }))
}

fn red_gate_reminder(db: &Db, session: i64) -> Result<Option<String>> {
    let Some(last) = db.last_gate_in_session(session)? else {
        return Ok(None);
    };
    if gate::body_is_green(&last.body) {
        return Ok(None);
    }
    Ok(Some(format!(
        "the gate was last {} - `rigger gate {}` to run it again",
        last.body,
        db.project_of_event(last.id)?.name
    )))
}

/// Tells kasl of a sitting just opened.
///
/// Told only when the sitting is new: joining one already open is not a
/// second interval, and telling kasl twice would split the time it
/// measures into two pieces of the same work.
///
/// It can take kasl seconds to answer, so this comes after everything that
/// must be true of the sitting from its first moment.
pub(crate) fn tell_kasl(db: &Db, place: &Place, change: db::Change) -> Result<Option<kasl::Told>> {
    if change == db::Change::Unchanged {
        return Ok(None);
    }
    if let Some(card) = &place.card {
        return Ok(Some(kasl::start(&format!("{} {}", card.key, card.title))));
    }
    let project = &place.project;
    let plan = db.plan_now(project.id)?;
    let stage = plan.current.as_ref().or(plan.assembled.last());
    let name = kasl::task_name(&project.name, stage.map(|s| (s.version.as_str(), s.title.as_deref())));
    Ok(Some(kasl::start(&name)))
}

/// Opens a sitting, or joins the one open. Everything recorded until `end`
/// belongs to it.
pub(crate) fn session_start(project: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let mut place = place::here(&db, project)?;
    place.project.ensure_working()?;
    let forgotten = close_forgotten(&db, &place)?;
    let put_down = put_down_the_other(&db, &place)?;
    if let Some(card) = &place.card {
        take_up(&db, card)?;
        // Its branches are read before its packet is.
        sync::cards(&db)?;
        place.card = db.card(card.id)?;
    }
    let (session, change) = db.start_session(place.on(), &db::now())?;
    let kasl = tell_kasl(&db, &place, change)?;
    let repositories = place.worked_in(&db)?;
    // The packet read next says whether the main branch is red.
    checks::look(&db, &repositories, jiff::SignedDuration::from_mins(10))?;

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "session": session,
                "card": place.card.as_ref().map(|card| &card.key),
                "already_open": change == db::Change::Unchanged,
                "forgotten_until": forgotten,
                "put_down": put_down,
                "kasl": kasl,
            }))?
        );
        return Ok(());
    }
    if let Some(ended) = &forgotten {
        println!("The session before was left open; it is closed as of {ended}, when it was last written in.");
    }
    if let Some(other) = &put_down {
        println!("The session on {other} is closed: one ticket at a time.");
    }
    match change {
        // Joining rather than splitting: an assistant that lost its place,
        // or a hook that fired twice, should not orphan half a sitting.
        db::Change::Unchanged => println!("A session on {} is already open, since {}.", place.name(), session.started_at),
        _ => println!("Session open on {}. Everything recorded now belongs to it.", place.name()),
    }
    // Whoever opens a sitting reads the packet and the rules next: of 74
    // sittings in a month, all did, by two more commands. The rules are as
    // long as an answer may be, so they stay one.
    match (&place.card, repositories.as_slice()) {
        (None, _) => println!("How the work is done here: `rigger rules {}`\n", place.name()),
        (Some(_), []) => println!("How the work is done here: `rigger rules`\n"),
        (Some(_), repositories) => {
            for name in repositories.iter().map(|project| &project.name) {
                println!("How the work is done in {name}: `rigger rules {name}`; what is known of it: `rigger context {name}`");
            }
            println!();
        }
    }
    let met = lessons::of_the_line(&db)?;
    if !met.is_empty() {
        println!("Met in more than one project, so look before stepping (`rigger find --again` has the rest):");
        for lesson in &met {
            println!("  [{}] {} · {}", lesson.last.id, lesson.last.says, lesson.projects.join(", "));
        }
        println!();
    }
    show_context(Some(place.name()), false, false, context::DEFAULT_BUDGET)
}

/// Ends the sitting this conversation has on another card, and says which: a
/// desk has one card in hand, and what is written next is about this one.
fn put_down_the_other(db: &Db, place: &Place) -> Result<Option<String>> {
    let Some(card) = &place.card else { return Ok(None) };
    let Some(open) = db.open_card_session()?.filter(|open| open.card != Some(card.id)) else {
        return Ok(None);
    };
    let other = place::of_sitting(db, &open)?;
    end_quietly(db, &other, &open, &db::now())?;
    Ok(Some(other.name().to_string()))
}

/// Closes the sitting and says what it held.
///
/// This is the end-of-session ritual, which has always been a list in a
/// skill file that the assistant had to remember at exactly the moment it
/// was running out of context. A ritual that depends on remembering is a
/// ritual that stops happening.
pub(crate) fn session_end(
    project: Option<&str>,
    heading: Option<&str>,
    diary: Option<&Path>,
    entry: Option<&Path>,
    closing: Closing,
    json: bool,
) -> Result<()> {
    if let Some(place) = close_sitting(project, heading, diary, entry, closing, json)? {
        // The code has just changed and nobody is waiting for it: the next
        // packet reads the index as it stands. After everything is said,
        // because a large repository read for the first time takes a while.
        for project in place.worked_in(&Db::current()?)? {
            nooma::refresh(&project);
        }
    }
    Ok(())
}

/// Whose sitting is meant, and the sitting when one is open. Nobody has to name
/// it: a repository knows the sittings in it, and one ticket's sitting may be
/// begun in another repository, or in the directory above all of them.
fn sitting_meant(db: &Db, name: Option<&str>) -> Result<(Place, Option<db::Session>)> {
    let place = match (name, project_here(db, None)) {
        (Some(name), _) => place::named(db, name)?,
        (None, Ok(project)) => match db.open_session_in(project.id)? {
            Some(open) => return Ok((place::of_sitting(db, &open)?, Some(open))),
            None => place::here(db, None)?,
        },
        (None, Err(_)) => match db.open_card_session()? {
            Some(open) => return Ok((place::of_sitting(db, &open)?, Some(open))),
            None => place::here(db, None)?,
        },
    };
    let open = db.open_session(place.on())?;
    Ok((place, open))
}

/// Closes the sitting and reports it: whose it was, or nothing when none was
/// closed.
fn close_sitting(
    project: Option<&str>,
    heading: Option<&str>,
    diary: Option<&Path>,
    entry: Option<&Path>,
    closing: Closing,
    json: bool,
) -> Result<Option<Place>> {
    let db = Db::current()?;
    let remind = closing != Closing::Asked;
    // A hook has no name to pass, so a failure to find one is not a failure
    // worth reporting: it fires in every directory, most of which are not
    // projects. Ending silently is the only behaviour that does not turn
    // every unrelated session into an error message.
    let (place, open) = match (sitting_meant(&db, project), remind) {
        (Ok(meant), _) => meant,
        (Err(_), true) => return Ok(None),
        (Err(e), false) => return Err(e),
    };
    let (project, name) = (&place.project, place.name());

    let Some(open) = open else {
        // A hook fires whether or not a session was opened, so having none
        // is ordinary and not a failure.
        if remind {
            return Ok(None);
        }
        if json {
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "session": serde_json::Value::Null }))?);
            return Ok(None);
        }
        println!("No session is open on {name}.");
        println!("Open one with: rigger session start {name}");
        return Ok(None);
    };

    // A hook fires at the end of every turn, and not every turn ends the
    // sitting. One handed back to wait for the assistant's own background
    // work is a pause; one in a sitting `go` holds ends when the assistant
    // exits, and `go` closes it then. Either way the hook leaves it open, and
    // says nothing: there is nothing yet to say. The one that says that the
    // conversation is over speaks for its own server too: Codex stops that one
    // without a word, and the sitting it held would stay open.
    let held = hold::presence(db.path(), open.id) == hold::Presence::Live;
    let by_ours = closing == Closing::Over && open.is_ours() && hold::holder(db.path(), open.id) == Some(hold::Holder::Conversation);
    if remind && (closing == Closing::Paused || held && !by_ours) {
        return Ok(None);
    }

    // One nobody has written in since yesterday ended yesterday.
    let at = db.quiet_since(&open)?.unwrap_or_else(db::now);
    let summary = session_summary(&db, &place, &open, &at)?;
    // The owner's words, when the draft was edited: they replace what was
    // composed, in the record and in the file alike. Read before anything
    // is closed, so an entry that cannot be read leaves the sitting open to
    // try again rather than closed without its diary.
    let entry = match entry {
        Some(path) => Some(read_entry(path)?),
        None => None,
    };

    db.end_session(open.id, &at)?;
    hold::clear(db.path(), open.id);
    // Closed right after the record closes the sitting, so the interval in
    // kasl ends where the session does rather than after a backup, a diary
    // and a hook have had their turn.
    let kasl = kasl::stop();

    // A sitting's worth of work has just been written down, and the record
    // is one file. If the newest copy predates today, take one now: the
    // ritual's step that is most often skipped is the one that costs most
    // when it is, and a session always ends, hook or not.
    // A copy that will not be written must not fail the close: the session is
    // already ended and reporting it as an error would invite a second `end`
    // on a record that has none open.
    let insured = copies::of_the_day(&db).unwrap_or_else(|e| {
        eprintln!("The session closed, but the database could not be copied: {e:#}");
        None
    });

    // The entry goes into the record whatever else happens to it: a hub
    // written from the record reads its diary from there, and a sitting
    // that only wrote to a file was lost the moment the file was generated.
    // `--diary` still appends it to a file, for a hub kept by hand.
    let day = crate::db::day_of(&at);
    let of_card = heading_of(&place);
    let heading = heading.or(of_card.as_deref());
    let edited = entry.is_some();
    let text = match entry {
        // The owner's words keep their own heading; words without one get
        // the heading a composed entry would have had.
        Some(text) if text.starts_with("## ") => text,
        Some(text) => format!("{}\n\n{text}\n", session::entry_heading(&day, heading)),
        None => session::diary_entry(&summary, &day, heading),
    };
    // One heading for the record and the file: the one the entry's text
    // carries. The record took it from `--heading` and the file from the
    // text, so an edited entry with a title of its own lost it in the
    // record, a `--heading` lost it in the file, and the hub's diary read
    // differently from the record it was generated from after either.
    let entry = diary_of(&text, &day);
    if !summary.empty() || edited {
        db.write_session_diary(open.id, project.id, &day, entry.heading.as_deref(), &entry.body)?;
    }
    let written = match diary {
        Some(path) => Some(write_diary(&db, project, path, &entry)?),
        None => None,
    };
    // The hub, brought up to date wherever that loses nothing: a file the
    // record last wrote is written again, one somebody wrote in is named.
    // A hub that will not be written must not fail the close any more than
    // a copy that will not be taken: the session is already ended.
    let hub = match hubfile::refresh(&db, project) {
        Ok(refreshed) => refreshed,
        Err(e) => {
            eprintln!("The session closed, but its hub was not brought up to date: {e:#}");
            hubfile::Refreshed::default()
        }
    };

    // The project's own closing command, after the record is written and
    // before anything is reported. After, because what it does - publishing
    // the pages written, say - belongs to the sitting that has just been
    // written down, and a command that ran first would publish a session
    // the record had not yet closed.
    let hook = run_session_hook(&db, project, json || matches!(closing, Closing::Hook | Closing::Over))?;

    let mut missing = summary.missing();
    if let Some(red) = red_gate_reminder(&db, open.id)? {
        missing.push(red);
    }
    if !hub.edited.is_empty() {
        missing.push(format!(
            "the hub holds edits the record has not seen ({}): `rigger import {} --hub <dir>` takes them in, `rigger export` discards them",
            hub.edited.join(", "),
            name
        ));
    }
    if let Some(run) = &hook
        && !run.passed
    {
        missing.push(format!("`{}` came back {}", run.command, run.verdict));
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "session": summary,
                "missing": missing,
                "diary": written,
                "hub": hub,
                "backup": insured.as_ref().map(|taken| &taken.backup),
                "elsewhere": insured.as_ref().and_then(|taken| taken.elsewhere.as_ref()),
                "on_session_end": hook,
                "kasl": kasl,
            }))?
        );
        return Ok(Some(place));
    }

    // A hook speaks only when there is something to say. A reminder that
    // fires on every stop is a reminder nobody reads.
    if remind {
        if missing.is_empty() {
            return Ok(Some(place));
        }
        let mut said = format!("Session on {name} closed - {}:", plural(summary.recorded(), "event", "events"));
        for item in &missing {
            let _ = write!(said, "\n  {item}");
        }
        // Every assistant shows the person this one field, and two of them take
        // plain words for a hook that failed.
        match closing {
            Closing::Hook | Closing::Over => println!("{}", serde_json::json!({ "systemMessage": said })),
            _ => println!("{said}"),
        }
        return Ok(Some(place));
    }

    println!("Session on {name} closed, open since {}.", open.started_at);
    println!();
    if summary.empty() {
        println!("Nothing was recorded in it.");
    } else {
        if !summary.shipped.is_empty() {
            println!("shipped {}", summary.shipped.join(", "));
        }
        let counted = [
            ("decision", "decisions", summary.decisions.len()),
            ("finding", "findings", summary.findings.len()),
            ("pitfall", "pitfalls", summary.pitfalls.len()),
            ("change", "changes", summary.changes.len()),
            ("question", "questions", summary.questions.len()),
            ("state line", "state lines", summary.state.len()),
        ];
        let recorded: Vec<String> = counted.iter().filter(|(_, _, n)| *n > 0).map(|(one, many, n)| plural(*n, one, many)).collect();
        if !recorded.is_empty() {
            println!("recorded {}", recorded.join(", "));
        }
        // A project's commits are its changes, and are counted there.
        if place.card.is_some() && !summary.commits.is_empty() {
            println!("made {}", plural(summary.commits.len(), "commit", "commits"));
        }
        if !summary.tasks_closed.is_empty() {
            println!("closed {}", plural(summary.tasks_closed.len(), "task", "tasks"));
        }
    }
    if let Some(next) = &summary.next_step {
        println!("next: {}", first_line(&next.text));
    }

    if let Some(target) = &insured {
        println!("copied the database to {}", target.backup.display());
        say_elsewhere(target);
    }
    if !hub.written.is_empty() {
        println!("brought the hub up to date: {}", hub.written.join(", "));
    }
    if let Some(dir) = hubfile::dir_of(project)
        && let Some(original) = db.whose_hub(&dir)?
    {
        println!(
            "left the hub as it was: this record is a copy of {}, and the hub is that one's",
            original.display()
        );
    }
    if let Some(run) = &hook {
        println!("{}: {}", run.command, run.verdict);
    }

    // Of one sitting, what is above is the report.
    if let Some(conversation) = db::conversation() {
        let whole = db.stretch_sittings(&db::Stretch {
            conversation: Some(conversation),
            from: None,
        })?;
        if whole.len() > 1 {
            println!(
                "\nThis conversation has been {}: `rigger session report` says what it did in all of them.",
                plural(whole.len(), "session", "sessions")
            );
        }
    }

    if !missing.is_empty() {
        println!();
        println!("The ritual asks for:");
        for item in &missing {
            println!("  {item}");
        }
    }

    // The diary of a hub the record writes takes the entry from the record,
    // so only a project with no such hub is told how to keep one by hand.
    match written {
        Some(path) => println!(
            "
Diary entry written to {path}"
        ),
        None if place.card.is_none() && hubfile::dir_of(project).is_none() => println!(
            "
Write it into a diary with: rigger session end {name} --diary <file>"
        ),
        None => {}
    }
    Ok(Some(place))
}

/// What the entry of a card's sitting is headed by: a desk has one diary for all
/// of its cards.
fn heading_of(place: &Place) -> Option<String> {
    place.card.as_ref().map(|card| format!("{} {}", card.key, card.title))
}

/// An entry of the diary out of its text.
fn diary_of(text: &str, day: &str) -> hub::DiaryEntry {
    let (title, body) = session::split_entry(text);
    hub::DiaryEntry {
        heading: (!title.is_empty() && title != day).then_some(title),
        date: day.to_string(),
        body: body.to_string(),
        followed_by_rule: false,
        gap_after: 1,
        rank: 0,
    }
}

/// Closes a sitting somebody left open, as of the last thing written in it,
/// and leaves its entry in the diary. Says when that was; nothing when there is
/// no such sitting.
///
/// A sitting has no end of its own when nobody is there to end it: the
/// assistant's window was closed, or it worked from a folder of no project and
/// no hook knew whose sitting to close. The next one used to join it, days
/// later, and two days' work was one sitting with a night in the middle.
pub(crate) fn close_forgotten(db: &Db, place: &Place) -> Result<Option<String>> {
    let Some(open) = db.open_session(place.on())? else { return Ok(None) };
    let Some(at) = db.quiet_since(&open)? else { return Ok(None) };
    // `go` closes the sitting it opened when its assistant exits. A conversation
    // may be waiting for a long run of its own; that a night has passed is for
    // itself to say, by going on.
    let live = hold::presence(db.path(), open.id) == hold::Presence::Live;
    if live && (!open.is_ours() || hold::holder(db.path(), open.id) == Some(hold::Holder::Go)) {
        return Ok(None);
    }
    end_quietly(db, place, &open, &at)?;
    // Whoever never ends a sitting has a copy a day all the same. One that is
    // not taken is said by the packet and the morning.
    let _ = copies::of_the_day(db);
    Ok(Some(at))
}

/// Ends a sitting as of a moment and leaves its entry in the diary, with nothing
/// said and nothing asked.
fn end_quietly(db: &Db, place: &Place, open: &db::Session, at: &str) -> Result<()> {
    // Ended before its commits are read, or today's would be its own.
    db.end_session(open.id, at)?;
    hold::clear(db.path(), open.id);
    let summary = session_summary(db, place, open, at)?;
    if !summary.empty() {
        let (day, heading) = (db::day_of(at), heading_of(place));
        let entry = diary_of(&session::diary_entry(&summary, &day, heading.as_deref()), &day);
        db.write_session_diary(open.id, place.project.id, &day, heading.as_deref(), &entry.body)?;
    }
    Ok(())
}

/// What is work on a project, as against a wish, a line for the next sitting
/// or the record's own bookkeeping.
const WORK: [&str; 6] = ["decision", "finding", "pitfall", "change", "blocker", "shipped"];

/// Sees to it that what an assistant writes down about its work has a sitting
/// to belong to, before it is written; says whether it had to open one.
///
/// An assistant ends its sitting and is asked for one thing more. What it
/// wrote after that belonged to no sitting, and no diary has it.
pub(crate) fn at_work(db: &Db, place: &Place, kind: &str, writer: db::Writer) -> Result<bool> {
    let nowhere = place.card.is_none() && place.project.kind == db::Kind::Service;
    if writer != db::Writer::Assistant || !WORK.contains(&kind) || nowhere {
        return Ok(false);
    }
    close_forgotten(db, place)?;
    if db.sitting(place.on())?.is_some() {
        return Ok(false);
    }
    let (_, change) = db.start_session(place.on(), &db::now())?;
    tell_kasl(db, place, change)?;
    Ok(true)
}

/// What is said when a sitting was opened by what was written.
pub(crate) fn opened_line(opened: bool, name: &str) -> String {
    match opened {
        true => format!("  no session was open: one on {name} began with this, and `rigger session end {name}` closes it\n"),
        false => String::new(),
    }
}

/// What a session holds up to a moment: the summary `end` writes and
/// `draft` shows.
///
/// The repositories it was worked in are read first. A commit made in the
/// sitting is part of what it did, and until `sync` has read it the record does not
/// know the commit exists - so a session that forgot to sync would leave a
/// diary with the day's work missing from it.
fn session_summary(db: &Db, place: &Place, open: &db::Session, at: &str) -> Result<session::Summary> {
    for project in place.worked_in(db)? {
        if project.kind.reads_git()
            && std::path::Path::new(&project.path).is_dir()
            && let Err(e) = sync::sync(db, &project)
        {
            eprintln!("The repository was not read, so this session's commits may be missing: {e:#}");
        }
    }
    let events = db.session_events(open.id)?;
    let shipped = db.shipped_between(place.project.id, &open.started_at, at)?;
    let closed = db.tasks_closed_between(place.on(), &open.started_at, at)?;
    let commits = db.sitting_commits(open, at)?;
    let next_step = db.next_step(place.on())?;
    let ended = db::Session {
        ended_at: Some(at.to_string()),
        ..open.clone()
    };
    let mut summary = session::summarise(place.name(), &ended, &events, shipped, closed, commits, next_step);
    summary.state = db.session_state_lines(open.id)?;
    summary.to_neighbours = db.to_neighbours(open)?;
    Ok(summary)
}

/// Reads an edited diary entry from a file, or from standard input as `-`.
///
/// The entry keeps the shape a composed one has: a `## ` heading line, then
/// the body. One that arrives without a heading is given one by `end`,
/// which knows the day and the `--heading`, so that an edit of the body
/// alone is still an entry the hub can place.
fn read_entry(path: &Path) -> Result<String> {
    let text = match path.as_os_str() == "-" {
        true => body_argument("-")?,
        false => std::fs::read_to_string(path).with_context(|| format!("cannot read the entry from {}", path.display()))?,
    };
    let text = text.trim();
    if text.is_empty() {
        bail!("the entry is empty; leave --entry out to write the composed one");
    }
    Ok(format!("{}\n", db::lf(text)))
}

/// Shows the diary entry the open session would leave, without closing it.
///
/// The entry is composed from what the sitting recorded, and the assistant
/// is the one who knows what the day meant. So it reads the draft, edits
/// it, and hands it back to `session end --entry` - editing a list of what
/// happened rather than remembering it from a blank page.
pub(crate) fn session_draft(project: Option<&str>, heading: Option<&str>, json: bool) -> Result<()> {
    let db = Db::current()?;
    let (place, open) = sitting_meant(&db, project)?;
    let Some(open) = open else {
        bail!("no session is open on {}; a draft is of the sitting in progress", place.name());
    };
    let of_card = heading_of(&place);
    let heading = heading.or(of_card.as_deref());
    // One nobody has written in since yesterday ended yesterday.
    let at = db.quiet_since(&open)?.unwrap_or_else(db::now);
    let summary = session_summary(&db, &place, &open, &at)?;
    let entry = session::diary_entry(&summary, &db::today(), heading);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "session": summary, "done": summary.done(), "entry": entry }))?
        );
        return Ok(());
    }
    print!("{entry}");
    Ok(())
}

/// Puts a sitting's entry into a diary file.
///
/// A diary the record generates is written from the record, by the
/// function the export uses: appending into it gave the file an entry the
/// record spelt differently, and the hub's diary drifted from the record on
/// every sitting. The hub's own diary is left to the refresh that follows,
/// which knows whether somebody has written in it; any other generated
/// diary says at its top that edits there are overwritten, and is
/// rewritten. A diary kept by hand gets the entry at the top, under its
/// preamble and above what came before - newest first, as the hubs write
/// it - in the shape the export would give it.
fn write_diary(db: &Db, project: &db::Project, path: &Path, entry: &hub::DiaryEntry) -> Result<String> {
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    if export::is_generated(&existing) {
        let canonical = |p: &Path| dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let hub_diary = hubfile::dir_of(project).map(|dir| canonical(&dir.join(export::GENERATED[2])));
        if hub_diary.as_deref() != Some(canonical(path).as_path()) {
            let text = hubfile::generate(db, project, export::GENERATED[2])?;
            let text = export::with_line_ending(&text, export::line_ending(&existing));
            std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))?;
        }
        return Ok(path.display().to_string());
    }

    // The preamble is whatever the file says before its first entry: a
    // title, a note about the format, a rule. A new entry goes after it and
    // above the entries, because that is where the newest one belongs.
    let ending = export::line_ending(&existing);
    let existing = db::lf(&existing);
    let (preamble, entries) = match existing.find("\n## ") {
        Some(at) => existing.split_at(at + 1),
        None => (existing.as_ref(), ""),
    };
    let mut out = String::new();
    if !preamble.trim().is_empty() {
        out.push_str(preamble.trim_end());
        out.push_str("\n\n");
    }
    out.push_str(&export::entry_heading(entry));
    out.push_str("\n\n");
    if !entry.body.trim().is_empty() {
        out.push_str(entry.body.trim());
        out.push_str("\n\n");
    }
    if !entries.trim().is_empty() {
        out.push_str(entries.trim_start());
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let out = export::with_line_ending(&out, ending);
    std::fs::write(path, out).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(path.display().to_string())
}
