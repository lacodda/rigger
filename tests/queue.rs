//! `rigger queue` on a record built for the purpose.
//!
//! What is under test is the rule and the facts it stands on, not the wording:
//! that git is read before choosing, so a commit nobody synced still counts;
//! that only a closed task or a release settles what is unfinished; that a
//! version assembled holds the line until its tag; that a weight moves the order
//! at once; that what the rule leaves out is named with its reason; and that the
//! MCP tool and the command agree.

use std::path::Path;
use std::process::Command;

use assert_cmd::Command as TestCommand;
use serde_json::Value;

fn rigger(data: &Path) -> TestCommand {
    let mut cmd = TestCommand::cargo_bin("rigger").unwrap();
    cmd.env("RIGGER_DATA_DIR", data);
    cmd
}

fn git(dir: &Path, args: &[&str], at: Option<&str>) {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    if let Some(at) = at {
        cmd.env("GIT_AUTHOR_DATE", at).env("GIT_COMMITTER_DATE", at);
    }
    let out = cmd.output().unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn commit(root: &Path, file: &str, message: &str, at: Option<&str>) {
    std::fs::write(root.join(file), message).unwrap();
    git(root, &["add", "."], at);
    git(root, &["commit", "--quiet", "-m", message], at);
}

/// A project with a plan of the given stages and one release, v0.1.0, made at
/// the moment given: the order of the moments is the order of the turns.
fn project_released(data: &Path, name: &str, stages: &[&str], released: &str) -> std::path::PathBuf {
    let root = data.join(name);
    let hub = data.join("hubs").join(name);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&hub).unwrap();

    let mut plan = String::from("# План\n\n");
    for stage in stages {
        plan.push_str(&format!("## {stage}\n\n- [ ] a task\n\n"));
    }
    std::fs::write(hub.join("План.md"), plan).unwrap();

    git(&root, &["init", "--quiet", "--initial-branch", "main"], None);
    commit(&root, "a.txt", "feat: the first thing", Some(released));
    git(&root, &["tag", "v0.1.0"], Some(released));

    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["import", name, "--hub"]).arg(&hub).assert().success();
    rigger(data).args(["sync", name]).assert().success();
    root
}

fn project(data: &Path, name: &str, stages: &[&str]) -> std::path::PathBuf {
    project_released(data, name, stages, "2026-08-10T12:00:00Z")
}

/// A sitting, opened and closed.
fn sitting(data: &Path, name: &str) {
    rigger(data).args(["session", "start", name]).assert().success();
    rigger(data).args(["session", "end", name]).assert().success();
}

fn queue(data: &Path) -> Value {
    let out = rigger(data).args(["queue", "--json"]).assert().success();
    serde_json::from_slice(&out.get_output().stdout).unwrap()
}

fn text(data: &Path, args: &[&str]) -> String {
    let out = rigger(data).args(args).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

fn order(found: &Value) -> Vec<String> {
    found["order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["project"].as_str().unwrap().to_string())
        .collect()
}

fn init(data: &Path) {
    rigger(data).arg("init").assert().success();
}

/// A change nobody synced still counts, because the queue reads git itself; and
/// it holds the line up however it was made - from a neighbour's sitting, or by
/// a sitting that knew and chose not to tag. With no task closed over it, only
/// a release settles it.
#[test]
fn a_commit_nobody_synced_puts_its_project_first_until_it_is_released() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "aaa", &["v0.2.0 · Second"]);
    let busy = project(data.path(), "busy", &["v0.2.0 · Second"]);

    // Nothing presses yet, and level on everything: the name decides.
    assert_eq!(order(&queue(data.path())), vec!["aaa", "busy"]);
    assert_eq!(queue(data.path())["order"][0]["reason"], "turn");

    commit(&busy, "b.txt", "feat(plugin): generate plugins for a neighbour", None);

    let found = queue(data.path());
    assert_eq!(order(&found), vec!["busy", "aaa"], "{found:#}");
    assert_eq!(found["order"][0]["reason"], "unfinished");
    assert_eq!(found["order"][0]["version"], "v0.2.0");
    assert_eq!(found["order"][0]["unfinished"]["untagged"][0], "feat(plugin): generate plugins for a neighbour");

    let said = text(data.path(), &["queue"]);
    assert!(said.starts_with("Next: busy  v0.2.0 · Second"), "{said}");
    assert!(said.contains("not finished: 1 change since the last release"), "{said}");

    // A sitting that has seen the change does not settle it.
    sitting(data.path(), "busy");
    assert_eq!(queue(data.path())["order"][0]["project"], "busy");

    // The tag does, and that was its turn: the other one is next.
    git(&busy, &["tag", "v0.2.0"], None);
    let found = queue(data.path());
    assert!(found["order"][0]["unfinished"].is_null(), "{found:#}");
    assert_eq!(found["order"][0]["project"], "aaa", "{found:#}");
    assert_eq!(found["order"][0]["waited"], 1, "{found:#}");
}

