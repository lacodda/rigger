//! Asking the record questions, on a record built for the purpose.
//!
//! Both commands here were shaped by what the owner's real database did to
//! them - a search whose results did not show why they matched, a `why` that
//! returned a project's whole history, a Russian word that found a third of
//! what it should. Each of those is a test below, on a fixture that
//! reproduces the shape rather than the data.

use std::path::Path;
use std::process::Command;

use predicates::prelude::*;

use crate::common::{git, git_at, json, output, rigger};

/// A project with two releases an hour apart on one day - the shape this
/// line actually has, where several versions ship in an afternoon.
fn two_releases_one_day(data: &Path) -> std::path::PathBuf {
    let root = data.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);

    std::fs::write(root.join("a.txt"), "one").unwrap();
    git(&root, &["add", "."]);
    git_at(&root, &["commit", "--quiet", "-m", "feat: the first thing"], "2026-03-01T09:00:00Z");
    git(&root, &["tag", "v0.1.0"]);

    std::fs::write(root.join("b.txt"), "two").unwrap();
    git(&root, &["add", "."]);
    git_at(&root, &["commit", "--quiet", "-m", "feat: the second thing"], "2026-03-01T15:00:00Z");
    git(&root, &["tag", "v0.2.0"]);

    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["sync", "proj"]).assert().success();
    root
}

#[test]
fn find_searches_every_project_at_once() {
    let data = tempfile::tempdir().unwrap();
    for name in ["alpha", "beta"] {
        let root = data.path().join(name);
        std::fs::create_dir_all(&root).unwrap();
        if name == "alpha" {
            rigger(data.path()).arg("init").assert().success();
        }
        rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    }
    rigger(data.path())
        .args(["note", "alpha", "The budget is a gate, not a suggestion.", "--kind", "decision"])
        .assert()
        .success();
    rigger(data.path())
        .args(["note", "beta", "A budget of ten thousand tokens is too many.", "--kind", "finding"])
        .assert()
        .success();

    let out = output(data.path(), &["find", "budget"]);
    assert!(out.contains("alpha"), "{out}");
    assert!(out.contains("beta"), "{out}");
    // The project column earns its place only when several are searched.
    let one = output(data.path(), &["find", "budget", "--project", "alpha"]);
    assert!(one.contains("gate"), "{one}");
    assert!(!one.contains("beta"), "{one}");
}

#[test]
fn a_result_shows_the_text_that_matched() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    // The shape that broke this on the real record: a long decision whose
    // heading says the subject and whose match is hundreds of characters in.
    let body = format!(
        "**A heading that names something else entirely.**\n\n{}\n\nAnd then the migration is what this is really about.",
        "Padding that goes on for a while. ".repeat(20)
    );
    rigger(data.path()).args(["note", "proj", &body, "--kind", "decision"]).assert().success();

    let out = output(data.path(), &["find", "migration"]);
    assert!(out.contains("migration"), "a result must show why it matched, not the start of the body: {out}");
}

#[test]
fn a_bare_word_matches_its_inflections() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    // Russian inflects and FTS5 has no stemmer for it. Searching the real
    // record for `бюджет` found two events where `бюджет*` found eight.
    rigger(data.path())
        .args(["note", "proj", "Решение про бюджета пакета контекста.", "--kind", "decision"])
        .assert()
        .success();

    let out = output(data.path(), &["find", "бюджет"]);
    assert!(out.contains("бюджета"), "an inflected form must be found: {out}");
}

#[test]
fn a_query_using_the_syntax_still_works() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path())
        .args(["note", "proj", "The packet holds a budget of three thousand.", "--kind", "decision"])
        .assert()
        .success();
    rigger(data.path())
        .args(["note", "proj", "The packet is rendered from the record.", "--kind", "finding"])
        .assert()
        .success();

    // Both words required: the full FTS5 language stays available.
    let both = output(data.path(), &["find", "packet AND budget"]);
    assert!(both.contains("three thousand"), "{both}");
    assert!(!both.contains("rendered"), "AND must exclude the other: {both}");
}

#[test]
fn a_filter_on_kind_narrows_the_search() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path())
        .args(["note", "proj", "A decision about caching.", "--kind", "decision"])
        .assert()
        .success();
    rigger(data.path())
        .args(["note", "proj", "A pitfall about caching.", "--kind", "pitfall"])
        .assert()
        .success();

    let out = output(data.path(), &["find", "caching", "--kind", "pitfall"]);
    assert!(out.contains("pitfall"), "{out}");
    assert!(!out.contains("A decision"), "{out}");
}

