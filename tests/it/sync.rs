//! Reading git, on repositories built for the purpose.
//!
//! Every repository here is made in a temporary directory and thrown away.
//! Testing against the owner's own checkouts would make the results depend
//! on what happened to be committed that morning, and would put the names of
//! real projects into the repository.
//!
//! The commits are made with `git` because that is what makes a fixture; the
//! product reads them through furca-core and never spawns anything.

use std::path::Path;
use std::process::Command;

use predicates::prelude::*;

use crate::common::{git, git_at, json, output, rigger};

/// A repository with one commit per name given, tagging where asked.
///
/// `steps` is a list of (message, tag) - the tag is applied to that commit
/// when it is not empty.
fn repo_with_history(root: &Path, steps: &[(&str, &str)]) {
    std::fs::create_dir_all(root).unwrap();
    git(root, &["init", "--quiet", "--initial-branch", "main"]);
    for (n, (message, tag)) in steps.iter().enumerate() {
        std::fs::write(root.join(format!("file{n}.txt")), message).unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "--quiet", "-m", message]);
        if !tag.is_empty() {
            git(root, &["tag", tag]);
        }
    }
}

/// A hub whose plan and changelog can be spelt per test.
fn hub(dir: &Path, plan: &str, changelog: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("План.md"), plan).unwrap();
    std::fs::write(dir.join("Изменения.md"), changelog).unwrap();
}

#[test]
fn a_tag_closes_the_version_whatever_the_plan_says() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0"), ("second", "v0.2.0"), ("third", "")]);
    // The plan still calls v0.2.0 open; git says otherwise, and git wins.
    hub(
        &root.join("hub"),
        "# План\n\n## v0.2.0 · Second stage\n\n- [ ] a task\n",
        "# Изменения\n\n## v0.1.0 · First stage — выпущен 2026-01-01\n",
    );

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("shipped    v0.2.0"));

    // And the packet now names it as the newest release, rather than the
    // stage being built.
    rigger(data.path())
        .args(["context", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Last shipped: v0.2.0").and(predicate::str::contains("Current stage").not()));
}

/// `v2.0.0-alpha.1` has the numbers of `v2.0.0`. Matched by them, the first
/// early build shipped the milestone, and the plan lost everything still to do.
#[test]
fn an_early_build_does_not_close_the_version_it_leads_to() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(
        &root,
        &[
            ("feat: first", "v1.0.0"),
            ("feat: window", "v2.0.0-alpha.1"),
            ("fix: window", "v2.0.0-alpha.2"),
            ("feat: more", ""),
        ],
    );
    hub(
        &root.join("hub"),
        "# План\n\n## v2.0.0 · The window\n\n- [ ] draw the frame\n",
        "# Изменения\n\n## v1.0.0 · First — выпущен 2026-01-01\n",
    );
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    rigger(data.path()).args(["sync", "proj"]).assert().success().stdout(
        predicate::str::contains("early      v2.0.0-alpha.1 on ")
            .and(predicate::str::contains("early      v2.0.0-alpha.2 on "))
            .and(predicate::str::contains("shipped    v2.0.0").not())
            .and(predicate::str::contains("not in the plan").not())
            // Counted from the release, not from the newest early build.
            .and(predicate::str::contains("3 commits since v1.0.0")),
    );
    // Known the second time, so it is not news.
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));

    rigger(data.path()).args(["context", "proj"]).assert().success().stdout(
        predicate::str::contains("Last shipped: v1.0.0")
            .and(predicate::str::contains("Early build: v2.0.0-alpha.2 on "))
            .and(predicate::str::contains("Current stage: v2.0.0 · The window"))
            .and(predicate::str::contains("draw the frame")),
    );
    rigger(data.path())
        .args(["version", "show", "proj", "v2.0.0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("early      v2.0.0-alpha.2 on ").and(predicate::str::contains(", 1 before it")));

    // The version itself: it ships, and what led to it is no longer ahead.
    git(&root, &["tag", "v2.0.0"]);
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("shipped    v2.0.0 on "));
    rigger(data.path())
        .args(["context", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Last shipped: v2.0.0").and(predicate::str::contains("Early build").not()));
}

/// A rigger that read `v2.0.0-alpha.1` as v2.0.0 left the milestone closed, and
/// its server may still be at work beside a newer program.
#[test]
fn a_version_an_early_build_closed_goes_back_in_the_plan() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("feat: first", "v1.0.0"), ("feat: window", "v2.0.0"), ("feat: pane", "v3.0.0")]);
    hub(
        &root.join("hub"),
        "# План\n\n## v2.0.0 · The window\n\n- [ ] draw the frame\n",
        "# Изменения\n\n## v1.0.0 · First — выпущен 2026-01-01\n",
    );
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();
    // What such a rigger leaves: both numbers closed by the early builds' tags,
    // and the second of them in no plan.
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("shipped    v2.0.0 on ").and(predicate::str::contains("shipped    v3.0.0 on ")));
    for number in ["v2.0.0", "v3.0.0"] {
        git(&root, &["tag", &format!("{number}-alpha.1"), number]);
        git(&root, &["tag", "-d", number]);
    }

    rigger(data.path()).args(["sync", "proj"]).assert().success().stdout(
        predicate::str::contains("reopened   v2.0.0: an early build of it had closed it")
            .and(predicate::str::contains("v3.0.0:").not())
            .and(predicate::str::contains("no tag").not())
            .and(predicate::str::contains("2 commits since v1.0.0")),
    );
    rigger(data.path()).args(["context", "proj"]).assert().success().stdout(
        predicate::str::contains("Last shipped: v1.0.0")
            .and(predicate::str::contains("Current stage: v2.0.0 · The window"))
            .and(predicate::str::contains("draw the frame")),
    );
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));

    // Its own tag, on the very commit of the early build, closes it for good.
    git(&root, &["tag", "v2.0.0", "v2.0.0-alpha.1"]);
    for said in ["shipped    v2.0.0 on ", "nothing changed"] {
        rigger(data.path())
            .args(["sync", "proj"])
            .assert()
            .success()
            .stdout(predicate::str::contains(said));
    }
}

