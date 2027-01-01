//! A sitting, and what it holds.
//!
//! What is under test is the boundary. Before this, an event knew its
//! project and its day and nothing else, so "what did we do last time" could
//! only be answered by a window of days - wrong in both directions: two
//! sittings in an evening became one blur, and one spanning midnight became
//! two. A session records the boundary instead of guessing it.
//!
//! The second half is the end-of-session ritual, which has always been a
//! list in a skill file that the assistant had to remember at exactly the
//! moment it was running out of context.

use std::path::Path;

use predicates::prelude::*;

use crate::common::{git, git_at, init, json, output, rigger};

fn project(data: &Path, name: &str, releases: &[(&str, &str)]) {
    let root = data.join(name);
    let hub = root.join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(hub.join("План.md"), "# План\n\n## v0.1.0 · First\n\n- [ ] a task\n").unwrap();

    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join("README.md"), name).unwrap();
    git_at(&root, &["add", "."], "2026-08-10T12:00:00Z");
    git_at(&root, &["commit", "--quiet", "-m", "chore: start"], "2026-08-10T12:00:00Z");
    for (n, (version, date)) in releases.iter().enumerate() {
        let at = format!("{date}T12:00:00Z");
        std::fs::write(root.join(format!("f{n}.txt")), version).unwrap();
        git_at(&root, &["add", "."], &at);
        git_at(&root, &["commit", "--quiet", "-m", &format!("feat: {version}")], &at);
        git_at(&root, &["tag", version], &at);
    }

    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["import", name, "--hub"]).arg(&hub).assert().success();
    rigger(data).args(["sync", name]).assert().success();
}

fn note(data: &Path, project: &str, kind: &str, text: &str) {
    rigger(data).args(["note", project, text, "--kind", kind]).assert().success();
}

/// The whole point: an event written while a session is open belongs to it,
/// and one written outside does not. Nothing has to be told to do this - the
/// assistant records as it always has, and the record applies the boundary.
#[test]
fn events_written_while_a_session_is_open_belong_to_it() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    // Before the sitting.
    note(data.path(), "alpha", "finding", "written beforehand");

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "decision", "written inside");
    note(data.path(), "alpha", "change", "also inside");

    let json = output(data.path(), &["session", "end", "alpha", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let session = &json["session"];
    assert_eq!(session["decisions"].as_array().unwrap().len(), 1, "{json}");
    assert_eq!(session["changes"].as_array().unwrap().len(), 1, "{json}");
    // The one written before the sitting is not in it - which is the claim,
    // and what a window of days could never get right.
    let findings = session["findings"].as_array().unwrap();
    assert!(findings.is_empty(), "an event from before the session was counted in it: {json}");
}

/// An event written after a session closed belongs to no session, and must
/// not be swept into the next one that happens to open.
/// Whoever opens a sitting reads the packet next, so one command gives both,
/// and joining a sitting already open does too.
#[test]
fn a_sitting_opens_with_the_packet() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    init(data);
    project(data, "sample", &[]);
    note(data, "sample", "decision", "Read sheets with one library");
    let opened = output(data, &["session", "start", "sample"]);
    let packet = output(data, &["context", "sample"]);
    assert!(opened.starts_with("Session open on sample.") && opened.ends_with(&packet), "{opened}");
    assert!(opened.contains("How the work is done here: `rigger rules sample`"), "{opened}");
    let joined = output(data, &["session", "start", "sample"]);
    assert!(
        joined.starts_with("A session on sample is already open") && joined.ends_with(&packet),
        "{joined}"
    );
}

