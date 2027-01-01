//! rigger bringing itself up to a newer release.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;

use crate::common::{program, put_program, releases, without_assistants};

/// This program copied to where an installer would have put it, over a page of
/// releases of its own.
struct Installed {
    dir: tempfile::TempDir,
    exe: PathBuf,
    place: String,
}

const NAME: &str = if cfg!(windows) { "rigger.exe" } else { "rigger" };

impl Installed {
    fn new(stable: &str, tags: &[&str]) -> Installed {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(NAME);
        put_program(Path::new(env!("CARGO_BIN_EXE_rigger")), &exe);
        let place = releases(stable, tags, dir.path());
        Installed { dir, exe, place }
    }

    fn run_from(&self, exe: &Path, args: &[&str]) -> Command {
        let dir = self.dir.path();
        let path = std::iter::once(dir.join("assistants")).chain(std::env::split_paths(without_assistants()));
        let mut run = Command::new(exe);
        run.env("RIGGER_DATA_DIR", dir.join("data"))
            .env("RIGGER_RELEASES", &self.place)
            .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
            .env("CODEX_HOME", dir.join("codex"))
            .env("GEMINI_CLI_HOME", dir)
            .env("PATH", std::env::join_paths(path).unwrap())
            .env_remove("RIGGER_ASSISTANT")
            .env_remove("RIGGER_SKILLS_DIR")
            .arg("update")
            .args(args);
        run
    }

    fn said(&self, args: &[&str]) -> String {
        let out = self.run_from(&self.exe, args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    }

    /// Why it was refused.
    fn refused(&self, exe: &Path) -> String {
        let out = self.run_from(exe, &[]).assert().failure();
        String::from_utf8_lossy(&out.get_output().stderr).into_owned()
    }

    /// Puts out the archive of a release for this machine, with `rigger` in it.
    fn put_out(&self, tag: &str, rigger: &[u8]) {
        let target = match std::env::consts::OS {
            "windows" => "x86_64-pc-windows-msvc",
            "macos" => "aarch64-apple-darwin",
            _ => "x86_64-unknown-linux-musl",
        };
        let name = format!("rigger-{tag}-{target}");
        let folder = self.dir.path().join(&name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(NAME), rigger).unwrap();
        let mut pack = if cfg!(windows) {
            let mut pack = Command::new("powershell");
            let line = format!("Compress-Archive -Path '{name}' -DestinationPath '{name}.zip'");
            pack.args(["-NoProfile", "-Command", &line]);
            pack
        } else {
            let mut pack = Command::new("tar");
            pack.args(["czf", &format!("{name}.tar.gz"), &name]);
            pack
        };
        pack.current_dir(self.dir.path()).assert().success();
    }
}

#[test]
fn a_newer_release_takes_the_place_of_the_program_that_asked_for_it() {
    let installed = Installed::new("v99.0.0", &["v99.0.0"]);
    let said = installed.said(&["--check"]);
    assert!(said.contains("rigger 99.0.0 is out") && said.contains("`rigger update` brings it in"), "{said}");
    assert!(said.contains("/releases/tag/v99.0.0"), "{said}");
    // A program that starts and is not the one there was.
    let mut new = b"#!/bin/sh\n# ".to_vec();
    if cfg!(windows) {
        new = std::fs::read(&installed.exe).unwrap();
    }
    new.extend(b"the new rigger\n");
    installed.put_out("v99.0.0", &new);
    let said = installed.said(&[]);
    assert!(said.contains(&format!("Updated rigger from {} to 99.0.0", env!("CARGO_PKG_VERSION"))), "{said}");
    assert!(std::fs::read(&installed.exe).unwrap() == new, "the old program is still there");
}

/// The builds for Linux once asked for a newer system than most people have:
/// an update to one took a rigger that worked away.
#[test]
fn a_release_that_does_not_start_here_leaves_the_program_as_it_was() {
    let installed = Installed::new("v99.0.0", &["v99.0.0"]);
    let before = std::fs::read(&installed.exe).unwrap();
    installed.put_out("v99.0.0", b"not a program");
    let why = installed.refused(&installed.exe);
    assert!(why.contains("does not start on this system, so nothing was changed"), "{why}");
    assert!(std::fs::read(&installed.exe).unwrap() == before, "the program was replaced");
    let beside = std::fs::read_dir(installed.exe.parent().unwrap()).unwrap();
    let left: Vec<_> = beside
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().contains(".new"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// The new rigger is connected to those the old one was connected to: a person
/// who kept one of their assistants apart is not asked again at every release.
#[test]
fn an_update_goes_to_the_assistants_that_were_connected() {
    let installed = Installed::new("v99.0.0", &["v99.0.0"]);
    let home = installed.dir.path();
    std::fs::create_dir_all(home.join("assistants")).unwrap();
    for name in ["claude", "codex"] {
        program(&home.join("assistants"), name, "exit /b 0", "exit 0");
        std::fs::create_dir_all(home.join(name)).unwrap();
    }
    let hooks = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"rigger session end --remind"}]}]}}"#;
    std::fs::write(home.join("codex").join("hooks.json"), hooks).unwrap();
    installed.put_out("v99.0.0", &std::fs::read(&installed.exe).unwrap());
    let said = installed.said(&[]);
    assert!(home.join("codex/skills/line/SKILL.md").is_file(), "{said}");
    assert_eq!(std::fs::read_dir(home.join("claude")).unwrap().count(), 0, "one nobody connected was connected");
}

