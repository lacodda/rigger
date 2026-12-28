//! An answer reaches whoever asked for it whole.
//!
//! An assistant's shell shows an answer of up to some thirty thousand bytes,
//! and of a longer one the first two thousand and the name of a file. Such a
//! shell keeps what a command prints in a file, which is how it is told from a
//! pipe; so these tests print into a file, both streams of it, as it does.

use std::path::Path;

use crate::common::{init, json, output, refusal, rigger};

/// The shortest answer an assistant was seen to get cut.
const CUT: usize = 30_000;

/// What an assistant's shell keeps of a command.
fn to_an_assistant(data: &Path, args: &[&str]) -> String {
    let path = data.join("answer.txt");
    let file = std::fs::File::create(&path).unwrap();
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_rigger"))
        .args(args)
        .env("RIGGER_DATA_DIR", data)
        .env("RIGGER_SKILLS_DIR", data.join("skills"))
        .env("CLAUDE_CONFIG_DIR", data.join("assistant"))
        .env_remove("RIGGER_PROFILE")
        .env("CLAUDECODE", "1")
        .stdout(file.try_clone().unwrap())
        .stderr(file)
        .status()
        .unwrap();
    assert!(status.success(), "rigger {args:?}: {}", std::fs::read_to_string(&path).unwrap());
    std::fs::read_to_string(&path).unwrap()
}

const LINE: &str = "лист читается целиком, и ни одна строка его не теряется по дороге к тому, кто его спросил. ";

/// A project with a hub, and rules that run to a small book.
fn long_rules(data: &Path) -> std::path::PathBuf {
    init(data);
    let (root, hub) = (data.join("sample"), data.join("hub"));
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(hub.join("Исследования")).unwrap();
    output(data, &["project", "add", root.to_str().unwrap()]);
    let rules: String = (1..=40).map(|n| format!("## Правило {n}\n\n{}\n\n", LINE.repeat(12))).collect();
    std::fs::write(hub.join("Ритуалы.md"), format!("# Ритуалы\n\n{rules}")).unwrap();
    output(data, &["import", "sample", "--hub", hub.to_str().unwrap()]);
    hub
}

/// A project that has been worked on for a year, by its hub: hundreds of
/// versions and decisions, and a hundred notes.
fn a_long_life(data: &Path) {
    let hub = long_rules(data);
    let line = LINE.repeat(2);
    let versions = |from: usize, to: usize, bullet: &str| -> String {
        (from..to)
            .map(|n| {
                let tasks: String = (1..=6).map(|k| format!("- {bullet}{n}.{k} {line}\n")).collect();
                format!("## v0.{n}.0 · Версия под номером {n}, о которой есть что сказать\n\n{tasks}\n")
            })
            .collect()
    };
    let decisions: String = (0..220)
        .map(|n| format!("## 2026-{:02}-{:02} · Решение {n}\n\n{}\n\n", n / 28 + 1, n % 28 + 1, line.repeat(3)))
        .collect();
    for (name, text) in [
        ("План.md", format!("# План\n\n{}", versions(200, 280, "[ ] "))),
        ("Изменения.md", format!("# Изменения\n\n{}", versions(1, 200, ""))),
        ("Решения.md", format!("# Решения\n\n{decisions}")),
    ] {
        std::fs::write(hub.join(name), text).unwrap();
    }
    for n in 0..260 {
        let note = format!("Исследования/2026-{:02}-{:02} — Заметка с длинным названием {n}.md", n / 28 + 1, n % 28 + 1);
        std::fs::write(hub.join(note), format!("# Заметка с длинным названием, под номером {n}\n\n{line}\n")).unwrap();
    }
    output(data, &["import", "sample", "--hub", hub.to_str().unwrap()]);
}

