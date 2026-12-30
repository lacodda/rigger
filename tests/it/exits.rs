//! What a run exits with is what the table on the page of the commands says.

use std::collections::BTreeMap;
use std::path::Path;

use crate::common::rigger;

/// The codes of the table, in its order.
fn told() -> Vec<String> {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/src/content/docs/reference/commands.md");
    let page = std::fs::read_to_string(page).unwrap();
    let (_, table) = page.split_once("## Exit codes").unwrap();
    let rows = table.lines().skip_while(|line| !line.starts_with('|')).take_while(|line| line.starts_with('|'));
    let codes = rows.skip(2).map(|row| row.split('|').nth(1).unwrap().trim().trim_matches('`').to_string());
    codes.collect()
}

#[test]
fn every_code_is_in_the_table() {
    assert_eq!(told(), ["0", "1", "1", "1", "the assistant's", "101"]);

    let data = tempfile::tempdir().unwrap();
    let project = data.path().join("sample");
    std::fs::create_dir_all(&project).unwrap();
    let code = |args: &[&str]| rigger(data.path()).args(args).output().unwrap().status.code();
    assert_eq!(code(&["init"]), Some(0));
    assert_eq!(code(&["project", "add", project.to_str().unwrap()]), Some(0));
    for (args, exits) in [
        (&["--help"][..], 0),
        (&["--version"], 0),
        (&["gate", "--help"], 0),
        (&["inbox"], 0),
        (&["find", "nothing"], 0),
        (&["no-such-command"], 1),
        (&["show", "ghost"], 1),
        (&["version", "add", "sample"], 1),
        (&["session", "end", "--no-such-flag"], 1),
    ] {
        assert_eq!(code(args), Some(exits), "{args:?}");
    }

    // Whatever a gate leaves with, red is 1, and the document is there.
    assert_eq!(code(&["project", "set", "sample", "--gate", "exit 7"]), Some(0));
    let red = rigger(data.path()).args(["gate", "sample", "--json"]).output().unwrap();
    assert_eq!(red.status.code(), Some(1));
    let said: serde_json::Value = serde_json::from_slice(&red.stdout).unwrap();
    assert_eq!((&said["passed"], &said["exit_code"]), (&false.into(), &7.into()));

    // Nor of the record's own state, which is said on both sides of it.
    assert_eq!(code(&["doctor"]), Some(0));
    std::fs::write(data.path().join("profiles/line/rigger.db"), "not a database any more").unwrap();
    let hurt = rigger(data.path()).args(["doctor", "--json"]).output().unwrap();
    assert_eq!(hurt.status.code(), Some(1));
    let said: serde_json::Value = serde_json::from_slice(&hurt.stdout).unwrap();
    assert_eq!(said["record"]["state"], "damaged");
}

/// A place that chooses its own code is one the table has to tell of: these
/// are `go`, `gate`, and the reader that left early.
#[test]
fn a_code_is_chosen_nowhere_else() {
    let mut chosen = BTreeMap::new();
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let times = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//") && line.contains("process::exit("))
                .count();
            if times > 0 {
                chosen.insert(path.file_name().unwrap().to_string_lossy().into_owned(), times);
            }
        }
    }
    let known = [("desk.rs", 1), ("lib.rs", 1), ("project.rs", 1), ("queue.rs", 1)];
    assert_eq!(
        chosen,
        known.map(|(file, times)| (file.to_string(), times)).into(),
        "say it in the table of docs/.../commands.md first"
    );
}