/// A project gathers notes for years; the packet names the newest and counts
/// the others, and always names the texts there is one of.
#[test]
fn the_packet_names_the_newest_notes_and_counts_the_others() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    init(data);
    project(data, "sample", &[]);
    output(data, &["doc", "add", "sample", "What it is for", "--kind", "vision", "--body", "Sheets."]);
    for n in 1..=11 {
        output(data, &["doc", "add", "sample", &format!("Note {n}"), "--kind", "research", "--body", "Read."]);
        database(data)
            .execute(
                "UPDATE documents SET updated_at = ?1 WHERE slug = ?2",
                [format!("2026-10-{:02}T09:00:00Z", n + 1), format!("note-{n}")],
            )
            .unwrap();
    }
    for command in ["context", "show"] {
        let said = output(data, &[command, "sample"]);
        assert!(said.contains("What it is for"), "{command}: {said}");
        let named: Vec<usize> = (1..=11)
            .filter(|n| said.contains(&format!("sample note-{n}`")) || said.contains(&format!("sample note-{n}\n")))
            .collect();
        assert_eq!(named, (4..=11).collect::<Vec<_>>(), "{command}: {said}");
        assert!(said.contains("(3 older notes: `rigger doc list sample`)"), "{command}: {said}");
    }
}

#[test]
fn an_event_written_between_sessions_belongs_to_neither() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "decision", "inside the first");
    rigger(data.path()).args(["session", "end", "alpha"]).assert().success();

    note(data.path(), "alpha", "finding", "in between");

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["session", "end", "alpha", "--json"])).unwrap();
    let session = &json["session"];
    assert!(session["findings"].as_array().unwrap().is_empty(), "{json}");
    assert!(session["decisions"].as_array().unwrap().is_empty(), "{json}");
}

/// Starting twice joins the sitting rather than splitting it. An assistant
/// that lost its place, or a hook that fired again, would otherwise orphan
/// half its events under a session nobody ever ends.
#[test]
fn starting_a_second_time_joins_the_sitting() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "decision", "before the second start");
    let again = output(data.path(), &["session", "start", "alpha"]);
    assert!(again.contains("already open"), "{again}");
    note(data.path(), "alpha", "finding", "after it");

    // Both events are in one session, not one each in two.
    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["session", "end", "alpha", "--json"])).unwrap();
    assert_eq!(json["session"]["decisions"].as_array().unwrap().len(), 1, "{json}");
    assert_eq!(json["session"]["findings"].as_array().unwrap().len(), 1, "{json}");

    // And there is nothing left open to end.
    let after = output(data.path(), &["session", "end", "alpha"]);
    assert!(after.contains("No session is open"), "{after}");
}

/// The chronicle read out of commit messages is what git already says, not
/// what the sitting did. Counting it would make any session that happened to
/// run `sync` look productive.
#[test]
fn the_chronicle_from_commits_is_not_counted_as_the_sessions_work() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    // A commit made and synced during the sitting: its change event is git's
    // sentence, not the session's.
    let root = data.path().join("alpha");
    std::fs::write(root.join("work.txt"), "x").unwrap();
    git_at(&root, &["add", "."], "2026-09-04T12:00:00Z");
    git_at(&root, &["commit", "--quiet", "-m", "feat: a committed change"], "2026-09-04T12:00:00Z");
    rigger(data.path()).args(["sync", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "a change the session wrote");

    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["session", "end", "alpha", "--json"])).unwrap();
    let changes = json["session"]["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{json}");
    assert_eq!(changes[0], "a change the session wrote");
}

/// The ritual asks for a next step and for a reason behind the work. These
/// are the last two steps of a sitting, so they are the two most often
/// missing - a session ends when attention has run out.
#[test]
fn the_end_says_what_the_ritual_asked_for_and_did_not_get() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "did a thing");
    let out = output(data.path(), &["session", "end", "alpha"]);
    assert!(out.contains("The ritual asks for"), "{out}");
    assert!(out.contains("no next step"), "{out}");
    assert!(out.contains("nothing says why"), "{out}");

    // With both, nothing is asked for.
    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "did another thing");
    note(data.path(), "alpha", "decision", "and here is why");
    note(data.path(), "alpha", "next", "carry on tomorrow");
    let out = output(data.path(), &["session", "end", "alpha"]);
    assert!(!out.contains("The ritual asks for"), "{out}");
}