/// The release engine reports an early build by the same word as a release.
#[test]
fn an_early_build_the_engine_made_closes_nothing_either() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("feat: first", "v1.0.0")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path())
        .args(["version", "add", "proj", "v2.0.0", "--title", "The window", "--task", "draw the frame"])
        .assert()
        .success();
    rigger(data.path())
        .args(["note", "proj", "--kind", "shipped", "--tag", "v2.0.0-alpha.1", "--release"])
        .assert()
        .success()
        .stdout(predicate::str::contains("proj v2.0.0-alpha.1 went out early"));
    rigger(data.path())
        .args(["version", "show", "proj", "v2.0.0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("tasks      1 open of 1").and(predicate::str::contains("shipped ").not()));
    // The tag's facts replace the engine's, and there is still one build.
    git(&root, &["tag", "v2.0.0-alpha.1"]);
    rigger(data.path()).args(["sync", "proj"]).assert().success();
    rigger(data.path())
        .args(["version", "show", "proj", "v2.0.0"])
        .assert()
        .success()
        .stdout(predicate::str::contains("before it").not());

    // Nor is it planned as a stage: by its numbers that is the version.
    rigger(data.path())
        .args(["version", "add", "proj", "v2.0.0-alpha.2", "--task", "draw it again"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("is an early build, not a stage: plan v2.0.0"));
}

#[test]
fn a_version_closed_without_a_tag_is_reported_not_corrected() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0")]);
    // The changelog claims a release git has never heard of.
    hub(
        &root.join("hub"),
        "# План\n\n## v0.3.0 · Next\n\n- [ ] a task\n",
        "# Изменения\n\n## v0.2.0 · Second — выпущен 2026-01-02\n\n## v0.1.0 · First — выпущен 2026-01-01\n",
    );

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("no tag     v0.2.0 is closed in the plan"));

    // Reported, not corrected: the claim survives, because the record cannot
    // prove a tag's absence - it may simply never have been fetched.
    rigger(data.path())
        .args(["doctor", "--json"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"version\": \"v0.2.0\""));
    rigger(data.path())
        .args(["doctor"])
        .assert()
        .success()
        .stdout(predicate::str::contains("closed in the plan, no tag in git (1)"));

    // However many there are, a run says it in one line.
    hub(
        &root.join("hub"),
        "# План\n\n## v0.3.0 · Next\n\n- [ ] a task\n",
        "# Изменения\n\n## v0.2.1 · Mend — выпущен 2026-01-03\n\n## v0.2.0 · Second — выпущен 2026-01-02\n\n## v0.1.0 · First — выпущен 2026-01-01\n",
    );
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();
    let said = output(data.path(), &["sync", "proj"]);
    let lines: Vec<_> = said.lines().filter(|line| line.contains("no tag")).collect();
    assert_eq!(lines, ["  no tag     v0.2.1 and 1 more are closed in the plan; `rigger doctor` names them"]);
}

