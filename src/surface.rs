//! What a script, a hook or an assistant may lean on: the commands with their
//! arguments, the fields of `--json`, the tools of the server, the settings and
//! the variables of the environment.
//!
//! All of it is written down in `tests/surface.txt`, one promise a line, and
//! held to it here. A line that is gone, or a call that needs what it did not
//! need before, breaks whoever leans on it: inside a major version that is
//! refused (docs/adr/0018). A line that is new is written down with
//! `RIGGER_BLESS=1 cargo test --lib surface`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use clap::{ArgAction, CommandFactory};
use serde_json::Value;

use crate::cli::Cli;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn written() -> PathBuf {
    root().join("tests/surface.txt")
}

/// The marks at the end of a line that say what a call may leave out. A line
/// without one, new on what was there before, is something a call now needs.
const MAY_BE_LEFT_OUT: &str = " may be left out";

/// The command line: every command, what it takes, and which of it is needed.
fn commands(command: &clap::Command, path: &str, out: &mut BTreeSet<String>) {
    out.insert(path.to_string());
    for alias in command.get_all_aliases() {
        let (before, _) = path.rsplit_once(' ').unwrap_or((path, ""));
        out.insert(format!("{before} {alias} is {path}"));
    }
    for arg in command.get_arguments() {
        // Said once, on the root, and taken by every command.
        if (arg.is_global_set() && path != "rigger") || matches!(arg.get_id().as_str(), "help" | "version") {
            continue;
        }
        let takes_a_value = matches!(arg.get_action(), ArgAction::Set | ArgAction::Append);
        let name = match (arg.get_index(), arg.get_long()) {
            (Some(at), _) => format!("{path} <{at}>"),
            (None, Some(long)) if takes_a_value => format!("{path} --{long} <value>"),
            (None, Some(long)) => format!("{path} --{long}"),
            (None, None) => panic!("an argument of `{path}` has neither a place nor a long name: {}", arg.get_id()),
        };
        if arg.get_num_args().is_some_and(|n| n.max_values() > 1) || matches!(arg.get_action(), ArgAction::Append) {
            out.insert(format!("{name} several times"));
        }
        if !arg.is_required_set() {
            out.insert(format!("{name}{MAY_BE_LEFT_OUT}"));
        }
        if let Some(short) = arg.get_short() {
            out.insert(format!("{name} is -{short}"));
        }
        if takes_a_value {
            for value in arg.get_possible_values().iter().filter(|value| !value.is_hide_set()) {
                out.insert(format!("{name} takes {}", value.get_name()));
            }
        }
        out.insert(name);
    }
    for sub in command.get_subcommands().filter(|sub| sub.get_name() != "help" && !sub.is_hide_set()) {
        commands(sub, &format!("{path} {}", sub.get_name()), out);
    }
}

/// The fields of `--json`, as the reference pages list them; that they are the
/// ones printed is what `json_contract` checks.
fn fields(out: &mut BTreeSet<String>) {
    const MARKER: &str = "<!-- json: ";
    for page in std::fs::read_dir(root().join("docs/src/content/docs/reference")).unwrap() {
        let text = std::fs::read_to_string(page.unwrap().path()).unwrap();
        for (at, _) in text.match_indices(MARKER) {
            let (leaves, table) = text[at + MARKER.len()..].split_once(" -->").unwrap();
            let rows = table
                .lines()
                .map(str::trim)
                .skip_while(|line| !line.starts_with('|'))
                .take_while(|line| line.starts_with('|'));
            for row in rows {
                let mut cells = row.trim_matches('|').split('|').map(str::trim);
                let (Some(field), Some(types)) = (cells.next(), cells.next()) else { continue };
                let Some(field) = field.strip_prefix('`').and_then(|field| field.strip_suffix('`')) else {
                    continue;
                };
                for leaf in leaves.split(',') {
                    out.insert(format!("rigger {} --json: {field} is {types}", leaf.trim()));
                }
            }
        }
    }
}

/// The tools of the server and what each takes.
fn tools(out: &mut BTreeSet<String>) {
    for tool in crate::mcp::listed() {
        let name = format!("tool {}", tool["name"].as_str().unwrap());
        out.insert(name.clone());
        let needed: Vec<&Value> = tool["inputSchema"]["required"].as_array().into_iter().flatten().collect();
        for (argument, takes) in tool["inputSchema"]["properties"].as_object().unwrap() {
            let argument_name = format!("{name} {argument}");
            if !needed.iter().any(|needed| *needed == argument) {
                out.insert(format!("{argument_name}{MAY_BE_LEFT_OUT}"));
            }
            for value in takes["enum"].as_array().into_iter().flatten() {
                out.insert(format!("{argument_name} takes {}", value.as_str().unwrap()));
            }
            out.insert(format!("{argument_name} is {}", takes["type"].as_str().unwrap()));
        }
    }
}

