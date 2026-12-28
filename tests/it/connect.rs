//! One step from a program just installed to assistants that work from the
//! record.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

use crate::common::{output, program, rigger};

/// A program that writes down what it is asked and does as it is told:
/// `mcp remove` finds something to remove once `mcp add` has been said.
fn assistant(data: &Path, name: &str) -> PathBuf {
    let bin = data.join("a bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (asked, held) = (data.join(format!("{name}.txt")), data.join(format!("{name}.held")));
    let (a, h) = (asked.display(), held.display());
    program(
        &bin,
        name,
        &format!("echo %*>>\"{a}\"\nif \"%2\"==\"remove\" if not exist \"{h}\" exit /b 1\nif \"%2\"==\"add\" echo x>\"{h}\"\nexit /b 0"),
        &format!("echo \"$*\" >> '{a}'\n[ \"$2\" = remove ] && [ ! -e '{h}' ] && exit 1\n[ \"$2\" = add ] && echo x > '{h}'\nexit 0"),
    )
}

/// The assistants are found by their names on the PATH, the way they are in
/// life, and there is nothing else on it.
fn connect(data: &Path) -> Command {
    let mut cmd = rigger(data);
    cmd.arg("connect").env("PATH", data.join("a bin")).env_remove("RIGGER_SKILLS_DIR");
    cmd
}

fn answer(mut cmd: Command) -> Value {
    let out = cmd.arg("--json").assert().success();
    serde_json::from_slice(&out.get_output().stdout).unwrap()
}

/// Each assistant with the state of its parts: the server, the skill, the hooks.
fn states(answer: &Value) -> Vec<String> {
    let state = |one: &Value, part: &str| one[part]["state"].as_str().unwrap_or("none").to_string();
    let assistants = answer["assistants"].as_array().unwrap();
    assistants
        .iter()
        .map(|one| {
            let parts = ["server", "skill", "hooks"].map(|part| state(one, part)).join(" ");
            format!("{}: {parts}", one["assistant"].as_str().unwrap())
        })
        .collect()
}

/// What an assistant was asked to register.
fn registered(data: &Path, name: &str) -> String {
    let asked = std::fs::read_to_string(data.join(format!("{name}.txt"))).unwrap();
    asked.lines().find(|line| line.starts_with("mcp add")).unwrap().trim_end().replace('"', "")
}

#[test]
fn every_assistant_of_a_machine_is_connected_in_one_step() {
    let data = tempfile::tempdir().unwrap();
    for name in ["claude", "codex", "gemini"] {
        assistant(data.path(), name);
    }
    let first = answer(connect(data.path()));
    assert_eq!(first["created"], true, "{first}");
    assert_eq!(
        states(&first),
        ["claude: added added added", "codex: added added added", "gemini: added added added"]
    );

    // A server for every project, by the path of the program that is asking.
    let server = first["assistants"][0]["server"]["path"].as_str().unwrap();
    assert!(Path::new(server).is_file(), "{server}");
    assert_eq!(registered(data.path(), "claude"), format!("mcp add --scope user rigger -- {server} mcp"));
    assert_eq!(registered(data.path(), "gemini"), format!("mcp add --scope user rigger {server} mcp"));
    // One of them starts a server with nothing of its own environment, and is
    // told where the record is when it is not where it would be looked for.
    let kept = data.path().display();
    assert_eq!(
        registered(data.path(), "codex"),
        format!("mcp add --env RIGGER_DATA_DIR={kept} rigger -- {server} mcp")
    );

    // A skill that has a use before there is a project, where each reads it.
    let mut skills = Vec::new();
    for (one, folder) in first["assistants"].as_array().unwrap().iter().zip(["assistant", "codex", "gemini/.gemini"]) {
        let path = PathBuf::from(one["skill"]["path"].as_str().unwrap());
        assert_eq!(path, data.path().join(folder).join("skills").join("line").join("SKILL.md"));
        skills.push(std::fs::read_to_string(path).unwrap());
    }
    assert!(skills[0].contains("rigger project add <path>") && skills.iter().all(|skill| *skill == skills[0]));

    // The record is there to be served, which is what makes the server answer.
    rigger(data.path()).arg("doctor").assert().success();
    let again = answer(connect(data.path()));
    assert_eq!(again["created"], false);
    assert_eq!(states(&again)[0], "claude: updated unchanged unchanged", "{again}");
}

/// The moments differ from one to the next, and a hook at one that never comes
/// is a sitting nobody closes.
#[test]
fn each_is_given_the_hooks_it_runs() {
    let data = tempfile::tempdir().unwrap();
    for name in ["claude", "codex", "gemini"] {
        assistant(data.path(), name);
    }
    let answer = answer(connect(data.path()));
    let moments = |file: &str| -> Vec<String> {
        let text = std::fs::read_to_string(data.path().join(file)).unwrap();
        let read: Value = serde_json::from_str(&text).unwrap();
        let mut moments: Vec<String> = read["hooks"].as_object().unwrap().keys().cloned().collect();
        moments.sort();
        moments
    };
    assert_eq!(moments("assistant/settings.json"), ["SessionStart", "Stop"]);
    assert_eq!(moments("codex/hooks.json"), ["SessionEnd", "SessionStart", "Stop"]);
    assert_eq!(moments("gemini/.gemini/settings.json"), ["AfterAgent"]);

    // One runs nothing until a person has looked at it, and says nothing of it.
    let waits: Vec<bool> = answer["assistants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["hooks_wait_for"].is_string())
        .collect();
    assert_eq!(waits, [false, true, false]);
}

#[test]
fn only_the_one_that_is_named_is_connected() {
    let data = tempfile::tempdir().unwrap();
    assistant(data.path(), "claude");
    assistant(data.path(), "codex");
    let mut one = connect(data.path());
    one.arg("codex");
    assert_eq!(states(&answer(one)), ["codex: added added added"]);
    assert!(!data.path().join("assistant").exists() && !data.path().join("claude.txt").exists());

    let mut absent = connect(data.path());
    let told = absent.arg("gemini").assert().failure();
    let told = String::from_utf8_lossy(&told.get_output().stderr).into_owned();
    assert!(told.contains("`gemini` is not on the PATH"), "{told}");
}

/// A command of a person's own stands in for the one it starts.
#[test]
fn a_wrapper_is_asked_in_the_place_of_its_assistant() {
    let data = tempfile::tempdir().unwrap();
    assistant(data.path(), "codex-at-work");
    let mut cmd = connect(data.path());
    cmd.env("RIGGER_ASSISTANT", "codex-at-work --profile work");
    let answer = answer(cmd);
    assert_eq!(states(&answer), ["codex: added added added"]);
    assert_eq!(answer["assistants"][0]["command"], "codex-at-work");
}

#[test]
fn settings_that_do_not_read_are_left_as_they_are() {
    let data = tempfile::tempdir().unwrap();
    assistant(data.path(), "claude");
    let settings = data.path().join("assistant").join("settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let theirs = "{ \"theme\": \"dark\", // mine\n}";
    std::fs::write(&settings, theirs).unwrap();
    let told = connect(data.path()).assert().success();
    let told = String::from_utf8_lossy(&told.get_output().stdout).into_owned();
    assert!(told.contains("  hooks    left alone:"), "{told}");
    assert!(told.contains("  server   registered"), "one part that failed stopped the others: {told}");
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), theirs);
}

/// The home of a program that is not there is not written into.
#[test]
fn without_an_assistant_there_is_a_record_and_nothing_else() {
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir(data.path().join("a bin")).unwrap();
    let answer = answer(connect(data.path()));
    assert_eq!(answer["created"], true);
    assert_eq!(states(&answer), Vec::<String>::new());
    for home in ["assistant", "codex", "gemini", "skills"] {
        assert!(!data.path().join(home).exists(), "{home}");
    }
}

/// The doctor reads what each of them has, and says the command that is missing.
#[test]
fn the_doctor_says_how_each_assistant_stands() {
    let data = tempfile::tempdir().unwrap();
    assistant(data.path(), "codex");
    assistant(data.path(), "gemini");
    let mut one = connect(data.path());
    one.arg("codex").assert().success();
    let doctor = || {
        let mut cmd = rigger(data.path());
        cmd.arg("doctor").env("PATH", data.path().join("a bin")).env_remove("RIGGER_SKILLS_DIR");
        let out = cmd.assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    };
    // The program that stands in for it keeps no settings of its own.
    let told = doctor();
    assert!(
        told.contains("codex:     connected in part, without the server; `rigger connect codex`"),
        "{told}"
    );
    assert!(told.contains("gemini:    not connected; `rigger connect gemini` does it"), "{told}");
    assert!(!told.contains("claude:"), "{told}");

    let config = data.path().join("codex").join("config.toml");
    let here = assert_cmd::cargo::cargo_bin("rigger");
    std::fs::write(&config, format!("[mcp_servers.rigger]\ncommand = '{}'\n", here.display())).unwrap();
    assert!(doctor().contains("codex:     connected: the server, the skill, the hooks"), "{}", doctor());
    std::fs::write(&config, "[mcp_servers.rigger]\ncommand = '/gone/rigger'\n").unwrap();
    assert!(doctor().contains("codex:     starts /gone/rigger, which is not there"), "{}", doctor());
}

/// Whose conversation a sitting is, each says in its own way, and Codex tells a
/// hook in its input alone.
#[test]
fn a_conversation_of_codex_closes_its_sitting_when_it_is_over() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().join("sample");
    std::fs::create_dir(&root).unwrap();
    rigger(data.path()).arg("init").assert().success();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    rigger(data.path())
        .args(["session", "start", "sample"])
        .env("CODEX_THREAD_ID", "thread-1")
        .env("CLAUDE_CODE_SESSION_ID", "the one it was started from")
        .assert()
        .success();
    let report = |conversation: &str| {
        let mut cmd = rigger(data.path());
        let out = cmd.args(["session", "report"]).env("CODEX_THREAD_ID", conversation).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    };
    assert!(report("thread-1").contains("over 1 session"), "{}", report("thread-1"));
    assert!(!report("thread-2").contains("over 1 session"), "{}", report("thread-2"));

    // Two of the three take plain words for a hook that failed.
    let hooked = rigger(data.path())
        .args(["session", "end", "sample", "--remind"])
        .write_stdin(r#"{"session_id":"thread-1","hook_event_name":"SessionEnd","reason":"other"}"#)
        .assert()
        .success();
    let said: Value = serde_json::from_slice(&hooked.get_output().stdout).unwrap();
    assert!(said["systemMessage"].as_str().unwrap().starts_with("Session on sample closed"), "{said}");
    assert!(output(data.path(), &["session", "end", "sample"]).contains("No session is open"));
}