#[test]
fn a_release_the_plan_never_mentioned_is_named_when_it_is_news() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    // v0.1.0 predates the plan; v0.2.1 is a patch shipped without a stage.
    repo_with_history(&root, &[("first", "v0.1.0"), ("second", "v0.2.0"), ("patch", "v0.2.1")]);
    hub(
        &root.join("hub"),
        "# План\n\n## v0.3.0 · Next\n\n- [ ] a task\n",
        "# Изменения\n\n## v0.2.0 · Second — выпущен 2026-01-02\n",
    );

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();

    let out = rigger(data.path()).args(["sync", "proj"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();

    // The patch above the plan's floor is news.
    assert!(stdout.contains("v0.2.1"), "{stdout}");
    assert!(
        stdout.lines().any(|l| l.contains("v0.2.1") && l.contains("not in the plan")),
        "a patch shipped without a stage must be named: {stdout}"
    );
    // The release below it is history, not a plan that lost track: every hub
    // starts somewhere, and naming all of it buries what matters.
    assert!(
        !stdout.lines().any(|l| l.contains("v0.1.0") && l.contains("not in the plan")),
        "a release older than the plan is not news: {stdout}"
    );
}

#[test]
fn activity_counts_commits_since_the_newest_tag() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0"), ("work", ""), ("more work", ""), ("still", "")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    // The first sync has news - two releases - so it says what has landed
    // since as well.
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("activity   3 commits since v0.1.0"));

    // The packet carries it, because "how long has this actually been still"
    // is a different question from "when did anyone last write a note".
    rigger(data.path())
        .args(["context", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("3 commits since the last release"));
}

#[test]
fn a_tag_that_is_not_a_version_is_not_a_release() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0"), ("second", "latest")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    let out = rigger(data.path()).args(["sync", "proj"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("v0.1.0"), "{stdout}");
    // A moving pointer is not a release; recording it would put a phantom
    // version in the record and on the calendar.
    assert!(!stdout.contains("latest"), "{stdout}");
}

/// Half of the repositories tag a release without the `v`, or with the name of
/// what is released before the numbers, and to every one of those rigger used
/// to say that nothing had ever come out of it.
#[test]
fn a_release_is_known_by_the_way_its_repository_tags_it() {
    let data = tempfile::tempdir().unwrap();
    let (bare, named, packages) = (data.path().join("bare"), data.path().join("named"), data.path().join("packages"));
    repo_with_history(&bare, &[("first", "1.0.0"), ("second", "1.1rc1"), ("third", "1.1.0"), ("fourth", "")]);
    repo_with_history(&named, &[("first", "named-1.7"), ("second", "named-1.8.2")]);
    repo_with_history(
        &packages,
        &[
            ("first", "packages@2.0.0"),
            ("second", "packages-core@3.0.0"),
            ("third", "vscode-packages/v4.0.0"),
        ],
    );
    rigger(data.path()).arg("init").assert().success();
    for root in [&bare, &named, &packages] {
        rigger(data.path()).args(["project", "add"]).arg(root).assert().success();
    }

    let said = json(data.path(), &["sync"]);
    let of = |name: &str| said.as_array().unwrap().iter().find(|one| one["project"] == name).unwrap().clone();
    let shipped = |name: &str| -> Vec<(String, String)> {
        let shipped = of(name)["shipped"].as_array().unwrap().clone();
        let text = |one: &serde_json::Value, key: &str| one[key].as_str().unwrap().to_string();
        shipped.iter().map(|one| (text(one, "version"), text(one, "tag"))).collect()
    };
    let pair = |version: &str, tag: &str| (version.to_string(), tag.to_string());
    let mut found = shipped("bare");
    found.sort();
    assert_eq!(found, [pair("v1.0.0", "1.0.0"), pair("v1.1.0", "1.1.0")]);
    assert_eq!(of("bare")["early"][0]["version"], "v1.1rc1");
    // Counted from the tag by the tag's own name.
    assert_eq!(of("bare")["commits_since_tag"], 1);
    let mut found = shipped("named");
    found.sort();
    assert_eq!(found, [pair("v1.7", "named-1.7"), pair("v1.8.2", "named-1.8.2")]);
    assert_eq!(shipped("packages"), [pair("v2.0.0", "packages@2.0.0")]);

    let page = output(data.path(), &["show", "named"]);
    assert!(page.contains("v1.8.2"), "{page}");
}

