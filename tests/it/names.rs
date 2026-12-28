//! The repository speaks of made-up projects.
//!
//! Examples, comments and fixtures are easiest to write from the projects at
//! hand, and a reader then has to know what each of those is to follow a page
//! about something else. So a product of the line is named here only where
//! rigger truly deals with it, and everything else is a sample, a widget or a
//! gadget. A rule nobody checks does not hold: this one is checked against the
//! line's own registry, which the documentation publishes.

use std::path::Path;

use serde_json::Value;

/// The programs rigger runs, reads the words of, or is released by, and the
/// library its window is drawn with.
const NEIGHBOURS: [&str; 8] = ["rigger", "dowel", "furca", "kasl", "lyrn", "nooma", "scheda", "turnout"];

/// What a reader opens. The decisions and the changelog are not here: they say
/// what happened, and to whom.
const READ: [&str; 10] = [
    "README.md",
    "crates",
    "desktop/src",
    "desktop/src-tauri/src",
    "desktop/tools",
    "docs/src",
    "npm",
    "src",
    "tests",
    "tools",
];
/// Copied from the library as they are, with what it says of itself.
const COPIED: &str = "desktop/src/components/ui";

#[test]
fn only_a_neighbour_is_called_by_its_name() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let registry: Value = serde_json::from_str(&std::fs::read_to_string(root.join("docs/public/line.json")).unwrap()).unwrap();
    let names: Vec<&str> = registry["products"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|product| product["name"].as_str())
        .filter(|name| !NEIGHBOURS.contains(name))
        .collect();
    assert!(!names.is_empty(), "the registry names nobody");
    let mut named = Vec::new();
    for place in READ {
        look(root, &root.join(place), &names, &mut named);
    }
    assert!(named.is_empty(), "a sample, a widget or a gadget would do here:\n{}", named.join("\n"));
}

fn look(root: &Path, path: &Path, names: &[&str], named: &mut Vec<String>) {
    if path.ends_with(COPIED) {
        return;
    }
    if path.is_dir() {
        for entry in std::fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name() != "node_modules" {
                look(root, &entry.path(), names, named);
            }
        }
        return;
    }
    // A picture or an archive has no words.
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let place = path.strip_prefix(root).unwrap().display();
    for (at, line) in text.lines().enumerate() {
        // The words inside a migration are in every record it was run on, and
        // one that shipped never changes.
        if path.ends_with("src/migrations.rs") && line.trim_start().starts_with("--") {
            continue;
        }
        if let Some(name) = names.iter().find(|name| says(&line.to_lowercase(), name)) {
            named.push(format!("  {place}:{}: {name}", at + 1));
        }
    }
}

/// Whether `line` has `name` as a word of its own.
fn says(line: &str, name: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(name)
        .any(|(at, _)| !line[..at].ends_with(part) && !line[at + name.len()..].starts_with(part))
}

#[test]
fn a_name_is_a_word_and_not_a_part_of_one() {
    for (line, said) in [
        ("rigger link add delta", true),
        ("`delta-core` is the library", true),
        ("the deltas of two texts", false),
        ("sub_delta", false),
        ("дельта", false),
    ] {
        assert_eq!(says(line, "delta"), said, "{line}");
    }
}