/// The measure the rule was drawn from: on the real line, a docs commit and a
/// chore commit after a tag sat in two projects with nothing wrong with them.
/// They wait for the next tag without holding anything up.
#[test]
fn docs_and_chores_after_a_tag_are_not_unfinished() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let root = project(data.path(), "alpha", &["v0.2.0 · Second"]);
    commit(&root, "b.txt", "docs: say how it is used", None);
    commit(&root, "c.txt", "chore(deps): take a newer lockfile", None);
    let found = queue(data.path());
    assert_eq!(found["order"][0]["reason"], "turn", "{found:#}");
    assert!(found["order"][0]["unfinished"].is_null(), "{found:#}");

    commit(&root, "d.txt", "fix: load the rows", None);
    let found = queue(data.path());
    assert_eq!(found["order"][0]["reason"], "unfinished", "{found:#}");
    assert_eq!(found["order"][0]["unfinished"]["untagged"].as_array().unwrap().len(), 1, "{found:#}");
}

/// Everything else git can say a repository holds, read from a real one.
#[test]
fn what_a_repository_holds_is_read_from_it() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let root = project(data.path(), "alpha", &["v0.2.0 · Second"]);
    let unfinished = || queue(data.path())["order"][0]["unfinished"].clone();
    assert!(unfinished().is_null());

    std::fs::write(root.join("new.txt"), "new").unwrap();
    assert_eq!(unfinished()["untracked"], 1);
    std::fs::remove_file(root.join("new.txt")).unwrap();

    std::fs::write(root.join("a.txt"), "changed").unwrap();
    assert_eq!(unfinished()["changed"], 1);
    git(&root, &["add", "a.txt"], None);
    assert_eq!(unfinished()["changed"], 1, "staged is still not committed");
    git(&root, &["reset", "--quiet", "--hard"], None);
    assert!(unfinished().is_null());

    // A stash nobody means to finish by the next tag holds nothing up.
    std::fs::write(root.join("a.txt"), "stashed").unwrap();
    git(&root, &["stash", "--quiet"], None);
    assert!(unfinished().is_null(), "a stash stopped the line");
}

/// A repository with a remote: a commit that has not reached it holds the line
/// up, and so does a tag that has not. The fixture's remote is a path, which a
/// scratch record may ask.
#[test]
fn what_has_not_reached_the_remote_is_unfinished() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let root = project(data.path(), "alpha", &["v0.2.0 · Second", "v0.3.0 · Third"]);
    let bare = data.path().join("alpha.git");
    git(
        data.path(),
        &["init", "--quiet", "--bare", "--initial-branch", "main", bare.to_str().unwrap()],
        None,
    );
    git(&root, &["remote", "add", "origin", bare.to_str().unwrap()], None);
    git(&root, &["push", "--quiet", "--set-upstream", "origin", "main", "v0.1.0"], None);
    let unfinished = || queue(data.path())["order"][0]["unfinished"].clone();
    assert!(unfinished().is_null(), "{}", unfinished());

    commit(&root, "b.txt", "docs: a line nobody has pushed", None);
    assert_eq!(unfinished()["unpushed"], 1);
    assert!(text(data.path(), &["queue"]).contains("1 commit not pushed"));
    git(&root, &["push", "--quiet"], None);
    assert!(unfinished().is_null(), "{}", unfinished());

    git(&root, &["tag", "v0.2.0"], None);
    assert_eq!(unfinished()["undelivered"], "v0.2.0: the tag is not on the remote");
    git(&root, &["push", "--quiet", "origin", "v0.2.0"], None);
    assert!(unfinished().is_null(), "{}", unfinished());

    // A release the record knows fell short holds it up as well, and one it
    // knows got out is not asked about again.
    rigger(data.path())
        .args(["note", "alpha", "--kind", "shipped", "--tag", "v0.2.0"])
        .assert()
        .success();
    assert_eq!(unfinished()["undelivered"], "v0.2.0: tag exists, no release");
    rigger(data.path())
        .args(["note", "alpha", "--kind", "shipped", "--tag", "v0.2.0", "--release", "--registry", "npm"])
        .assert()
        .success();
    git(data.path(), &["--git-dir", bare.to_str().unwrap(), "tag", "--delete", "v0.2.0"], None);
    assert!(unfinished().is_null(), "the record's word was asked about again: {}", unfinished());
}