#[test]
fn a_search_that_matches_nothing_says_so_and_how_to_search_better() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    // An empty result is a result, not a failure.
    rigger(data.path())
        .args(["find", "zzznotawordanywhere"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Nothing matches"));

    // A project that does not exist is a typo, and saying "nothing found"
    // would send someone looking for the wrong thing.
    rigger(data.path())
        .args(["find", "anything", "--project", "ghost"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no project named 'ghost'"));
}

#[test]
fn why_shows_only_the_work_of_that_version() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());

    // Events either side of the second release, on the same day as both.
    rigger(data.path())
        .args(["note", "proj", "Belongs to the second version.", "--kind", "decision"])
        .assert()
        .success();

    let out = output(data.path(), &["why", "proj", "v0.2.0"]);
    assert!(out.contains("v0.2.0"), "{out}");
    assert!(out.contains("the second thing"), "{out}");
    // The defect this exists for: two versions shipped on one day, and a
    // day-wide window handed the second one the first one's work as well.
    assert!(!out.contains("the first thing"), "v0.1.0's work must not appear under v0.2.0: {out}");
}

#[test]
fn why_names_the_release_it_follows() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());

    let out = output(data.path(), &["why", "proj", "v0.2.0"]);
    assert!(out.contains("after v0.1.0"), "{out}");

    // The first release of all follows nothing, and says that rather than
    // pretending there was a predecessor.
    let first = output(data.path(), &["why", "proj", "v0.1.0"]);
    assert!(first.contains("from the start of the record"), "{first}");
    assert!(first.contains("the first thing"), "{first}");
}

#[test]
fn why_on_a_version_still_being_built_shows_the_work_so_far() {
    let data = tempfile::tempdir().unwrap();
    let root = two_releases_one_day(data.path());
    let hub = root.join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(hub.join("План.md"), "# План\n\n## v0.3.0 · Next\n\n- [ ] a task\n").unwrap();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(&hub).assert().success();
    rigger(data.path())
        .args(["note", "proj", "Something decided while building v0.3.0.", "--kind", "decision"])
        .assert()
        .success();

    // An unshipped version has no upper bound, so its window runs to now -
    // which is exactly the work in progress a session wants to see.
    let out = output(data.path(), &["why", "proj", "v0.3.0"]);
    assert!(out.contains("being built"), "{out}");
    assert!(out.contains("while building v0.3.0"), "{out}");
}

#[test]
fn why_refuses_a_version_the_record_does_not_have() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());
    rigger(data.path())
        .args(["why", "proj", "v9.9.9"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no version 'v9.9.9'"));
}

#[test]
fn a_version_is_found_however_its_number_is_spelt() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());
    // Hubs write `v1.9` for a stage released as `v1.9.0`; a person types
    // whichever they remember.
    for spelling in ["v0.2.0", "0.2.0", "v0.2"] {
        let out = output(data.path(), &["why", "proj", spelling]);
        assert!(out.contains("v0.2.0"), "{spelling} did not find the version: {out}");
    }
}

#[test]
fn both_commands_answer_as_json() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());

    let found = output(data.path(), &["find", "second", "--json"]);
    let parsed: serde_json::Value = serde_json::from_str(&found).expect("find --json must be JSON");
    // Two lists, because a search answers over two kinds of thing: what was
    // recorded as it happened, and what was written down as a document.
    assert!(parsed["events"].as_array().is_some_and(|a| !a.is_empty()), "{found}");
    assert!(parsed["documents"].as_array().is_some(), "{found}");

    let why = output(data.path(), &["why", "proj", "v0.2.0", "--json"]);
    let parsed: serde_json::Value = serde_json::from_str(&why).expect("why --json must be JSON");
    assert_eq!(parsed["version"]["name"], "v0.2.0", "{why}");
    assert_eq!(parsed["after"]["name"], "v0.1.0", "{why}");
}