/// A day spent deciding is not a day that owes an explanation. Without this
/// the check would tell a session off for the very thing it did.
#[test]
fn a_session_that_only_reasoned_is_not_asked_why() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "decision", "we will use ISO weeks");
    note(data.path(), "alpha", "next", "start on it");
    let out = output(data.path(), &["session", "end", "alpha"]);
    assert!(!out.contains("nothing says why"), "{out}");
}

/// A hook fires on every stop. One that speaks every time is one nobody
/// reads, so `--remind` says something only when something is missing - and
/// having no session open at all is ordinary, not a failure.
#[test]
fn a_reminder_speaks_only_when_there_is_something_to_say() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    // No session: silent, and successful.
    let out = output(data.path(), &["session", "end", "alpha", "--remind"]);
    assert!(out.trim().is_empty(), "a hook spoke about nothing: {out}");

    // A complete session: also silent.
    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "a change");
    note(data.path(), "alpha", "decision", "and why");
    note(data.path(), "alpha", "next", "onwards");
    let out = output(data.path(), &["session", "end", "alpha", "--remind"]);
    assert!(out.trim().is_empty(), "a hook spoke about a complete session: {out}");

    // An incomplete one: speaks, and names what is missing.
    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "a lone change");
    let out = output(data.path(), &["session", "end", "alpha", "--remind"]);
    assert!(out.contains("nothing says why"), "{out}");
}

/// What Claude Code hands its `Stop` hook on standard input: the work still
/// in flight in the background, and the wakeups it scheduled.
fn stop_input(status: &str) -> String {
    format!(
        r#"{{"session_id":"abc","hook_event_name":"Stop","stop_hook_active":false,
            "background_tasks":[{{"id":"t1","type":"shell","status":"{status}","command":"cargo mutants"}}],
            "session_crons":[]}}"#
    )
}

/// A turn handed back to wait for the assistant's own background work is a
/// pause, not the end of the sitting: on v0.45.0 the hook closed the sitting
/// there, and everything written afterwards - the release included - belonged
/// to no sitting while the queue saw the project free.
#[test]
fn a_hook_leaves_a_sitting_open_while_the_assistants_own_work_runs() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "started the mutation run");
    let out = rigger(data.path())
        .args(["session", "end", "alpha", "--remind"])
        .write_stdin(stop_input("running"))
        .assert()
        .success();
    assert!(String::from_utf8(out.get_output().stdout.clone()).unwrap().trim().is_empty());
    // Still open: what is written after the wait is the sitting's.
    note(data.path(), "alpha", "decision", "written after the wait");
    rigger(data.path()).args(["session", "draft", "alpha"]).assert().success();

    // The turn that ends with nothing left running ends the sitting.
    rigger(data.path())
        .args(["session", "end", "alpha", "--remind"])
        .write_stdin(stop_input("completed"))
        .assert()
        .success();
    rigger(data.path())
        .args(["session", "draft", "alpha"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no session is open"));
    let hub = data.path().join("written");
    std::fs::create_dir_all(&hub).unwrap();
    rigger(data.path()).args(["export", "alpha", "--move", "--hub"]).arg(&hub).assert().success();
    let diary = std::fs::read_to_string(hub.join("Дневник.md")).unwrap();
    assert!(diary.contains("started the mutation run"), "{diary}");
    assert!(diary.contains("written after the wait"), "{diary}");
}

/// The database a test's record lives in, for the states the CLI cannot make.
fn database(data: &Path) -> rusqlite::Connection {
    let doctor: serde_json::Value = serde_json::from_str(&output(data, &["doctor", "--json"])).unwrap();
    rusqlite::Connection::open(doctor["database"].as_str().unwrap()).unwrap()
}

/// A commit made between two sittings is nearly always the work the second
/// one goes on with, and it used to belong to neither: the sitting held its
/// commits by a window of time. Now a commit read while a sitting is open is
/// its work - unless it is older than the sitting before it.
#[test]
fn a_commit_made_between_two_sittings_is_the_next_ones_work() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);
    let root = data.path().join("alpha");

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    rigger(data.path()).args(["session", "end", "alpha"]).assert().success();
    // Moments are kept to the second: the commit falls after the first
    // sitting ended and before the second began.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(root.join("between.txt"), "x").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "feat: made between the sittings"]);
    std::thread::sleep(std::time::Duration::from_millis(1100));

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    // Backdated to before the first sitting: history, whenever it is read.
    std::fs::write(root.join("old.txt"), "x").unwrap();
    git_at(&root, &["add", "."], "2026-08-20T12:00:00Z");
    git_at(&root, &["commit", "--quiet", "-m", "fix: an old one"], "2026-08-20T12:00:00Z");

    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["session", "end", "alpha", "--json"])).unwrap();
    let commits: Vec<&str> = json["session"]["commits"].as_array().unwrap().iter().filter_map(|c| c.as_str()).collect();
    assert_eq!(commits, vec!["feat: made between the sittings"], "{json}");
}

