//! Milestones, the alpha beside the stable line, and the versions that wait for
//! their release.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{git, json, output, queue, refusal, rigger};

/// A repository with one commit, recorded as `sample`.
fn project(data: &Path) -> PathBuf {
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet"]);
    std::fs::write(root.join("a.txt"), "a").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "docs: begin"]);
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    root
}

/// Plans a stage of one task, and gives back the task's id.
fn plan(data: &Path, version: &str) -> String {
    let title = format!("Stage {version}");
    let task = format!("the work of {version}");
    let shown = json(data, &["version", "add", "sample", version, "--title", &title, "--task", &task]);
    shown["tasks"][0]["id"].to_string()
}

fn close(data: &Path, task: &str) {
    rigger(data).args(["task", "status", task, "done"]).assert().success();
}

fn context(data: &Path) -> Value {
    json(data, &["context", "sample"])
}

fn versions<'a>(list: &'a Value) -> Vec<&'a str> {
    list.as_array().unwrap().iter().map(|v| v["version"].as_str().unwrap()).collect()
}

#[test]
fn a_milestone_says_what_it_promises_and_when_it_is_ready() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let task = plan(data, "v1.0.0");
    let set = [
        "milestone",
        "set",
        "sample",
        "v1.0.0",
        "--promise",
        "The report is made by itself.",
        "--condition",
    ];
    let shown = json(data, &[&set[..], &["It runs at night", "--condition", "It is read in the morning"]].concat());
    let conditions = shown["milestone"]["conditions"].as_array().unwrap();
    assert_eq!(shown["milestone"]["promise"], "The report is made by itself.");
    assert_eq!(conditions.len(), 2);

    // Said again, a condition is the one there is.
    let again = json(data, &[&set[..], &["It runs at night"]].concat());
    assert_eq!(again["milestone"]["conditions"], shown["milestone"]["conditions"]);

    let packet = output(data, &["context", "sample"]);
    assert!(
        packet.contains("> The report is made by itself.\nReady when:\n- [ ] It runs at night [condition "),
        "{packet}"
    );

    // Its tasks done, it still waits for its conditions - and is not said to
    // be waiting for a tag.
    close(data, &task);
    let now = context(data);
    assert_eq!(now["assembled"], serde_json::json!([]));
    assert_eq!(now["current"]["version"], "v1.0.0");
    let id = |n: usize| conditions[n]["id"].to_string();
    assert_eq!(json(data, &["milestone", "met", &id(0)])["changed"], true);
    assert_eq!(json(data, &["milestone", "met", &id(0)])["changed"], false);
    assert_eq!(context(data)["assembled"], serde_json::json!([]));
    rigger(data).args(["milestone", "met", &id(1)]).assert().success();
    let now = context(data);
    assert_eq!(versions(&now["assembled"]), ["v1.0.0"]);
    assert_eq!(now["current"], Value::Null);

    // Taken back, it is being built again; struck, it is asked for no more.
    rigger(data).args(["milestone", "met", &id(1), "--not"]).assert().success();
    assert_eq!(context(data)["current"]["version"], "v1.0.0");
    rigger(data).args(["milestone", "drop", &id(1)]).assert().success();
    assert_eq!(versions(&context(data)["assembled"]), ["v1.0.0"]);
    refusal(data, &["milestone", "met", &id(1)]);
}

#[test]
fn only_a_major_version_is_a_milestone() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    plan(data, "v0.2.0");
    plan(data, "v1.0.0");
    let said = refusal(data, &["milestone", "set", "sample", "v0.2.0", "--promise", "Everything"]);
    assert!(said.contains("v0.2.0 is not a milestone"), "{said}");
    refusal(data, &["milestone", "alpha", "sample", "v0.2.0"]);
    assert_eq!(json(data, &["version", "show", "sample", "v0.2.0"])["milestone"], Value::Null);

    // With a promise to keep it stays a major version; without one it is free.
    rigger(data)
        .args(["milestone", "set", "sample", "v1.0.0", "--promise", "Everything"])
        .assert()
        .success();
    let said = refusal(data, &["version", "move", "sample", "v1.0.0", "v1.1.0"]);
    assert!(said.contains("a promise to keep"), "{said}");
    rigger(data).args(["version", "move", "sample", "v1.0.0", "v2.0.0"]).assert().success();
    assert_eq!(json(data, &["version", "show", "sample", "v2.0.0"])["milestone"]["promise"], "Everything");
}

