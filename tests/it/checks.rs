//! The checks of a main branch: asked of GitHub once for the whole line, kept,
//! and said where work begins.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{commit, git, init, json, program, queue, rigger};

/// A line of two projects on GitHub, both pushed, and a `gh` that answers with
/// what `answer` writes for it.
struct Line {
    data: tempfile::TempDir,
    _work: tempfile::TempDir,
    said: PathBuf,
    gh: PathBuf,
    roots: Vec<PathBuf>,
}

impl Line {
    fn new() -> Line {
        let data = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        init(data.path());
        let roots = ["sample", "widget"].map(|name| {
            let root = work.path().join(name);
            std::fs::create_dir_all(&root).unwrap();
            git(&root, &["init", "--quiet", "--initial-branch", "main"]);
            git(&root, &["remote", "add", "origin", &format!("https://github.com/acme/{name}.git")]);
            commit(&root, "a.txt", "docs: begin");
            push(&root);
            rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
            root
        });
        let said = work.path().join("said.json");
        let gh = program(
            work.path(),
            "gh",
            &format!("if not \"%1 %2\"==\"api graphql\" exit /b 1\ntype \"{}\"\nexit /b 0", said.display()),
            &format!("[ \"$1 $2\" = \"api graphql\" ] || exit 1\ncat '{}'", said.display()),
        );
        Line {
            data,
            _work: work,
            said,
            gh,
            roots: roots.to_vec(),
        }
    }

    /// What GitHub says of `sample` from now on; `widget` has no checks.
    fn answer(&self, conclusion: &str) {
        let commit = git(&self.roots[0], &["rev-parse", "HEAD"]);
        let ended = if conclusion.is_empty() { "IN_PROGRESS" } else { "COMPLETED" };
        std::fs::write(
            &self.said,
            serde_json::json!({ "data": {
                "r0": { "defaultBranchRef": { "name": "main", "target": {
                    "oid": commit, "messageHeadline": "docs: begin",
                    "statusCheckRollup": { "contexts": { "nodes": [{
                        "name": "linux", "status": ended, "conclusion": conclusion,
                        "startedAt": "2026-12-22T03:00:00Z", "completedAt": "2026-12-22T03:05:00Z", "detailsUrl": "https://example.com/linux",
                        "checkSuite": { "workflowRun": { "workflow": { "name": "CI" } } },
                    }] } },
                } } },
                "r1": { "defaultBranchRef": { "name": "main", "target": {
                    "oid": "c0ffee", "messageHeadline": "docs: begin", "statusCheckRollup": null,
                } } },
            } })
            .to_string(),
        )
        .unwrap();
    }

    fn run(&self, args: &[&str]) -> String {
        let out = rigger(self.data.path()).env("RIGGER_GH", &self.gh).args(args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    }

    fn reason(&self) -> Value {
        let queue = queue(self.data.path());
        let sample = queue["order"].as_array().unwrap().iter().find(|c| c["project"] == "sample").unwrap();
        sample["unfinished"]["red"].clone()
    }
}

/// Stands in for a push: what the remote is known to have is what is here.
fn push(root: &Path) {
    git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
}

#[test]
fn a_red_branch_is_said_until_it_is_green() {
    let line = Line::new();
    line.answer("FAILURE");
    let red = "main is red since 2026-12-22: CI · linux";
    // Said on every run: it stands until somebody mends it.
    for _ in 0..2 {
        let said = line.run(&["sync"]);
        assert!(said.contains(&format!("checks     {red}")), "{said}");
        assert!(!said.contains("widget"), "a project with nothing to say was named: {said}");
    }
    let data = line.data.path();
    assert_eq!(json(data, &["show", "sample"])["checks"]["standing"], "red");
    assert_eq!(json(data, &["show", "widget"])["checks"]["standing"], "unchecked");
    assert!(line.run(&["context", "sample"]).contains(&format!("Checks: {red}")));
    assert!(!line.run(&["context", "widget"]).contains("Checks:"));

    // Being mended: not green yet, and not a reason to take the turn again.
    line.answer("");
    line.run(&["sync"]);
    let mending = json(data, &["show", "sample"])["checks"].clone();
    assert_eq!(
        (&mending["standing"], &mending["red_since"]),
        (&"running".into(), &"2026-12-22T03:05:00Z".into())
    );
    assert!(!line.run(&["context", "sample"]).contains("Checks:"));

    line.answer("SUCCESS");
    assert!(line.run(&["sync"]).contains("checks     main is green"));
    assert!(!line.run(&["sync"]).contains("checks"), "green is news once");
}

#[test]
fn a_red_branch_comes_before_a_new_stage_until_something_is_pushed() {
    let line = Line::new();
    assert_eq!(line.reason(), Value::Null);
    line.answer("CANCELLED");
    line.run(&["sync"]);
    assert_eq!(line.reason(), "main is red since 2026-12-22: CI · linux (cancelled)");
    // What was pushed on top of it nobody has checked yet.
    commit(&line.roots[0], "b.txt", "docs: go on");
    push(&line.roots[0]);
    assert_eq!(line.reason(), Value::Null);
}

#[test]
fn a_sitting_asks_when_the_answer_is_old() {
    let line = Line::new();
    line.answer("SUCCESS");
    line.run(&["session", "start", "sample"]);
    let checks = || json(line.data.path(), &["show", "sample"])["checks"].clone();
    assert_eq!(checks()["standing"], "green");
    // Asked a moment ago, it is not asked again.
    line.answer("FAILURE");
    line.run(&["session", "start", "sample"]);
    assert_eq!(checks()["standing"], "green");

    let db = line.data.path().join("profiles").join("line").join("rigger.db");
    rusqlite::Connection::open(db)
        .unwrap()
        .execute("UPDATE checks SET read_at = '2026-12-01T00:00:00Z'", [])
        .unwrap();
    line.run(&["session", "start", "sample"]);
    assert_eq!(checks()["standing"], "red");
}