/// The first second of a sitting is the sitting's. Moments are kept to the
/// second, and a strict boundary lost a task closed or a version shipped in
/// the second the sitting opened - the second `rigger go` makes likely.
#[test]
fn the_first_second_of_a_sitting_is_its_own() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);
    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();

    // Exactly the second it began, which a test cannot hit by running.
    database(data.path())
        .execute_batch(
            "UPDATE tasks SET status = 'done', closed_at = (SELECT started_at FROM sessions WHERE ended_at IS NULL);
             UPDATE versions SET status = 'shipped', shipped_at = substr((SELECT started_at FROM sessions WHERE ended_at IS NULL), 1, 10),
                    shipped_ts = (SELECT started_at FROM sessions WHERE ended_at IS NULL);",
        )
        .unwrap();

    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["session", "end", "alpha", "--json"])).unwrap();
    assert_eq!(json["session"]["tasks_closed"], serde_json::json!(["a task"]), "{json}");
    assert_eq!(json["session"]["shipped"], serde_json::json!(["v0.1.0"]), "{json}");
}

/// A line saying where the work stands belongs to the sitting that wrote it,
/// and its diary says it beside the work. `lyrn stage` writes one at the start
/// of every stage, and it reached the hub's state block and no diary.
#[test]
fn a_state_line_written_in_a_sitting_is_in_its_diary() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);
    note(data.path(), "alpha", "state", "written before any sitting");

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "state", "Stage v0.2.0 began at 71c2514");
    let draft = output(data.path(), &["session", "draft", "alpha"]);
    assert!(draft.contains("**Где стоит.**\n\n- Stage v0.2.0 began at 71c2514"), "{draft}");

    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["session", "end", "alpha", "--json"])).unwrap();
    assert_eq!(json["session"]["state"], serde_json::json!(["Stage v0.2.0 began at 71c2514"]), "{json}");
    // A sitting that only said where things stand is not an empty one.
    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "state", "nothing else today");
    let out = output(data.path(), &["session", "end", "alpha"]);
    assert!(out.contains("recorded 1 state line"), "{out}");
}

/// The entry is the session's own sentences, arranged. rigger has no opinion
/// about the day, and inventing one would put words in the owner's diary
/// that nobody said.
#[test]
fn the_diary_entry_is_written_from_what_was_recorded() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);
    let diary = data.path().join("diary.md");
    std::fs::write(
        &diary,
        "# Дневник работы\n\nОдна запись на сессию, новые сверху.\n\n---\n\n## 2026-09-01 · раньше\n\nЧто-то было.\n",
    )
    .unwrap();

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "added the calendar");
    note(data.path(), "alpha", "pitfall", "the grid wraps at 46 releases");
    note(data.path(), "alpha", "next", "ship the retro");

    rigger(data.path())
        .args(["session", "end", "alpha", "--heading", "v0.1.0 «First»", "--diary"])
        .arg(&diary)
        .assert()
        .success();

    let text = std::fs::read_to_string(&diary).unwrap();
    // The preamble survives, the new entry is above the old one, and the old
    // one is untouched: a diary kept by hand is added to, never rewritten.
    assert!(text.starts_with("# Дневник работы"), "{text}");
    let new_at = text.find("v0.1.0 «First»").unwrap_or_else(|| panic!("no new entry: {text}"));
    let old_at = text.find("## 2026-09-01 · раньше").unwrap_or_else(|| panic!("the old entry was lost: {text}"));
    assert!(new_at < old_at, "the new entry went below the old one: {text}");
    assert!(text.contains("Что-то было."), "{text}");

    assert!(text.contains("added the calendar"), "{text}");
    assert!(text.contains("the grid wraps at 46 releases"), "{text}");
    assert!(text.contains("**Следующий шаг.** ship the retro"), "{text}");
    // An empty section is not printed as a bare heading.
    assert!(!text.contains("**Решения.**"), "{text}");
}

