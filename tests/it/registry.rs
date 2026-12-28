//! The public registry of the line: what is in it is what GitHub calls public.

use std::path::Path;

use predicates::prelude::*;
use serde_json::{Value, json};

use crate::common::{git, init, program, rigger};

/// A line of a public product, a public one whose mark is not drawn, a private
/// one, one kept elsewhere, one retired and a folder of texts - and a `gh` that
/// knows of them what GitHub would.
struct Line {
    data: tempfile::TempDir,
    gh: std::path::PathBuf,
}

const MARK: [&str; 8] = [
    "--code",
    "sa",
    "--accent",
    "#3FA873",
    "--form",
    "cli",
    "--docs",
    "https://example.github.io/sample/",
];

impl Line {
    fn new() -> Line {
        let data = tempfile::tempdir().unwrap();
        init(data.path());
        let github = |name: &str| format!("https://github.com/acme/{name}.git");
        for (name, remote) in [
            ("sample", Some(github("sample"))),
            ("gadget", Some(github("gadget"))),
            ("secret", Some(github("secret"))),
            ("attic", Some(github("attic"))),
            ("delta", Some("git@git.example.com:acme/delta.git".to_string())),
            ("texts", None),
        ] {
            let root = data.path().join(name);
            std::fs::create_dir_all(&root).unwrap();
            if let Some(remote) = remote {
                git(&root, &["init", "--quiet"]);
                git(&root, &["remote", "add", "origin", &remote]);
            }
            rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
        }
        let sample = "[package]\nname = \"sample\"\ndescription = \"A sample product\"\n";
        std::fs::write(data.path().join("sample").join("Cargo.toml"), sample).unwrap();
        rigger(data.path()).args(["project", "mark", "sample"]).args(MARK).assert().success();
        rigger(data.path())
            .args(["project", "retire", "attic", "--why", "Folded into sample."])
            .assert()
            .success();

        // In the order they are asked about: by name, those on GitHub.
        let said = data.path().join("said.json");
        let open = |name: &str, release: Value| json!({ "isPrivate": false, "url": format!("https://github.com/acme/{name}"), "latestRelease": release });
        let answer = json!({ "data": {
            "r0": open("gadget", Value::Null),
            "r1": open("sample", json!({ "tagName": "v0.3.0", "publishedAt": "2026-10-02T10:00:00Z" })),
            "r2": { "isPrivate": true, "url": "https://github.com/acme/secret", "latestRelease": null },
        } });
        std::fs::write(&said, answer.to_string()).unwrap();
        let gh = program(data.path(), "gh", &format!("type \"{}\"", said.display()), &format!("cat '{}'", said.display()));
        Line { data, gh }
    }

    fn export(&self, args: &[&str]) -> assert_cmd::assert::Assert {
        rigger(self.data.path())
            .env("RIGGER_GH", &self.gh)
            .args(["export", "--line"])
            .args(args)
            .assert()
    }

    fn file(&self) -> std::path::PathBuf {
        self.data.path().join("line.json")
    }
}

fn said(run: &assert_cmd::assert::Assert) -> (String, String) {
    let out = run.get_output();
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    (text(&out.stdout), text(&out.stderr))
}

#[test]
fn the_registry_publishes_what_is_public_and_nothing_else() {
    let line = Line::new();
    let (json, beside) = said(&line.export(&[]).success());
    let registry: Value = serde_json::from_str(&json).expect("the registry is JSON");
    assert_eq!(
        registry["products"],
        json!([
            // Its mark is not drawn yet, and it is part of the line all the same.
            { "name": "gadget", "repository": "https://github.com/acme/gadget" },
            {
                "name": "sample", "about": "A sample product", "mark": "sa", "accent": "#3FA873", "form": "cli",
                "repository": "https://github.com/acme/sample", "release": "v0.3.0", "released_at": "2026-10-02",
                "docs": "https://example.github.io/sample/",
            },
        ])
    );
    // Whoever writes it hears what is missing, and the file does not.
    assert!(beside.contains("secret is left out: its repository is private"), "{beside}");
    assert!(beside.contains("delta is left out: it has no repository on GitHub"), "{beside}");
    for nobody in ["attic", "texts"] {
        assert!(!beside.contains(nobody), "{beside}");
    }
}

#[test]
fn nothing_is_published_while_github_says_nothing() {
    let line = Line::new();
    let silent = program(line.data.path(), "silent", "exit /b 1", "exit 1");
    let file = line.file();
    for gh in [Some(&silent), None] {
        let mut run = rigger(line.data.path());
        if let Some(gh) = gh {
            run.env("RIGGER_GH", gh);
        }
        run.args(["export", "--line", "--to"])
            .arg(&file)
            .assert()
            .failure()
            .stderr(predicate::str::contains("GitHub did not say which repositories are public"));
        assert!(!file.exists());
    }
}

/// The one mistake this command can make is the one that cannot be taken
/// back. So the guard is checked by making it fire, not by trusting it.
#[test]
fn a_registry_carrying_a_private_path_is_refused_before_it_is_written() {
    let line = Line::new();
    // A description is read from the manifest and goes into the registry, so a
    // manifest is how a path gets in without anyone meaning it to.
    let manifest = "[package]\nname = \"sample\"\ndescription = \"the one in C:\\\\Projects\\\\sample\"\n";
    std::fs::write(line.data.path().join("sample").join("Cargo.toml"), manifest).unwrap();
    line.export(&["--to", &line.file().display().to_string()])
        .failure()
        .stderr(predicate::str::contains("path on a machine"));
    assert!(!line.file().exists(), "nothing is written when the check refuses");
}

#[test]
fn a_repository_given_an_address_later_is_found_by_the_next_sync() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let root = data.path().join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet"]);
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    let remote = |data: &Path| crate::common::json(data, &["project", "list"])[0]["remote"].clone();
    assert_eq!(remote(data.path()), Value::Null);
    git(&root, &["remote", "add", "origin", "https://github.com/acme/sample.git"]);
    let sync = |said: &str| {
        let out = crate::common::output(data.path(), &["sync"]);
        assert_eq!(out.contains("address    https://github.com/acme/sample.git"), said == "said", "{out}");
    };
    sync("said");
    sync("nothing");
    assert_eq!(remote(data.path()), "https://github.com/acme/sample.git");

    // Whoever reads git learns it: nobody has to know which command does.
    git(&root, &["remote", "set-url", "origin", "https://github.com/acme/widget.git"]);
    crate::common::output(data.path(), &["queue"]);
    assert_eq!(remote(data.path()), "https://github.com/acme/widget.git");
}