/// The plan names a version as a person types it, with a `v` or without.
#[test]
fn a_version_typed_without_a_v_is_the_same_version() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    repo_with_history(&root, &[("first", "")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    output(data.path(), &["version", "add", "sample", "1.2.0", "--title", "The sorter", "--task", "sort"]);
    let card = json(data.path(), &["version", "show", "sample", "1.2.0"]);
    assert_eq!(card["version"], "v1.2.0");
    output(data.path(), &["version", "move", "sample", "1.2.0", "1.3.0"]);
    git(&root, &["tag", "1.3.0"]);
    output(data.path(), &["sync", "sample"]);
    let card = json(data.path(), &["version", "show", "sample", "v1.3.0"]);
    assert_eq!((card["status"].as_str(), card["title"].as_str()), (Some("shipped"), Some("The sorter")));
    rigger(data.path()).args(["version", "add", "sample", "sorter"]).assert().failure();
}

/// Whether a release has left this machine is asked by the tag's own name:
/// under the record's no remote has it.
#[test]
fn a_tag_is_looked_for_on_the_remote_by_its_own_name() {
    let data = tempfile::tempdir().unwrap();
    let (root, remote) = (data.path().join("sample"), data.path().join("remote.git"));
    repo_with_history(&root, &[("first", "sample-1.0.0")]);
    git(data.path(), &["init", "--quiet", "--bare", remote.to_str().unwrap()]);
    git(&root, &["remote", "add", "origin", remote.to_str().unwrap()]);
    git(&root, &["push", "--quiet", "-u", "origin", "main"]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    output(data.path(), &["sync", "sample"]);
    output(data.path(), &["version", "add", "sample", "v1.1.0", "--task", "sort"]);
    let held = "the tag is not on the remote";
    let queue = output(data.path(), &["queue", "--json"]);
    assert!(queue.contains(held), "{queue}");
    git(&root, &["push", "--quiet", "origin", "sample-1.0.0"]);
    let queue = output(data.path(), &["queue", "--json"]);
    assert!(!queue.contains(held), "{queue}");
}

#[test]
fn an_annotated_tag_is_read_through_to_its_commit() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join("a.txt"), "one").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "one"]);
    git(&root, &["tag", "-a", "v1.0.0", "-m", "the first release"]);

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    // An annotated tag points at a tag object, not at a commit; without
    // peeling, its date and its identity are both wrong.
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("shipped    v1.0.0"));
}

#[test]
fn a_tag_on_a_tree_is_a_release_of_nothing() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0")]);
    // A tag may point at a tree; there is no commit to date it by, and it
    // releases nothing. Leaving it out must not cost the tags beside it.
    git(&root, &["tag", "v0.2.0", "HEAD^{tree}"]);

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    let out = rigger(data.path()).args(["sync", "proj"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("shipped    v0.1.0"), "{stdout}");
    assert!(!stdout.contains("v0.2.0"), "{stdout}");
}

#[test]
fn syncing_twice_changes_nothing_the_second_time() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0"), ("second", "v0.2.0")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    rigger(data.path()).args(["sync", "proj"]).assert().success();
    // A command meant to run at the start of every session must be quiet
    // when nothing moved, or nobody will read its output at all.
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));
}

#[test]
fn a_project_without_a_repository_is_reported_not_fatal() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("not-a-repo");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    // Recorded as a repository, which then went away - moved, deleted, a
    // checkout half made. One such project must not stop a sync of the
    // whole line. (A directory that never had git is a folder, and is not
    // asked at all.)
    std::fs::remove_dir_all(root.join(".git")).unwrap();

    rigger(data.path())
        .args(["sync"])
        .assert()
        .success()
        .stdout(predicate::str::contains("not a git repository"));
}

#[test]
fn an_empty_repository_has_no_releases_and_no_activity() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("fresh");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    // No commits at all: a repository initialised and not yet used. Walking
    // history from a HEAD that does not exist must not be an error.
    rigger(data.path())
        .args(["sync", "fresh"])
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing changed"));
}

#[test]
fn a_project_never_synced_is_named_by_doctor() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();

    // Before the first sync, doctor cannot tell a claim from a fact, and
    // says so instead of reporting a mismatch it has not checked for.
    rigger(data.path())
        .args(["doctor"])
        .assert()
        .success()
        .stdout(predicate::str::contains("never synced (1): proj"));

    rigger(data.path()).args(["sync", "proj"]).assert().success();
    rigger(data.path())
        .args(["doctor"])
        .assert()
        .success()
        .stdout(predicate::str::contains("never synced").not());
}