#[test]
fn a_change_recorded_with_only_its_day_is_given_back_its_time() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());

    // What an earlier rigger stored: the day, which places every change of
    // a day at midnight - before any tag made that day, and so under the
    // wrong release.
    let db = data.path().join("profiles").join("line").join("rigger.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute(
        "UPDATE events SET created_at = substr(created_at, 1, 10) || 'T00:00:00Z' WHERE author = 'git'",
        [],
    )
    .unwrap();
    drop(conn);

    // The defect, reproduced: with every change at midnight, none of them
    // falls inside a window bounded by tag moments - the second version's
    // own work vanishes, and both changes pile up under the first release.
    let before = output(data.path(), &["why", "proj", "v0.2.0"]);
    assert!(!before.contains("the second thing"), "the fixture should reproduce the defect first: {before}");
    let first = output(data.path(), &["why", "proj", "v0.1.0"]);
    assert!(first.contains("the second thing"), "both changes land under v0.1.0: {first}");

    // A sync corrects it: the same commit, dated by itself rather than by
    // what the reader could store at the time.
    rigger(data.path()).args(["sync", "proj"]).assert().success();

    let after = output(data.path(), &["why", "proj", "v0.2.0"]);
    assert!(after.contains("the second thing"), "{after}");
    assert!(
        !after.contains("the first thing"),
        "a corrected timestamp must file the change under its own release: {after}"
    );
}

/// The strings people copy out of the record to look for - a version, a
/// ticket id, a crate's name, a path, a date - were syntax errors to FTS5.
#[test]
fn what_is_copied_out_of_the_record_can_be_looked_for() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    for text in [
        "Released v0.27.0 with the contract",
        "ACME-7310 waits for the reader",
        "sync reads through furca-core now",
        "the tray takes inbox/intake/video files",
        "сверка 11.09 settled the order",
        "budget AND packet stays the language of the index",
    ] {
        rigger(data.path()).args(["note", "sample", text]).assert().success();
    }
    for (query, found) in [
        ("v0.27.0", "Released v0.27.0"),
        ("ACME-7310", "ACME-7310 waits"),
        ("furca-core", "furca-core now"),
        ("inbox/intake/video", "inbox/intake/video files"),
        ("сверка 11.09", "сверка 11.09"),
    ] {
        rigger(data.path())
            .args(["find", query])
            .assert()
            .success()
            .stdout(predicate::str::contains(found).and(predicate::str::contains("read as the phrase").not()));
    }

    // Syntax that does not parse is asked again as the phrase it is, and the
    // answer says so - in the text and in the JSON.
    rigger(data.path())
        .args(["find", "budget AND"])
        .assert()
        .success()
        .stdout(predicate::str::contains("read as the phrase \"budget AND\"").and(predicate::str::contains("budget AND packet stays")));
    let out = rigger(data.path()).args(["find", "budget AND", "--json"]).assert().success();
    let hits: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(hits["read_as"], "\"budget AND\"");
    // And syntax that parses is the language it always was.
    let out = rigger(data.path()).args(["find", "budget AND packet", "--json"]).assert().success();
    let hits: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert!(hits.get("read_as").is_none(), "{hits}");
}