/// A diary that does not exist yet is made, rather than being a reason to
/// fail at the end of a session.
#[test]
fn a_diary_is_created_if_it_is_not_there() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);
    let diary = data.path().join("new-diary.md");

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "change", "the first thing");
    rigger(data.path()).args(["session", "end", "alpha", "--diary"]).arg(&diary).assert().success();

    let text = std::fs::read_to_string(&diary).unwrap();
    assert!(text.contains("the first thing"), "{text}");
    assert!(text.starts_with("## "), "{text}");
}

/// The question an assistant returning to a project actually has is not
/// "what has been going on" but "what changed while I was away". Without the
/// line, every session re-reads the same history unable to tell which part
/// of it is new.
#[test]
fn the_packet_says_what_happened_since_the_last_sitting() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    // No session has ever ended, so there is nothing to be since.
    let packet = output(data.path(), &["context", "alpha"]);
    assert!(!packet.contains("Last session ended"), "{packet}");

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    note(data.path(), "alpha", "decision", "inside the sitting");
    rigger(data.path()).args(["session", "end", "alpha"]).assert().success();

    // Straight after, nothing has happened since - and saying so is the
    // point: it tells the reader the events below are all from before.
    let packet = output(data.path(), &["context", "alpha"]);
    assert!(packet.contains("nothing since"), "{packet}");

    // Recorded immediately, which is the case that nearly went missing:
    // timestamps are kept to the second, so the first thing written after a
    // sitting usually shares the second the sitting closed in. With a strict
    // boundary it would vanish from the one line meant to report it.
    note(data.path(), "alpha", "finding", "after hours");
    let packet = output(data.path(), &["context", "alpha"]);
    assert!(packet.contains("1 event recorded"), "{packet}");
    assert!(!packet.contains("nothing since"), "{packet}");
}

/// The boundary second belongs to "since". Timestamps are kept to the
/// second, so an event written in the same second as a session closed is not
/// strictly after it - and that is the most likely second for the next thing
/// to be written in.
#[test]
fn an_event_in_the_second_the_session_closed_counts_as_since() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["session", "end", "alpha", "--json"])).unwrap();
    let ended_at = json["session"]["ended_at"].as_str().unwrap().to_string();

    // Recorded again and again until one lands in the closing second, so
    // the case is exercised rather than hoped for. A handful of tries is
    // plenty: notes take milliseconds.
    let mut hit = false;
    for n in 0..40 {
        note(data.path(), "alpha", "finding", &format!("attempt {n}"));
        let packet: serde_json::Value = serde_json::from_str(&output(data.path(), &["context", "alpha", "--json"])).unwrap();
        let events = packet["state"]["since_last_session"]["events"].as_u64().unwrap_or(0);
        // Whatever else is true, every note written after the close must be
        // counted - including the one sharing its second.
        assert_eq!(events, n + 1, "an event after the close went uncounted (ended {ended_at}): {packet}");
        hit = true;
    }
    assert!(hit);
}

