//! The morning of the line: one screen for what goes out, what is red, what
//! comes next and where every project stands.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{commit, git, init, json, output, program, rigger};

fn repository(work: &Path, name: &str) -> PathBuf {
    let root = work.join(name);
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&root, "a.txt", "docs: begin");
    root
}

fn project(data: &Path, work: &Path, name: &str) -> PathBuf {
    let root = repository(work, name);
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    root
}

fn row(found: &Value, project: &str) -> Value {
    let rows = found["projects"].as_array().unwrap();
    rows.iter()
        .find(|row| row["project"] == project)
        .unwrap_or_else(|| panic!("no row of {project}: {found:#}"))
        .clone()
}

#[test]
fn a_record_with_nothing_in_it_says_how_to_begin() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    assert!(output(data.path(), &["today"]).contains("rigger project add"));
}

#[test]
fn a_project_is_one_row_with_how_far_each_line_of_it_got() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let data = data.path();
    init(data);
    let root = project(data, work.path(), "sample");
    project(data, work.path(), "widget");
    git(&root, &["tag", "v0.1.0"]);
    output(data, &["sync"]);
    let plan = |args: &[&str]| output(data, args);
    // Two lines of one theme are one theme, and a line alone is one of its own.
    plan(&[
        "version",
        "add",
        "sample",
        "v0.2.0",
        "--title",
        "Search",
        "--theme",
        "Index",
        "--task",
        "build it",
        "--task",
        "keep it fresh",
    ]);
    plan(&["version", "add", "sample", "v0.2.0", "--task", "a query language"]);
    plan(&["version", "add", "sample", "v1.0.0", "--title", "Finds it", "--task", "ranking"]);
    plan(&[
        "milestone",
        "set",
        "sample",
        "v1.0.0",
        "--promise",
        "finds anything",
        "--condition",
        "a week of use",
    ]);
    plan(&["ask", "sample", "Which day?"]);

    let found = json(data, &["today"]);
    let sample = row(&found, "sample");
    assert_eq!(sample["shipped"]["version"], "v0.1.0");
    let stable = serde_json::json!({ "version": "v0.2.0", "title": "Search", "done": 0, "themes": 2, "conditions": null });
    assert_eq!(sample["stable"], stable);
    assert_eq!(sample["milestone"], serde_json::json!({ "version": "v1.0.0", "title": "Finds it" }));
    assert_eq!(sample["waiting"].as_array().unwrap().len(), 1);
    // Nothing planned and nothing shipped is a row too.
    let widget = row(&found, "widget");
    assert_eq!(
        (&widget["shipped"], &widget["stable"], &widget["milestone"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );

    let turn = |found: &Value| found["next"].as_array().unwrap().iter().find(|turn| turn["project"] == "sample").unwrap()["theme"].clone();
    assert_eq!(turn(&found), serde_json::json!({ "title": "Index", "place": 1, "of": 2 }));

    // A theme done moves the turn to the next one, and the alpha takes the
    // milestone's place in the row.
    let theme = json(data, &["version", "show", "sample", "v0.2.0"])["tasks"][0]["theme"]["id"].to_string();
    plan(&["theme", "close", &theme]);
    plan(&["milestone", "alpha", "sample", "v1.0.0"]);
    let found = json(data, &["today"]);
    let sample = row(&found, "sample");
    assert_eq!((&sample["stable"]["done"], &sample["milestone"]), (&1.into(), &Value::Null));
    assert_eq!(sample["alpha"]["conditions"], serde_json::json!({ "met": 0, "of": 1 }));
    assert_eq!(turn(&found), serde_json::json!({ "title": "a query language", "place": 2, "of": 2 }));
    let said = output(data, &["today"]);
    assert!(said.contains("v0.2.0 1/2") && said.contains("v1.0.0 0/1"), "{said}");
}

#[test]
fn a_version_with_nothing_left_waits_for_its_release_and_is_the_next_turn() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let data = data.path();
    init(data);
    project(data, work.path(), "sample");
    output(data, &["version", "add", "sample", "v0.1.0", "--title", "Search", "--task", "an index"]);
    let task = json(data, &["version", "show", "sample", "v0.1.0"])["tasks"][0]["id"].to_string();
    output(data, &["task", "status", &task, "done"]);

    let found = json(data, &["today"]);
    assert_eq!(row(&found, "sample")["assembled"], serde_json::json!(["v0.1.0"]));
    assert_eq!(found["next"][0]["theme"], Value::Null);
    let said = output(data, &["today"]);
    assert!(said.contains("waits       sample: v0.1.0 for the release, 1 of 2"), "{said}");
    assert!(said.contains("1  sample  v0.1.0 - its release"), "{said}");
}

#[test]
fn a_release_is_on_its_way_until_its_checks_are_done() {
    let data = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    init(data.path());
    let root = repository(work.path(), "sample");
    git(&root, &["remote", "add", "origin", "https://github.com/acme/sample.git"]);
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    let said = work.path().join("said.json");
    let gh = program(
        work.path(),
        "gh",
        &format!("type \"{}\"\nexit /b 0", said.display()),
        &format!("cat '{}'", said.display()),
    );
    let check = |name: &str, conclusion: Value| {
        serde_json::json!({
            "name": name, "status": if conclusion.is_null() { "IN_PROGRESS" } else { "COMPLETED" }, "conclusion": conclusion,
            "startedAt": "2026-12-22T03:00:00Z", "completedAt": null, "detailsUrl": null,
            "checkSuite": { "workflowRun": { "workflow": { "name": "CI" } } },
        })
    };
    let answer = serde_json::json!({ "data": { "r0": { "defaultBranchRef": { "name": "main", "target": {
        "oid": "c0ffee", "messageHeadline": "chore(release): v0.2.0",
        "statusCheckRollup": { "contexts": { "nodes": [check("linux", "SUCCESS".into()), check("windows", Value::Null)] } },
    } } } } });
    std::fs::write(&said, answer.to_string()).unwrap();
    let out = rigger(data.path()).env("RIGGER_GH", &gh).arg("today").assert().success();
    let out = String::from_utf8_lossy(&out.get_output().stdout).into_owned();
    assert!(
        out.contains("on its way  sample v0.2.0 is being checked before its tag, 1 of 2 checks done"),
        "{out}"
    );
}
