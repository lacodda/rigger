//! One step from a program just installed to an assistant that works from the
//! record.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

use crate::common::{program, rigger};

/// An assistant that writes down what it is asked and does as it is told:
/// `mcp remove` finds something to remove once `mcp add` has been said.
fn assistant(data: &Path) -> PathBuf {
    let bin = data.join("a bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (asked, held) = (data.join("asked.txt"), data.join("held.txt"));
    let (a, h) = (asked.display(), held.display());
    program(
        &bin,
        "assistant",
        &format!(
            "echo %*>>\"{a}\"\nif \"%1\"==\"--version\" exit /b 0\nif \"%2\"==\"remove\" if not exist \"{h}\" exit /b 1\nif \"%2\"==\"add\" echo x>\"{h}\"\nexit /b 0"
        ),
        &format!("echo \"$*\" >> '{a}'\n[ \"$2\" = remove ] && [ ! -e '{h}' ] && exit 1\n[ \"$2\" = add ] && echo x > '{h}'\nexit 0"),
    )
}

/// The assistant is found by its name on the PATH, the way it is in life.
fn connect(data: &Path, bin: Option<&Path>) -> Command {
    let mut cmd = rigger(data);
    cmd.arg("connect").env("RIGGER_ASSISTANT", "assistant");
    match bin {
        Some(assistant) => cmd.env("PATH", assistant.parent().unwrap()),
        None => cmd.env("PATH", data),
    };
    cmd
}

fn answer(mut cmd: Command) -> Value {
    let out = cmd.arg("--json").assert().success();
    serde_json::from_slice(&out.get_output().stdout).unwrap()
}

/// The state of each part: the server, the skill, the hook.
fn states(answer: &Value) -> [String; 3] {
    ["server", "skill", "hook"].map(|part| answer[part]["state"].as_str().unwrap_or("none").to_string())
}

#[test]
fn a_clean_machine_is_connected_in_one_step() {
    let data = tempfile::tempdir().unwrap();
    let assistant = assistant(data.path());
    let first = answer(connect(data.path(), Some(&assistant)));
    assert_eq!(first["created"], true, "{first}");
    assert_eq!(states(&first), ["added", "added", "added"], "{first}");

    // What the assistant was asked: a server for every project, by the path of
    // the program that is asking.
    let asked = std::fs::read_to_string(data.path().join("asked.txt")).unwrap();
    let add = asked.lines().find(|line| line.starts_with("mcp add")).unwrap();
    assert!(add.starts_with("mcp add --scope user rigger -- ") && add.trim_end().ends_with(" mcp"), "{add}");
    let server = first["server"]["path"].as_str().unwrap();
    assert!(add.contains(server) && Path::new(server).is_file(), "{add}");

    // A skill that has a use before there is a project.
    let skill = std::fs::read_to_string(first["skill"]["path"].as_str().unwrap()).unwrap();
    assert!(skill.contains("rigger project add <path>"), "{skill}");
    let settings = std::fs::read_to_string(data.path().join("assistant").join("settings.json")).unwrap();
    assert!(settings.contains("rigger session end --remind"), "{settings}");

    // The record is there to be served, which is what makes the server answer.
    rigger(data.path()).arg("doctor").assert().success();
    let again = answer(connect(data.path(), Some(&assistant)));
    assert_eq!(again["created"], false);
    assert_eq!(states(&again), ["updated", "unchanged", "unchanged"], "{again}");
}

#[test]
fn settings_that_do_not_read_are_left_as_they_are() {
    let data = tempfile::tempdir().unwrap();
    let assistant = assistant(data.path());
    let settings = data.path().join("assistant").join("settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let theirs = "{ \"theme\": \"dark\", // mine\n}";
    std::fs::write(&settings, theirs).unwrap();
    let told = connect(data.path(), Some(&assistant)).assert().success();
    let told = String::from_utf8_lossy(&told.get_output().stdout).into_owned();
    assert!(told.contains("hooks      left alone:"), "{told}");
    assert!(told.contains("server     registered"), "one part that failed stopped the others: {told}");
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), theirs);
}

/// The home of a program that is not there is not written into.
#[test]
fn without_an_assistant_there_is_a_record_and_nothing_else() {
    let data = tempfile::tempdir().unwrap();
    let answer = answer(connect(data.path(), None));
    assert_eq!((&answer["created"], &answer["found"]), (&Value::Bool(true), &Value::Bool(false)));
    assert_eq!(states(&answer), ["none", "none", "none"]);
    assert!(!data.path().join("assistant").exists() && !data.path().join("skills").exists());
}