/// The tasks of a version, by id.
fn tasks(data: &Path, name: &str, version: &str) -> Vec<String> {
    let shown: Value = serde_json::from_str(&text(data, &["version", "show", name, version, "--json"])).unwrap();
    shown["tasks"].as_array().unwrap().iter().map(|t| t["id"].to_string()).collect()
}

/// A turn is one theme. A closed task covers what was committed for it, so a
/// version in the middle of its tasks holds nobody up, and its project goes to
/// the back of the line; a change after it is work begun again; and a version
/// with every task closed holds the line until its tag is made.
#[test]
fn a_closed_task_is_a_turn_and_an_assembled_version_waits_for_its_tag() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let busy = project_released(data.path(), "busy", &["v0.2.0 · Second", "v0.3.0 · Third"], "2026-08-01T12:00:00Z");
    project_released(data.path(), "other", &["v0.2.0 · Second"], "2026-08-02T12:00:00Z");
    rigger(data.path())
        .args(["version", "add", "busy", "v0.2.0", "--task", "one more"])
        .assert()
        .success();
    let tasks = tasks(data.path(), "busy", "v0.2.0");
    assert_eq!(tasks.len(), 2);

    commit(&busy, "b.txt", "feat: half of it", Some("2026-08-20T12:00:00Z"));
    assert_eq!(queue(data.path())["order"][0]["reason"], "unfinished");

    // The task closed, the commits after the tag are covered, and it was a turn.
    rigger(data.path()).args(["task", "status", &tasks[0], "done"]).assert().success();
    let found = queue(data.path());
    assert_eq!(order(&found), vec!["other", "busy"], "{found:#}");
    assert_eq!(found["order"][0]["waited"], 1, "{found:#}");
    assert_eq!(found["order"][1]["reason"], "turn", "{found:#}");
    assert_eq!(found["order"][1]["waited"], 0, "{found:#}");
    assert_eq!(found["order"][1]["version"], "v0.2.0", "{found:#}");

    // A fix after it, outside any sitting, is work nothing says is done.
    commit(&busy, "c.txt", "fix: a corner of it", Some("2027-08-21T12:00:00Z"));
    let said = text(data.path(), &["queue"]);
    assert!(said.contains("Next: busy  v0.2.0"), "{said}");
    assert!(said.contains("not finished: 1 change since the last closed task"), "{said}");

    // Every task closed and no tag: the release is what is left of it, and it
    // covers the fix as well.
    rigger(data.path()).args(["task", "status", &tasks[1], "done"]).assert().success();
    rigger(data.path()).args(["sync", "busy"]).assert().success();
    let found = queue(data.path());
    assert_eq!(found["order"][0]["project"], "busy", "{found:#}");
    assert_eq!(found["order"][0]["unfinished"]["assembled"], "v0.2.0", "{found:#}");
    let said = text(data.path(), &["queue"]);
    assert!(said.contains("every task of v0.2.0 is closed and it has no tag"), "{said}");
    git(&busy, &["tag", "v0.2.0"], None);
    let found = queue(data.path());
    assert_eq!(order(&found), vec!["other", "busy"], "{found:#}");
    assert_eq!(found["order"][1]["version"], "v0.3.0", "{found:#}");
}