#[test]
fn a_release_that_does_not_come_down_leaves_the_program_as_it_was() {
    let installed = Installed::new("v99.0.0", &["v99.0.0"]);
    let before = std::fs::metadata(&installed.exe).unwrap().len();
    let why = installed.refused(&installed.exe);
    assert!(why.contains("did not bring in rigger 99.0.0; this one is where it was"), "{why}");
    assert_eq!(std::fs::metadata(&installed.exe).unwrap().len(), before);
    assert!(installed.said(&["--check"]).contains("99.0.0"));
}

#[test]
fn the_alpha_is_for_whoever_asked_for_it() {
    let current = concat!("v", env!("CARGO_PKG_VERSION"));
    // An early build goes on with the early ones until its person says, and
    // goes back to a release though its number is the lower one.
    let early = current.contains('-');
    let release = if early { "v1.0.0" } else { current };
    let unasked = if early { "alpha" } else { "stable" };
    let of_stable = if early { "1.0.0".into() } else { Value::Null };

    let tags = ["v99.0.0-alpha.10", release, "v99.0.0-alpha.9", "lacodda-mcp-v100.0.0"];
    let installed = Installed::new(release, &tags);
    let newest = |args: &[&str]| -> Value { serde_json::from_str(&installed.said(args)).unwrap() };
    assert_eq!(newest(&["--check", "--json"])["channel"], unasked);
    let stable = newest(&["--check", "--json", "--channel", "stable"]);
    assert_eq!((&stable["channel"], &stable["newest"]), (&"stable".into(), &of_stable));
    let alpha = newest(&["--check", "--json", "--channel", "alpha"]);
    assert_eq!((&alpha["channel"], &alpha["newest"]), (&"alpha".into(), &"99.0.0-alpha.10".into()));
    // Chosen once, it stays chosen.
    assert_eq!(newest(&["--check", "--json"])["channel"], "alpha");
    let back = installed.said(&["--check", "--channel", "stable"]);
    let told = if early {
        "rigger 1.0.0 is out"
    } else {
        "is the newest of the stable channel"
    };
    assert!(back.contains(told), "{back}");
}

#[test]
fn a_program_another_hand_put_there_is_left_to_it() {
    let installed = Installed::new("v99.0.0", &["v99.0.0"]);
    for (place, command) in [
        ("node_modules/@lacodda/rigger", "`npm install -g @lacodda/rigger@99.0.0` brings it in"),
        (".cargo/bin", "`cargo install rigger --version 99.0.0` brings it in"),
    ] {
        let dir = installed.dir.path().join(place);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(NAME);
        put_program(&installed.exe, &exe);
        let why = installed.refused(&exe);
        assert!(why.contains(command), "{why}");
    }
}
