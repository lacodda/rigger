//! `tools/release-due.mjs`: whether the commit CI is on is a release.
//!
//! What it says is what goes out: a release commit does, a fix over it goes out
//! under the same number, and neither the work on the next version nor a commit
//! that is out already does.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::common::{commit, git};

/// A clone on a release commit of v0.3.0, with the origin it was pushed to.
fn released(data: &Path) -> PathBuf {
    let (origin, root) = (data.join("origin.git"), data.join("sample"));
    for dir in [&origin, &root] {
        std::fs::create_dir_all(dir).unwrap();
    }
    git(&origin, &["init", "--quiet", "--bare"]);
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["remote", "add", "origin", origin.to_str().unwrap()]);
    commit(&root, "a.txt", "feat: read a sheet");
    std::fs::write(root.join("Cargo.toml"), "[workspace.package]\nversion = \"0.3.0\"\n").unwrap();
    git(&root, &["add", "Cargo.toml"]);
    commit(&root, "CHANGELOG.md", "chore(release): v0.3.0");
    root
}

fn run(root: &Path, branch: &str, event: &str) -> Output {
    let outputs = root.with_extension("outputs");
    let _ = std::fs::remove_file(&outputs);
    Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/release-due.mjs"))
        .current_dir(root)
        .env("GITHUB_REF_NAME", branch)
        .env("GITHUB_EVENT_NAME", event)
        .env("GITHUB_OUTPUT", &outputs)
        .output()
        .expect("node runs the script, as it does in CI")
}

/// What the script says of the commit, and the outputs it leaves for the job.
fn asked(root: &Path, branch: &str, event: &str) -> (String, String) {
    let run = run(root, branch, event);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    (
        String::from_utf8(run.stdout).unwrap().trim().to_string(),
        std::fs::read_to_string(root.with_extension("outputs")).unwrap(),
    )
}

/// The window the release carries, built with `key` to tell its updates by.
fn with_a_window(root: &Path, key: &str) {
    let config = root.join("desktop/src-tauri/tauri.conf.json");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let text = serde_json::json!({ "plugins": { "updater": { "pubkey": key } } });
    std::fs::write(&config, text.to_string()).unwrap();
}

#[test]
fn a_release_commit_and_a_fix_over_it_go_out() {
    let data = tempfile::tempdir().unwrap();
    let root = released(data.path());
    let everywhere = "due=true\nversion=0.3.0\nearly=false\nos=[\"ubuntu-latest\",\"windows-latest\",\"macos-latest\"]\n";
    assert_eq!(
        asked(&root, "main", "push"),
        ("v0.3.0 goes out from this commit".to_string(), everywhere.to_string())
    );
    commit(&root, "b.txt", "fix: read an empty sheet");
    assert_eq!(asked(&root, "main", "push").1, everywhere);

    commit(&root, "c.txt", "feat: draw a chart");
    let (said, outputs) = asked(&root, "main", "push");
    assert_eq!(said, "nothing to put out: what comes next has begun: feat: draw a chart");
    assert_eq!(outputs, "due=false\nversion=0.3.0\nearly=false\nos=[\"ubuntu-latest\",\"windows-latest\"]\n");
}

#[test]
fn what_is_out_or_is_not_a_release_stays() {
    let data = tempfile::tempdir().unwrap();
    let root = released(data.path());
    // Only a push to the main branch puts out; a run asked for by hand checks
    // every system and goes no further.
    assert!(asked(&root, "next", "push").1.starts_with("due=false"));
    assert!(asked(&root, "7/merge", "pull_request").1.starts_with("due=false"));
    let (said, outputs) = asked(&root, "main", "workflow_dispatch");
    assert_eq!(said, "nothing to put out: a workflow_dispatch puts nothing out");
    assert!(outputs.starts_with("due=false") && outputs.contains("macos-latest"), "{outputs}");

    git(&root, &["tag", "v0.3.0"]);
    assert!(asked(&root, "main", "push").1.starts_with("due=true"), "a tag nobody pushed is not a release");
    git(&root, &["push", "--quiet", "origin", "v0.3.0"]);
    assert_eq!(asked(&root, "main", "push").0, "nothing to put out: v0.3.0 is out");

    std::fs::write(root.join("Cargo.toml"), "[workspace.package]\nversion = \"0.4.0\"\n").unwrap();
    assert_eq!(asked(&root, "main", "push").0, "nothing to put out: no release commit says v0.4.0");
}

#[test]
fn an_early_build_goes_out_from_its_own_branch_and_without_macos() {
    let data = tempfile::tempdir().unwrap();
    let root = released(data.path());
    std::fs::write(root.join("Cargo.toml"), "[workspace.package]\nversion = \"1.0.0-alpha.2\"\n").unwrap();
    // Whoever tries an early build can be asked to take the next one by hand.
    with_a_window(&root, "");
    git(&root, &["add", "Cargo.toml", "desktop"]);
    commit(&root, "CHANGELOG.md.2", "chore(release): v1.0.0-alpha.2");
    let (said, outputs) = asked(&root, "next", "push");
    assert_eq!(said, "v1.0.0-alpha.2 goes out from this commit");
    assert_eq!(
        outputs,
        "due=true\nversion=1.0.0-alpha.2\nearly=true\nos=[\"ubuntu-latest\",\"windows-latest\"]\n"
    );
    assert_eq!(
        asked(&root, "main", "push").0,
        "nothing to put out: v1.0.0-alpha.2 goes out from next, not from main"
    );
}

/// A window that knows no key takes no update, and everybody would have to
/// replace theirs by hand.
#[test]
fn a_release_does_not_go_out_with_a_window_that_knows_no_key() {
    let data = tempfile::tempdir().unwrap();
    let root = released(data.path());
    with_a_window(&root, "");
    let refused = run(&root, "main", "push");
    assert_eq!(refused.status.code(), Some(1));
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(said.contains("names no key updates are signed with"), "{said}");

    with_a_window(&root, "a key");
    assert_eq!(asked(&root, "main", "push").0, "v0.3.0 goes out from this commit");
}

/// A branch the workflow does not run on puts nothing out, and says nothing.
#[test]
fn the_workflow_runs_on_every_branch_a_release_goes_out_from() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = std::fs::read_to_string(root.join("tools/release-due.mjs")).unwrap();
    assert!(script.contains("early ? 'next' : 'main'"), "the script names other branches now");
    let workflow = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
    assert!(workflow.contains("branches: [main, next]"), "ci.yml does not run on both branches");
}