/// Work committed between sessions is counted apart from work recorded in
/// them: most of what happens to a project is commits, and a returning
/// assistant needs to know which of the two it missed.
#[test]
fn commits_since_the_last_sitting_are_counted_apart_from_events() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    rigger(data.path()).args(["session", "end", "alpha"]).assert().success();

    // Dated after the sitting, because a commit event carries its commit's
    // own date: work committed with an older date is not work done since,
    // however recently it was pushed, and "since" has to mean since.
    let root = data.path().join("alpha");
    std::fs::write(root.join("later.txt"), "x").unwrap();
    let after = "2099-01-01T12:00:00Z";
    git_at(&root, &["add", "."], after);
    git_at(&root, &["commit", "--quiet", "-m", "feat: done outside a session"], after);
    rigger(data.path()).args(["sync", "alpha"]).assert().success();

    let json: serde_json::Value = serde_json::from_str(&output(data.path(), &["context", "alpha", "--json"])).unwrap();
    let since = &json["state"]["since_last_session"];
    assert_eq!(since["commits"], 1, "{json}");
    assert_eq!(since["events"], 0, "{json}");

    let packet = output(data.path(), &["context", "alpha"]);
    assert!(packet.contains("1 change committed"), "{packet}");
}

/// The budget is a gate, and a new section in the packet is exactly the kind
/// of thing that quietly pushes it over.
#[test]
fn the_packet_still_fits_its_budget_with_a_session_line() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    rigger(data.path()).args(["session", "start", "alpha"]).assert().success();
    for n in 0..60 {
        note(
            data.path(),
            "alpha",
            "finding",
            &format!("a finding numbered {n}, with enough words in it to cost something worth counting"),
        );
    }
    rigger(data.path()).args(["session", "end", "alpha"]).assert().success();

    let explained = output(data.path(), &["context", "alpha", "--explain"]);
    let total: usize = explained
        .lines()
        .find(|l| l.trim_start().starts_with("total"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("no total in --explain: {explained}"));
    assert!(total <= 3000, "the packet went over its budget: {total}");
    assert!(explained.contains("Last session ended"), "{explained}");
}

/// A hook has no project name to pass: the Stop hook of an assistant is
/// handed a working directory and nothing else. But it runs in the project,
/// and the record knows every project by its path - so the directory is the
/// name, and the hook needs to be told nothing.
#[test]
fn the_working_directory_names_the_project_when_nothing_else_does() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);
    let root = data.path().join("alpha");

    rigger(data.path()).current_dir(&root).args(["session", "start"]).assert().success();
    note(data.path(), "alpha", "change", "recorded from the root");

    // And from a subdirectory, because a session ends wherever the last
    // command left the shell - which is rarely the checkout's root.
    let deep = root.join("src").join("deep");
    std::fs::create_dir_all(&deep).unwrap();
    let out = rigger(data.path()).current_dir(&deep).args(["session", "end"]).assert().success();
    let out = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(out.contains("alpha"), "{out}");
    assert!(out.contains("1 change"), "{out}");
}

/// A hook fires in every directory, most of which are not projects. Failing
/// there would turn every unrelated session into an error message - and an
/// assistant's Stop hook that exits non-zero can hold the turn open, so the
/// cost of getting this wrong is not cosmetic.
#[test]
fn a_reminder_outside_any_project_is_silent_and_successful() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "alpha", &[]);

    let elsewhere = data.path().join("not-a-project");
    std::fs::create_dir_all(&elsewhere).unwrap();

    let out = rigger(data.path())
        .current_dir(&elsewhere)
        .args(["session", "end", "--remind"])
        .assert()
        .success();
    assert!(String::from_utf8(out.get_output().stdout.clone()).unwrap().trim().is_empty());

    // Asked directly, in the same place, it says what is wrong: the silence
    // is for the hook, not a general refusal to explain itself.
    rigger(data.path())
        .current_dir(&elsewhere)
        .args(["session", "end"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no project recorded"));
}

#[test]
fn a_project_nobody_recorded_is_refused_by_both_halves() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();

    for args in [vec!["session", "start", "ghost"], vec!["session", "end", "ghost"]] {
        rigger(data.path()).args(&args).assert().failure().stderr(predicate::str::contains("ghost"));
    }
}