/// The alpha is built beside the stable line: neither is the other's next
/// stage, and what goes out next on the stable line is never the milestone.
#[test]
fn an_alpha_stands_beside_the_stable_line() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let small = plan(data, "v0.2.0");
    plan(data, "v1.0.0");
    plan(data, "v1.1.0");
    rigger(data).args(["milestone", "alpha", "sample", "v1.0.0"]).assert().success();

    let now = context(data);
    assert_eq!((&now["current"]["version"], &now["alpha"]["version"]), (&"v0.2.0".into(), &"v1.0.0".into()));
    let packet = output(data, &["context", "sample"]);
    assert!(
        packet.contains("## Alpha, beside the stable line: v1.0.0 · Stage v1.0.0\n- the work of v1.0.0\n"),
        "{packet}"
    );
    let first = &queue(data)["order"][0];
    assert_eq!((&first["version"], &first["alpha"]["version"]), (&"v0.2.0".into(), &"v1.0.0".into()));
    let list = output(data, &["version", "list", "sample"]);
    assert!(list.contains("> v0.2.0") && list.contains("a v1.0.0"), "{list}");
    // A forecast is of the stable line.
    let ahead = json(data, &["queue", "--ahead", "3"]);
    assert_eq!(versions(&ahead["ahead"]), ["v0.2.0", "v1.1.0", "unplanned"]);

    // The stable stage done, the one after it is next, over the milestone.
    close(data, &small);
    let now = context(data);
    assert_eq!((versions(&now["assembled"]), &now["current"]["version"]), (vec!["v0.2.0"], &"v1.1.0".into()));

    // Put back into the order, it comes where its number is.
    rigger(data).args(["milestone", "alpha", "sample", "--off"]).assert().success();
    let now = context(data);
    assert_eq!((&now["current"]["version"], &now["alpha"]), (&"v1.0.0".into(), &Value::Null));

    // Gone out, it is nobody's alpha.
    rigger(data).args(["milestone", "alpha", "sample", "v1.0.0"]).assert().success();
    rigger(data).args(["note", "sample", "--kind", "shipped", "--tag", "v1.0.0"]).assert().success();
    assert_eq!(context(data)["alpha"], Value::Null);
    let said = refusal(data, &["milestone", "alpha", "sample", "v1.0.0"]);
    assert!(said.contains("is out already"), "{said}");
}

/// A project with nothing on its stable line builds its alpha, and has not run
/// out of plan.
#[test]
fn with_nothing_on_the_stable_line_the_turn_is_the_alphas() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let task = plan(data, "v1.0.0");
    rigger(data).args(["milestone", "alpha", "sample", "v1.0.0"]).assert().success();
    let first = &queue(data)["order"][0];
    assert_eq!((&first["version"], &first["alpha"]), (&"v1.0.0".into(), &Value::Null));
    close(data, &task);
    let first = &queue(data)["order"][0];
    assert_eq!(first["unfinished"]["assembled"], "v1.0.0");
}

