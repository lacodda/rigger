//! What the packet says of the code, asked of a stand-in for nooma.
//!
//! What is under test is rigger's half: which modules it names and how many,
//! that the budget holds however much nooma has to say, that a machine without
//! nooma has the packet it always had, and that a sitting's end is what brings
//! the index up to date.

use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::Command as TestCommand;
use serde_json::Value;

fn rigger(data: &Path) -> TestCommand {
    let mut cmd = TestCommand::cargo_bin("rigger").unwrap();
    cmd.env("RIGGER_DATA_DIR", data).env_remove("RIGGER_NOOMA");
    cmd
}

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn commit(root: &Path, file: &str, message: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, message).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", message]);
}

/// A stand-in for nooma: it logs what it is asked, and answers with what is in
/// a file - or, with none, refuses as nooma does before it has read anything.
struct Nooma {
    program: PathBuf,
    log: PathBuf,
    answer: PathBuf,
}

impl Nooma {
    fn new(data: &Path) -> Nooma {
        let (log, answer) = (data.join("nooma.log"), data.join("summary.json"));
        let program = if cfg!(windows) {
            let path = data.join("nooma.cmd");
            let script = format!(
                "@echo off\r\necho %*>>\"{log}\"\r\nif not exist \"{answer}\" (echo not indexed 1>&2& exit /b 1)\r\ntype \"{answer}\"\r\n",
                log = log.display(),
                answer = answer.display(),
            );
            std::fs::write(&path, script).unwrap();
            path
        } else {
            let path = data.join("nooma");
            let script = format!(
                "#!/bin/sh\necho \"$*\" >> '{log}'\nif [ ! -f '{answer}' ]; then echo 'not indexed' >&2; exit 1; fi\ncat '{answer}'\n",
                log = log.display(),
                answer = answer.display(),
            );
            std::fs::write(&path, script).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            path
        };
        Nooma { program, log, answer }
    }

    fn says(&self, commit: &str, modules: &[(String, Option<&str>)]) {
        let modules: Vec<Value> = modules
            .iter()
            .map(|(path, header)| serde_json::json!({ "path": path, "header": header, "language": "rust" }))
            .collect();
        let summary = serde_json::json!({ "commit": commit, "dirty": false, "modules": modules });
        std::fs::write(&self.answer, summary.to_string()).unwrap();
    }

