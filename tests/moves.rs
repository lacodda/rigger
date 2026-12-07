//! What moves the queue on its own: what one project needs of another.
//!
//! On records built for the purpose, with real manifests: a release of a library
//! that breaks its users moves them up, an order built moves up who asked for it,
//! a stage waiting moves up what it waits on, and each of them is settled by the
//! next release rather than by anybody remembering.

use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::Command as TestCommand;
use serde_json::Value;

fn rigger(data: &Path) -> TestCommand {
    let mut cmd = TestCommand::cargo_bin("rigger").unwrap();
    cmd.env("RIGGER_DATA_DIR", data);
    cmd
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn commit(root: &Path, file: &str, message: &str) {
    std::fs::write(root.join(file), message).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", message]);
}

/// The record's clock is whole seconds, and these tests are about what came
/// after what.
fn tick() {
    std::thread::sleep(std::time::Duration::from_millis(1100));
}

/// A project with a manifest, one release behind it and a stage planned.
fn project(data: &Path, name: &str, manifest: &str) -> PathBuf {
    project_of(data, name, &[("package.json", manifest)])
}

/// A project of the manifests given, by path, with one release behind it and
/// a stage planned.
fn project_of(data: &Path, name: &str, manifests: &[(&str, &str)]) -> PathBuf {
    let root = data.join("repos").join(name);
    for (path, text) in manifests {
        write(&root, path, text);
    }
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&root, "a.txt", "feat: the first thing");
    git(&root, &["tag", "v0.1.0"]);
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data)
        .args(["version", "add", name, "v0.2.0", "--title", "Second", "--task", "a task"])
        .assert()
        .success();
    rigger(data)
        .args(["version", "add", name, "v0.3.0", "--title", "Third", "--task", "a task"])
        .assert()
        .success();
    rigger(data).args(["sync", name]).assert().success();
    tick();
    root
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A release made of a commit that changed the files given.
fn release_of(root: &Path, files: &[&str], message: &str, tag: &str) {
    for file in files {
        write(root, file, message);
    }
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", message]);
    git(root, &["tag", tag]);
    tick();
}

const LIBRARY: &str = r#"{ "name": "widget-ui" }"#;
const APP: &str = r#"{ "name": "app", "private": true, "dependencies": { "widget-ui": "^0.1.0" } }"#;
const LONER: &str = r#"{ "name": "loner", "private": true }"#;

fn queue(data: &Path) -> Value {
    let out = rigger(data).args(["queue", "--json"]).assert().success();
    serde_json::from_slice(&out.get_output().stdout).unwrap()
}

fn entry<'a>(found: &'a Value, name: &str) -> &'a Value {
    found["order"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["project"] == name)
        .unwrap_or_else(|| panic!("{name} is not in the order: {found:#}"))
}

