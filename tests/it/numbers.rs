//! The numbers of a plan: given by its order, given up without leaving a gap,
//! and the versions and tasks a release left behind.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{commit, git, json, output, refusal, rigger};

/// A repository recorded as `sample`, whose v0.1.0 and v0.4.0 are tagged.
fn project(data: &Path) -> PathBuf {
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet"]);
    commit(&root, "a.txt", "feat: begin");
    git(&root, &["tag", "v0.1.0"]);
    commit(&root, "b.txt", "feat: go on");
    git(&root, &["tag", "v0.4.0"]);
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["sync", "sample"]).assert().success();
    root
}

fn add(data: &Path, args: &[&str]) -> Value {
    add_to(data, "sample", args)
}

fn add_to(data: &Path, project: &str, args: &[&str]) -> Value {
    json(data, &[&["version", "add", project], args].concat())
}

fn plan(data: &Path) -> Vec<(String, String)> {
    listed(&json(data, &["version", "list", "sample"]))
}

fn listed(shown: &Value) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    shown["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (text(&v["version"]), text(&v["title"])))
        .collect()
}

fn pairs(plan: &[(&str, &str)]) -> Vec<(String, String)> {
    plan.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// Closes every task of a version.
fn finish(data: &Path, version: &str) {
    for task in json(data, &["version", "show", "sample", version])["tasks"].as_array().unwrap() {
        rigger(data).args(["task", "status", &task["id"].to_string(), "done"]).assert().success();
    }
}

/// A version the plan calls shipped with nothing to show for it, as a hub
/// written by hand leaves them.
fn shipped_by_hand(data: &Path, version: &str, task: &str) {
    add(data, &[version, "--task", task]);
    let db = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap();
    db.execute("UPDATE versions SET status = 'shipped', shipped_at = '2026-01-05' WHERE name = ?1", [version])
        .unwrap();
}

#[test]
fn a_version_nobody_numbered_takes_the_next_free_number() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);

    assert_eq!(add(data, &["--title", "Search", "--task", "an index"])["version"], "v0.5.0");
    assert_eq!(add(data, &["--milestone", "--title", "By itself"])["version"], "v1.0.0");
    // The stable line goes on before the milestone, and after what stands
    // behind it once something does.
    assert_eq!(add(data, &["--title", "Export"])["version"], "v0.6.0");
    add(data, &["v1.1.0", "--title", "After"]);
    assert_eq!(add(data, &["--title", "Later"])["version"], "v1.2.0");
    assert_eq!(add(data, &["--milestone", "--title", "The window"])["version"], "v2.0.0");

    // The title is what it is known by: said again, it is the same version.
    let again = add(data, &["--title", "Search", "--task", "a query"]);
    assert_eq!(again["version"], "v0.5.0");
    assert_eq!(again["tasks"].as_array().unwrap().len(), 2);

    assert!(refusal(data, &["version", "add", "sample", "--task", "lost"]).contains("--title"));
}

#[test]
fn a_struck_version_leaves_no_gap() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    for (version, title) in [
        ("v0.5.0", "A"),
        ("v0.5.1", "A patch"),
        ("v0.6.0", "B"),
        ("v1.0.0", "C"),
        ("v1.1.0", "D"),
        ("v3.0.0", "E"),
    ] {
        add(data, &[version, "--title", title, "--task", title]);
    }
    let anchored = json(data, &["version", "show", "sample", "v0.6.0"])["tasks"][0]["id"].clone();

    rigger(data).args(["version", "drop", "sample", "v0.5.1"]).assert().success();
    let left = [("v0.5.0", "A"), ("v0.6.0", "B"), ("v1.0.0", "C"), ("v1.1.0", "D"), ("v2.0.0", "E")];
    assert_eq!(plan(data), pairs(&left));

    let dropped = json(data, &["version", "drop", "sample", "v0.5.0"]);
    assert_eq!((dropped["dropped"].as_str(), dropped["tasks"].as_u64()), (Some("v0.5.0"), Some(1)));
    assert_eq!(listed(&dropped), pairs(&[("v0.5.0", "B"), ("v1.0.0", "C"), ("v1.1.0", "D"), ("v2.0.0", "E")]));
    // The version is the same one under its new number, tasks and all.
    assert_eq!(json(data, &["version", "show", "sample", "v0.5.0"])["tasks"][0]["id"], anchored);

    // Work done is not struck, and neither is what went out.
    finish(data, "v0.5.0");
    assert!(refusal(data, &["version", "drop", "sample", "v0.5.0"]).contains("work done"));
    assert!(refusal(data, &["version", "drop", "sample", "v0.4.0"]).contains("has shipped"));
}

