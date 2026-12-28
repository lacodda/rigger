//! `rigger rules`: how the work is done, read from the record.
//!
//! The line's rituals and a project's are two documents, not one glued
//! copy per skill file. These check that both are found, that each is found
//! without the other, and that a project of the profile's own name cannot
//! quietly become the place the line's rituals live.

use std::path::Path;

use predicates::prelude::*;

use crate::common::{output, refusal, rigger};

fn repo(root: &Path, name: &str) {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(root.join("Cargo.toml"), format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n")).unwrap();
}

/// A record with one project, ready for documents.
fn record(data: &Path, work: &Path, name: &str) {
    rigger(data).arg("init").assert().success();
    repo(&work.join(name), name);
    rigger(data)
        .args(["project", "add"])
        .arg(work.join(name))
        .args(["--name", name])
        .assert()
        .success();
}

fn write_rituals(data: &Path, project: &str, title: &str, body: &str) {
    rigger(data)
        .args(["doc", "add", project, title, "--kind", "rituals", "--body", body])
        .assert()
        .success();
}

#[test]
fn the_line_and_the_project_are_printed_together() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    record(data.path(), work.path(), "widget");

    write_rituals(data.path(), "line", "Rituals", "A stage ends in a tag.");
    write_rituals(data.path(), "widget", "Rituals", "Widgets are measured before they are claimed.");

    rigger(data.path())
        .args(["rules", "widget"])
        .assert()
        .success()
        .stdout(predicate::str::contains("A stage ends in a tag.").and(predicate::str::contains("Widgets are measured")));

    // Without a project named, only the line's - a rule of the line is not
    // a rule of some project that happened to be asked about.
    rigger(data.path())
        .arg("rules")
        .assert()
        .success()
        .stdout(predicate::str::contains("A stage ends in a tag.").and(predicate::str::contains("Widgets are measured").not()));
}

#[test]
fn a_project_without_its_own_still_gets_the_lines() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    record(data.path(), work.path(), "widget");
    write_rituals(data.path(), "line", "Rituals", "A stage ends in a tag.");

    rigger(data.path())
        .args(["rules", "widget"])
        .assert()
        .success()
        .stdout(predicate::str::contains("A stage ends in a tag."));
}

#[test]
fn with_nothing_written_the_way_to_write_it_is_the_whole_message() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    record(data.path(), work.path(), "widget");

    rigger(data.path())
        .args(["rules", "widget"])
        .assert()
        .success()
        .stdout(predicate::str::contains("rigger doc add line").and(predicate::str::contains("rigger doc add widget")));
}

/// The address a document lands on comes from its title, and an English
/// title is the only one that makes `rituals` out of itself. A Russian one
/// falls through to a made-up address, an imported one keeps the address
/// the hub gave it, and `--slug` says outright. `rules` asks by kind so
/// that none of that decides whether the rituals of the line are found.
#[test]
fn rituals_are_found_by_kind_not_by_the_address_a_title_happens_to_make() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    record(data.path(), work.path(), "widget");

    rigger(data.path())
        .args([
            "doc",
            "add",
            "line",
            "Ритуалы линейки",
            "--kind",
            "rituals",
            "--slug",
            "how-the-line-works",
            "--body",
            "A stage ends in a tag.",
        ])
        .assert()
        .success();

    // The address is deliberately not the kind: looking the document up by
    // slug would find nothing here, and the rituals of the line would go
    // silently missing from every sitting that asked for them.
    let listed = rigger(data.path()).args(["doc", "list", "line", "--json"]).output().unwrap();
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout).unwrap();
    assert_eq!(listed[0]["slug"], "how-the-line-works");
    assert_eq!(listed[0]["kind"], "rituals");

    rigger(data.path())
        .arg("rules")
        .assert()
        .success()
        .stdout(predicate::str::contains("A stage ends in a tag."));
}

#[test]
fn json_names_both_halves() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    record(data.path(), work.path(), "widget");
    write_rituals(data.path(), "line", "Rituals", "A stage ends in a tag.");

    let out = rigger(data.path()).args(["rules", "widget", "--json"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["line"], "A stage ends in a tag.");
    assert_eq!(v["project"], "widget");
    assert!(v["project_rules"].is_null(), "widget has written none of its own");
}