    fn asked(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

/// A repository whose last changes touched one module twice and another once.
fn project(data: &Path) -> PathBuf {
    rigger(data).arg("init").assert().success();
    let root = data.join("widget");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&root, "src/read.rs", "feat: read a sheet");
    commit(&root, "src/write.rs", "feat: write the report");
    commit(&root, "src/write.rs", "fix: keep the footer");
    commit(&root, "tests/write.rs", "fix: a test of the footer");
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    rigger(data).args(["sync", "widget"]).assert().success();
    root
}

fn context(data: &Path, nooma: &Nooma, more: &[&str]) -> String {
    let out = rigger(data)
        .env("RIGGER_NOOMA", &nooma.program)
        .args(["context", "widget"])
        .args(more)
        .assert()
        .success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

/// A line for each module that says what it is: the first sentence of its
/// comment, however the file wrapped it. One that says nothing and a test are
/// left out.
#[test]
fn the_packet_says_what_the_modules_are() {
    let data = tempfile::tempdir().unwrap();
    let root = project(data.path());
    let nooma = Nooma::new(data.path());
    let head = git(&root, &["rev-parse", "HEAD"]);
    nooma.says(
        &head,
        &[
            ("src/main.rs".into(), None),
            ("src/read.rs".into(), Some("Reads a sheet, cell\nby cell. A merged cell is its first.\n\nMore.")),
            ("src/write.rs".into(), Some("Writes the report.")),
            ("tests/write.rs".into(), Some("What the report must hold.")),
        ],
    );
    let said = context(data.path(), &nooma, &[]);
    assert!(
        said.contains("\n## The code\n- src/read.rs - Reads a sheet, cell by cell.\n- src/write.rs - Writes the report.\n"),
        "{said}"
    );
    assert!(!said.contains("src/main.rs"), "{said}");
    assert!(!said.contains("tests/write.rs"), "{said}");
    assert!(!said.contains("as of"), "the index is at HEAD: {said}");
    // Only what is there already is asked for: a session does not wait for a
    // repository to be read.
    assert!(nooma.asked().contains("--no-refresh"), "{}", nooma.asked());

    // The repository moved on after nooma read it.
    commit(&root, "src/read.rs", "feat: read a merged cell");
    let said = context(data.path(), &nooma, &[]);
    assert!(said.contains(&format!("(as of {}, the last nooma read)", &head[..7])), "{said}");
    let found: Value = serde_json::from_str(&context(data.path(), &nooma, &["--json"])).unwrap();
    assert_eq!(found["code"]["behind"], true, "{found:#}");
}

/// Where there are more modules than the share holds, the ones under work are
/// named, the rest are counted, and the packet stays within its budget.
#[test]
fn a_large_repository_is_named_by_where_the_work_is() {
    let data = tempfile::tempdir().unwrap();
    let root = project(data.path());
    let nooma = Nooma::new(data.path());
    let mut modules: Vec<(String, Option<&str>)> = (0..2000)
        .map(|n| {
            (
                format!("src/a/part_{n:04}.rs"),
                Some("One part of many, with a sentence long enough to cost what a sentence costs in a file somebody took care over."),
            )
        })
        .collect();
    modules.push(("src/write.rs".into(), Some("Writes the report.")));
    nooma.says(&git(&root, &["rev-parse", "HEAD"]), &modules);

    let found: Value = serde_json::from_str(&context(data.path(), &nooma, &["--json"])).unwrap();
    let named = found["code"]["modules"].as_array().unwrap();
    assert_eq!(named.last().unwrap()["path"], "src/write.rs", "{named:#?}");
    assert!((5..40).contains(&named.len()), "{} modules named", named.len());
    assert_eq!(found["code"]["omitted"].as_u64().unwrap() as usize, 2001 - named.len());
    let said = context(data.path(), &nooma, &[]);
    assert!(said.chars().count() / 4 <= 3000, "{} characters", said.chars().count());

    // A thinner share names fewer, and none at all leaves the code out.
    rigger(data.path()).args(["config", "context.code", "100"]).assert().success();
    let found: Value = serde_json::from_str(&context(data.path(), &nooma, &["--json"])).unwrap();
    let fewer = found["code"]["modules"].as_array().unwrap().len();
    assert!(fewer < named.len(), "{fewer}");
    rigger(data.path())
        .args(["config", "context.code", "0", "--project", "widget"])
        .assert()
        .success();
    let found: Value = serde_json::from_str(&context(data.path(), &nooma, &["--json"])).unwrap();
    assert!(found["code"].is_null(), "{found:#}");
}

/// Without nooma, or before it has read the repository, the packet is the one
/// it always was; and what reads it is the end of a sitting.
#[test]
fn a_sitting_that_ends_has_nooma_read_the_code() {
    let data = tempfile::tempdir().unwrap();
    let root = project(data.path());
    let plain = rigger(data.path()).args(["context", "widget"]).assert().success();
    let plain = String::from_utf8(plain.get_output().stdout.clone()).unwrap();
    assert!(!plain.contains("The code"), "{plain}");

    let nooma = Nooma::new(data.path());
    assert_eq!(context(data.path(), &nooma, &[]), plain, "a refusal is not a thing to say");
    std::fs::remove_file(&nooma.log).unwrap();

    rigger(data.path()).args(["session", "start", "widget"]).assert().success();
    let ended = || {
        rigger(data.path())
            .env("RIGGER_NOOMA", &nooma.program)
            .args(["session", "end", "widget"])
            .assert()
            .success()
    };
    ended();
    let asked = nooma.asked();
    assert_eq!(asked.lines().count(), 1, "{asked}");
    assert!(asked.starts_with("repo index "), "{asked}");
    assert!(asked.contains(root.file_name().unwrap().to_str().unwrap()), "{asked}");
    // Nothing was open, so nothing ended.
    ended();
    assert_eq!(nooma.asked().lines().count(), 1, "{}", nooma.asked());
}