/// What was committed after a task was closed and before the sitting ended
/// belongs to that task; and a sitting is one turn, however many it closed.
#[test]
fn a_sitting_that_closed_a_task_is_one_turn_and_covers_its_commits() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let busy = project_released(data.path(), "busy", &["v0.2.0 · Second"], "2026-08-01T12:00:00Z");
    project_released(data.path(), "other", &["v0.2.0 · Second"], "2026-08-02T12:00:00Z");
    rigger(data.path())
        .args(["version", "add", "busy", "v0.2.0", "--task", "two", "--task", "three"])
        .assert()
        .success();
    let tasks = tasks(data.path(), "busy", "v0.2.0");

    let pause = || std::thread::sleep(std::time::Duration::from_millis(1100));
    rigger(data.path()).args(["session", "start", "busy"]).assert().success();
    rigger(data.path()).args(["task", "status", &tasks[0], "done"]).assert().success();
    pause();
    rigger(data.path()).args(["task", "status", &tasks[1], "done"]).assert().success();
    pause();
    commit(&busy, "b.txt", "feat: both of them", None);
    pause();
    rigger(data.path()).args(["session", "end", "busy"]).assert().success();

    let found = queue(data.path());
    assert_eq!(order(&found), vec!["other", "busy"], "{found:#}");
    assert!(found["order"][1]["unfinished"].is_null(), "{found:#}");
    assert_eq!(found["order"][0]["waited"], 1, "one sitting, one turn: {found:#}");
}

/// A turn is a release too, whoever made it and however long ago: the order
/// counts turns, not days, and one made by hand moves it like any other.
#[test]
fn the_order_goes_by_turns_since_each_projects_last() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project_released(data.path(), "old", &["v0.2.0 · Second"], "2026-08-01T12:00:00Z");
    project_released(data.path(), "middle", &["v0.2.0 · Second"], "2026-08-02T12:00:00Z");
    let new = project_released(data.path(), "new", &["v0.2.0 · Second", "v0.3.0 · Third"], "2026-08-03T12:00:00Z");

    let found = queue(data.path());
    assert_eq!(order(&found), vec!["old", "middle", "new"], "{found:#}");
    assert_eq!(found["order"][0]["waited"], 2);
    assert_eq!(found["order"][2]["waited"], 0);
    assert!(text(data.path(), &["queue"]).contains("its turn: 2 turns since its last, at weight 2"));

    // A sitting that closed nothing is not a turn.
    sitting(data.path(), "old");
    assert_eq!(order(&queue(data.path())), vec!["old", "middle", "new"]);

    // A release is, and it goes to the back of the line.
    commit(&new, "b.txt", "docs: the release", Some("2026-08-04T12:00:00Z"));
    git(&new, &["tag", "v0.2.0"], Some("2026-08-04T12:00:00Z"));
    let found = queue(data.path());
    assert_eq!(found["order"][0]["waited"], 3, "the release counted for the rest: {found:#}");
    assert_eq!(found["order"][2]["project"], "new", "{found:#}");
}

/// A weight moves the order at once, with nothing to recompute: the same record
/// reads differently. Up, down and a number; 0 leaves the queue; a word that is
/// none of those changes nothing.
#[test]
fn a_weight_moves_the_order_at_once() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project_released(data.path(), "older", &["v0.2.0 · Second"], "2026-08-01T12:00:00Z");
    project_released(data.path(), "newer", &["v0.2.0 · Second"], "2026-08-02T12:00:00Z");
    assert_eq!(order(&queue(data.path())), vec!["older", "newer"]);

    // (1 + 1) * 2 against (0 + 1) * 2, until newer is worth more than that.
    assert!(text(data.path(), &["priority", "newer", "up"]).contains("newer has weight 3"));
    assert_eq!(order(&queue(data.path())), vec!["older", "newer"]);
    assert!(text(data.path(), &["priority", "newer", "5"]).contains("newer has weight 5"));
    assert_eq!(order(&queue(data.path())), vec!["newer", "older"]);
    assert!(text(data.path(), &["priority", "newer", "down"]).contains("newer has weight 4"));
    assert_eq!(order(&queue(data.path())), vec!["newer", "older"]);

    let found: Value = serde_json::from_str(&text(data.path(), &["priority", "--json"])).unwrap();
    assert_eq!(found["weights"][0]["project"], "newer");
    assert_eq!(found["weights"][0]["weight"], 4);
    let said = text(data.path(), &["priority"]);
    assert!(said.contains("4 turns in every 6"), "{said}");
    assert!(said.contains("2 turns in every 6"), "{said}");
    assert!(text(data.path(), &["priority", "newer"]).contains("newer has weight 4"));

    assert!(text(data.path(), &["priority", "newer", "0"]).contains("out of the queue"));
    assert_eq!(order(&queue(data.path())), vec!["older"]);
    assert_eq!(queue(data.path())["left_out"][0]["why"], "out");
    assert!(text(data.path(), &["priority"]).contains("out of the queue"));
    // Down from nothing stays at nothing.
    assert!(text(data.path(), &["priority", "newer", "down"]).contains("out of the queue"));

    rigger(data.path())
        .args(["priority", "newer", "higher"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("not a change of weight"));
    rigger(data.path()).args(["priority", "no-such", "up"]).assert().failure();
}