#[test]
fn syncing_the_whole_line_prints_only_what_moved() {
    let data = tempfile::tempdir().unwrap();
    let quiet = data.path().join("quiet");
    let noisy = data.path().join("noisy");
    repo_with_history(&quiet, &[("first", "v0.1.0")]);
    repo_with_history(&noisy, &[("first", "v0.1.0")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&quiet).assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&noisy).assert().success();
    rigger(data.path()).args(["sync"]).assert().success();

    // A second release lands in one of them only.
    std::fs::write(noisy.join("b.txt"), "two").unwrap();
    git(&noisy, &["add", "."]);
    git(&noisy, &["commit", "--quiet", "-m", "two"]);
    git(&noisy, &["tag", "v0.2.0"]);

    let out = rigger(data.path()).args(["sync"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("noisy"), "{stdout}");
    // Seventeen "nothing changed" lines hide the one that matters.
    assert!(!stdout.contains("quiet"), "a quiet project must stay quiet in a run over many: {stdout}");

    // A run in which none of them moved says so once, and is not silent.
    assert_eq!(output(data.path(), &["sync"]), "Nothing changed in 2 projects\n");
}

/// A repository of packages named otherwise has no release of the project, and
/// an empty answer to `sync` looked like a repository without a tag.
#[test]
fn tags_that_name_no_release_are_counted_and_said() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("gadget");
    repo_with_history(&root, &[("first", "gadget-core@1.0.0"), ("second", "latest")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    let said = output(data.path(), &["sync", "gadget"]);
    assert!(said.contains("2 tags here, and none names a release of gadget"), "{said}");
    git(&root, &["tag", "1.0.0"]);
    let said = output(data.path(), &["sync", "gadget"]);
    assert!(said.contains("v1.0.0") && !said.contains("none names"), "{said}");
    // What is out is named where nothing is planned.
    let list = output(data.path(), &["version", "list", "gadget"]);
    assert!(
        list.starts_with("Nothing is planned for gadget.\n1 version shipped, the newest v1.0.0 on "),
        "{list}"
    );
}

#[test]
fn a_run_that_changed_nothing_says_only_that() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", "v0.1.0"), ("work", ""), ("more", "")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["sync", "proj"]).assert().success();

    // Activity is state, not news: it reads the same on every run until
    // someone commits. Printed beside "nothing changed" it contradicts it -
    // two lines that disagree about whether anything happened.
    let out = rigger(data.path()).args(["sync", "proj"]).assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(stdout.contains("nothing changed"), "{stdout}");
    assert!(
        !stdout.contains("activity"),
        "a run that changed nothing must not also report activity: {stdout}"
    );

    // It is not lost - it belongs in the packet, where a session reads it.
    rigger(data.path())
        .args(["context", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("2 commits since the last release"));
}

/// A long history made in one go: `git fast-import` writes a thousand
/// commits in the time `git commit` makes three. Commit `n` (from 1) is
/// made at `1_700_000_000 + 60 * n`; `tags` names the commits to tag.
fn long_history(root: &Path, commits: usize, tags: &[(usize, &str)]) {
    std::fs::create_dir_all(root).unwrap();
    git(root, &["init", "--quiet", "--initial-branch", "main"]);
    let mut stream = String::new();
    for n in 1..=commits {
        let message = format!("chore: step {n}");
        stream.push_str(&format!(
            "commit refs/heads/main\nmark :{n}\ncommitter Fixture <fixture@example.com> {} +0000\ndata {}\n{message}\n",
            1_700_000_000 + 60 * n,
            message.len()
        ));
        if n > 1 {
            stream.push_str(&format!("from :{}\n", n - 1));
        }
        stream.push('\n');
    }
    for (n, tag) in tags {
        stream.push_str(&format!("reset refs/tags/{tag}\nfrom :{n}\n\n"));
    }
    let mut child = Command::new("git")
        .args(["fast-import", "--quiet"])
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(stream.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success(), "git fast-import failed");
}

#[test]
fn a_tag_far_down_a_long_history_still_dates_its_release() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    // The first release sits under 700 later commits - past the newest few
    // hundred, which is where a reader that looked for its commit in a walk
    // and gave up early would lose it.
    long_history(&root, 701, &[(1, "v0.1.0"), (701, "v0.2.0")]);

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        // 1_700_000_060 is 2023-11-14T22:14:20Z; commit 701 is 700 minutes on.
        .stdout(predicate::str::contains("shipped    v0.1.0 on 2023-11-14").and(predicate::str::contains("v0.2.0 on 2023-11-15")));
}

#[test]
fn a_directory_inside_another_repository_is_not_read_as_that_repository() {
    let data = tempfile::tempdir().unwrap();
    let outer = data.path().join("outer");
    repo_with_history(&outer, &[("first", "v0.1.0")]);
    let inner = outer.join("inner");
    std::fs::create_dir_all(inner.join(".git")).unwrap();

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&inner).assert().success();
    // Recorded as a repository whose own git then went; without it, a
    // directory is a folder and git is never asked.
    std::fs::remove_dir_all(inner.join(".git")).unwrap();
    // git would find `outer` by walking up from `inner`; its tags are
    // somebody else's releases, and the project must not inherit them.
    rigger(data.path())
        .args(["sync", "inner"])
        .assert()
        .success()
        .stdout(predicate::str::contains("is not a git repository rigger can read").and(predicate::str::contains("v0.1.0").not()));
}

