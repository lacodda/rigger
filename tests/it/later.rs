//! What waits outside the plan: milestones, events and a reserve.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{commit, git, json, output, refusal, rigger};

/// A repository recorded as `sample`, with v0.1.0 out.
fn project(data: &Path) -> PathBuf {
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet"]);
    commit(&root, "a.txt", "feat: begin");
    git(&root, &["tag", "v0.1.0"]);
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["sync", "sample"]).assert().success();
    root
}

fn run(data: &Path, args: &[&str]) {
    rigger(data).args(args).assert().success();
}

fn keep(data: &Path, kind: &str, title: &str, task: &str) -> String {
    let kept = json(data, &["later", "add", "sample", title, "--kind", kind, "--task", task]);
    kept["later"]["id"].to_string()
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// What waits, as kind and title.
fn waiting(data: &Path) -> Vec<(String, String)> {
    let shown = json(data, &["later", "list", "sample"]);
    match shown["projects"].get(0) {
        Some(project) => project["later"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| (text(&one["kind"]), text(&one["title"])))
            .collect(),
        None => Vec::new(),
    }
}

fn plan(data: &Path) -> Vec<(String, String)> {
    let shown = json(data, &["version", "list", "sample"]);
    let versions = shown["versions"].as_array().unwrap();
    versions.iter().map(|v| (text(&v["version"]), text(&v["title"]))).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn what_waits_is_in_no_plan_and_in_no_count() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    run(data, &["version", "add", "sample", "--title", "Search", "--task", "an index"]);
    keep(data, "candidate", "The window", "a frame");
    keep(data, "event", "Going public", "the announcement");
    let reserve = keep(data, "reserve", "Small things", "a shortcut");
    // Under the same title it is the same thing, and grows.
    assert_eq!(keep(data, "reserve", "Small things", "a sound"), reserve);
    assert_eq!(keep(data, "reserve", "Small things", "a sound"), reserve);

    assert_eq!(
        waiting(data),
        pairs(&[("candidate", "The window"), ("event", "Going public"), ("reserve", "Small things")])
    );
    assert_eq!(plan(data), pairs(&[("v0.2.0", "Search")]));
    let packet = output(data, &["context", "sample"]);
    assert!(
        packet.contains("1 version planned, 1 task open\nLater: 1 candidate, 1 event, 2 tasks in reserve\n"),
        "{packet}"
    );
    assert!(output(data, &["show", "sample"]).contains("Later: 1 candidate, 1 event, 2 tasks in reserve"));
    let list = output(data, &["version", "list", "sample"]);
    assert!(list.contains("Later, with no place in the order"), "{list}");
    assert_eq!(
        json(data, &["later", "list", "--kind", "event"])["projects"][0]["later"][0]["title"],
        "Going public"
    );
    assert!(output(data, &["doctor"]).contains("tasks:     5"));
}

#[test]
fn a_version_nobody_began_can_wait_and_come_back() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    for (version, title) in [("v0.2.0", "Search"), ("v1.0.0", "By itself"), ("v2.0.0", "The window"), ("v3.0.0", "The phone")] {
        run(data, &["version", "add", "sample", version, "--title", title, "--task", title]);
    }
    run(
        data,
        &[
            "milestone",
            "set",
            "sample",
            "v2.0.0",
            "--promise",
            "A day in one window",
            "--condition",
            "It opens",
        ],
    );
    let task = json(data, &["version", "show", "sample", "v2.0.0"])["tasks"][0]["id"].clone();
    run(data, &["theme", "set", "The frame", &task.to_string()]);

    run(data, &["later", "put", "sample", "v2.0.0", "--kind", "candidate"]);
    // The number is free, and what stood behind it closed ranks.
    assert_eq!(plan(data), pairs(&[("v0.2.0", "Search"), ("v1.0.0", "By itself"), ("v2.0.0", "The phone")]));
    let kept = json(data, &["later", "list", "sample"])["projects"][0]["later"][0].clone();
    assert_eq!(
        (text(&kept["promise"]), text(&kept["conditions"][0]["text"])),
        ("A day in one window".into(), "It opens".into())
    );
    assert_eq!(
        (&kept["tasks"][0]["id"], text(&kept["tasks"][0]["theme"]["title"])),
        (&task, "The frame".into())
    );

    let back = json(data, &["later", "plan", &kept["id"].to_string()]);
    assert_eq!((text(&back["version"]), &back["added"]), ("v3.0.0".into(), &Value::Bool(true)));
    let shown = json(data, &["version", "show", "sample", "v3.0.0"]);
    assert_eq!(shown["milestone"]["promise"], "A day in one window");
    assert_eq!(shown["milestone"]["conditions"][0]["text"], "It opens");
    assert_eq!(
        (&shown["tasks"][0]["id"], text(&shown["tasks"][0]["theme"]["title"])),
        (&task, "The frame".into())
    );
    assert_eq!(waiting(data), Vec::new());

    // What has been begun does not wait, and neither does what went out.
    run(data, &["task", "status", &task.to_string(), "done"]);
    assert!(refusal(data, &["later", "put", "sample", "v3.0.0", "--kind", "candidate"]).contains("work done"));
    assert!(refusal(data, &["later", "put", "sample", "v0.1.0", "--kind", "reserve"]).contains("has shipped"));
}