/// What waits for its release does not stop what comes after it - until as many
/// wait as may.
#[test]
fn as_many_versions_wait_for_a_release_as_may() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let tasks: Vec<String> = ["v0.1.0", "v0.2.0", "v0.3.0"].map(|version| plan(data, version)).into();
    close(data, &tasks[0]);
    let now = context(data);
    assert_eq!((versions(&now["assembled"]), &now["current"]["version"]), (vec!["v0.1.0"], &"v0.2.0".into()));
    let packet = output(data, &["context", "sample"]);
    assert!(packet.contains("Assembled, waiting for its release: v0.1.0 · Stage v0.1.0\n"), "{packet}");
    assert!(!packet.contains("No other version begins"), "{packet}");
    let first = &queue(data)["order"][0];
    // The turn is the release's; what comes after it is told beside it.
    assert_eq!((&first["version"], &first["then"]["version"]), (&"v0.1.0".into(), &"v0.2.0".into()));
    assert!(output(data, &["queue"]).contains("while it goes out: v0.2.0 · Stage v0.2.0"));

    // What a release engine asks for is the one to go out, not the one begun.
    assert_eq!(json(data, &["version", "show", "sample"])["version"], "v0.1.0");

    close(data, &tasks[1]);
    let packet = output(data, &["context", "sample"]);
    assert!(
        packet.contains("No other version begins until one of them is out. Meanwhile, in this order: the release itself"),
        "{packet}"
    );
    let said = output(data, &["queue"]);
    assert!(said.contains("2 versions are assembled and not out, so no other begins"), "{said}");
    assert!(!said.contains("while it goes out"), "{said}");

    // One of them out, there is room again; and the limit is the owner's.
    rigger(data).args(["note", "sample", "--kind", "shipped", "--tag", "v0.1.0"]).assert().success();
    assert!(!output(data, &["context", "sample"]).contains("No other version begins"));
    rigger(data).args(["config", "gap.limit", "1"]).assert().success();
    assert!(output(data, &["context", "sample"]).contains("No other version begins"));
    rigger(data).args(["config", "gap.limit", "0", "--project", "sample"]).assert().success();
    assert!(!output(data, &["context", "sample"]).contains("No other version begins"));
}

/// A hub shows a milestone with its promise and its conditions, and says back
/// what somebody changed there.
#[test]
fn a_hub_keeps_what_a_milestone_promises() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    plan(data, "v1.0.0");
    let set = [
        "milestone",
        "set",
        "sample",
        "v1.0.0",
        "--promise",
        "By itself.",
        "--condition",
        "It runs",
        "--condition",
        "It is read",
    ];
    let shown = json(data, &set);
    rigger(data)
        .args(["milestone", "met", &shown["milestone"]["conditions"][0]["id"].to_string()])
        .assert()
        .success();
    let before = json(data, &["version", "show", "sample"]);

    let hub = data.join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    rigger(data).args(["export", "sample", "--hub"]).arg(&hub).assert().success();
    let written = std::fs::read_to_string(hub.join("План.md")).unwrap();
    let opens = "## v1.0.0 · Stage v1.0.0\n\n> By itself.\n\n1. [x] It runs\n2. [ ] It is read\n\n- [ ] the work of v1.0.0\n";
    assert!(written.contains(opens), "{written}");

    let import = ["import", "sample", "--hub", hub.to_str().unwrap()];
    // Touched but saying the same: the record is what it was.
    std::fs::write(hub.join("План.md"), format!("{written}\n")).unwrap();
    assert_eq!(json(data, &import)["versions_updated"], 0);
    assert_eq!(json(data, &["version", "show", "sample"]), before);

    // An empty box does not take back what the record knows; a full one is news.
    let edited = written.replace("1. [x] It runs", "1. [ ] It runs").replace("2. [ ]", "2. [x]");
    std::fs::write(hub.join("План.md"), edited.replace("> By itself.", "> Without anyone.")).unwrap();
    assert_eq!(json(data, &import)["versions_updated"], 1);
    let after = json(data, &["version", "show", "sample"]);
    assert_eq!(after["milestone"]["promise"], "Without anyone.");
    let met: Vec<bool> = after["milestone"]["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["met_at"].is_string())
        .collect();
    assert_eq!(met, [true, true]);
}