/// "It cannot wait" holds until its next release settles it, needs nobody to
/// undo it, and can be taken back.
#[test]
fn a_project_put_first_stays_first_until_it_ships() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project_released(data.path(), "older", &["v0.2.0 · Second"], "2026-08-01T12:00:00Z");
    let urgent = project_released(data.path(), "urgent", &["v0.2.0 · Second"], "2026-08-02T12:00:00Z");
    assert_eq!(order(&queue(data.path())), vec!["older", "urgent"]);

    let said = text(data.path(), &["queue", "first", "urgent", "--why", "needed for Monday"]);
    assert!(said.contains("urgent comes first until its next release: needed for Monday"), "{said}");
    let found = queue(data.path());
    assert_eq!(order(&found), vec!["urgent", "older"], "{found:#}");
    assert_eq!(found["order"][0]["reason"], "moved");
    assert_eq!(found["order"][0]["moved"][0]["head"], "needed for Monday");
    assert!(text(data.path(), &["queue"]).contains("moved up: needed for Monday"));

    // `rigger go` opens a sitting before the assistant starts, and sends it here
    // for what moved the project: the sitting must not hide the answer.
    rigger(data.path()).args(["session", "start", "urgent"]).assert().success();
    let found = queue(data.path());
    assert_eq!(found["order"][0]["reason"], "unfinished", "{found:#}");
    assert_eq!(found["order"][0]["moved"][0]["head"], "needed for Monday", "{found:#}");
    let said = text(data.path(), &["queue"]);
    assert!(said.contains("a sitting open since"), "{said}");
    assert!(said.contains("moved up: needed for Monday"), "{said}");
    rigger(data.path()).args(["session", "end", "urgent"]).assert().success();

    // Back in its turn.
    assert!(text(data.path(), &["queue", "back", "urgent"]).contains("urgent is back in its turn."));
    assert_eq!(order(&queue(data.path())), vec!["older", "urgent"]);
    assert!(text(data.path(), &["queue", "back", "urgent"]).contains("was not moved up"));

    // Without a reason, it is the owner's word; a release settles it.
    assert!(text(data.path(), &["queue", "first", "urgent"]).contains("the owner put it first"));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    commit(&urgent, "b.txt", "docs: the release", None);
    git(&urgent, &["tag", "v0.2.0"], None);
    let found = queue(data.path());
    assert_eq!(found["order"][0]["project"], "older", "{found:#}");
    assert_eq!(found["order"][1]["moved"], serde_json::json!([]), "{found:#}");

    // A project with no plan, put first, is asked for all the same.
    rigger(data.path()).args(["priority", "older", "0"]).assert().success();
    assert_eq!(queue(data.path())["left_out"][0]["project"], "older");
    rigger(data.path()).args(["queue", "first", "older"]).assert().success();
    assert_eq!(queue(data.path())["order"][0]["project"], "older");
}