/// A command of an assistant, in one of its conversations.
fn in_conversation(data: &Path, conversation: &str, args: &[&str]) -> String {
    let mut cmd = rigger(data);
    cmd.env("CLAUDECODE", "1").env("CLAUDE_CODE_SESSION_ID", conversation);
    let out = cmd.args(args).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

/// Whose sitting an event belongs to, by what it says.
fn sitting_of(data: &Path, text: &str) -> Option<String> {
    database(data)
        .query_row(
            "SELECT p.name FROM events e LEFT JOIN sessions s ON s.id = e.session_id LEFT JOIN projects p ON p.id = s.project_id WHERE e.body = ?1",
            [text],
            |r| r.get(0),
        )
        .unwrap()
}

fn two_projects() -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "sample", &[]);
    project(data.path(), "widget", &[]);
    data
}

/// Puts everything a sitting holds a day and a half into the past, and says
/// which moment that is.
fn long_ago(data: &Path) -> String {
    let db = database(data);
    let at: String = db
        .query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-36 hours')", [], |r| r.get(0))
        .unwrap();
    db.execute("UPDATE sessions SET started_at = ?1", [&at]).unwrap();
    db.execute("UPDATE events SET created_at = ?1", [&at]).unwrap();
    at
}

#[test]
fn work_written_down_with_no_sitting_open_begins_one() {
    let data = two_projects();
    let data = data.path();
    let said = in_conversation(data, "one", &["note", "sample", "The reader drops a row", "--kind", "finding"]);
    assert!(said.contains("no session was open: one on sample began with this"), "{said}");
    let said = in_conversation(data, "one", &["note", "sample", "Rows are counted from one", "--kind", "decision"]);
    assert!(!said.contains("no session was open"), "{said}");
    assert_eq!(sitting_of(data, "The reader drops a row").as_deref(), Some("sample"));

    let ended = json(data, &["session", "end", "sample"]);
    assert_eq!(ended["session"]["findings"].as_array().unwrap().len(), 1, "{ended}");
    assert_eq!(ended["session"]["decisions"].as_array().unwrap().len(), 1, "{ended}");
}

/// A line for the next sitting is written at the end of one, a wish is an
/// order, and a person at a terminal is not a sitting of an assistant's.
#[test]
fn not_everything_written_down_begins_a_sitting() {
    let data = two_projects();
    let data = data.path();
    in_conversation(data, "one", &["note", "sample", "Read the sheet next", "--kind", "next"]);
    in_conversation(data, "one", &["wish", "widget", "A wider margin", "--from", "sample"]);
    output(data, &["note", "sample", "A person's own thought", "--kind", "finding"]);
    let sittings: i64 = database(data).query_row("SELECT count(*) FROM sessions", [], |r| r.get(0)).unwrap();
    assert_eq!(sittings, 0);
}

