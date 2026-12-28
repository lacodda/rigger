//! A card's activity, read from git.
//!
//! What the release promises: a branch or a commit that carries a card's
//! key ties the card to the repository without anybody running `task link`;
//! `task show` says which branches, the last commit and how long the card
//! has stood still; a branch deleted after its merge leaves the card, the
//! commits made for it stay; and an id that names no card makes none.

use std::path::Path;

use crate::common::{commit, git, output, rigger};

/// A desk with a card, and a repository where the card is worked without
/// anybody having said so: a commit on main that names it, and a branch
/// named after it whose own commit does not.
fn desk(data: &Path) -> std::path::PathBuf {
    rigger(data).arg("init").assert().success();
    let repo = data.join("webapp");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&repo, "a.txt", "chore: start");
    rigger(data).args(["project", "add"]).arg(&repo).assert().success();
    rigger(data)
        .args(["task", "new", "rtf files are not supported", "--id", "ACME-7310"])
        .assert()
        .success();
    commit(&repo, "b.txt", "feat(acme-7310): read the rtf header");
    // Another ticket whose id begins with the card's.
    commit(&repo, "c.txt", "fix(ACME-73100): somebody else's ticket");
    git(&repo, &["checkout", "--quiet", "-b", "fix/ACME-7310-rtf"]);
    commit(&repo, "d.txt", "fix: keep the rtf body");
    git(&repo, &["checkout", "--quiet", "main"]);
    repo
}

fn show(data: &Path, card: &str) -> serde_json::Value {
    serde_json::from_str(&output(data, &["task", "show", card, "--json"])).unwrap()
}

#[test]
fn a_branch_and_a_commit_that_carry_the_key_tie_the_card_to_the_repository() {
    let data = tempfile::tempdir().unwrap();
    desk(data.path());

    let out = output(data.path(), &["sync", "webapp"]);
    assert!(out.contains("card       ACME-7310: 1 new commit, 1 branch, linked now"), "{out}");

    let json = show(data.path(), "ACME-7310");
    assert_eq!(json["card"]["status"], "active", "a card with work in it is begun: {json:#}");
    let links = json["links"].as_array().unwrap();
    assert_eq!(links.len(), 1, "{json:#}");
    assert_eq!(links[0]["project"], "webapp");
    assert_eq!(links[0]["branch"], "fix/ACME-7310-rtf", "the branch found is the link's: {json:#}");

    let activity = &json["activity"][0];
    assert_eq!(activity["project"], "webapp");
    assert_eq!(activity["commits"], 1, "ACME-73100 is another ticket: {json:#}");
    assert_eq!(activity["branches"][0]["name"], "fix/ACME-7310-rtf");
    assert!(activity["branches"][0]["remote"].is_null());
    // The branch tip is the newest movement, though its commit does not
    // repeat the key.
    assert_eq!(activity["last_commit"]["subject"], "fix: keep the rtf body", "{json:#}");
    assert_eq!(json["idle_days"], 0);

    let text = output(data.path(), &["task", "show", "ACME-7310"]);
    assert!(text.contains("in git:"), "{text}");
    assert!(text.contains("branch fix/ACME-7310-rtf"), "{text}");
    assert!(text.contains("idle:     moved today"), "{text}");

    let packet = output(data.path(), &["task", "context", "ACME-7310"]);
    assert!(packet.contains("## In git"), "{packet}");
    assert!(packet.contains("fix: keep the rtf body"), "{packet}");

    // Read again, git says nothing new about the card.
    let again = output(data.path(), &["sync", "webapp"]);
    assert!(!again.contains("card "), "{again}");
    assert!(again.contains("nothing changed"), "{again}");
}

#[test]
fn a_deleted_branch_leaves_the_card_and_its_commits_stay() {
    let data = tempfile::tempdir().unwrap();
    let repo = desk(data.path());
    rigger(data.path()).args(["sync", "webapp"]).assert().success();

    git(&repo, &["merge", "--quiet", "--no-edit", "fix/ACME-7310-rtf"]);
    git(&repo, &["branch", "--quiet", "-d", "fix/ACME-7310-rtf"]);
    rigger(data.path()).args(["sync", "webapp"]).assert().success();

    let json = show(data.path(), "ACME-7310");
    let activity = &json["activity"][0];
    assert_eq!(activity["branches"].as_array().unwrap().len(), 0, "{json:#}");
    assert_eq!(activity["commits"], 1, "{json:#}");
    // The link is the record's: the branch it names stays as history of
    // where the card was worked.
    assert_eq!(json["links"][0]["branch"], "fix/ACME-7310-rtf");
}

#[test]
fn a_branch_only_on_the_remote_says_which_remote() {
    let data = tempfile::tempdir().unwrap();
    let origin = desk(data.path());
    let clone = data.path().join("clone");
    git(data.path(), &["clone", "--quiet", origin.to_str().unwrap(), clone.to_str().unwrap()]);
    rigger(data.path())
        .args(["project", "add"])
        .arg(&clone)
        .args(["--name", "webapp-clone"])
        .assert()
        .success();
    rigger(data.path()).args(["sync", "webapp-clone"]).assert().success();

    let json = show(data.path(), "ACME-7310");
    let activity = json["activity"].as_array().unwrap();
    let cloned = activity.iter().find(|a| a["project"] == "webapp-clone").expect("the clone is read");
    assert_eq!(cloned["branches"][0]["name"], "fix/ACME-7310-rtf", "{json:#}");
    assert_eq!(cloned["branches"][0]["remote"], "origin", "{json:#}");
}