/// What the rule does not consider is named, each with its reason, rather than
/// vanishing from the screen.
#[test]
fn what_is_left_out_is_named_with_its_reason() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "working", &["v0.2.0 · Second"]);
    project(data.path(), "aside", &["v0.2.0 · Second"]);
    project(data.path(), "frozen", &["v0.2.0 · Second"]);
    rigger(data.path()).args(["priority", "aside", "0"]).assert().success();
    let stage = text(data.path(), &["version", "show", "frozen", "--json"]);
    let stage: Value = serde_json::from_str(&stage).unwrap();
    let task = stage["tasks"][0]["id"].as_i64().unwrap().to_string();
    rigger(data.path()).args(["task", "freeze", &task]).assert().success();

    let found = queue(data.path());
    assert_eq!(order(&found), vec!["working"], "{found:#}");
    let aside: Vec<(String, String)> = found["left_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["project"].as_str().unwrap().to_string(), l["why"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(
        aside,
        vec![("aside".to_string(), "out".to_string()), ("frozen".to_string(), "put-down".to_string()),]
    );
    let said = text(data.path(), &["queue"]);
    assert!(said.contains("Left out"), "{said}");
    assert!(said.contains("everything planned is put down"), "{said}");
}

/// A release settles what was said while it was on its way: a blocker, or the
/// owner asking for it first, recorded after its commit and before it got out.
/// Its commit says what is in it, and the release engine's word says when it
/// got out - whether that word comes after the tag is read or before.
#[test]
fn a_release_settles_what_was_said_while_it_was_on_its_way() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let read_first = project(data.path(), "tag-read-first", &["v0.2.0 · Second", "v0.3.0 · Third"]);
    let said_first = project(data.path(), "word-said-first", &["v0.2.0 · Second", "v0.3.0 · Third"]);
    project(data.path(), "other", &["v0.2.0 · Second"]);
    let left_out = |found: &Value| -> Vec<String> {
        found["left_out"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["project"].as_str().unwrap().to_string())
            .collect()
    };
    let moved = |found: &Value, name: &str| -> Value {
        found["order"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["project"] == name)
            .unwrap_or_else(|| panic!("{name} is not in the order: {found:#}"))["moved"]
            .clone()
    };

    // The release commits are made; while their CI runs, the tags are
    // stopped, and the owner asks for one of them first.
    for (root, name) in [(&read_first, "tag-read-first"), (&said_first, "word-said-first")] {
        commit(root, "b.txt", "feat: the second thing", Some("2026-08-20T12:00:00Z"));
        rigger(data.path()).args(["sync", name]).assert().success();
        rigger(data.path())
            .args(["note", name, "The runner is down", "--kind", "blocker", "--waits-for", "service"])
            .assert()
            .success();
    }
    rigger(data.path())
        .args(["queue", "first", "tag-read-first", "--why", "needed for Monday"])
        .assert()
        .success();
    assert_eq!(left_out(&queue(data.path())), vec!["tag-read-first", "word-said-first"]);

    // A tag on the commit made before the blocker was said does not settle it
    // by itself: the commit is older than the blocker.
    git(&read_first, &["tag", "v0.2.0"], Some("2026-08-20T12:00:00Z"));
    assert_eq!(left_out(&queue(data.path())), vec!["tag-read-first", "word-said-first"]);

    // The engine's word that it went out does, after the tag was read...
    std::thread::sleep(std::time::Duration::from_millis(1100));
    rigger(data.path())
        .args(["note", "tag-read-first", "--kind", "shipped", "--tag", "v0.2.0", "--release"])
        .assert()
        .success();
    let found = queue(data.path());
    assert_eq!(left_out(&found), vec!["word-said-first"], "{found:#}");
    assert_eq!(
        moved(&found, "tag-read-first"),
        serde_json::json!([]),
        "the release answered the owner too: {found:#}"
    );

    // ...and before it, where reading the tag then moves the release back to
    // its commit.
    rigger(data.path())
        .args(["note", "word-said-first", "--kind", "shipped", "--tag", "v0.2.0", "--release"])
        .assert()
        .success();
    git(&said_first, &["tag", "v0.2.0"], Some("2026-08-20T12:00:00Z"));
    let found = queue(data.path());
    assert!(left_out(&found).is_empty(), "{found:#}");

    // A blocker said after the release got out is the next one's.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    rigger(data.path())
        .args(["note", "tag-read-first", "No signing key", "--kind", "blocker", "--waits-for", "service"])
        .assert()
        .success();
    assert_eq!(left_out(&queue(data.path())), vec!["tag-read-first"]);
}