#[test]
fn work_since_a_release_includes_a_branch_begun_before_it() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    repo_with_history(&root, &[("first", ""), ("second", "v0.1.0")]);
    // A branch started before the release and merged after it brings work
    // the release did not have, though its commit is older than the tag.
    git(&root, &["checkout", "--quiet", "-b", "topic", "HEAD~1"]);
    std::fs::write(root.join("topic.txt"), "topic").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "-m", "topic work"]);
    git(&root, &["checkout", "--quiet", "main"]);
    git(&root, &["merge", "--quiet", "--no-ff", "topic", "-m", "merge topic"]);

    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path())
        .args(["sync", "proj"])
        .assert()
        .success()
        .stdout(predicate::str::contains("activity   2 commits since v0.1.0"));
}

#[test]
fn a_plan_one_step_ahead_of_its_tags_is_named_by_doctor() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("proj");
    // The changelog closes v0.2.0, which git never tagged; git has v0.3.0,
    // which the plan never named. Side by side, that is a plan whose stages
    // took the numbers of the tags one step on.
    repo_with_history(&root, &[("first", "v0.1.0"), ("second", "v0.3.0")]);
    hub(
        &root.join("hub"),
        "# План\n\n## v0.4.0 · Fourth\n\n- [ ] a task\n",
        "# Изменения\n\n## v0.2.0 · Second — выпущен 2026-01-02\n\n## v0.1.0 · First — выпущен 2026-01-01\n",
    );
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path()).args(["import", "proj", "--hub"]).arg(root.join("hub")).assert().success();
    rigger(data.path()).args(["sync", "proj"]).assert().success();

    rigger(data.path())
        .args(["doctor"])
        .assert()
        .success()
        .stdout(predicate::str::contains("v0.2.0 closed without a tag, beside v0.3.0 tagged without a stage"));
    let out = rigger(data.path()).args(["doctor", "--json"]).assert().success();
    let json: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(
        json["one_step_apart"],
        serde_json::json!([{ "project": "proj", "closed": "v0.2.0", "tagged": "v0.3.0" }])
    );

    // Tagging the closed stage settles it: no version closed without a tag,
    // nothing one step apart.
    std::process::Command::new("git")
        .args(["tag", "v0.2.0", "HEAD~1"])
        .current_dir(&root)
        .output()
        .unwrap();
    rigger(data.path()).args(["sync", "proj"]).assert().success();
    rigger(data.path())
        .args(["doctor"])
        .assert()
        .success()
        .stdout(predicate::str::contains("one step apart").not());
}