#[test]
fn what_is_written_about_a_neighbour_is_the_work_of_the_sitting_that_wrote_it() {
    let data = two_projects();
    let data = data.path();
    in_conversation(data, "one", &["session", "start", "sample"]);
    in_conversation(data, "one", &["note", "widget", "The margin is counted twice", "--kind", "finding"]);
    in_conversation(data, "one", &["wish", "widget", "A wider margin", "--from", "sample"]);
    assert_eq!(sitting_of(data, "The margin is counted twice").as_deref(), Some("sample"));

    // Another conversation is at the neighbour itself, and has its own.
    in_conversation(data, "two", &["session", "start", "widget"]);
    in_conversation(data, "two", &["note", "widget", "Margins are in points", "--kind", "decision"]);
    in_conversation(data, "one", &["note", "widget", "The ruler is in twips", "--kind", "pitfall"]);
    assert_eq!(sitting_of(data, "Margins are in points").as_deref(), Some("widget"));
    assert_eq!(sitting_of(data, "The ruler is in twips").as_deref(), Some("sample"));

    let ended = json(data, &["session", "end", "sample"]);
    assert!(ended["session"]["findings"].as_array().unwrap().is_empty(), "not one of its own: {ended}");
    let left: Vec<&str> = ended["session"]["to_neighbours"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["kind"].as_str().unwrap())
        .collect();
    assert_eq!(left, ["finding", "wish", "pitfall"]);
    let diary: String = database(data).query_row("SELECT notes FROM sessions WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert!(diary.contains("**Соседям.**") && diary.contains("widget · находка ["), "{diary}");

    // To the neighbour it is news.
    in_conversation(data, "two", &["session", "end", "widget"]);
    database(data).execute("UPDATE events SET created_at = '2026-03-11T12:00:00Z'", []).unwrap();
    in_conversation(data, "one", &["session", "start", "sample"]);
    in_conversation(data, "one", &["note", "widget", "Twips are gone", "--kind", "change"]);
    let packet = json(data, &["context", "widget"]);
    assert_eq!(packet["state"]["since_last_session"]["events"], 1, "{}", packet["state"]);
}

#[test]
fn a_forgotten_sitting_ends_when_it_was_last_written_in() {
    let data = two_projects();
    let data = data.path();
    output(data, &["session", "start", "sample"]);
    note(data, "sample", "decision", "Rows are counted from one");
    let last = long_ago(data);

    let started = json(data, &["session", "start", "sample"]);
    assert_eq!(started["forgotten_until"], last.as_str());
    assert_eq!(started["already_open"], false);
    let (ended, notes): (String, String) = database(data)
        .query_row("SELECT ended_at, notes FROM sessions ORDER BY id LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(ended, last);
    assert!(notes.contains("Rows are counted from one"), "its entry is in the diary: {notes}");
    // The day has its copy, as after a sitting somebody ended.
    assert_eq!(json(data, &["backup", "--list"])["backups"].as_array().unwrap().len(), 1);

    // And one closed by hand after a night ends the evening before.
    note(data, "sample", "decision", "Rows are named");
    let last = long_ago(data);
    let ended = json(data, &["session", "end", "sample"]);
    assert_eq!(ended["session"]["ended_at"], last.as_str());
}

#[test]
fn a_next_step_says_its_day_and_what_went_out_since() {
    let data = two_projects();
    let data = data.path();
    note(data, "sample", "next", "Release v0.2.0");
    let day = json(data, &["today"])["day"].clone();
    let packet = json(data, &["context", "sample"]);
    assert_eq!(packet["next_step"]["text"], "Release v0.2.0");
    assert_eq!(packet["next_step"]["shipped_since"], serde_json::json!([]));
    assert!(day.is_null() || packet["next_step"]["day"] == day, "{packet}");

    long_ago(data);
    output(data, &["note", "sample", "--kind", "shipped", "--tag", "v0.2.0", "--release"]);
    output(data, &["note", "sample", "--kind", "shipped", "--tag", "v0.3.0", "--release"]);
    let packet = json(data, &["context", "sample"]);
    assert_eq!(packet["next_step"]["shipped_since"], serde_json::json!(["v0.2.0", "v0.3.0"]));
    let text = output(data, &["context", "sample"]);
    assert!(
        text.contains("before v0.2.0 to v0.3.0 went out: read it beside the plan above)\nRelease v0.2.0"),
        "{text}"
    );

    // The sitting that did the work is asked for a line of its own.
    output(data, &["session", "start", "sample"]);
    note(data, "sample", "decision", "Rows are named");
    let missing = json(data, &["session", "end", "sample"])["missing"].to_string();
    assert!(missing.contains("a next step of its own"), "{missing}");
}

/// A conversation that waits for a run of its own is at work, however long the
/// run is, and nobody else closes its sitting.
#[test]
fn a_sitting_somebody_is_at_is_not_forgotten() {
    let data = two_projects();
    let data = data.path();
    in_conversation(data, "one", &["session", "start", "sample"]);
    long_ago(data);
    let lock = data.join("profiles/line/sittings/1.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let held = std::fs::File::create(&lock).unwrap();
    held.lock().unwrap();
    let other = in_conversation(data, "two", &["session", "start", "sample"]);
    assert!(other.contains("is already open"), "{other}");
    drop(held);
    let other = in_conversation(data, "two", &["session", "start", "sample"]);
    assert!(other.contains("The session before was left open"), "{other}");
}