/// The record read without a word: the newest events first, narrowed by
/// project, by kinds and by a day. "What did this project find this month?"
/// names no word, and with one required the question went to sqlite3.
#[test]
fn find_without_a_word_lists_the_newest_first() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());
    let other = data.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    rigger(data.path()).args(["project", "add"]).arg(&other).assert().success();
    for (project, kind, text) in [
        ("proj", "finding", "A finding of this month."),
        ("proj", "decision", "A decision of this month."),
        ("proj", "pitfall", "A pitfall of this month."),
        ("other", "finding", "A finding of another project."),
    ] {
        rigger(data.path()).args(["note", project, text, "--kind", kind]).assert().success();
    }
    rigger(data.path())
        .args([
            "doc",
            "add",
            "proj",
            "Vision",
            "--kind",
            "vision",
            "--body",
            "A finding of this month, written down.",
        ])
        .assert()
        .success();

    // Everything, newest first: what was written now above the commits of
    // March, and the later commit above the earlier one.
    let all = output(data.path(), &["find"]);
    let at = |text: &str| all.find(text).unwrap_or_else(|| panic!("{text} is missing:\n{all}"));
    assert!(at("A finding of another project.") < at("A pitfall of this month."), "{all}");
    assert!(at("A pitfall of this month.") < at("the second thing"), "{all}");
    assert!(at("the second thing") < at("the first thing"), "{all}");
    // No word, so no document is an answer.
    assert!(!all.contains("Documents"), "{all}");
    assert!(all.contains("(Any [id] above reads whole with `rigger event <id>`.)"), "{all}");

    // Several kinds at once, in one project: the question the ritual asks.
    let mine = output(data.path(), &["find", "--project", "proj", "--kind", "finding", "--kind", "pitfall"]);
    assert!(mine.contains("A finding of this month.") && mine.contains("A pitfall of this month."), "{mine}");
    assert!(
        !mine.contains("A decision") && !mine.contains("another project") && !mine.contains("second thing"),
        "{mine}"
    );

    // A day, or a span back from today: the commits of March fall before both.
    for since in ["30d", "2026-03-02"] {
        let recent = output(data.path(), &["find", "--project", "proj", "--since", since]);
        assert!(recent.contains("A decision of this month."), "--since {since}: {recent}");
        assert!(
            !recent.contains("the first thing") && !recent.contains("the second thing"),
            "--since {since}: {recent}"
        );
    }
    let whole_day = output(data.path(), &["find", "--project", "proj", "--kind", "change", "--since", "2026-03-01"]);
    assert!(whole_day.contains("the first thing") && whole_day.contains("the second thing"), "{whole_day}");
    // And a word narrowed by a day leaves out what matched before it.
    let worded = output(data.path(), &["find", "thing", "--since", "2026-03-02"]);
    assert!(worded.contains("Nothing matches \"thing\" since 2026-03-02."), "{worded}");

    // A word of blanks is no word, rather than a query FTS5 cannot parse.
    let blank = output(data.path(), &["find", "  ", "--project", "other"]);
    assert!(blank.contains("A finding of another project."), "{blank}");

    // Each line carries the id that reads it whole.
    let out = rigger(data.path()).args(["--json", "find", "--project", "other"]).assert().success();
    let hits: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let id = hits["events"][0]["id"].as_i64().unwrap();
    assert_eq!(hits["documents"], serde_json::json!([]), "{hits}");
    assert!(output(data.path(), &["find", "--project", "other"]).contains(&format!("[{id}] A finding of another project.")));
    assert!(output(data.path(), &["event", &id.to_string()]).contains("A finding of another project."));

    let none = output(data.path(), &["find", "--project", "other", "--kind", "pitfall"]);
    assert_eq!(none.trim(), "Nothing is recorded in other, among pitfall events.");
}

#[test]
fn a_day_to_read_from_that_is_not_one_is_refused() {
    let data = tempfile::tempdir().unwrap();
    two_releases_one_day(data.path());
    for wrong in ["last month", "+3d", "2026-02-30"] {
        rigger(data.path())
            .args(["find", "--since", wrong])
            .assert()
            .failure()
            .stderr(predicate::str::contains("is not a day to read from"));
    }
}

/// A change read out of git names its commit, so that the diff is one
/// command away - the case of a neighbour's breaking change the queue says
/// to take up, read by the id the queue printed.
#[test]
fn a_change_read_from_git_names_its_commit() {
    let data = tempfile::tempdir().unwrap();
    let root = two_releases_one_day(data.path());
    let head = Command::new("git").args(["rev-parse", "HEAD"]).current_dir(&root).output().unwrap();
    let hash = String::from_utf8(head.stdout).unwrap().trim().to_string();

    let out = rigger(data.path())
        .args(["--json", "find", "--kind", "change", "--limit", "1"])
        .assert()
        .success();
    let hits: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let event = &hits["events"][0];
    assert_eq!(event["commit_hash"], hash.as_str(), "{hits}");
    let id = event["id"].as_i64().unwrap().to_string();

    rigger(data.path())
        .args(["event", &id])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("from the commit {}\n", &hash[..7])).and(predicate::str::contains("the second thing")));
    let out = rigger(data.path()).args(["event", &id, "--json"]).assert().success();
    let read: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(read["event"]["commit_hash"], hash.as_str(), "{read}");
}

