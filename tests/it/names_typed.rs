//! A project's name as a person types it: with a slip, as `.`, or not at all.

use std::path::Path;

use crate::common::{init, output, refusal, rigger};

/// Two projects, each a folder with one inside it.
fn line(data: &Path) {
    init(data);
    for name in ["sample", "widget"] {
        let inside = data.join(name).join("src");
        std::fs::create_dir_all(&inside).unwrap();
        crate::common::git(&data.join(name), &["init", "--quiet"]);
        rigger(data).args(["project", "add"]).arg(data.join(name)).assert().success();
    }
}

/// What a command prints when it is run inside a directory.
fn output_in(data: &Path, inside: &str, args: &[&str]) -> String {
    let out = rigger(data).current_dir(data.join(inside)).args(args).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

#[test]
fn a_slip_in_a_name_says_which_was_meant() {
    let data = tempfile::tempdir().unwrap();
    line(data.path());
    for command in [
        vec!["show", "smaple"],
        vec!["project", "show", "smaple"],
        vec!["sync", "smaple"],
        vec!["version", "list", "smaple"],
    ] {
        let said = refusal(data.path(), &command);
        assert_eq!(said.trim(), "error: no project named 'smaple'; did you mean sample?", "{command:?}");
    }
    // Nobody is near it, and nobody is named.
    let said = refusal(data.path(), &["show", "ghost"]);
    assert_eq!(said.trim(), "error: no project named 'ghost'; `rigger project list` lists them");

    output(
        data.path(),
        &["doc", "add", "sample", "Vision", "--kind", "vision", "--slug", "vision", "--body", "Why."],
    );
    let said = refusal(data.path(), &["doc", "show", "sample", "vison"]);
    assert_eq!(said.trim(), "error: sample has no document at 'vison'; did you mean vision?");
}

#[test]
fn the_project_here_needs_no_name() {
    let data = tempfile::tempdir().unwrap();
    line(data.path());
    for command in [vec!["show"], vec!["show", "."], vec!["project", "show", "."]] {
        let said = output_in(data.path(), "widget/src", &command);
        assert!(said.starts_with("widget\n"), "{command:?}: {said}");
    }
    assert!(output_in(data.path(), "sample", &["context"]).starts_with("# sample\n"));
    // `.` stands for a name wherever one is asked for, a neighbour's too.
    let wish = ["wish", "sample", "A quieter log", "--from", "."];
    assert!(output_in(data.path(), "widget", &wish).contains("for sample from widget"));
    assert!(output_in(data.path(), "sample", &["find", "log", "--project", "."]).contains("A quieter log"));

    rigger(data.path())
        .current_dir(data.path())
        .args(["show", "."])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("no project recorded at"));
}

#[test]
fn a_project_typed_for_a_command_is_pointed_to_its_screen() {
    let data = tempfile::tempdir().unwrap();
    line(data.path());
    let said = refusal(data.path(), &["widget"]);
    assert!(said.contains("tip: widget is a project: `rigger show widget`"), "{said}");
    assert!(!said.contains("similar subcommand"), "{said}");
    // Any other word is clap's to explain.
    let said = refusal(data.path(), &["qeue"]);
    assert!(
        said.contains("tip: a similar subcommand exists: 'queue'") && !said.contains("is a project"),
        "{said}"
    );
}

#[test]
fn a_search_is_as_many_words_as_were_typed() {
    let data = tempfile::tempdir().unwrap();
    line(data.path());
    output(
        data.path(),
        &["note", "sample", "The bot answers in the chat it was asked in", "--kind", "decision"],
    );
    output(data.path(), &["note", "sample", "The chat is long", "--kind", "finding"]);
    let found = output(data.path(), &["find", "bot", "--project", "sample", "chat"]);
    assert!(found.contains("The bot answers") && !found.contains("The chat is long"), "{found}");
    output(data.path(), &["task", "new", "Files of rtf open empty", "--id", "ACME-7"]);
    assert!(output(data.path(), &["task", "find", "rtf", "open"]).contains("ACME-7"));

    // What is written down is one argument, and never put together by guess.
    let said = refusal(data.path(), &["wish", "sample", "a", "quieter", "log"]);
    assert!(said.contains("tip: the text is one argument: put it in quotes"), "{said}");
    let said = refusal(data.path(), &["queue", "back", "sample", "log"]);
    assert!(!said.contains("in quotes"), "{said}");
}
