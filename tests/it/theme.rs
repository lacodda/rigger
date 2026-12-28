//! Themes: which lines of a plan make up one thing, done in one turn.

use std::path::Path;

use serde_json::Value;

use crate::common::{git, json, output, refusal, rigger};

/// A project whose v0.1.0 has the lines `one` to `five`, and their ids.
fn planned(data: &Path) -> Vec<String> {
    let root = data.join("sample");
    std::fs::create_dir_all(root.join(".git")).unwrap();
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    let mut add = vec!["version", "add", "sample", "v0.1.0", "--title", "First light"];
    for line in ["one", "two", "three", "four", "five"] {
        add.extend(["--task", line]);
    }
    let shown = json(data, &add);
    shown["tasks"].as_array().unwrap().iter().map(|t| t["id"].to_string()).collect()
}

fn titles(shown: &Value) -> Vec<&str> {
    shown["tasks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect()
}

/// Every task's theme, by title; a task in none is an empty string.
fn themes(shown: &Value) -> Vec<&str> {
    shown["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["theme"]["title"].as_str().unwrap_or_default())
        .collect()
}

fn hub(data: &Path, name: &str) -> std::path::PathBuf {
    let hub = data.join(name);
    std::fs::create_dir_all(&hub).unwrap();
    hub
}

#[test]
fn a_task_in_no_theme_is_a_theme_of_its_own() {
    let data = tempfile::tempdir().unwrap();
    let ids = planned(data.path());
    assert!(output(data.path(), &["version", "list", "sample"]).contains("5 open of 5 themes"));

    let said = output(data.path(), &["theme", "set", "Reading", &ids[0], &ids[3]]);
    assert!(said.starts_with("Reading [theme ") && said.trim_end().ends_with(": 2 tasks"), "{said}");
    let shown = json(data.path(), &["version", "show", "sample"]);
    // The theme stands where its first line does, its lines together.
    assert_eq!(titles(&shown), ["one", "four", "two", "three", "five"]);
    assert_eq!(themes(&shown), ["Reading", "Reading", "", "", ""]);
    assert_eq!((&shown["themes"], &shown["open_themes"]), (&4.into(), &4.into()));

    // Half of it done leaves it open; all of it, and it is not.
    rigger(data.path()).args(["task", "status", &ids[0], "done"]).assert().success();
    assert_eq!(json(data.path(), &["version", "show", "sample"])["open_themes"], 4);
    rigger(data.path()).args(["task", "status", &ids[3], "done"]).assert().success();
    let shown = json(data.path(), &["version", "show", "sample"]);
    assert_eq!((&shown["themes"], &shown["open_themes"]), (&4.into(), &3.into()));
    assert!(output(data.path(), &["version", "list", "sample"]).contains("3 open of 4 themes"));
}

#[test]
fn a_theme_is_found_again_by_its_title_and_gone_with_its_last_line() {
    let data = tempfile::tempdir().unwrap();
    let ids = planned(data.path());
    let first = json(data.path(), &["theme", "set", "Reading", &ids[0]]);
    let again = json(data.path(), &["theme", "set", " Reading ", &ids[1]]);
    assert_eq!(first["theme"], again["theme"]);
    assert_eq!(themes(&json(data.path(), &["version", "show", "sample"])), ["Reading", "Reading", "", "", ""]);

    let id = first["theme"]["id"].to_string();
    let renamed = json(data.path(), &["theme", "rename", &id, "The reader"]);
    assert_eq!(
        (renamed["was"].as_str(), renamed["theme"]["title"].as_str()),
        (Some("Reading"), Some("The reader"))
    );

    assert_eq!(json(data.path(), &["theme", "clear", &ids[0], &ids[1], &ids[2]])["taken_out"], 2);
    let said = refusal(data.path(), &["theme", "rename", &id, "Anything"]);
    assert!(said.contains(&format!("no theme {id}")), "{said}");
    // A line moved to another theme empties the one it was in, too.
    let old = json(data.path(), &["theme", "set", "Before", &ids[0]])["theme"]["id"].to_string();
    rigger(data.path()).args(["theme", "set", "After", &ids[0]]).assert().success();
    refusal(data.path(), &["theme", "close", &old]);
}

#[test]
fn a_theme_is_closed_whole() {
    let data = tempfile::tempdir().unwrap();
    let ids = planned(data.path());
    let id = json(data.path(), &["theme", "set", "Reading", &ids[0], &ids[1], &ids[2]])["theme"]["id"].to_string();
    rigger(data.path()).args(["task", "status", &ids[0], "done"]).assert().success();
    rigger(data.path()).args(["task", "status", &ids[1], "dropped"]).assert().success();

    let closed = json(data.path(), &["theme", "close", &id]);
    assert_eq!(
        closed["closed"].as_array().unwrap().iter().map(Value::to_string).collect::<Vec<_>>(),
        [ids[2].clone()]
    );
    let shown = json(data.path(), &["version", "show", "sample"]);
    assert_eq!(shown["open_tasks"], 2);
    assert!(output(data.path(), &["theme", "close", &id]).contains("Nothing was open in Reading"));
}

#[test]
fn what_does_not_make_a_theme_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let ids = planned(data.path());
    let next = json(data.path(), &["version", "add", "sample", "v0.2.0", "--task", "later"]);
    let later = next["tasks"][0]["id"].to_string();

    let said = refusal(data.path(), &["theme", "set", "Reading", &ids[0], &later]);
    assert!(said.contains("stands in another version"), "{said}");
    // Refused, it changed nothing: not the line it had read before that one.
    assert_eq!(themes(&json(data.path(), &["version", "show", "sample"])), [""; 5]);

    for title in [" ", "a **bold** one", "two\nlines"] {
        refusal(data.path(), &["theme", "set", title, &ids[0]]);
    }
    let said = refusal(data.path(), &["theme", "set", "Reading", "999"]);
    assert!(said.contains("no task [999]"), "{said}");
    rigger(data.path()).args(["task", "status", &ids[4], "dropped"]).assert().success();
    refusal(data.path(), &["theme", "set", "Reading", &ids[4]]);
}

#[test]
fn a_stage_is_planned_with_its_themes() {
    let data = tempfile::tempdir().unwrap();
    planned(data.path());
    let add = [
        "version",
        "add",
        "sample",
        "v0.2.0",
        "--theme",
        "Export",
        "--task",
        "to a sheet",
        "--task",
        "to a page",
    ];
    let shown = json(data.path(), &add);
    assert_eq!(themes(&shown), ["Export", "Export"]);
    let shown = json(
        data.path(),
        &["version", "add", "sample", "v0.2.0", "--theme", "Export", "--task", "to a letter"],
    );
    assert_eq!(themes(&shown), ["Export", "Export", "Export"]);
    assert_eq!(shown["themes"], 1);
    refusal(data.path(), &["version", "add", "sample", "v0.2.0", "--theme", "Nothing in it"]);
}

/// A hub shows a theme as a bold line with its tasks beneath, and read back
/// the record is what it was.
#[test]
fn a_hub_keeps_the_themes_it_is_given() {
    let data = tempfile::tempdir().unwrap();
    let ids = planned(data.path());
    rigger(data.path()).args(["theme", "set", "Reading", &ids[1], &ids[4]]).assert().success();
    rigger(data.path()).args(["theme", "set", "Writing", &ids[2]]).assert().success();
    let before = json(data.path(), &["version", "show", "sample"]);

    let hub = hub(data.path(), "hub");
    rigger(data.path()).args(["export", "sample", "--hub"]).arg(&hub).assert().success();
    let plan = std::fs::read_to_string(hub.join("План.md")).unwrap();
    let list = "- [ ] one\n- **Reading**\n  - [ ] two\n  - [ ] five\n- **Writing**\n  - [ ] three\n- [ ] four\n";
    assert!(plan.contains(list), "{plan}");

    // A file the record wrote itself is not read back, so somebody adds to it.
    std::fs::write(hub.join("План.md"), plan.replace("- [ ] four\n", "- [ ] four\n- [ ] six\n")).unwrap();
    let read = json(data.path(), &["import", "sample", "--hub", hub.to_str().unwrap()]);
    assert_eq!((&read["tasks_added"], &read["tasks_updated"]), (&1.into(), &0.into()), "{read}");
    let after = json(data.path(), &["version", "show", "sample"]);
    let kept = after["tasks"].as_array().unwrap();
    assert_eq!(kept[..5], before["tasks"].as_array().unwrap()[..]);
}

/// A plan written by hand names its themes the same way; one written before
/// there were themes says nothing of them, which is not a word against them.
#[test]
fn a_plan_written_by_hand_is_read_with_its_themes() {
    let data = tempfile::tempdir().unwrap();
    planned(data.path());
    let hub = hub(data.path(), "hub");
    let plan = "# План\n\n## v0.2.0 · Export\n\n- **Pages**\n  - [ ] the first\n  - [x] the last\n- [ ] alone\n- **Pages**\n  - [ ] the margins\n";
    std::fs::write(hub.join("План.md"), plan).unwrap();
    rigger(data.path()).args(["import", "sample", "--hub"]).arg(&hub).assert().success();
    let shown = json(data.path(), &["version", "show", "sample", "v0.2.0"]);
    assert_eq!(titles(&shown), ["the first", "the last", "the margins", "alone"]);
    assert_eq!(themes(&shown), ["Pages", "Pages", "Pages", ""]);

    let plain = "# План\n\n## v0.2.0 · Export\n\n- [ ] the first\n- [x] the last\n- [ ] the margins\n- [ ] alone\n";
    std::fs::write(hub.join("План.md"), plain).unwrap();
    rigger(data.path()).args(["import", "sample", "--hub"]).arg(&hub).assert().success();
    assert_eq!(
        themes(&json(data.path(), &["version", "show", "sample", "v0.2.0"])),
        ["Pages", "Pages", "Pages", ""]
    );
}

/// The packet groups the open lines by theme, each with its id; a turn of the
/// forecast is a theme.
#[test]
fn the_packet_and_the_forecast_go_by_themes() {
    let data = tempfile::tempdir().unwrap();
    let ids = planned(data.path());
    git(&data.path().join("sample"), &["init", "--quiet"]);
    rigger(data.path())
        .args(["theme", "set", "Reading", &ids[0], &ids[1], &ids[2]])
        .assert()
        .success();
    let packet = output(data.path(), &["context", "sample"]);
    let lines: Vec<&str> = packet.lines().map(|line| line.split(" [t").next().unwrap()).collect();
    assert!(
        lines.join("\n").contains("- **Reading**\n  - one\n  - two\n  - three\n- four\n- five"),
        "{packet}"
    );

    let ahead = json(data.path(), &["queue", "--ahead", "4"]);
    let ships: Vec<bool> = ahead["ahead"].as_array().unwrap().iter().map(|t| t["ships"].as_bool().unwrap()).collect();
    assert_eq!(ships[..3], [false, false, true], "{ahead}");
}

/// The tasks of a version by title, in the order they stand.
fn stands(data: &Path, version: &str) -> Vec<String> {
    titles(&json(data, &["version", "show", "sample", version]))
        .into_iter()
        .map(str::to_string)
        .collect()
}

#[test]
fn a_theme_moves_whole_to_another_version_and_to_its_place_there() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let ids = planned(data);
    output(data, &["theme", "set", "Reading", &ids[0], &ids[3]]);
    output(data, &["version", "add", "sample", "v0.2.0", "--task", "six", "--task", "seven"]);

    // Named by any line of it, a theme comes with the others.
    let said = output(data, &["version", "take", "sample", "v0.2.0", &ids[3], "--at", "2"]);
    assert_eq!(said.trim_end(), "v0.2.0 2 of 3: Reading");
    assert_eq!(stands(data, "v0.2.0"), ["six", "one", "four", "seven"]);
    assert_eq!(stands(data, "v0.1.0"), ["two", "three", "five"]);

    // Several at once stand in the order they are named, and last when no
    // place is given.
    let said = json(data, &["version", "take", "sample", "v0.2.0", &ids[4], &ids[1]]);
    assert_eq!(
        said["taken"],
        serde_json::json!([ids[4].parse::<i64>().unwrap(), ids[1].parse::<i64>().unwrap()])
    );
    assert_eq!(stands(data, "v0.2.0"), ["six", "one", "four", "seven", "five", "two"]);

    // Within one version it is another place, and one past the end is the last.
    output(data, &["version", "take", "sample", "v0.2.0", &ids[0], "--at", "99"]);
    assert_eq!(stands(data, "v0.2.0"), ["six", "seven", "five", "two", "one", "four"]);
    output(data, &["version", "take", "sample", "v0.2.0", &ids[1], "--at", "1"]);
    assert_eq!(stands(data, "v0.2.0"), ["two", "six", "seven", "five", "one", "four"]);
}