/// The guard: no command that reads the record is cut without saying so
/// first, however long the record has grown.
#[test]
fn no_answer_of_a_long_record_arrives_cut() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    a_long_life(data);
    let ids: Vec<String> = (1..=90).map(|id| id.to_string()).collect();
    let events: Vec<&str> = std::iter::once("event").chain(ids.iter().map(String::as_str)).collect();
    let numbers: Vec<String> = (200..280).map(|n| format!("v0.{n}.0")).collect();
    let versions: Vec<&str> = ["version", "show", "sample"].into_iter().chain(numbers.iter().map(String::as_str)).collect();
    // Longer than is shown, or the guard would be watching over nothing.
    let long: Vec<Vec<&str>> = vec![
        events,
        versions,
        vec!["rules", "sample"],
        vec!["rules", "sample", "строка"],
        vec!["find", "строка", "--whole", "--limit", "80"],
        vec!["find", "строка", "--limit", "200"],
        vec!["doc", "list", "sample"],
        vec!["version", "list", "sample", "--all"],
    ];
    for command in &long {
        let bytes = output(data, command).len();
        assert!(bytes > CUT, "{bytes} bytes is not long: rigger {}", command.join(" "));
    }
    let others: Vec<Vec<&str>> = vec![
        vec!["rules", "sample", "--part", "2"],
        vec!["doc", "show", "sample", "rituals", "--part", "1"],
        vec!["version", "list", "sample"],
        vec!["version", "show", "sample"],
        vec!["context", "sample"],
        vec!["show", "sample"],
        vec!["tail", "sample"],
        vec!["later", "list", "sample"],
        vec!["digest", "sample"],
        vec!["session", "start", "sample"],
        vec!["find", "--project", "sample", "--kind", "decision", "--limit", "200"],
        vec!["queue"],
        vec!["today"],
        vec!["inbox"],
        vec!["doctor", "--hubs"],
        vec!["task", "list"],
    ];
    let mut cut = Vec::new();
    for command in long.iter().chain(&others) {
        let bytes = to_an_assistant(data, command).len();
        if bytes > CUT {
            cut.push(format!("{bytes} bytes: rigger {}", command[..command.len().min(6)].join(" ")));
        }
    }
    assert!(cut.is_empty(), "longer than an assistant is shown:\n{}", cut.join("\n"));
}

#[test]
fn the_rules_come_in_parts_and_every_word_of_them_is_in_one() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    long_rules(data);
    let whole = output(data, &["rules", "sample"]);
    assert!(whole.len() > 2 * CUT);
    // A person has a screen that scrolls, and a pipe has a program behind it,
    // which would take a part of the rules for the rules.
    assert!(!whole.contains("--part"));
    let piped = rigger(data).args(["rules", "sample"]).env("CLAUDECODE", "1").assert().success();
    assert_eq!(String::from_utf8_lossy(&piped.get_output().stdout), whole);

    let first = to_an_assistant(data, &["rules", "sample"]);
    let count: usize = first.split_once("Part 1 of ").unwrap().1.split_once(':').unwrap().0.parse().unwrap();
    let parts: Vec<String> = (1..=count)
        .map(|n| to_an_assistant(data, &["rules", "sample", "--part", &n.to_string()]))
        .collect();
    assert_eq!(parts[0], first);
    for number in 1..=40 {
        let heading = format!("\n## Правило {number}\n");
        assert_eq!(parts.iter().filter(|part| part.contains(&heading)).count(), 1, "{heading}");
    }
    // The first says where the rest is, in words that can be typed.
    assert!(first.contains(&format!("`rigger rules sample --part {count}`: Правило ")), "{}", &first[..600]);
    let refused = refusal(data, &["rules", "sample", "--part", "99"]);
    assert!(refused.contains(&format!("comes in {count} parts, and there is no part 99")), "{refused}");
}

/// What is left out is named by the command that reads it, and reading on by
/// those commands comes to an end with everything read.
#[test]
fn events_left_out_are_read_by_the_command_that_names_them() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    a_long_life(data);
    let mut command: Vec<String> = std::iter::once("event".to_string()).chain((1..=60).map(|id| id.to_string())).collect();
    let mut read = Vec::new();
    loop {
        let args: Vec<&str> = command.iter().map(String::as_str).collect();
        let said = to_an_assistant(data, &args);
        read.extend(said.lines().filter_map(|line| line.strip_prefix('[')?.split_once("] ")?.0.parse::<u32>().ok()));
        let Some((_, rest)) = said.split_once("not shown, for the answer to arrive whole: `rigger ") else {
            break;
        };
        command = rest.split_once('`').unwrap().0.split(' ').map(str::to_string).collect();
    }
    assert_eq!(read, (1..=60).collect::<Vec<_>>());
}

/// A document is saved and written back, so it is never given in part unasked:
/// the warning goes ahead of it, and beside it.
#[test]
fn a_long_document_is_printed_whole_and_says_it_will_be_cut() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    long_rules(data);
    let whole = json(data, &["doc", "show", "sample", "rituals"])["body"].as_str().unwrap().to_string();
    let said = to_an_assistant(data, &["doc", "show", "sample", "rituals"]);
    assert!(
        said.starts_with("note: ") && said.contains("`rigger doc show sample rituals --part 1`"),
        "{}",
        &said[..300]
    );
    assert!(said.contains(&whole));
    let part = to_an_assistant(data, &["doc", "show", "sample", "rituals", "--part", "2"]);
    assert!(part.starts_with("Part 2 of ") && part.len() < CUT);
    // To a person, and to a program, nothing is said.
    let shown = rigger(data).args(["doc", "show", "sample", "rituals"]).assert().success();
    assert!(shown.get_output().stderr.is_empty());
}