/// Every change recorded of a project, by id: its text.
fn changes(data: &Path, project: &str) -> Vec<(i64, String)> {
    let db = rusqlite::Connection::open(data.join("profiles/line/rigger.db")).unwrap();
    let mut rows = db
        .prepare("SELECT e.id, e.body FROM events e JOIN projects p ON p.id = e.project_id WHERE p.name = ?1 AND e.kind = 'change' ORDER BY e.id")
        .unwrap();
    let rows = rows.query_map([project], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

/// Two repositories of three keep no convention, and rigger used to find no
/// change in any of them.
#[test]
fn where_no_convention_is_kept_the_first_line_is_the_change() {
    let data = tempfile::tempdir().unwrap();
    let (plain, typed) = (data.path().join("plain"), data.path().join("typed"));
    let said = [
        "Read a sheet\n\nIt was asked for.",
        "Write the report (#2)",
        "docs: say how",
        "fix: close the file",
        "Release 0.1.0",
        "net: close the socket",
        "Sort the rows",
        "Sort them faster",
        "Draw a chart",
        "Print it",
        "Print it in colour",
    ];
    let steps: Vec<(&str, &str)> = said.iter().map(|message| (*message, "")).collect();
    repo_with_history(&plain, &steps);
    let mut steps: Vec<(&str, &str)> = [("feat: read a sheet", ""), ("docs: say how", ""), ("test: read one", "")].repeat(4);
    steps.push(("Draw a chart", ""));
    repo_with_history(&typed, &steps);
    rigger(data.path()).arg("init").assert().success();
    for root in [&plain, &typed] {
        rigger(data.path()).args(["project", "add"]).arg(root).assert().success();
    }
    output(data.path(), &["sync"]);
    let bodies = |project: &str| -> Vec<String> { changes(data.path(), project).into_iter().map(|(_, body)| body).collect() };
    let mut found = bodies("plain");
    found.sort();
    assert_eq!(
        found,
        [
            "Draw a chart",
            "Print it",
            "Print it in colour",
            "Read a sheet",
            "Sort the rows",
            "Sort them faster",
            "Write the report (#2)",
            "fix: close the file",
            "net: close the socket",
        ]
    );
    assert!(bodies("typed").iter().all(|body| body == "feat: read a sheet"), "{:?}", bodies("typed"));
    // Asked again, nothing is new.
    let again = json(data.path(), &["sync", "plain"]);
    assert_eq!(again[0]["changes_recorded"], 0);

    // Where the work is told by task cards, only what names its type is.
    output(data.path(), &["profile", "add", "desk", "--kind", "tickets", "--use"]);
    rigger(data.path()).args(["project", "add"]).arg(&plain).assert().success();
    assert_eq!(json(data.path(), &["sync", "plain"])[0]["changes_recorded"], 1);
}

/// One commit of `file`, authored and committed at `at`.
fn commit_at(root: &Path, file: &str, message: &str, at: &str) {
    std::fs::write(root.join(file), message).unwrap();
    git(root, &["add", "."]);
    git_at(root, &["commit", "--quiet", "-m", message], at);
}

#[test]
fn a_rewritten_history_brings_no_change_twice() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    commit_at(&root, "a", "feat: begin", "2026-10-01T10:00:00Z");
    commit_at(&root, "b", "feat: ACME-7 the header", "2026-10-02T10:00:00Z");
    commit_at(&root, "c", "fix: a typo", "2026-10-03T10:00:00Z");
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    assert_eq!(json(data, &["sync", "sample"])[0]["changes_recorded"], 3);
    let before = changes(data, "sample");

    // A base slipped under the last two, a week later, with one of them said in
    // other words; and a change that is truly new, in the words of an old one.
    git(&root, &["checkout", "--quiet", "-b", "anew", "HEAD~2"]);
    commit_at(&root, "base", "chore: a base", "2026-10-10T09:00:00Z");
    git_at(&root, &["cherry-pick", "main~1", "main"], "2026-10-10T10:00:00Z");
    // `cherry-pick` keeps the author's moment; the environment above sets the
    // committer's alone.
    assert_eq!(git(&root, &["log", "-1", "--format=%aI"]), git(&root, &["log", "-1", "--format=%aI", "main"]));
    git(&root, &["reset", "--quiet", "--hard", "HEAD~1"]);
    git_at(&root, &["commit", "--quiet", "--amend", "-m", "feat: the header"], "2026-10-10T10:00:00Z");
    git_at(&root, &["cherry-pick", "main"], "2026-10-10T10:00:00Z");
    git(&root, &["branch", "--quiet", "-M", "main"]);
    commit_at(&root, "d", "fix: a typo", "2026-10-11T10:00:00Z");

    let said = output(data, &["sync", "sample"]);
    assert!(said.contains("rewritten  2 changes found again under the commits' new hashes"), "{said}");
    assert!(said.contains("read       1 change from commit messages"), "{said}");
    let after = changes(data, "sample");
    assert_eq!(after.len(), 4, "{after:?}");
    // The ones they were, in the words the history has now.
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1], (before[1].0, "feat: the header".to_string()));
    assert_eq!(after[2], before[2]);

    // Read again, it says nothing.
    let again = json(data, &["sync", "sample"]);
    assert_eq!((&again[0]["changes_found_again"], &again[0]["changes_recorded"]), (&0.into(), &0.into()));
    assert_eq!(changes(data, "sample"), after);
}