/// The line's rituals hang off a service project named after the profile.
/// A repository of that name is a collision, and a collision that is
/// guessed around files the rules of a line under one product.
#[test]
fn a_repository_named_after_the_profile_is_refused_rather_than_used() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    record(data.path(), work.path(), "line");

    // `rules` reads, and a repository called `line` is simply not the
    // service project, so nothing of the line is found.
    rigger(data.path())
        .arg("rules")
        .assert()
        .success()
        .stdout(predicate::str::contains("has not written down how the work is done"));
}

/// The line keeps its text against a project of the profile's name, and asked
/// of by that name it is the same one text, not that text twice.
#[test]
fn the_line_asked_of_by_its_name_is_read_once() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    record(data.path(), work.path(), "widget");
    write_rituals(data.path(), "line", "Rituals", "A stage ends in a tag.");
    let named = output(data.path(), &["rules", "line"]);
    assert_eq!(named.matches("A stage ends in a tag.").count(), 1, "{named}");
    assert_eq!(named, output(data.path(), &["rules"]));
}

/// Rules are read at the start of every sitting, so whoever makes them longer
/// than one answer hears of it there and then, and `doctor` keeps saying it.
#[test]
fn rules_that_outgrow_one_answer_are_said_to_their_writer() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let data = data.path();
    record(data, work.path(), "widget");
    write_rituals(data, "line", "Rituals", &"A stage ends in a tag.\n\n".repeat(700));
    let short = output(data, &["doc", "add", "widget", "Rituals", "--kind", "rituals", "--body", "Measure first."]);
    assert!(!short.contains("note:"), "{short}");
    assert!(!output(data, &["doctor"]).contains("rules longer than one answer"));

    let long = "Widgets are measured before they are claimed.\n\n".repeat(400);
    let said = output(data, &["doc", "edit", "widget", "rituals", "--body", &long]);
    assert!(
        said.contains("note: `rigger rules widget` runs to 35 KB and reaches an assistant in 2 answers"),
        "{said}"
    );
    let doctor = output(data, &["doctor"]);
    let listed = doctor.split_once("rules longer than one answer (1):").expect(&doctor).1;
    assert!(listed.trim_start().starts_with("widget ") && listed.contains("35 KB, 2 answers"), "{doctor}");
    // Another kind of text is as long as it is.
    let research = output(data, &["doc", "add", "widget", "Notes", "--kind", "research", "--body", &long]);
    assert!(!research.contains("note:"), "{research}");
}

/// A rule moved into a text of its own, to be read before its own task, is
/// found by the same question as before it moved.
#[test]
fn words_are_asked_of_the_texts_the_rules_send_to() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let data = data.path();
    record(data, work.path(), "widget");
    write_rituals(data, "line", "Rituals", "Before a milestone: `rigger doc show line milestones`.");
    write_rituals(
        data,
        "widget",
        "Rituals",
        "Before an update: `rigger doc show widget parser`, and `rigger doc show widget gone`.",
    );
    for (project, slug, body) in [
        ("line", "milestones", "The alpha lives in its branch."),
        ("widget", "parser", "Read the changelog first.\n\nThen the tests."),
        ("widget", "unnamed", "A changelog nobody sends to."),
    ] {
        output(data, &["doc", "add", project, slug, "--slug", slug, "--body", body]);
    }
    let said = output(data, &["rules", "widget", "changelog"]);
    assert_eq!(said, "Read the changelog first.\n\n(from `rigger doc show widget parser`)\n");
    assert!(output(data, &["rules", "widget", "alpha"]).contains("(from `rigger doc show line milestones`)"));
    // Asked for nothing, the rules are the rules.
    let whole = output(data, &["rules", "widget"]);
    assert!(!whole.contains("Read the changelog first") && !whole.contains("(from "), "{whole}");
    assert!(refusal(data, &["rules", "widget", "zeppelin"]).contains("says nothing of 'zeppelin'"));
}