/// The settings, and the variables of the environment that a page tells of.
fn settings(out: &mut BTreeSet<String>) {
    out.extend(crate::config::SETTINGS.iter().map(|setting| format!("setting {}", setting.key)));
    let mut folders = vec![root().join("docs/src/content/docs")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for named in text.split('`').skip(1).step_by(2).filter(|named| named.starts_with("RIGGER_")) {
                let name: String = named.chars().take_while(|c| c.is_ascii_uppercase() || *c == '_').collect();
                if name != "RIGGER_" {
                    out.insert(format!("variable {name}"));
                }
            }
        }
    }
}

fn surface() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut command = Cli::command();
    command.build();
    commands(&command, "rigger", &mut out);
    fields(&mut out);
    tools(&mut out);
    settings(&mut out);
    out
}

/// What of `now` breaks whoever leaned on `before`.
fn broken(before: &BTreeSet<String>, now: &BTreeSet<String>) -> Vec<String> {
    let mut out: Vec<String> = before.difference(now).map(|gone| format!("gone: {gone}")).collect();
    for new in now.difference(before) {
        let argument = match new.strip_prefix("tool ") {
            Some(tool) => tool.split_once(' ').and_then(|(name, rest)| {
                rest.split_once(" is ")
                    .map(|(argument, _)| (format!("tool {name}"), format!("tool {name} {argument}")))
            }),
            None if new.ends_with('>') => new
                .rfind(" <")
                .map(|at| new[..at].rfind(" --").filter(|_| new.ends_with("<value>")).unwrap_or(at))
                .map(|at| (new[..at].to_string(), new.clone())),
            None => None,
        };
        // An argument of a command that was there, and one it cannot go without.
        if let Some((owner, argument)) = argument
            && before.contains(&owner)
            && !now.contains(&format!("{argument}{MAY_BE_LEFT_OUT}"))
            && !before.iter().any(|line| line.starts_with(&format!("{argument} ")))
        {
            out.push(format!("needed now: {argument}"));
        }
    }
    out
}

/// The major version whose promise is written down, and the promise.
fn promised() -> (u32, BTreeSet<String>) {
    let text = std::fs::read_to_string(written()).unwrap_or_default().replace("\r\n", "\n");
    let (first, rest) = text.split_once('\n').unwrap_or_default();
    let major = first.rsplit(' ').next().and_then(|major| major.parse().ok()).unwrap_or(0);
    (major, rest.lines().map(str::to_string).collect())
}

#[test]
fn what_is_leaned_on_is_what_was_promised() {
    let major: u32 = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap();
    let now = surface();
    let (promised_by, before) = promised();
    let broken = broken(&before, &now);
    if promised_by == major && major > 0 {
        assert!(
            broken.is_empty(),
            "inside {major}.x this breaks whoever leans on it; keep it, or let it wait for the next major version:\n{}",
            broken.join("\n")
        );
    }
    if std::env::var_os("RIGGER_BLESS").is_some() {
        let lines: Vec<String> = now.into_iter().collect();
        std::fs::write(written(), format!("# The promise of rigger {major}\n{}\n", lines.join("\n"))).unwrap();
        return;
    }
    let new: Vec<&String> = now.difference(&before).collect();
    assert!(
        broken.is_empty() && new.is_empty() && promised_by == major,
        "tests/surface.txt is behind; `RIGGER_BLESS=1 cargo test --lib surface` writes it:\n{}\nnew: {new:#?}",
        broken.join("\n")
    );
}

#[test]
fn a_break_is_told_from_an_addition() {
    let lines = |lines: &[&str]| lines.iter().map(|line| line.to_string()).collect::<BTreeSet<_>>();
    let before = lines(&[
        "rigger add",
        "rigger add <1>",
        "rigger add --title <value>",
        "rigger add --title <value> may be left out",
        "tool wish",
        "tool wish text is string",
    ]);
    let and = |more: &[&str]| before.union(&lines(more)).cloned().collect::<BTreeSet<_>>();
    // Something new that nobody has to say.
    for added in [
        &["rigger remove", "rigger remove <1>"][..],
        &["rigger add --notes <value>", "rigger add --notes <value> may be left out"],
        &["rigger add --quiet", "rigger add --quiet may be left out"],
        &["rigger add <1> takes several"],
        &["tool wish from is string", "tool wish from may be left out"],
        &["tool event", "tool event id is integer"],
        &["rigger add --json: id is integer"],
    ] {
        assert_eq!(broken(&before, &and(added)), Vec::<String>::new(), "{added:?}");
    }
    // Something a call has to say from now on.
    for (needed, named) in [
        ("rigger add <2>", "needed now: rigger add <2>"),
        ("rigger add --notes <value>", "needed now: rigger add --notes <value>"),
        ("tool wish from is string", "needed now: tool wish from"),
    ] {
        assert_eq!(broken(&before, &and(&[needed])), [named]);
    }
    // And something that is not there any more.
    for gone in [
        "rigger add --title <value>",
        "rigger add --title <value> may be left out",
        "tool wish text is string",
    ] {
        let now: BTreeSet<String> = before.iter().filter(|line| *line != gone).cloned().collect();
        assert_eq!(broken(&before, &now), [format!("gone: {gone}")]);
    }
}