#[test]
fn a_plan_closes_ranks_when_asked() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    for (version, title) in [("v0.3.0", "Passed by"), ("v0.7.0", "A"), ("v0.9.0", "B"), ("v4.0.0", "C"), ("v4.2.0", "D")] {
        add(data, &[version, "--title", title]);
    }
    let said = output(data, &["version", "list", "sample"]);
    assert!(said.contains("`rigger version renumber sample`"), "{said}");

    let shown = json(data, &["version", "renumber", "sample"]);
    // A version the last release has gone past is the next of nothing.
    let closed = [("v0.3.0", "Passed by"), ("v0.5.0", "A"), ("v0.6.0", "B"), ("v1.0.0", "C"), ("v1.1.0", "D")];
    assert_eq!(listed(&shown), pairs(&closed));
    assert_eq!(shown["moved"].as_array().unwrap().len(), 4);
    assert_eq!(json(data, &["version", "renumber", "sample"])["moved"], Value::Array(Vec::new()));
}

#[test]
fn two_versions_waiting_go_out_as_one() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    add(data, &["v0.5.0", "--title", "Search", "--task", "an index"]);
    add(data, &["v0.6.0", "--title", "Export", "--task", "to a sheet", "--task", "to a page"]);
    add(data, &["v0.7.0", "--title", "Themes", "--task", "dark"]);
    finish(data, "v0.5.0");
    finish(data, "v0.6.0");

    let shown = json(
        data,
        &["version", "fold", "sample", "v0.6.0", "--into", "v0.5.0", "--title", "Search and export"],
    );
    assert_eq!(shown["folded"][0]["tasks"], 2);
    assert_eq!(shown["folded"][0]["went_out"], false);
    assert_eq!(listed(&shown), pairs(&[("v0.5.0", "Search and export"), ("v0.6.0", "Themes")]));
    let one = json(data, &["version", "show", "sample"]);
    let titles: Vec<&str> = one["tasks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect();
    assert_eq!((one["version"].as_str(), titles), (Some("v0.5.0"), vec!["an index", "to a sheet", "to a page"]));
}

#[test]
fn a_version_that_went_out_in_another_is_not_asked_for_its_tag() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let root = project(data);
    shipped_by_hand(data, "v0.2.0", "the second");
    shipped_by_hand(data, "v0.3.0", "the third");
    let doctor = json(data, &["doctor"]);
    assert_eq!(doctor["closed_without_a_tag"].as_array().unwrap().len(), 2);
    assert_eq!(doctor["closed_without_a_tag"][0]["next_tag"], "v0.4.0");
    let advice = "rigger version fold sample v0.2.0 v0.3.0 --into v0.4.0";
    assert!(output(data, &["doctor"]).contains(advice));

    // What went out in another's release was nobody's turn: a neighbour has
    // waited one turn less than when it stood as a release of its own.
    let other = data.join("other");
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "--quiet"]);
    rigger(data).args(["project", "add"]).arg(&other).assert().success();
    add_to(data, "other", &["v0.1.0", "--task", "wait"]);
    let waited = || {
        let queue = json(data, &["queue"]);
        let order = queue["order"].as_array().unwrap();
        order.iter().find(|p| p["project"] == "other").unwrap()["waited"].as_u64().unwrap()
    };
    let before = waited();
    rigger(data).args(&advice.split(' ').collect::<Vec<_>>()[1..]).assert().success();
    assert_eq!(json(data, &["doctor"])["closed_without_a_tag"], Value::Array(Vec::new()));
    assert_eq!(waited(), before - 1);
    let shown = json(data, &["version", "show", "sample", "v0.2.0"]);
    let carrier = json(data, &["version", "show", "sample", "v0.4.0"]);
    assert_eq!((shown["status"].as_str(), shown["shipped_in"].as_str()), (Some("shipped"), Some("v0.4.0")));
    assert_eq!(shown["shipped_at"], carrier["shipped_at"]);
    assert!(output(data, &["version", "list", "sample", "--all"]).contains(" in v0.4.0"));

    // A tag of its own, found later, is what a version went out in after all.
    git(&root, &["tag", "v0.3.0", "HEAD~1"]);
    rigger(data).args(["sync", "sample"]).assert().success();
    assert_eq!(json(data, &["version", "show", "sample", "v0.3.0"])["shipped_in"], Value::Null);

    assert!(refusal(data, &["version", "fold", "sample", "v0.1.0", "--into", "v0.4.0"]).contains("release of its own"));
    assert!(refusal(data, &["version", "fold", "sample", "v0.4.0", "--into", "v0.2.0"]).contains("release of its own"));
}