/// A project with a hub, whose files have prose in them and the record's own
/// lists among the prose.
fn with_prose(data: &Path, name: &str) {
    if !data.join("profiles").exists() {
        rigger(data).arg("init").assert().success();
    }
    let root = data.join(name);
    let hub = data.join(format!("{name}-hub"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(
        hub.join("План.md"),
        format!(
            "# План разработки\n\nA milestone of {name} is agreed a season ahead.\n\n## Ждёт решения владельца\n\n1. Which axis comes first?\n\n\
             ## The core of it\n\nSheets are read before they are drawn.\n\n## v0.2.0 · Charts\n\n- [ ] draw a chart\n"
        ),
    )
    .unwrap();
    std::fs::write(
        hub.join("README.md"),
        format!("# {name}\n\nWhat it is.\n\n## Состояние\n\n- **2026-09-01** — the loader reads sheets\n"),
    )
    .unwrap();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["import", name, "--hub"]).arg(&hub).assert().success();
}

/// The addresses of the prose a search found, each with its project.
fn prose_found(data: &Path, args: &[&str]) -> Vec<(String, String)> {
    let hits = json(data, &[&["find"], args].concat());
    hits["documents"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|doc| doc["kind"] == "prose")
        .map(|doc| (doc["project"].as_str().unwrap().to_string(), doc["slug"].as_str().unwrap().to_string()))
        .collect()
}

/// A phrase of a plan's preface was found with grep over the exported file or
/// not at all. It is found by the address `doc` opens and edits it at.
#[test]
fn a_phrase_of_a_plan_is_found_at_the_address_that_opens_it() {
    let data = tempfile::tempdir().unwrap();
    with_prose(data.path(), "sample");
    with_prose(data.path(), "widget");

    let out = output(data.path(), &["find", "season"]);
    assert!(out.contains("Prose in the hubs' own files\n"), "{out}");
    // The words that matched stand a paragraph below the heading, and are
    // shown all the same.
    assert!(
        out.contains("prose     # План разработки A milestone of sample is agreed a season ahead."),
        "{out}"
    );
    assert!(
        out.contains("rigger doc show sample План.md\n") && out.contains("rigger doc show widget План.md\n"),
        "{out}"
    );
    // A heading has spaces in it, and the command printed can be typed.
    let out = output(data.path(), &["find", "drawn", "--project", "sample"]);
    assert!(out.contains("rigger doc show sample \"План.md#The core of it\"\n"), "{out}");
    assert!(!out.contains("widget"), "{out}");

    let found = prose_found(data.path(), &["drawn", "--project", "widget"]);
    assert_eq!(found, [("widget".to_string(), "План.md#The core of it".to_string())]);
    let text = output(data.path(), &["doc", "show", "widget", &found[0].1]);
    assert!(text.contains("Sheets are read before they are drawn."), "{text}");

    // What is found is what stands there now.
    output(
        data.path(),
        &["doc", "edit", "widget", &found[0].1, "--body", &text.replace("drawn", "painted")],
    );
    assert_eq!(
        prose_found(data.path(), &["drawn"]),
        [("sample".to_string(), "План.md#The core of it".to_string())]
    );
    assert_eq!(prose_found(data.path(), &["painted"]), found);

    // By the words of a heading before the same words in a text.
    output(
        data.path(),
        &[
            "doc",
            "edit",
            "sample",
            "README.md",
            "--body",
            "# sample\n\nWhat it is, and the core of the loader in it.",
        ],
    );
    let found = prose_found(data.path(), &["core", "--project", "sample"]);
    let addresses: Vec<&str> = found.iter().map(|(_, address)| address.as_str()).collect();
    assert_eq!(addresses, ["План.md#The core of it", "README.md"]);
}

/// Beside the events and the documents, and only where they are asked for.
#[test]
fn prose_stands_after_the_documents_and_is_no_event() {
    let data = tempfile::tempdir().unwrap();
    with_prose(data.path(), "sample");
    rigger(data.path())
        .args(["note", "sample", "The season has thirteen weeks.", "--kind", "decision"])
        .assert()
        .success();
    rigger(data.path())
        .args(["doc", "add", "sample", "Vision", "--kind", "vision", "--body", "# Vision\n\nA season is short."])
        .assert()
        .success();
    let out = output(data.path(), &["find", "season"]);
    let places: Vec<usize> = [
        "thirteen weeks",
        "\nDocuments\n",
        "A season is short.",
        "\nProse in the hubs' own files\n",
        "agreed a season",
    ]
    .iter()
    .map(|words| out.find(words).unwrap_or_else(|| panic!("{words}: {out}")))
    .collect();
    assert!(places.is_sorted(), "{out}");
    let hits = json(data.path(), &["find", "season"]);
    let kinds: Vec<&str> = hits["documents"].as_array().unwrap().iter().map(|doc| doc["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["vision", "prose"], "{hits}");

    assert!(prose_found(data.path(), &["season", "--kind", "decision"]).is_empty());
    assert!(
        prose_found(data.path(), &["--project", "sample"]).is_empty(),
        "with no word there is nothing to match"
    );
    // A list cut short says so by itself.
    let cut = output(data.path(), &["find", "sheets OR season", "--limit", "1"]);
    assert_eq!(cut.matches("(1 shown; --limit for more)").count(), 3, "{cut}");
    // A query the index cannot parse is a phrase to the prose as well.
    let read_as = output(data.path(), &["find", "agreed a season AND"]);
    assert!(read_as.contains("read as the phrase"), "{read_as}");
}

/// The rows of the prose hold the questions and the state lines as the last
/// import read them. An answered question must not come back as a line of the
/// plan, and a state line recorded since must be found.
#[test]
fn the_lists_among_the_prose_are_searched_as_they_stand_now() {
    let data = tempfile::tempdir().unwrap();
    with_prose(data.path(), "sample");
    let hits = json(data.path(), &["find", "axis"]);
    let events: Vec<&str> = hits["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(events, ["question"], "{hits}");
    assert_eq!(hits["documents"], serde_json::json!([]), "a question was found as prose: {hits}");
    let id = hits["events"][0]["id"].as_i64().unwrap().to_string();
    output(data.path(), &["resolve", &id, "The one with the dates."]);
    assert!(prose_found(data.path(), &["axis"]).is_empty(), "an answered question was found in the plan");

    // The line that stands for the questions is rigger's, and is in the plan
    // of every project that asks any.
    for word in ["resolve", "\"open questions\""] {
        assert!(prose_found(data.path(), &[word]).is_empty(), "{word} found the mark");
    }

    let state = ("sample".to_string(), "README.md#Состояние".to_string());
    assert_eq!(prose_found(data.path(), &["loader"]), std::slice::from_ref(&state));
    output(data.path(), &["note", "sample", "--kind", "state", "the chart has a legend"]);
    assert_eq!(prose_found(data.path(), &["legend"]), [state]);
}

/// `--since` narrows the prose by the day a piece last changed. One whose day
/// the record does not know cannot be placed, and the answer says there was
/// one rather than that nothing matched.
#[test]
fn a_day_narrows_the_prose_by_when_it_changed() {
    let data = tempfile::tempdir().unwrap();
    with_prose(data.path(), "sample");
    let whole = json(data.path(), &["find", "season"]);
    assert_eq!(whole["documents"][0]["updated_at"], serde_json::Value::Null, "{whole}");
    assert_eq!(whole["undated"], 0, "nothing was left out: {whole}");
    let out = output(data.path(), &["find", "season"]);
    assert!(out.contains("sample       unknown     prose     "), "{out}");
    assert!(!out.contains("left out"), "{out}");

    let recent = json(data.path(), &["find", "season", "--since", "30d"]);
    assert_eq!(
        (&recent["documents"], &recent["undated"]),
        (&serde_json::json!([]), &serde_json::json!(1)),
        "{recent}"
    );
    let out = output(data.path(), &["find", "season", "--since", "30d"]);
    assert!(
        out.contains("Nothing matches") && out.contains("`--since` left out 1 matching piece of prose"),
        "{out}"
    );

    output(
        data.path(),
        &[
            "doc",
            "edit",
            "sample",
            "План.md",
            "--body",
            "# План разработки\n\nA milestone is agreed a season behind.",
        ],
    );
    let recent = json(data.path(), &["find", "season", "--since", "2d"]);
    assert_eq!(recent["documents"][0]["slug"], "План.md", "{recent}");
    assert_eq!(recent["undated"], 0, "{recent}");
    let day = jiff::ZonedDateTime::now().date();
    let out = output(data.path(), &["find", "season", "--since", "2d"]);
    assert!(out.contains(&format!("sample       {day}  prose     ")), "{out}");

    let record = rusqlite::Connection::open(data.path().join("profiles/line/rigger.db")).unwrap();
    record.execute("UPDATE hub_prose SET updated_at = '2025-12-01T10:00:00Z'", []).unwrap();
    let old = json(data.path(), &["find", "season", "--since", "2025-12-02"]);
    assert_eq!((&old["documents"], &old["undated"]), (&serde_json::json!([]), &serde_json::json!(0)), "{old}");
    // The whole of the day asked for is in.
    let old = json(data.path(), &["find", "season", "--since", "2025-12-01"]);
    assert_eq!(old["documents"][0]["slug"], "План.md", "{old}");
}

/// A project with a few events about one thing, and the vision of it.
fn about_sheets(data: &Path) {
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    let note = |text: &str, kind: &str| {
        output(data, &["note", "sample", text, "--kind", kind]);
    };
    note("Публичный репозиторий открыт.\n\nПод ним стоит лицензия.", "decision");
    note("The packet keeps its budget.", "finding");
    note("Три темы разложены по версиям.", "finding");
}

#[test]
fn a_word_is_found_whatever_its_ending() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    about_sheets(data);
    for (typed, said) in [
        ("публичным", "Публичный"),
        ("репозитории", "репозиторий"),
        ("тема", "темы"),
        ("budgets", "budget"),
        ("версия тем", "Три темы"),
    ] {
        let found = output(data, &["find", typed]);
        assert!(found.contains(said) && !found.contains("Nothing"), "{typed}: {found}");
    }
    assert!(output(data, &["find", "температура"]).starts_with("Nothing matches"));
}

#[test]
fn the_nearest_says_what_it_lacks() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    about_sheets(data);
    let found = output(data, &["find", "packet budget telescope"]);
    assert!(
        found.starts_with("Nothing matches \"packet budget telescope\".\nNothing at all says telescope.\nThe nearest say 2 of the 3 words:\n"),
        "{found}"
    );
    assert!(found.contains("The packet keeps its budget."), "{found}");
    // Each of the words is said, and nowhere together.
    let found = json(data, &["find", "packet репозиторий"]);
    assert_eq!(found["nearest"], serde_json::json!({ "said": 1, "of": 2, "unknown": [] }));
    assert_eq!(found["events"].as_array().unwrap().len(), 2);
    // One word of four is about something else.
    let found = json(data, &["find", "packet telescope zeppelin quasar"]);
    assert_eq!(found["events"], serde_json::json!([]));
    assert_eq!(found["nearest"]["unknown"], serde_json::json!(["telescope", "zeppelin", "quasar"]));
}

#[test]
fn a_projects_name_among_the_words_is_the_project() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    about_sheets(data);
    let found = output(data, &["find", "sample", "budget"]);
    assert!(found.starts_with("(read as `rigger find budget --project sample`"), "{found}");
    assert!(found.contains("The packet keeps its budget."), "{found}");
    // Said by an event, it is a word like any other.
    output(data, &["note", "sample", "The sample has a budget of its own.", "--kind", "finding"]);
    let found = output(data, &["find", "sample", "budget"]);
    assert!(!found.contains("read as") && found.contains("of its own"), "{found}");
}

#[test]
fn a_number_is_what_it_numbers() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    about_sheets(data);
    output(data, &["version", "add", "sample", "v0.2.0", "--title", "Charts", "--task", "name the axis"]);
    assert_eq!(
        output(data, &["find", "[1]"]),
        "Event 1 of sample is decision: `rigger event 1` reads it whole.\nTask 1 of sample is new: name the axis\n"
    );
    assert!(output(data, &["find", "9000"]).starts_with("Nothing matches"));
}

#[test]
fn what_is_found_is_read_whole_at_once() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    about_sheets(data);
    rigger(data)
        .args(["doc", "add", "sample", "Vision", "--kind", "vision", "--body", "-"])
        .write_stdin("# Vision\n\nAnyone reads a sheet.\n\n## Licence\n\nУ публичного кода своя лицензия.\n")
        .assert()
        .success();
    let found = output(data, &["find", "публичная", "лицензия", "--whole"]);
    assert!(
        found.starts_with("[1] decision · sample · ") && found.contains("\n\nПубличный репозиторий открыт.\n\nПод ним стоит лицензия.\n"),
        "{found}"
    );
    assert!(
        found.contains("\nsample · rigger doc show sample vision\n\n# Vision\n\n## Licence\n\nУ публичного кода своя лицензия.\n"),
        "{found}"
    );
    assert!(!found.contains("Anyone reads"), "{found}");
    // Without a word, the newest are read the same way.
    let newest = output(data, &["find", "--project", "sample", "--limit", "1", "--whole"]);
    assert!(newest.contains("\n\nТри темы разложены по версиям.\n"), "{newest}");
}
