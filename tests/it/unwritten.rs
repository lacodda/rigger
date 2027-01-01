//! What is read where nothing can be written: a record that is only to be
//! read, and settings with a line that does not read.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{commit, git, init, json, output, refusal, rigger};
use crate::old_record;

/// A record of one project, with a commit of it not read yet.
fn line(home: &Path) -> PathBuf {
    let (data, repo) = (home.join("data"), home.join("sample"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "--initial-branch", "main"]);
    init(&data);
    output(&data, &["project", "add", repo.to_str().unwrap()]);
    output(&data, &["version", "add", "sample", "v0.1.0", "--title", "Search", "--task", "an index"]);
    output(&data, &["note", "sample", "The parser drops empty rows", "--kind", "finding"]);
    commit(&repo, "a.txt", "feat: read empty rows");
    data
}

/// A file nobody may write, and may again when this goes: the folder it is in
/// has to be deleted.
struct ReadOnly(PathBuf);

impl ReadOnly {
    fn of(path: PathBuf) -> ReadOnly {
        set(&path, true);
        ReadOnly(path)
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        set(&self.0, false);
    }
}

#[allow(clippy::permissions_set_readonly_false)] // It is thrown away the next moment.
fn set(path: &Path, readonly: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(readonly);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn a_record_that_cannot_be_written_is_read_all_the_same() {
    let home = tempfile::tempdir().unwrap();
    let data = line(home.path());
    let before = std::fs::read(old_record::path(&data)).unwrap();
    let kept = ReadOnly::of(old_record::path(&data));

    // Those that note what git says on their way to the answer, too.
    for args in [
        &[][..],
        &["queue"],
        &["queue", "--ahead", "3"],
        &["today"],
        &["context", "sample"],
        &["show", "sample"],
        &["find", "parser"],
    ] {
        let out = rigger(&data).args(args).assert().success();
        assert!(!out.get_output().stdout.is_empty(), "{args:?}");
    }
    let queue = rigger(&data).arg("queue").assert().success().get_output().clone();
    let (said, noted) = (String::from_utf8(queue.stdout).unwrap(), String::from_utf8(queue.stderr).unwrap());
    assert!(said.contains("sample"), "{said}");
    assert_eq!(noted, "note: the record cannot be written, so what git says now is shown and not kept\n");

    // What would be written is refused, in words of the record.
    for args in [
        &["note", "sample", "One more", "--kind", "finding"][..],
        &["session", "start", "sample"],
        &["sync"],
    ] {
        let said = refusal(&data, args);
        assert!(said.contains("nothing can be written into the record at "), "{args:?}: {said}");
        assert!(said.contains("What it holds reads as before"), "{args:?}: {said}");
    }
    // A copy of it can be had, and is one like any other.
    let copy = json(&data, &["backup"])["backup"].as_str().unwrap().to_string();
    assert_eq!(json(&data, &["restore", &copy, "--check"])["holds"]["projects"], 1);
    assert!(output(&data, &["doctor"]).contains("\nrecord:    sound, and nothing can be written into it: "));
    assert_eq!(json(&data, &["doctor"])["record"]["read_only"], true);
    assert_eq!(std::fs::read(old_record::path(&data)).unwrap(), before);
    drop(kept);
    assert_eq!(json(&data, &["doctor"])["record"]["read_only"], false);
}

#[test]
fn an_older_record_that_cannot_be_written_is_read_as_a_newer_one() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    init(&data);
    let path = old_record::path(&data);
    std::fs::remove_file(&path).unwrap();
    let old = old_record::at(&path, 40);
    old.execute(
        "INSERT INTO projects (name, path, created_at) VALUES ('sample', '/nowhere/sample', '2026-01-02T08:00:00Z')",
        [],
    )
    .unwrap();
    drop(old);
    let before = std::fs::read(&path).unwrap();
    let _kept = ReadOnly::of(path.clone());

    assert!(output(&data, &["project", "list"]).contains("sample"));
    assert!(output(&data, &["context", "sample"]).contains("# sample"));
    let said = refusal(&data, &["note", "sample", "One more", "--kind", "finding"]);
    assert!(said.contains("nothing can be written into the record at "), "{said}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// Puts something in place of the settings, and gives back what `doctor` says
/// of them: its document, its screen and its error.
fn told_of(data: &Path, settings: &str) -> (Value, String, String) {
    std::fs::write(data.join("config.toml"), settings).unwrap();
    let document = rigger(data).args(["doctor", "--json"]).assert().code(1).get_output().clone();
    let screen = rigger(data).arg("doctor").assert().code(1).get_output().clone();
    (
        serde_json::from_slice(&document.stdout).unwrap(),
        String::from_utf8(screen.stdout).unwrap(),
        String::from_utf8(screen.stderr).unwrap(),
    )
}

#[test]
fn settings_that_do_not_read_do_not_stop_the_doctor() {
    let home = tempfile::tempdir().unwrap();
    let data = line(home.path());
    let (document, screen, error) = told_of(&data, "current = \"line\"\n\n[profiles.line]\nkind = \"line\"\nroot = [\"/dev\"]\n");
    assert!(
        screen.contains("\nsettings:  1 line that cannot be read:\n  line 5: unknown field `root`"),
        "{screen}"
    );
    assert!(screen.contains("\nrecord:    sound\n") && screen.contains("\nprojects:  1\n"), "{screen}");
    assert!(error.contains("config.toml does not read (line 5: "), "{error}");
    assert_eq!(document["settings"]["misread"][0]["line"], 5);
    assert_eq!(document["counts"]["projects"], 1);

    // Every other command stops at it, and says where.
    let said = refusal(&data, &["queue"]);
    assert!(said.contains("config.toml") && said.contains("line 5"), "{said}");

    // A name nobody has: the record there is, is the one.
    let (document, screen, _) = told_of(&data, "current = \"lnie\"\n\n[profiles.line]\n");
    assert_eq!(document["settings"]["misread"][0]["why"], "there is no profile named 'lnie'; there is line");
    assert!(screen.contains("\nprojects:  1\n"), "{screen}");

    // Damage of both is said of both.
    std::fs::write(old_record::path(&data), "not a database any more").unwrap();
    let (document, screen, error) = told_of(&data, "current = line\n");
    assert_eq!(document["record"]["state"], "damaged");
    assert!(screen.contains("line 1: ") && screen.contains("record:    damaged"), "{screen}");
    assert!(error.contains("the record is damaged"), "{error}");
}