fn text(data: &Path, args: &[&str]) -> String {
    let out = rigger(data).args(args).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

fn release(root: &Path, message: &str, tag: &str) {
    commit(root, &format!("{tag}.txt"), message);
    git(root, &["tag", tag]);
    tick();
}

/// A release that breaks its users moves them up, and only them; nobody needs
/// to do anything but ship to settle it. One that does not break them moves
/// nothing: they take it up in their own turn.
#[test]
fn a_breaking_release_moves_up_who_uses_it() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let library = project(data.path(), "library", LIBRARY);
    let app = project(data.path(), "app", APP);
    project(data.path(), "loner", LONER);

    release(&library, "feat: a new part", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(entry(&found, "app")["reason"], "turn", "an ordinary release moves nothing: {found:#}");

    release(&library, "feat!: change the part", "v0.3.0");
    let found = queue(data.path());
    assert_eq!(found["order"][0]["project"], "app", "{found:#}");
    assert_eq!(entry(&found, "app")["reason"], "moved");
    assert_eq!(entry(&found, "app")["moved"][0]["head"], "library broke what it uses: feat: change the part");
    assert_eq!(entry(&found, "loner")["reason"], "turn", "{found:#}");
    assert!(text(data.path(), &["queue"]).contains("moved up: library broke what it uses"));

    // Putting it back cannot undo this: what it uses has still broken.
    assert!(text(data.path(), &["queue", "back", "app"]).contains("stays moved up"));

    // Its release settles it, and it has spent its turn, not gained one.
    release(&app, "fix: take up the change", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(entry(&found, "app")["reason"], "turn", "{found:#}");
    assert_eq!(entry(&found, "app")["waited"], 0, "{found:#}");
}

/// A breaking release reaches through the packages it changed. A workspace
/// that publishes two packages breaks the users of the one its breaking commit
/// changed, and not the users of the other; what the commit changed beside
/// every package - its docs - reaches nobody. A tie in the record names no
/// package, and is moved by any breaking change, as before.
#[test]
fn a_breaking_release_moves_up_only_who_uses_what_it_changed() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let kit = project_of(
        data.path(),
        "kit",
        &[
            ("package.json", r#"{ "name": "kit", "private": true, "workspaces": ["packages/*"] }"#),
            ("packages/core/package.json", r#"{ "name": "kit-core" }"#),
            ("packages/release/package.json", r#"{ "name": "kit-release" }"#),
            ("packages/release-notes/package.json", r#"{ "name": "kit-release-notes", "private": true }"#),
        ],
    );
    project(
        data.path(),
        "core-user",
        r#"{ "name": "core-user", "private": true, "dependencies": { "kit-core": "^0.1.0" } }"#,
    );
    project(
        data.path(),
        "release-user",
        r#"{ "name": "release-user", "private": true, "dependencies": { "kit-release": "^0.1.0" } }"#,
    );
    project(data.path(), "reader", LONER);
    rigger(data.path())
        .args(["link", "add", "reader", "kit", "--kind", "consumer", "--note", "reads its JSON"])
        .assert()
        .success();

    let uses: Value = serde_json::from_str(&text(data.path(), &["link", "uses", "--json"])).unwrap();
    let directory = |consumer: &str| uses["uses"].as_array().unwrap().iter().find(|u| u["consumer"] == consumer).unwrap()["directory"].clone();
    assert_eq!(directory("core-user"), "packages/core", "{uses:#}");
    assert_eq!(directory("release-user"), "packages/release", "{uses:#}");
    assert!(directory("reader").is_null(), "a tie names no directory: {uses:#}");

    // What reaches whom; when it moves them is the share's to say.
    let asks = |found: &Value, name: &str| entry(found, name)["moved"].as_array().unwrap().len();
    release_of(
        &kit,
        &["packages/release/run.js", "packages/release-notes/notes.js", "docs/release.md"],
        "feat(release)!: run the plan in steps",
        "v0.2.0",
    );
    let found = queue(data.path());
    assert_eq!(asks(&found, "release-user"), 1, "{found:#}");
    assert_eq!(asks(&found, "core-user"), 0, "kit-core did not change: {found:#}");
    assert_eq!(asks(&found, "reader"), 1, "a tie reaches all of it: {found:#}");

    release_of(&kit, &["packages/core/part.js"], "feat(core)!: change the part", "v0.3.0");
    let found = queue(data.path());
    assert_eq!(asks(&found, "core-user"), 1, "{found:#}");
    assert_eq!(
        entry(&found, "core-user")["moved"][0]["head"],
        "kit broke what it uses: feat(core): change the part"
    );
    let release_user = entry(&found, "release-user")["moved"].as_array().unwrap().clone();
    assert_eq!(release_user.len(), 1, "kit-release did not change again: {found:#}");
    assert_eq!(release_user[0]["head"], "kit broke what it uses: feat(release): run the plan in steps");
    assert_eq!(entry(&found, "reader")["moved"].as_array().unwrap().len(), 2, "{found:#}");
}

/// Everything that asks for a project to come first is named, not only the
/// first: a note with nothing to do in it must not hide a release that broke
/// the build. The screen gives the first and counts the rest; the JSON has
/// them all, the owner's word first.
#[test]
fn every_reason_to_come_first_is_named() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let library = project(data.path(), "library", LIBRARY);
    project(data.path(), "app", APP);
    rigger(data.path())
        .args(["queue", "first", "app", "--why", "the owner asked"])
        .assert()
        .success();
    release(&library, "feat!: change the part", "v0.2.0");
    release(&library, "feat!: change it again", "v0.3.0");

    let found = queue(data.path());
    let heads: Vec<&str> = entry(&found, "app")["moved"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["head"].as_str().unwrap())
        .collect();
    assert_eq!(
        heads,
        vec![
            "the owner asked",
            "library broke what it uses: feat: change the part",
            "library broke what it uses: feat: change it again"
        ],
        "{found:#}"
    );
    // The first reason with the id that reads it whole: `rigger event` takes
    // it alone, though the event may be a neighbour's.
    let ids: Vec<i64> = entry(&found, "app")["moved"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_i64().unwrap())
        .collect();
    let said = text(data.path(), &["queue"]);
    assert!(said.contains(&format!("moved up: the owner asked [{}] (and 2 more)", ids[0])), "{said}");

    // Back in its turn, the owner's word is gone, and what broke is still named.
    let said = text(data.path(), &["queue", "back", "app"]);
    assert!(
        said.contains(&format!(
            "app stays moved up: library broke what it uses: feat: change the part [{}] (and 1 more).",
            ids[1]
        )),
        "{said}"
    );
    assert!(text(data.path(), &["event", &ids[1].to_string()]).contains("change the part"));
    let found = queue(data.path());
    assert_eq!(entry(&found, "app")["moved"].as_array().unwrap().len(), 2, "{found:#}");
}

/// Two projects that use each other cannot hand the line back and forth: what
/// a neighbour broke moves a project only once it has waited its share, and
/// until then the projects in their turn that waited longer come first.
#[test]
fn two_projects_that_break_each_other_wait_their_share() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let one = project(data.path(), "one", LONER);
    let two = project(data.path(), "two", LONER);
    let three = project(data.path(), "three", LONER);
    for (consumer, supplier) in [("two", "one"), ("one", "two")] {
        rigger(data.path())
            .args(["link", "add", consumer, supplier, "--kind", "consumer", "--note", "reads its JSON"])
            .assert()
            .success();
    }
    let order = |found: &Value| -> Vec<String> {
        found["order"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["project"].as_str().unwrap().to_string())
            .collect()
    };

    // Two has waited a whole round: one's break moves it.
    release(&one, "feat!: rename a field", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(order(&found)[0], "two", "{found:#}");
    assert_eq!(entry(&found, "two")["reason"], "moved");

    // One has just had its turn: two's break waits for its share, and three,
    // in its turn and waiting longer, comes first.
    release(&two, "feat!: rename another", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(order(&found), vec!["three", "one", "two"], "{found:#}");
    assert_eq!(entry(&found, "one")["reason"], "turn", "{found:#}");
    assert_eq!(entry(&found, "one")["moved"][0]["head"], "two broke what it uses: feat: rename another");
    let said = text(data.path(), &["queue"]);
    assert!(
        said.contains("one  v0.3.0  waited 1 of 2 releases before moving up: two broke what it uses: feat: rename another"),
        "{said}"
    );
    let said = text(data.path(), &["queue", "back", "one"]);
    assert!(
        said.contains("one was not moved up: it is in its turn already - waited 1 of 2 releases"),
        "{said}"
    );

    // One release later it has.
    release(&three, "feat: something else", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(order(&found)[0], "one", "{found:#}");
    assert_eq!(entry(&found, "one")["reason"], "moved", "{found:#}");
}

/// A change that broke something and has not been released has reached nobody.
#[test]
fn a_breaking_change_not_released_moves_nothing() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let library = project(data.path(), "library", LIBRARY);
    project(data.path(), "app", APP);
    commit(&library, "b.txt", "feat!: change the part");
    let found = queue(data.path());
    assert_eq!(entry(&found, "app")["reason"], "turn", "{found:#}");
    assert_eq!(entry(&found, "library")["reason"], "unfinished", "{found:#}");
}

/// A tie in the record counts the same as a manifest: what reads a command's
/// output has no dependency to name.
#[test]
fn a_tie_in_the_record_is_a_use() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let tool = project(data.path(), "tool", LONER);
    project(data.path(), "reader", LONER);
    rigger(data.path())
        .args(["link", "add", "reader", "tool", "--kind", "consumer", "--note", "reads its JSON"])
        .assert()
        .success();

    release(&tool, "feat!: rename a field", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(entry(&found, "reader")["reason"], "moved", "{found:#}");

    let uses: Value = serde_json::from_str(&text(data.path(), &["link", "uses", "--json"])).unwrap();
    assert_eq!(uses["uses"].as_array().unwrap().len(), 1, "seen from both ends, it is one: {uses:#}");
    assert_eq!(uses["uses"][0]["consumer"], "reader");
    assert_eq!(uses["uses"][0]["supplier"], "tool");
    assert_eq!(uses["uses"][0]["note"], "reads its JSON");
}

/// A tie reaches through what it says its project reads: a commit scope it
/// names, or a file changed under a path it names - so a program that runs two
/// commands of another is not moved by a break of a third. A tie whose reading
/// is still to come is moved by nothing until it is said to read; and a
/// reading a version of the project brings waits until that version is out.
#[test]
fn a_tie_is_reached_through_what_it_reads() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let record = project(data.path(), "record", LONER);
    let tie = |consumer: &str, extra: &[&str]| -> String {
        let mut args = vec!["link", "add", consumer, "record", "--kind", "consumer", "--json"];
        args.extend(extra);
        let added: Value = serde_json::from_str(&text(data.path(), &args)).unwrap();
        added["link"]["id"].as_i64().unwrap().to_string()
    };
    project(data.path(), "runner", LONER);
    tie("runner", &["--reads", "version,note"]);
    project(data.path(), "scraper", LONER);
    tie("scraper", &["--reads", "src/line.rs"]);
    project(data.path(), "planner", LONER);
    let planner = tie("planner", &["--waits"]);
    let future = project(data.path(), "future", LONER);
    tie("future@v0.3.0", &[]);
    project(data.path(), "anyone", LONER);
    tie("anyone", &[]);
    let asks = |found: &Value, name: &str| entry(found, name)["moved"].as_array().unwrap().len();

    release_of(&record, &["src/queue.rs"], "feat(queue)!: one order for everything", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(asks(&found, "anyone"), 1, "a tie that names nothing reads all of it: {found:#}");
    for untouched in ["runner", "scraper", "planner", "future"] {
        assert_eq!(asks(&found, untouched), 0, "{untouched}: {found:#}");
    }

    release_of(&record, &["src/line.rs"], "feat(version)!: show the stage whole", "v0.3.0");
    let found = queue(data.path());
    assert_eq!(asks(&found, "runner"), 1, "its scope: {found:#}");
    assert_eq!(
        entry(&found, "runner")["moved"][0]["head"],
        "record broke what it uses: feat(version): show the stage whole"
    );
    assert_eq!(asks(&found, "scraper"), 1, "its file: {found:#}");
    assert_eq!(asks(&found, "planner"), 0, "it reads nothing yet: {found:#}");
    assert_eq!(asks(&found, "future"), 0, "its reading comes with v0.3.0: {found:#}");

    // The reading arrives, and what broke since its last turn reaches it.
    assert!(text(data.path(), &["link", "reads", &planner]).contains("reads all of record"));
    assert_eq!(asks(&queue(data.path()), "planner"), 2);

    // The version that brings the reading goes out; the next break reaches it.
    release(&future, "feat: read the record", "v0.2.0");
    release(&future, "feat: read it whole", "v0.3.0");
    rigger(data.path()).args(["sync", "future"]).assert().success();
    assert_eq!(asks(&queue(data.path()), "future"), 0, "its release took up what came before");
    release_of(&record, &["README.md"], "feat!: a break that names no scope", "v0.4.0");
    let found = queue(data.path());
    assert_eq!(asks(&found, "future"), 1, "{found:#}");
    assert_eq!(asks(&found, "runner"), 2, "no scope may be any scope: {found:#}");
    assert_eq!(asks(&found, "scraper"), 1, "its file did not change: {found:#}");

    let said = text(data.path(), &["link", "uses", "record"]);
    assert!(said.contains("runner uses record [1] - a tie in the record · reads note, version"), "{said}");
    assert!(!said.contains("waits"), "{said}");
}

/// Set aside on purpose, a project stays aside: only the owner's word brings it
/// back. And one that has not released yet has nothing to catch up with.
#[test]
fn a_project_set_aside_is_not_pulled_back() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let library = project(data.path(), "library", LIBRARY);
    project(data.path(), "app", APP);
    rigger(data.path()).args(["priority", "app", "0"]).assert().success();
    release(&library, "feat!: change the part", "v0.2.0");
    let found = queue(data.path());
    assert_eq!(found["left_out"][0]["project"], "app", "{found:#}");
    assert_eq!(found["left_out"][0]["why"], "out");
}

/// An order built moves up who asked for it - once it is released, and not
/// for an order only sorted into the plan, which is a promise and not a part.
#[test]
fn an_order_built_moves_up_who_asked() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let library = project(data.path(), "library", LIBRARY);
    let app = project(data.path(), "app", APP);
    let order = |text: &str| {
        let out = rigger(data.path())
            .args(["wish", "library", text, "--from", "app", "--json"])
            .assert()
            .success();
        let said: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
        said["event"]["id"].as_i64().unwrap().to_string()
    };

    let sorted = order("A slider");
    rigger(data.path()).args(["resolve", "library", &sorted]).assert().success();
    assert_eq!(entry(&queue(data.path()), "app")["reason"], "turn");

    let built = order("A date picker");
    commit(&library, "b.txt", "feat: a date picker");
    assert!(text(data.path(), &["resolve", "library", &built, "--built"]).contains(&format!("Built [{built}]")));
    let found = queue(data.path());
    assert_eq!(entry(&found, "app")["reason"], "turn", "built and not released: {found:#}");

    git(&library, &["tag", "v0.2.0"]);
    tick();
    let found = queue(data.path());
    assert_eq!(entry(&found, "app")["reason"], "moved", "{found:#}");
    assert_eq!(entry(&found, "app")["moved"][0]["head"], "library built what it asked for: A date picker");

    release(&app, "feat: use the date picker", "v0.2.0");
    assert_eq!(entry(&queue(data.path()), "app")["reason"], "turn");

    // What was built for someone else is theirs.
    project(data.path(), "other", APP);
    let out = rigger(data.path())
        .args(["wish", "library", "A chart", "--from", "other", "--json"])
        .assert()
        .success();
    let said: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let id = said["event"]["id"].as_i64().unwrap().to_string();
    rigger(data.path()).args(["resolve", "library", &id, "--built"]).assert().success();
    let found = queue(data.path());
    assert_eq!(
        entry(&found, "other")["moved"][0]["head"],
        "library built what it asked for: A chart",
        "{found:#}"
    );
    assert_eq!(entry(&found, "app")["moved"], serde_json::json!([]), "{found:#}");

    // Only a wish is built.
    let question = rigger(data.path())
        .args(["note", "library", "Which colour?", "--kind", "question", "--json"])
        .assert()
        .success();
    let question: Value = serde_json::from_slice(&question.get_output().stdout).unwrap();
    let id = question["event"]["id"].as_i64().unwrap().to_string();
    rigger(data.path())
        .args(["resolve", "library", &id, "--built"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("only a wish is built"));
}

/// An order usually goes through the plan on its way: sorted when it finds a
/// stage, built when that stage is done. Without the second step, an order that
/// waited its turn in a plan could never move up who asked for it.
#[test]
fn an_order_sorted_into_the_plan_is_built_when_its_stage_is_done() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let library = project(data.path(), "library", LIBRARY);
    project(data.path(), "app", APP);
    let out = rigger(data.path())
        .args(["wish", "library", "A date picker", "--from", "app", "--json"])
        .assert()
        .success();
    let said: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let id = said["event"]["id"].as_i64().unwrap().to_string();

    assert!(text(data.path(), &["resolve", "library", &id]).contains(&format!("Sorted [{id}]")));
    assert_eq!(entry(&queue(data.path()), "app")["reason"], "turn");

    // Sorted once is sorted: only the word that it was built changes it again.
    rigger(data.path())
        .args(["resolve", "library", &id])
        .assert()
        .failure()
        .stderr(predicates::str::contains("only those are resolved"));

    commit(&library, "b.txt", "feat: a date picker");
    assert!(text(data.path(), &["resolve", "library", &id, "--built"]).contains(&format!("Built [{id}]")));
    git(&library, &["tag", "v0.2.0"]);
    tick();
    let found = queue(data.path());
    assert_eq!(entry(&found, "app")["reason"], "moved", "{found:#}");
    assert_eq!(entry(&found, "app")["moved"][0]["head"], "library built what it asked for: A date picker");

    // Built once is built.
    rigger(data.path())
        .args(["resolve", "library", &id, "--built"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("only those are resolved"));
}

/// A stage waiting on a neighbour moves the neighbour up, and says so in its
/// packet; resolving the order settles it, whichever way.
#[test]
fn a_stage_waiting_moves_up_what_it_waits_on() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "app", APP);
    project(data.path(), "library", LIBRARY);
    let before = queue(data.path());
    assert_eq!(before["order"][0]["project"], "app", "the older release comes first: {before:#}");

    // An order alone waits its turn.
    rigger(data.path())
        .args(["wish", "library", "A date picker", "--from", "app"])
        .assert()
        .success();
    assert_eq!(queue(data.path())["order"][0]["project"], "app");

    let out = rigger(data.path())
        .args(["wish", "library", "A reader block", "--from", "app", "--waits", "--json"])
        .assert()
        .success();
    let said: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let id = said["event"]["id"].as_i64().unwrap().to_string();
    let found = queue(data.path());
    assert_eq!(found["order"][0]["project"], "library", "{found:#}");
    assert_eq!(found["order"][0]["moved"][0]["head"], "app waits on it: A reader block");
    let packet = text(data.path(), &["context", "library"]);
    assert!(packet.contains("(app asks, and its stage waits on this) A reader block"), "{packet}");

    rigger(data.path()).args(["resolve", "library", &id, "--built"]).assert().success();
    assert_eq!(queue(data.path())["order"][0]["project"], "app");

    // `--waits` says whose stage: it means nothing without one.
    rigger(data.path()).args(["wish", "library", "Something", "--waits"]).assert().failure();
}

/// `link uses` says what the manifests say.
#[test]
fn what_is_used_is_listed() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    project(data.path(), "library", LIBRARY);
    project(data.path(), "app", APP);
    project(data.path(), "loner", LONER);

    let said = text(data.path(), &["link", "uses"]);
    assert_eq!(said.trim(), "app uses library - widget-ui ^0.1.0");
    assert_eq!(
        text(data.path(), &["link", "uses", "loner"]).trim(),
        "Nothing is drawn on: no manifest names a neighbour's package, and no tie says so."
    );
    assert!(text(data.path(), &["link", "uses", "library"]).contains("app uses library"));
    rigger(data.path()).args(["link", "uses", "no-such"]).assert().failure();
}
