//! The checks of a project's branches: asked of GitHub once for the whole line,
//! kept, and said where work begins.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{commit, git, init, json, program, queue, rigger};
use crate::old_record;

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
        self.answer_of_both(conclusion, None);
    }

    /// The same, with what it says of the milestone built beside `main`.
    fn answer_of_both(&self, conclusion: &str, next: Option<&str>) {
        let commit = git(&self.roots[0], &["rev-parse", "HEAD"]);
        let head = |name: &str, conclusion: &str| {
            let ended = if conclusion.is_empty() { "IN_PROGRESS" } else { "COMPLETED" };
            serde_json::json!({ "name": name, "target": {
                "oid": commit, "messageHeadline": "docs: begin",
                "statusCheckRollup": { "contexts": { "nodes": [{
                    "name": "linux", "status": ended, "conclusion": conclusion,
                    "startedAt": "2026-12-22T03:00:00Z", "completedAt": "2026-12-22T03:05:00Z",
                    "detailsUrl": "https://github.com/acme/sample/actions/runs/71/job/8",
                    "checkSuite": { "workflowRun": { "workflow": { "name": "CI" } } },
                }] } },
            } })
        };
        let mut main = head("main", conclusion);
        main["compare"] = next.map_or(Value::Null, |_| serde_json::json!({ "aheadBy": 2 }));
        std::fs::write(
            &self.said,
            serde_json::json!({ "data": {
                "r0": { "defaultBranchRef": main, "next": next.map(|conclusion| head("next", conclusion)) },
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
        sample["unfinished"]["checks"].clone()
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
    assert_eq!(json(data, &["show", "sample"])["checks"][0]["standing"], "red");
    assert_eq!(json(data, &["show", "widget"])["checks"][0]["standing"], "unchecked");
    assert!(line.run(&["context", "sample"]).contains(&format!("Checks: {red}")));
    assert!(!line.run(&["context", "widget"]).contains("Checks:"));

    // Being mended: not green yet, and not a reason to take the turn again.
    line.answer("");
    line.run(&["sync"]);
    let mending = json(data, &["show", "sample"])["checks"][0].clone();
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
    line.answer("TIMED_OUT");
    line.run(&["sync"]);
    assert_eq!(line.reason()[0], "main is red since 2026-12-22: CI · linux (timed out)");
    // What was pushed on top of it nobody has checked yet.
    commit(&line.roots[0], "b.txt", "docs: go on");
    push(&line.roots[0]);
    assert_eq!(line.reason(), Value::Null);
}

#[test]
fn a_check_github_cancelled_is_one_to_run_again() {
    let line = Line::new();
    line.answer("CANCELLED");
    let cut = "main was not checked to the end, GitHub cancelled CI · linux; `gh run rerun 71 --failed` runs it again";
    let said = line.run(&["sync"]);
    assert!(said.contains(&format!("checks     {cut}")), "{said}");
    assert_eq!(line.reason()[0], cut);
    let today = line.run(&["today"]);
    assert!(today.contains(&format!("cut short   sample: {cut}")), "{today}");
    assert!(!today.contains("red"), "{today}");
    line.answer("SUCCESS");
    assert!(line.run(&["sync"]).contains("checks     main is green"));
}

#[test]
fn a_milestone_built_beside_the_main_branch_is_red_by_itself() {
    let line = Line::new();
    line.answer_of_both("SUCCESS", Some("FAILURE"));
    let red = "next is red since 2026-12-22: CI · linux";
    let said = line.run(&["sync"]);
    assert!(said.contains(&format!("checks     {red}")), "{said}");
    assert!(!said.contains("main is"), "{said}");
    let shown = line.run(&["show", "sample"]);
    assert!(shown.contains("Checks: main is green") && shown.contains(&format!("Checks: {red}")), "{shown}");
    assert!(line.run(&["context", "sample"]).contains(&format!("Checks: {red}")));
    // Merged into the main branch, it is nobody's work.
    line.answer("SUCCESS");
    line.run(&["sync"]);
    assert!(!line.run(&["show", "sample"]).contains("next is"));
}

#[test]
fn a_sitting_asks_when_the_answer_is_old() {
    let line = Line::new();
    line.answer("SUCCESS");
    line.run(&["session", "start", "sample"]);
    let checks = || json(line.data.path(), &["show", "sample"])["checks"][0].clone();
    assert_eq!(checks()["standing"], "green");
    // Asked a moment ago, it is not asked again.
    line.answer("FAILURE");
    line.run(&["session", "start", "sample"]);
    assert_eq!(checks()["standing"], "green");

    let db = line.data.path().join("profiles").join("line").join("rigger.db");
    rusqlite::Connection::open(db)
        .unwrap()
        .execute("UPDATE branch_checks SET read_at = '2026-12-01T00:00:00Z'", [])
        .unwrap();
    line.run(&["session", "start", "sample"]);
    assert_eq!(checks()["standing"], "red");
}

#[test]
fn a_branch_told_red_for_a_cancelled_check_was_never_red() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let conn = old_record::at(&old_record::path(data.path()), old_record::before("CREATE TABLE branch_checks"));
    let project = |id: u8, name: &str, checks: &[(&str, &str)]| {
        let root = data.path().join(name);
        std::fs::create_dir_all(&root).unwrap();
        conn.execute(
            "INSERT INTO projects (id, name, path, created_at) VALUES (?1, ?2, ?3, '2026-12-01T10:00:00Z')",
            rusqlite::params![id, name, root.display().to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO checks (project_id, branch, commit_hash, subject, done, total, red_since, read_at)
             VALUES (?1, 'main', 'c0ffee', 'docs: begin', 2, 2, '2026-12-22T03:05:00Z', '2026-12-22T04:00:00Z')",
            [id],
        )
        .unwrap();
        for (position, (job, how)) in checks.iter().enumerate() {
            conn.execute(
                "INSERT INTO failed_checks (project_id, position, workflow, job, how) VALUES (?1, ?2, 'CI', ?3, ?4)",
                rusqlite::params![id, position as i64, job, how],
            )
            .unwrap();
        }
    };
    project(1, "sample", &[("macos", "cancelled")]);
    project(2, "widget", &[("linux", "failed"), ("macos", "cancelled")]);
    drop(conn);
    let checks = |name: &str| json(data.path(), &["show", name])["checks"][0].clone();
    let sample = checks("sample");
    assert_eq!((&sample["standing"], &sample["red_since"]), (&"cut-short".into(), &Value::Null));
    let widget = checks("widget");
    assert_eq!((&widget["standing"], &widget["red_since"]), (&"red".into(), &"2026-12-22T03:05:00Z".into()));
    assert_eq!(widget["unpassed"].as_array().unwrap().len(), 2);
}