#[test]
fn a_reserve_fills_versions_and_an_event_happens() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    run(data, &["version", "add", "sample", "--title", "Search", "--task", "an index"]);
    let reserve = keep(data, "reserve", "Small things", "a shortcut");
    let event = keep(data, "event", "Going public", "the announcement");
    let candidate = keep(data, "candidate", "The window", "a frame");

    run(data, &["later", "plan", &reserve, "--into", "v0.2.0"]);
    let shown = json(data, &["version", "show", "sample", "v0.2.0"]);
    let titles: Vec<String> = shown["tasks"].as_array().unwrap().iter().map(|t| text(&t["title"])).collect();
    assert_eq!((text(&shown["title"]), titles), ("Search".into(), vec!["an index".into(), "a shortcut".into()]));

    assert!(refusal(data, &["later", "done", &candidate]).contains("no event"));
    assert_eq!(json(data, &["later", "done", &event])["tasks"], 1);
    assert!(refusal(data, &["later", "drop", &event]).contains("happened"));
    assert!(refusal(data, &["later", "plan", &event]).contains("happened already"));
    run(data, &["later", "drop", &candidate]);
    assert_eq!(waiting(data), Vec::new());
    // What happened is over, so its title is free for the next time.
    assert_ne!(keep(data, "event", "Going public", "again"), event);
}

#[test]
fn candidates_stand_in_the_order_the_owner_gives_them() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    for title in ["A", "B", "C"] {
        keep(data, "candidate", title, title);
    }
    let event = keep(data, "event", "Between", "it");
    let id = |title: &str| {
        let shown = json(data, &["later", "list", "sample"]);
        let later = shown["projects"][0]["later"].as_array().unwrap().clone();
        later.iter().find(|one| one["title"] == title).unwrap()["id"].to_string()
    };
    let order = |shown: &Value| -> Vec<String> { shown["order"].as_array().unwrap().iter().map(|one| text(&one["title"])).collect() };
    assert_eq!(order(&json(data, &["later", "move", &id("C"), "1"])), ["C", "A", "B"]);
    assert_eq!(order(&json(data, &["later", "move", &id("C"), "9"])), ["A", "B", "C"]);
    assert_eq!(order(&json(data, &["later", "move", &event, "1"])), ["Between"]);
    rigger(data).args(["later", "move", &event, "0"]).assert().failure();
}