/// A service that was down and came back tells nobody. Left alone, a project
/// it stopped stood out of the queue for four weeks; now it comes back to be
/// looked at, and what waits for the owner stands in the inbox instead.
#[test]
fn what_a_service_stopped_is_looked_at_again_and_what_the_owner_holds_is_not() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    for name in ["outage", "needs-key", "fresh"] {
        project(data.path(), name, &["v0.2.0 · Second"]);
    }
    let blocked = |name: &str, what: &str, whom: &str| {
        let args = ["note", name, what, "--kind", "blocker", "--waits-for", whom, "--json"];
        serde_json::from_str::<Value>(&text(data.path(), &args)).unwrap()["event"]["id"]
            .as_i64()
            .unwrap()
    };
    let outage = blocked("outage", "The runner is down", "service");
    let key = blocked("needs-key", "The signing key has expired", "owner");
    blocked("fresh", "The registry refuses uploads", "service");
    let left_out = || -> Vec<String> {
        queue(data.path())["left_out"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["project"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(left_out(), ["fresh", "needs-key", "outage"]);

    // Twenty-seven days go by for two of them.
    let moment = jiff::Timestamp::from_second(jiff::Timestamp::now().as_second() - 27 * 86_400).unwrap();
    rusqlite::Connection::open(data.path().join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute(
            "UPDATE events SET created_at = ?1 WHERE id IN (?2, ?3)",
            rusqlite::params![moment.to_string(), outage, key],
        )
        .unwrap();
    assert_eq!(left_out(), ["fresh", "needs-key"]);
    let said = text(data.path(), &["queue"]);
    assert!(
        said.contains(&format!("look again at what stopped it 27 days ago: The runner is down [{outage}]")),
        "{said}"
    );
    assert!(said.contains("blocked for 27 days, waits for the owner: The signing key has expired"), "{said}");
    let packet = text(data.path(), &["context", "outage"]);
    assert!(packet.contains("look again before anything else"), "{packet}");
    assert!(packet.contains(&format!("rigger resolve {outage} --still")), "{packet}");

    // The owner sees theirs, with the tag it holds, and not the service's.
    let said = text(data.path(), &["inbox"]);
    assert!(said.contains("1 blocker waits for you"), "{said}");
    assert!(said.contains("The signing key has expired  27 days, holds v0.2.0"), "{said}");
    assert!(!said.contains("The runner is down"), "{said}");

    // Looked at and still down: out for a few days more, and as old as it was.
    let said = text(data.path(), &["resolve", &outage.to_string(), "--still"]);
    assert!(said.contains(&format!("Still blocked [{outage}]: The runner is down")), "{said}");
    assert_eq!(left_out(), ["fresh", "needs-key", "outage"]);
    let packet = text(data.path(), &["context", "outage"]);
    assert!(packet.contains("(27 days, waits for a service outside)"), "{packet}");

    // Whom it waits for is said by whoever records it, and only of a blocker.
    let refused = rigger(data.path()).args(["note", "fresh", "Something", "--kind", "blocker"]).assert().failure();
    assert!(String::from_utf8_lossy(&refused.get_output().stderr).contains("--waits-for owner"));
    rigger(data.path())
        .args(["note", "fresh", "Something", "--waits-for", "owner"])
        .assert()
        .failure();
}

/// A folder makes no releases: its turn is a sitting, and it needs no version
/// planned to have one.
#[test]
fn a_folders_turn_is_a_sitting_and_it_needs_no_plan() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project_released(data.path(), "repo", &["v0.2.0 · Second"], "2026-08-01T12:00:00Z");
    let notes = data.path().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    rigger(data.path()).args(["project", "add"]).arg(&notes).assert().success();

    let found = queue(data.path());
    assert_eq!(order(&found), vec!["notes", "repo"], "it has never had a turn: {found:#}");
    assert_eq!(found["order"][0]["version"], "unplanned");
    assert_eq!(found["order"][0]["kind"], "folder");

    sitting(data.path(), "notes");
    let found = queue(data.path());
    assert_eq!(found["order"][0]["project"], "repo", "{found:#}");
}

/// `rigger` alone is the queue: the one screen worth seeing without asking.
/// Before there is a record there is no queue, and the help says how to start.
#[test]
fn rigger_alone_is_the_queue() {
    let data = tempfile::tempdir().unwrap();
    let before = text(data.path(), &[]);
    assert!(before.contains("Usage:"), "{before}");
    assert!(!data.path().join("profiles").exists(), "looking at the help made a record");

    init(data.path());
    project(data.path(), "alpha", &["v0.2.0 · Second"]);
    assert!(text(data.path(), &[]).starts_with("Next: alpha  v0.2.0 · Second"));
    let found: Value = serde_json::from_str(&text(data.path(), &["--json"])).unwrap();
    assert_eq!(found["order"][0]["project"], "alpha");
}

/// A program reading the help gets the whole list, and `--help --all` is that list
/// for a person. What a person sees at a terminal is a unit test of the short one.
#[test]
fn the_help_lists_everything_for_a_program() {
    let data = tempfile::tempdir().unwrap();
    for help in [text(data.path(), &["--help"]), text(data.path(), &["--help", "--all"])] {
        for command in ["go", "queue", "note", "context", "session", "export"] {
            assert!(
                help.lines().any(|l| l.trim_start().starts_with(command)),
                "{command} missing:
{help}"
            );
        }
    }
    assert!(text(data.path(), &["note", "--help"]).contains("--kind"));
}

/// The forecast, from a real record: a project moves on through its own plan,
/// and the screen and the JSON say the same.
#[test]
fn the_queue_plays_forward() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project_released(
        data.path(),
        "heavy",
        &["v0.2.0 · Second", "v0.3.0 · Third", "v0.4.0 · Fourth", "v0.5.0 · Fifth", "v0.6.0 · Sixth"],
        "2026-08-01T12:00:00Z",
    );
    project_released(
        data.path(),
        "light",
        &["v0.2.0 · Other", "v0.3.0 · More", "v0.4.0 · Again", "v0.5.0 · Yet", "v0.6.0 · Last"],
        "2026-08-02T12:00:00Z",
    );
    rigger(data.path()).args(["priority", "heavy", "3"]).assert().success();
    rigger(data.path()).args(["priority", "light", "1"]).assert().success();

    let found: Value = serde_json::from_str(&text(data.path(), &["queue", "--ahead", "5", "--json"])).unwrap();
    let turns: Vec<(String, String)> = found["ahead"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["project"].as_str().unwrap().to_string(), t["version"].as_str().unwrap().to_string()))
        .collect();
    let want = [
        ("heavy", "v0.2.0"),
        ("heavy", "v0.3.0"),
        ("heavy", "v0.4.0"),
        ("light", "v0.2.0"),
        ("heavy", "v0.5.0"),
    ];
    assert_eq!(turns, want.map(|(p, v)| (p.to_string(), v.to_string())), "{found:#}");
    assert_eq!(found["ahead"][0]["title"], "Second");
    assert_eq!(found["ahead"][0]["turn"], 1);

    let said = text(data.path(), &["queue", "--ahead", "5"]);
    assert!(said.lines().next().unwrap().contains("heavy"), "{said}");
    assert!(said.contains("Other"), "{said}");
    // Alone, the flag means the default.
    let found: Value = serde_json::from_str(&text(data.path(), &["queue", "--ahead", "--json"])).unwrap();
    assert_eq!(found["ahead"].as_array().unwrap().len(), 40);
}

/// "Due today" means the day where the owner is. Two zones more than a day apart
/// always disagree on the date, whatever the time of the run.
#[test]
fn today_is_the_day_where_the_owner_is() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    project(data.path(), "alpha", &["v0.2.0 · Second"]);
    let due = |zone: &str, question: &str| {
        let out = rigger(data.path())
            .env("TZ", zone)
            .args(["note", "alpha", question, "--kind", "question", "--due", "today", "--json"])
            .assert()
            .success();
        let said: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
        said["event"]["due"].as_str().unwrap().to_string()
    };
    let west = due("Etc/GMT+12", "From the far west?");
    let east = due("Etc/GMT-14", "From the far east?");
    assert!(west < east, "{west} and {east}: today did not follow the zone");
}