#[test]
fn what_is_done_of_a_theme_stays_and_two_of_one_title_become_one() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let ids = planned(data);
    output(data, &["theme", "set", "Reading", &ids[0], &ids[3]]);
    output(data, &["task", "status", &ids[0], "done"]);
    output(data, &["version", "add", "sample", "v0.2.0", "--theme", "Reading", "--task", "six"]);
    output(data, &["version", "add", "sample", "v0.2.0", "--task", "seven"]);

    output(data, &["version", "take", "sample", "v0.2.0", &ids[3], "--at", "2"]);
    assert_eq!(stands(data, "v0.1.0"), ["one", "two", "three", "five"]);
    let shown = json(data, &["version", "show", "sample", "v0.2.0"]);
    assert_eq!(titles(&shown), ["six", "four", "seven"]);
    assert_eq!(themes(&shown), ["Reading", "Reading", ""]);
    assert_eq!(shown["themes"], 2, "two themes of one title in one version: {shown:#}");

    let refused = |args: &[&str], why: &str| {
        let said = refusal(data, args);
        assert!(said.contains(why), "{args:?}: {said}");
    };
    refused(&["version", "take", "sample", "v0.2.0", &ids[0]], "is done, and stays where it is");
    refused(&["version", "take", "sample", "v0.9.0", &ids[1]], "has no version v0.9.0");
    refused(&["version", "take", "sample", "v0.2.0", "999"], "no task [999]");
}

#[test]
fn a_task_in_reserve_is_drawn_into_a_version() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    planned(data);
    output(
        data,
        &[
            "later",
            "add",
            "sample",
            "Small things",
            "--kind",
            "reserve",
            "--task",
            "six",
            "--task",
            "seven",
        ],
    );
    let later = json(data, &["later", "list", "sample"]);
    let six = later["projects"][0]["later"][0]["tasks"][0]["id"].to_string();
    output(data, &["version", "take", "sample", "v0.1.0", &six, "--at", "1"]);
    assert_eq!(stands(data, "v0.1.0"), ["six", "one", "two", "three", "four", "five"]);
    assert_eq!(
        json(data, &["later", "list", "sample"])["projects"][0]["later"][0]["tasks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