#[test]
fn a_hub_keeps_what_waits_after_the_plan() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let hub = data.join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(
        hub.join("План.md"),
        "# The plan\n\nIn order.\n\n## v0.2.0 · Search\n\n- [ ] an index\n\n## Candidate · The window\n\n> A day in one window\n\n\
         1. [ ] It opens\n\n- **The frame**\n  - [ ] a title bar\n- [x] a sketch\n\n## Event · Going public\n\nWhen it is good.\n",
    )
    .unwrap();
    std::fs::write(hub.join("README.md"), "# Sample\n\n## Event · A heading like any other\n\nProse.\n").unwrap();
    run(data, &["import", "sample", "--hub", hub.to_str().unwrap()]);
    assert_eq!(waiting(data), pairs(&[("candidate", "The window"), ("event", "Going public")]));
    let candidate = json(data, &["later", "list", "sample"])["projects"][0]["later"][0].clone();
    assert_eq!(
        (text(&candidate["promise"]), text(&candidate["conditions"][0]["text"])),
        ("A day in one window".into(), "It opens".into())
    );
    assert_eq!(text(&candidate["tasks"][0]["theme"]["title"]), "The frame");
    assert_eq!(text(&candidate["tasks"][1]["status"]), "done");

    // Written and read again, it changes nothing.
    run(data, &["export", "sample", "--adopt"]);
    let path = hub.join("План.md");
    let written = std::fs::read_to_string(&path).unwrap();
    let ends = "## Candidate · The window\n\n> A day in one window\n\n1. [ ] It opens\n\n- **The frame**\n  - [ ] a title bar\n- [x] a sketch\n\n\
                ## Event · Going public\n\nWhen it is good.\n";
    assert!(written.ends_with(ends), "{written}");
    assert!(
        std::fs::read_to_string(hub.join("README.md"))
            .unwrap()
            .contains("## Event · A heading like any other\n\nProse.\n")
    );
    std::fs::write(&path, format!("{written}\n")).unwrap();
    let read = json(data, &["import", "sample", "--hub", hub.to_str().unwrap()]);
    for count in ["versions_added", "versions_updated", "tasks_added", "tasks_updated", "prose_files"] {
        assert_eq!(read[count], 0, "{count} in {read}");
    }

    // A file from before the milestone got its number does not call it back.
    run(data, &["later", "plan", &candidate["id"].to_string()]);
    std::fs::write(&path, format!("{written}\n\n")).unwrap();
    run(data, &["import", "sample", "--hub", hub.to_str().unwrap()]);
    assert_eq!(waiting(data), pairs(&[("event", "Going public")]));
    assert_eq!(plan(data), pairs(&[("v0.2.0", "Search"), ("v1.0.0", "The window")]));
}

#[test]
fn what_is_written_about_a_version_is_shown_and_goes_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    project(data);
    run(
        data,
        &[
            "version",
            "add",
            "sample",
            "v2.0.0",
            "--title",
            "The window",
            "--notes",
            "First.",
            "--task",
            "it opens",
        ],
    );
    run(
        data,
        &["version", "add", "sample", "v2.0", "--notes", " Begins with a mockup.\nSmall screens too. "],
    );
    let words = "Begins with a mockup.\nSmall screens too.";
    let shown = json(data, &["version", "show", "sample", "v2.0.0"]);
    assert_eq!((text(&shown["title"]), text(&shown["notes"])), ("The window".to_string(), words.to_string()));
    let shown = output(data, &["version", "show", "sample", "v2.0.0"]);
    assert!(shown.contains("The window\n\nBegins with a mockup.\nSmall screens too.\n\n"), "{shown}");
    let packet = output(data, &["context", "sample"]);
    assert!(packet.contains(&format!("The window\n\n{words}\n\n- ")), "{packet}");

    let put = json(data, &["later", "put", "sample", "v2.0.0", "--kind", "candidate"]);
    assert_eq!(text(&put["later"]["notes"]), words);
    let listed = output(data, &["later", "list", "sample"]);
    assert!(listed.contains("            Small screens too.\n"), "{listed}");

    let again = json(data, &["later", "add", "sample", "The window", "--kind", "candidate", "--notes", ""]);
    assert!(again["later"]["notes"].is_null(), "{again}");
    let id = again["later"]["id"].to_string();
    run(data, &["later", "plan", &id]);
    let packet = output(data, &["context", "sample"]);
    assert!(!packet.contains("version show"), "{packet}");
}