/// What `doctor` advises, `version fold` does: a version the engine tagged and
/// released no further, whose tag is no more, went out in the next one. One it
/// released is advised nothing, whatever git says of its tag.
#[test]
fn a_tag_taken_back_is_no_release_of_its_own() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    for (version, task, more) in [("v0.2.0", "the second", None), ("v0.3.0", "the third", Some("--release"))] {
        add(data, &[version, "--task", task]);
        let said = ["note", "sample", "--kind", "shipped", "--tag", version];
        rigger(data).args(said).args(more).assert().success();
    }
    let doctor = json(data, &["doctor"]);
    let untagged: Vec<(&str, &str)> = doctor["closed_without_a_tag"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["version"].as_str().unwrap(), one["next_tag"].as_str().unwrap_or("-")))
        .collect();
    assert_eq!(untagged, [("v0.3.0", "-"), ("v0.2.0", "v0.4.0")]);
    assert!(refusal(data, &["version", "fold", "sample", "v0.3.0", "--into", "v0.4.0"]).contains("release of its own"));

    rigger(data)
        .args(["version", "fold", "sample", "v0.2.0", "--into", "v0.4.0"])
        .assert()
        .success();
    let shown = json(data, &["version", "show", "sample", "v0.2.0"]);
    assert_eq!((&shown["shipped_in"], &shown["delivery"]), (&Value::from("v0.4.0"), &Value::Null));
}

#[test]
fn a_version_still_open_did_not_go_out_whole() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    add(data, &["v0.3.0", "--title", "Export", "--task", "to a sheet"]);
    let fold = ["version", "fold", "sample", "v0.3.0", "--into", "v0.4.0"];
    assert!(refusal(data, &fold).contains("1 still open"));
    finish(data, "v0.3.0");
    rigger(data).args(fold).assert().success();
    assert_eq!(plan(data), Vec::new());

    add(data, &["v1.0.0", "--task", "the lamp"]);
    add(data, &["v1.1.0", "--task", "the shade"]);
    rigger(data)
        .args(["milestone", "set", "sample", "v1.0.0", "--promise", "Light"])
        .assert()
        .success();
    assert!(refusal(data, &["version", "fold", "sample", "v1.0.0", "--into", "v1.1.0"]).contains("promise"));
    rigger(data)
        .args(["version", "fold", "sample", "v1.1.0", "--into", "v1.0.0"])
        .assert()
        .success();
}

#[test]
fn what_a_release_left_open_is_settled_in_one_go() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    shipped_by_hand(data, "v0.2.0", "the second");
    shipped_by_hand(data, "v0.3.0", "the third");
    for (version, task) in [("v0.1.0", "the first"), ("v0.4.0", "the fourth")] {
        // Put there before the release was read, as a plan would have had it.
        let db = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap();
        db.execute(
            "INSERT INTO tasks (project_id, version_id, title, status, created_at, position)
             SELECT project_id, id, ?2, 'new', '2026-01-01', 0 FROM versions WHERE name = ?1",
            [version, task],
        )
        .unwrap();
    }
    let doctor = json(data, &["doctor"]);
    assert_eq!(
        (doctor["left_open"][0]["versions"].as_u64(), doctor["left_open"][0]["tasks"].as_u64()),
        (Some(4), Some(4))
    );
    assert!(output(data, &["doctor"]).contains("open in versions that shipped (4)"));
    let shown = json(data, &["version", "leftovers"]);
    assert_eq!((shown["tasks"].as_u64(), &shown["settled"]), (Some(4), &Value::Null));

    let turns = || json(data, &["queue"])["order"].clone();
    let before = turns();
    rigger(data)
        .args(["version", "leftovers", "sample", "v0.1.0", "v0.2.0", "--done"])
        .assert()
        .success();
    // Done then, and not today: sorting old lines is nobody's turn.
    let closed: String = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .query_row("SELECT closed_at FROM tasks WHERE title = 'the second'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(closed, "2026-01-05");
    assert_eq!(turns(), before);

    rigger(data).args(["version", "leftovers", "sample", "v0.3.0", "--drop"]).assert().success();
    assert!(refusal(data, &["version", "leftovers", "sample", "--to", "v0.4.0"]).contains("has shipped"));
    assert!(refusal(data, &["version", "leftovers", "sample", "v0.3.0", "--done"]).contains("left nothing open"));
    add(data, &["v0.5.0", "--task", "the fifth"]);
    rigger(data).args(["version", "leftovers", "sample", "--to", "v0.5.0"]).assert().success();
    let next = json(data, &["version", "show", "sample", "v0.5.0"]);
    let titles: Vec<&str> = next["tasks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect();
    assert_eq!(titles, vec!["the fifth", "the fourth"]);
    assert_eq!(json(data, &["version", "leftovers", "sample"])["tasks"], 0);
    assert_eq!(json(data, &["doctor"])["left_open"], Value::Array(Vec::new()));

    // Every project at once is a list, and never a verdict.
    rigger(data).args(["version", "leftovers", "--done"]).assert().failure();
}