/// The branch is often there first: cut in the morning, and the card made when
/// there is something to write on it.
#[test]
fn a_card_made_after_its_branch_knows_it_at_once() {
    let data = tempfile::tempdir().unwrap();
    let repo = desk(data.path());
    git(&repo, &["branch", "fix/ACME-88-margins"]);
    output(data.path(), &["task", "new", "margins are lost", "--id", "ACME-88"]);
    let json = show(data.path(), "ACME-88");
    assert_eq!(json["links"][0]["branch"], "fix/ACME-88-margins", "{json:#}");

    // The commit it was cut from is somebody else's, and moves nothing.
    let activity = &json["activity"][0];
    assert_eq!(activity["branches"][0]["empty"], true, "{json:#}");
    assert!(activity["last_commit"].is_null() && json["idle_days"].is_null(), "{json:#}");
    let text = output(data.path(), &["task", "show", "ACME-88"]);
    assert!(text.contains("branch fix/ACME-88-margins, nothing of its own yet"), "{text}");

    // The line it was cut from goes on, and the branch is where it was.
    commit(&repo, "README.md", "docs: say how");
    rigger(data.path()).args(["sync", "webapp"]).assert().success();
    assert_eq!(show(data.path(), "ACME-88")["activity"][0]["branches"][0]["empty"], true);

    // A commit that names no ticket is the card's all the same.
    git(&repo, &["checkout", "--quiet", "fix/ACME-88-margins"]);
    commit(&repo, "margins.txt", "fix: keep the margins");
    rigger(data.path()).args(["sync", "webapp"]).assert().success();
    let json = show(data.path(), "ACME-88");
    assert_eq!(json["activity"][0]["branches"][0]["empty"], false, "{json:#}");
    assert_eq!(json["activity"][0]["last_commit"]["subject"], "fix: keep the margins", "{json:#}");
}

#[test]
fn a_branch_named_by_hand_is_not_overwritten_by_git() {
    let data = tempfile::tempdir().unwrap();
    desk(data.path());
    rigger(data.path())
        .args(["task", "link", "ACME-7310", "webapp", "--branch", "hotfix/rtf"])
        .assert()
        .success();
    rigger(data.path()).args(["sync", "webapp"]).assert().success();
    let json = show(data.path(), "ACME-7310");
    assert_eq!(json["links"][0]["branch"], "hotfix/rtf", "{json:#}");
}

#[test]
fn an_old_key_kept_as_an_alias_still_finds_the_work() {
    let data = tempfile::tempdir().unwrap();
    desk(data.path());
    // The ticket moved to another tracker; the branch still carries the
    // old id.
    rigger(data.path()).args(["task", "rename", "ACME-7310", "API-7"]).assert().success();
    let out = output(data.path(), &["sync", "webapp"]);
    assert!(out.contains("card       API-7:"), "{out}");
}

#[test]
fn an_id_that_names_no_card_makes_none() {
    let data = tempfile::tempdir().unwrap();
    desk(data.path());
    rigger(data.path()).args(["sync", "webapp"]).assert().success();
    let list = output(data.path(), &["task", "list", "--status", "all"]);
    assert!(list.contains("ACME-7310"), "{list}");
    assert!(!list.contains("ACME-73100"), "a ticket nobody handed over is not a card: {list}");
}

/// A ticket's branch is rebased day after day, and each time its commits are new
/// ones to git.
#[test]
fn a_rebased_branch_has_the_commits_it_had() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    let repo = desk(data);
    output(data, &["sync", "webapp"]);

    commit(&repo, "base.txt", "chore: a base");
    git(&repo, &["rebase", "--quiet", "main", "fix/ACME-7310-rtf"]);
    let out = output(data, &["sync", "webapp"]);
    assert!(!out.contains("card "), "a rebase is no new work: {out}");
    assert_eq!(show(data, "ACME-7310")["activity"][0]["commits"], 1);

    commit(&repo, "e.txt", "fix(ACME-7310): the table too");
    let out = output(data, &["sync", "webapp"]);
    assert!(out.contains("ACME-7310: 1 new commit"), "{out}");
    assert_eq!(show(data, "ACME-7310")["activity"][0]["commits"], 2);
}

/// Whoever watches the record for a change asks again at each one, and asking
/// reads git: a look that wrote down that it had looked was a change, and so
/// there was no end to it.
#[test]
fn a_look_that_hears_nothing_new_changes_nothing_in_the_record() {
    let data = tempfile::tempdir().unwrap();
    let repo = desk(data.path());
    git(&repo, &["tag", "v0.1.0"]);
    output(data.path(), &["sync"]);
    output(data.path(), &["today"]);
    let record = || std::fs::read(data.path().join("profiles/line/rigger.db")).unwrap();
    let stands = record();
    for look in ["sync", "queue", "today"] {
        output(data.path(), &[look]);
        assert!(record() == stands, "`{look}` wrote, with nothing to write");
    }

    git(&repo, &["checkout", "--quiet", "fix/ACME-7310-rtf"]);
    commit(&repo, "e.txt", "fix: keep the rtf footer");
    output(data.path(), &["queue"]);
    assert!(record() != stands, "news is written");
    assert_eq!(
        show(data.path(), "ACME-7310")["activity"][0]["last_commit"]["subject"],
        "fix: keep the rtf footer"
    );
}