/// What an older rigger left: every change twice, and no moment of the author's.
#[test]
fn changes_recorded_twice_by_an_older_rigger_become_one() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    commit_at(&root, "a", "feat: begin", "2026-10-01T10:00:00Z");
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    output(data, &["sync", "sample"]);
    let db = rusqlite::Connection::open(data.join("profiles/line/rigger.db")).unwrap();
    db.execute_batch(
        "UPDATE events SET authored_at = NULL;
         INSERT INTO events (project_id, kind, body, author, created_at, commit_hash)
         SELECT project_id, kind, body, author, created_at, 'c0ffee' FROM events WHERE kind = 'change';",
    )
    .unwrap();
    drop(db);
    assert_eq!(changes(data, "sample").len(), 2);
    assert_eq!(json(data, &["sync", "sample"])[0]["changes_found_again"], 1);
    let left = changes(data, "sample");
    assert_eq!(left.len(), 1);
    let db = rusqlite::Connection::open(data.join("profiles/line/rigger.db")).unwrap();
    let hash: String = db.query_row("SELECT commit_hash FROM events WHERE id = ?1", [left[0].0], |r| r.get(0)).unwrap();
    assert_eq!(hash, git(&root, &["rev-parse", "HEAD"]));
}

/// The names of the projects whose git the queue could not read.
fn unread(data: &Path) -> serde_json::Value {
    json(data, &["queue"])["unread"].clone()
}

/// Told from its history being gone: a repository that is read says so, and one
/// that has nothing new is not read.
#[test]
fn the_order_reads_only_the_repositories_that_have_changed() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    repo_with_history(&root, &[("feat: first", "v0.1.0"), ("feat: second", "")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    assert_eq!(unread(data.path()), serde_json::json!([]));

    let objects = root.join(".git").join("objects");
    let away = data.path().join("objects");
    std::fs::rename(&objects, &away).unwrap();
    std::fs::create_dir(&objects).unwrap();
    assert_eq!(unread(data.path()), serde_json::json!([]), "nothing has changed, so nothing is read");

    // A tag is a change, though it points at a commit that was there.
    let refs = root.join(".git").join("refs");
    std::fs::copy(refs.join("heads").join("main"), refs.join("tags").join("v0.2.0")).unwrap();
    assert_eq!(unread(data.path()), serde_json::json!(["sample"]));

    // Read badly, it is not taken for read.
    std::fs::remove_dir(&objects).unwrap();
    std::fs::rename(&away, &objects).unwrap();
    assert_eq!(unread(data.path()), serde_json::json!([]));
    assert!(output(data.path(), &["context", "sample"]).contains("Last shipped: v0.2.0"));
}

/// The history has not moved, but what it is read for has: a card taken today
/// was worked in the commits of yesterday.
#[test]
fn a_card_made_after_its_commits_is_found_by_the_next_look() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    repo_with_history(&root, &[("fix(ACME-1): read the header", "")]);
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    output(data.path(), &["queue"]);
    output(data.path(), &["task", "new", "The header is not read", "--id", "ACME-1"]);
    output(data.path(), &["queue"]);
    assert_eq!(json(data.path(), &["task", "show", "ACME-1"])["links"][0]["project"], "sample");
}

/// By its numbers `v2.0.0-alpha.1` is `v2.0.0`: striking the one struck the
/// other, a milestone with everything still to do in it.
#[test]
fn an_early_build_is_not_taken_for_the_version_it_leads_to() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    output(
        data.path(),
        &["version", "add", "sample", "v2.0.0", "--title", "The window", "--task", "a screen"],
    );
    for command in [
        vec!["version", "drop", "sample", "v2.0.0-alpha.1"],
        vec!["version", "move", "sample", "v2.0.0-alpha.1", "v3.0.0"],
        vec!["version", "show", "sample", "v2.0.0-alpha.1"],
        vec!["version", "fold", "sample", "v2.0.0-alpha.1", "--into", "v2.0.0"],
        vec!["why", "sample", "v2.0.0-alpha.1"],
    ] {
        rigger(data.path()).args(&command).assert().failure().stderr(predicate::str::contains(
            "v2.0.0-alpha.1 is an early build, not a version: v2.0.0 is what it leads to",
        ));
    }
    assert!(output(data.path(), &["version", "show", "sample", "v2.0.0"]).contains("a screen"));
}

/// The changes of a changelog are not all that happens in a repository: one
/// whose last `feat` was a year ago is not quiet while it is worked on.
#[test]
fn a_project_is_not_quiet_while_anything_is_committed_to_it() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git_at(
        &root,
        &["commit", "--quiet", "--allow-empty", "-m", "feat: read a sheet"],
        "2026-01-10T12:00:00Z",
    );
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    output(data.path(), &["sync", "sample"]);
    assert!(output(data.path(), &["context", "sample"]).contains("Quiet for"));
    git(&root, &["commit", "--quiet", "--allow-empty", "-m", "docs: say how"]);
    output(data.path(), &["sync", "sample"]);
    let packet = output(data.path(), &["context", "sample"]);
    assert!(!packet.contains("Quiet for"), "{packet}");
}
