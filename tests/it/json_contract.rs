//! The JSON every command prints is a contract, and this is its gate.
//!
//! `--json` is one flag on the root of the command line, so every command
//! accepts it by construction. Accepting is not keeping: a command that took
//! the flag and printed its sentences anyway would break the program reading
//! it, and a field renamed for taste would break it more quietly still.
//!
//! So every leaf command is run here with `--json` against one synthetic
//! record, rich enough to fill every field: its output has to parse as one
//! JSON document, and every field in it - each path through objects and
//! arrays, with its type - has to be written down in the "JSON" table of
//! the command's reference page, and every row of that table has to be
//! seen. A field renamed, removed, retyped or added without its row is a
//! red build rather than a surprise for whoever reads the output.
//!
//! The record is synthetic throughout: made-up projects, made-up tickets.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use assert_cmd::Command as TestCommand;
use serde_json::Value;

use crate::common::{ASSISTANTS, commit, ffmpeg, git, program, releases};

/// Commands with no `--json` document of their own, and why.
const EXEMPT: &[(&str, &str)] = &[("mcp", "it speaks JSON-RPC on stdin and stdout; there is no one document to print")];

/// Fewer leaves than this means the help went unread, not that the CLI shrank.
const AT_LEAST: usize = 70;

fn rigger_bin() -> TestCommand {
    TestCommand::cargo_bin("rigger").unwrap()
}

fn help_of(args: &[&str]) -> String {
    let out = rigger_bin().args(args).arg("--help").output().unwrap();
    assert!(out.status.success(), "rigger {args:?} --help failed");
    String::from_utf8(out.stdout).unwrap()
}

/// The names under `Commands:` in a help text.
fn commands_in(help: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in help.lines() {
        if line.trim_end() == "Commands:" {
            inside = true;
            continue;
        }
        if inside {
            if line.trim().is_empty() {
                break;
            }
            if let Some(name) = line.strip_prefix("  ").and_then(|l| l.split_whitespace().next())
                && name != "help"
            {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Every leaf command, `task new` style, read from the help the binary
/// prints - so a command added to the CLI is a command this gate asks
/// about, without anybody remembering to list it.
fn leaves() -> Vec<String> {
    let mut out = Vec::new();
    for top in commands_in(&help_of(&[])) {
        let help = help_of(&[&top]);
        let subs = commands_in(&help);
        if subs.is_empty() {
            out.push(top);
        } else {
            // Subcommands in brackets, or a usage line of its own beside the
            // one with a subcommand: it also runs on its own.
            let usage: Vec<&str> = help
                .lines()
                .skip_while(|l| !l.starts_with("Usage:"))
                .take_while(|l| !l.trim().is_empty())
                .collect();
            // A group that lists what it has when no word is given prints what
            // its `list` does: see `cli::a_group_without_a_word_is_its_list`.
            let bare = help.contains("[COMMAND]") || usage.iter().any(|l| !l.contains("<COMMAND>"));
            if bare && !subs.iter().any(|sub| sub == "list") {
                out.push(top.clone());
            }
            out.extend(subs.into_iter().map(|s| format!("{top} {s}")));
        }
    }
    out
}

/// What one run of the gate saw: for every leaf, every path with the types
/// it came in.
type Seen = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

struct Record {
    data: PathBuf,
    env: Vec<(String, OsString)>,
    seen: Seen,
    /// Runs that failed or printed something other than one JSON document.
    /// Kept rather than panicked on, so one run of the gate names them all.
    broken: Vec<String>,
}

impl Record {
    /// Runs `rigger <args> --json`, insists it succeeds with one JSON
    /// document, and files every path of it under `leaf`.
    fn json(&mut self, leaf: &str, args: &[&str]) -> Value {
        self.document(leaf, args, true)
    }

    /// The same of a command that leaves with 1 and prints its document all
    /// the same: a record that is damaged is told of so.
    fn red(&mut self, leaf: &str, args: &[&str]) -> Value {
        self.document(leaf, args, false)
    }

    fn document(&mut self, leaf: &str, args: &[&str], done: bool) -> Value {
        let mut cmd = rigger_bin();
        cmd.env("RIGGER_DATA_DIR", &self.data);
        cmd.env("RIGGER_SKILLS_DIR", self.data.join("skills"));
        cmd.env("CLAUDE_CONFIG_DIR", self.data.join("assistant"));
        for assistant in ASSISTANTS {
            cmd.env_remove(assistant);
        }
        for (key, value) in &self.env {
            cmd.env(key, value);
        }
        let out = cmd.args(args).arg("--json").output().unwrap();
        if out.status.success() != done {
            self.broken.push(format!(
                "{leaf}: rigger {args:?} --json {}: {}",
                if done { "failed" } else { "did not fail" },
                String::from_utf8_lossy(&out.stderr).trim()
            ));
            return Value::Null;
        }
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(e) => {
                let head: String = text.lines().take(3).collect::<Vec<_>>().join(" / ");
                self.broken
                    .push(format!("{leaf}: rigger {args:?} --json printed what is not one JSON document ({e}): {head}"));
                return Value::Null;
            }
        };
        let paths = self.seen.entry(leaf.to_string()).or_default();
        walk(&value, "", paths);
        value
    }

    fn with(&mut self, key: &str, value: impl Into<OsString>) {
        self.env.retain(|(k, _)| k != key);
        self.env.push((key.to_string(), value.into()));
    }
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Files every path under `at`: `key`, `key.inner`, `list[]`, `list[].key`.
/// The root itself is not a field and is not filed.
fn walk(value: &Value, at: &str, out: &mut BTreeMap<String, BTreeSet<String>>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                let path = if at.is_empty() { key.clone() } else { format!("{at}.{key}") };
                out.entry(path.clone()).or_default().insert(kind_of(inner).to_string());
                walk(inner, &path, out);
            }
        }
        Value::Array(items) => {
            let path = format!("{at}[]");
            for inner in items {
                out.entry(path.clone()).or_default().insert(kind_of(inner).to_string());
                walk(inner, &path, out);
            }
        }
        _ => {}
    }
}

/// One row of a page's JSON table: a path, which may hold `*` for a key
/// that is data rather than a name, and the types it may come in.
struct Row {
    path: String,
    types: BTreeSet<String>,
}

/// A JSON table, and the leaves whose output it documents. Commands that
/// print one shape - every write that answers with the card it changed -
/// share one table: `<!-- json: task new, task open -->`. A command that
/// prints two shapes - `priority` shows one weight or all of them - may
/// sit in two tables; its output is then held to their rows together.
struct Table {
    page: String,
    leaves: Vec<String>,
    rows: Vec<Row>,
}

/// Leaves documented on another command's page.
const PAGE_OF: &[(&str, &str)] = &[("wish", "note")];

/// The reference page a leaf is documented on.
fn page_of(leaf: &str) -> String {
    let top = leaf.split(' ').next().unwrap_or_default();
    PAGE_OF
        .iter()
        .find(|(l, _)| *l == top)
        .map(|(_, page)| page.to_string())
        .unwrap_or_else(|| top.to_string())
}

fn docs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/src/content/docs/reference")
}

const MARKER: &str = "<!-- json: ";

/// Every JSON table of every reference page: the table that follows each
/// marker `<!-- json: <leaf>[, <leaf>...] -->`.
fn tables() -> Result<Vec<Table>, String> {
    let mut out = Vec::new();
    let mut pages: Vec<PathBuf> = std::fs::read_dir(docs_dir())
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    pages.sort();
    for page in pages {
        let name = page.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&page).map_err(|e| format!("{}: {e}", page.display()))?;
        for (at, _) in text.match_indices(MARKER) {
            let rest = &text[at + MARKER.len()..];
            let Some(close) = rest.find(" -->") else {
                return Err(format!("{name}.md: a JSON marker is never closed"));
            };
            let leaves: Vec<String> = rest[..close].split(',').map(|l| l.trim().to_string()).collect();
            let mut rows = Vec::new();
            let mut in_table = false;
            for line in rest[close..].lines().skip(1) {
                let line = line.trim();
                if !line.starts_with('|') {
                    if in_table {
                        break;
                    }
                    continue;
                }
                in_table = true;
                let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
                let Some(path) = cells.first().and_then(|c| c.strip_prefix('`')).and_then(|c| c.strip_suffix('`')) else {
                    continue; // the header and the separator
                };
                let types = cells.get(1).copied().unwrap_or_default().split(" or ").map(|t| t.trim().to_string()).collect();
                rows.push(Row { path: path.to_string(), types });
            }
            if rows.is_empty() {
                return Err(format!("{name}.md: the JSON table of {leaves:?} has no rows"));
            }
            out.push(Table {
                page: name.clone(),
                leaves,
                rows,
            });
        }
    }
    Ok(out)
}

/// Whether a documented path names an emitted one: equal, except that a
/// `*` segment stands for any key.
fn names(documented: &str, emitted: &str) -> bool {
    let d: Vec<&str> = documented.split('.').collect();
    let e: Vec<&str> = emitted.split('.').collect();
    d.len() == e.len()
        && d.iter().zip(&e).all(|(d, e)| {
            if d == e {
                return true;
            }
            // `*` is one key and nothing more: `*[]` is the elements under
            // it, and `*` alone does not reach into them.
            match d.strip_prefix('*').map(|rest| e.strip_suffix(rest)) {
                Some(Some(key)) => !key.is_empty() && !key.contains("[]"),
                _ => false,
            }
        })
}

/// Commands that take a card where they take a project, and print of it what
/// another command does: that one's page documents it.
const OF_A_CARD: &[(&str, &str)] = &[("show", "task show"), ("context", "task context")];

/// Every way the documented and the printed disagree.
///
/// Forwards, per leaf: each path a command printed has a row, and came in
/// a type the row allows. Backwards, per table: each row was printed by
/// at least one of the commands that share it.
fn disagreements(leaves: &[String], seen: &Seen) -> Vec<String> {
    let tables = match tables() {
        Ok(tables) => tables,
        Err(why) => return vec![why],
    };
    let mut out = Vec::new();
    for table in &tables {
        for leaf in &table.leaves {
            if !leaves.contains(leaf) {
                out.push(format!("{}.md documents `{leaf}`, which the CLI does not have", table.page));
            } else if page_of(leaf) != table.page {
                out.push(format!("`{leaf}` is documented on {}.md; it belongs on {}.md", table.page, page_of(leaf)));
            }
        }
    }
    for leaf in leaves {
        if EXEMPT.iter().any(|(name, _)| name == leaf) {
            continue;
        }
        let Some(emitted) = seen.get(leaf) else {
            out.push(format!("{leaf}: never run here; add it to `fill`"));
            continue;
        };
        let of_a_card = OF_A_CARD.iter().find(|(name, _)| name == leaf).map(|(_, same)| *same);
        let told = |table: &&Table| table.leaves.iter().any(|name| name == leaf || Some(name.as_str()) == of_a_card);
        let rows: Vec<&Row> = tables.iter().filter(told).flat_map(|t| &t.rows).collect();
        if rows.is_empty() {
            out.push(format!("{leaf}: {}.md has no `{MARKER}{leaf} -->` before a JSON table", page_of(leaf)));
            continue;
        }
        for (path, types) in emitted {
            match rows.iter().find(|r| names(&r.path, path)) {
                None => out.push(format!("{leaf}: `{path}` ({}) is printed but not documented", join(types))),
                Some(row) => {
                    let stray: Vec<&String> = types.iter().filter(|t| !row.types.contains(*t)).collect();
                    if !stray.is_empty() {
                        out.push(format!("{leaf}: `{path}` came as {stray:?}, documented as {}", join(&row.types)));
                    }
                }
            }
        }
    }
    for table in &tables {
        for row in &table.rows {
            let printed = table
                .leaves
                .iter()
                .filter_map(|leaf| seen.get(leaf))
                .any(|emitted| emitted.keys().any(|p| names(&row.path, p)));
            if !printed {
                out.push(format!("{}: `{}` is documented but never printed", table.leaves.join(", "), row.path));
            }
        }
    }
    out
}

fn join(types: &BTreeSet<String>) -> String {
    types.iter().cloned().collect::<Vec<_>>().join(" or ")
}

#[test]
fn the_help_is_read_whole() {
    // The sentry of the scanner below: a help layout it no longer reads
    // would find no commands, and a gate over no commands is green.
    let found = leaves();
    assert!(found.len() >= AT_LEAST, "only {} leaf commands read from --help: {found:?}", found.len());
    for known in ["init", "task new", "doc template", "link drift", "doctor", "mcp"] {
        assert!(found.iter().any(|l| l == known), "`{known}` was not read from --help: {found:?}");
    }
}

/// A day of tickets: the order of the cards, a sitting on one, what it told,
/// and what is asked about it.
fn a_desk(r: &mut Record, repo: &Path) {
    let main = crate::common::git(repo, &["branch", "--show-current"]).trim().to_string();
    r.with("CLAUDE_CODE_SESSION_ID", "a day of tickets");
    r.json("project add", &["project", "add", repo.to_str().unwrap()]);
    r.json("queue", &["queue"]);
    r.json("today", &["today"]);
    r.json("go", &["go"]);
    r.json("task take", &["task", "take", "ACME-1", "--project", "alpha"]);
    r.json("task alias", &["task", "alias", "ACME-1", "footer"]);
    r.json("task take", &["task", "take", "ACME-2"]);
    r.json("task new", &["task", "new", "Old import bug", "--id", "ACME-3"]);
    r.json("task new", &["task", "new", "Slow first page", "--id", "ACME-5"]);
    r.json("task snooze", &["task", "snooze", "ACME-5", "--until", "2999-01-01"]);
    r.json("task new", &["task", "new", "Totals round twice", "--id", "ACME-6"]);
    r.json("task close", &["task", "close", "ACME-6"]);
    let shot = repo.with_file_name("shot.png");
    std::fs::write(&shot, "what the tester saw").unwrap();
    r.json("tray fetch", &["tray", "fetch", "ACME-1", "--from", shot.to_str().unwrap()]);
    git(repo, &["checkout", "--quiet", "-b", "fix/ACME-1-footer"]);

    r.json("session start", &["session", "start", "ACME-2"]);
    r.json("session start", &["session", "start", "ACME-1"]);
    commit(repo, "footer.txt", "fix(ACME-1): draw the footer once");
    r.json("note", &["note", "ACME-1", "Draw it in the page.", "--kind", "decision"]);
    r.json("note", &["note", "ACME-1", "The template is shared.", "--kind", "finding"]);
    r.json("note", &["note", "ACME-1", "Look at the rtf.", "--kind", "next"]);
    r.json("ask", &["ask", "ACME-1", "Is the invoice in scope?"]);
    r.json("ask", &["ask", "ACME-2", "Which sheet is the right one?"]);
    r.json("inbox", &["inbox"]);
    r.json("find", &["find", "template"]);
    r.json("context", &["context", "ACME-1"]);
    r.json("show", &["show", "ACME-1"]);
    r.json("why", &["why", "ACME-1"]);
    r.json("session draft", &["session", "draft", "ACME-1"]);
    r.json("session report", &["session", "report", "--all"]);
    r.json("session recall", &["session", "recall"]);
    r.json("queue", &["queue"]);
    r.json("queue", &["queue", "ACME-1"]);
    r.json("today", &["today"]);
    r.json("go", &["go", "--force"]);
    r.json("session end", &["session", "end", "ACME-1"]);
    r.json("go", &["go", "ACME-1"]);
    git(repo, &["checkout", "--quiet", &main]);
    r.with("CLAUDE_CODE_SESSION_ID", "");
}

const LESSON: &str = "The ruler counts twips and not points, so two margins drift apart";

/// The same lesson from an earlier day, among enough others for the record to
/// tell a rare word from a common one.
fn learnt_before(data: &Path) {
    let conn = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap();
    let on_the_day = "INSERT INTO events (project_id, kind, body, created_at) SELECT id, ?1, ?2, '2026-03-11T12:00:00Z' FROM projects WHERE name = ?3";
    for n in 0..45 {
        let text = format!("Tray{n} hides drawer{n} behind handle{n}");
        conn.execute(on_the_day, ["finding", &text, "alpha"]).unwrap();
    }
    for project in ["alpha", "echo"] {
        conn.execute(on_the_day, ["pitfall", LESSON, project]).unwrap();
    }
}

#[test]
fn every_command_prints_the_json_its_page_documents() {
    let data = tempfile::tempdir().unwrap();
    let mut r = Record {
        data: data.path().to_path_buf(),
        env: Vec::new(),
        seen: Seen::new(),
        broken: Vec::new(),
    };
    fill(&mut r, data.path());

    if let Some(dump) = std::env::var_os("RIGGER_JSON_CONTRACT_DUMP") {
        std::fs::write(dump, serde_json::to_string_pretty(&r.seen).unwrap()).unwrap();
    }

    let mut problems = r.broken.clone();
    problems.extend(disagreements(&leaves(), &r.seen));
    assert!(problems.is_empty(), "{} disagreements:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn a_path_with_a_star_stands_for_any_key() {
    assert!(names("card.key", "card.key"));
    assert!(names("weeks.*.focus", "weeks.2026-W41.focus"));
    assert!(names("links[].project", "links[].project"));
    assert!(names("*[].id", "alpha[].id"));
    assert!(!names("card.key", "card.title"));
    assert!(!names("card", "card.key"));
    assert!(!names("*[].id", "[].id"));
}

/// Builds the record and runs every command against it, in an order that
/// gives each one something to say: every list a command prints is meant
/// to hold at least one item here, so that the fields of its items are
/// seen and held to their rows.
fn fill(r: &mut Record, data: &Path) {
    let bin = data.join("bin");
    std::fs::create_dir_all(&bin).unwrap();

    // Stand-ins for what the record reaches outside itself.
    let inbox = bin.join("inbox.json");
    std::fs::write(
        &inbox,
        r#"{"issues":[
  {"key":"ACME-1","summary":"Export drops the footer","status":"Open","priority":"Medium","first_seen":"2026-09-20T09:00:00","pinned":false},
  {"key":"ACME-2","summary":"Import reads the wrong sheet","status":"In Progress","priority":"High","score":8.0,"url":"https://tracker.example.com/browse/ACME-2","first_seen":"2026-09-19T09:00:00","taken_at":"2026-09-21T10:00:00","pinned":true},
  {"key":"ACME-3","summary":"Old import bug","status":"Done","gone_at":"2026-09-24T10:00:00"},
  {"key":"ACME-4","summary":"Later, perhaps","status":"Open","snoozed_until":"2999-01-01T09:00:00"}
]}"#,
    )
    .unwrap();
    let kasl = program(&bin, "kasl", &format!("type \"{}\"", inbox.display()), &format!("cat '{}'", inbox.display()));
    // GitHub's answer about the branches of alpha, the only project there.
    let checks = bin.join("checks.json");
    std::fs::write(
        &checks,
        r#"{"data":{"r0":{"isPrivate":false,"url":"https://github.com/acme/alpha","latestRelease":{"tagName":"v0.2.0","publishedAt":"2026-09-20T09:00:00Z"},"defaultBranchRef":{"name":"main","target":{"oid":"0000000000000000000000000000000000000001","messageHeadline":"feat: read the first file","statusCheckRollup":{"contexts":{"nodes":[
  {"name":"linux","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-09-20T09:00:00Z","completedAt":"2026-09-20T09:05:00Z","detailsUrl":"https://example.com/linux","checkSuite":{"workflowRun":{"workflow":{"name":"CI"}}}},
  {"context":"preview","state":"ERROR","createdAt":"2026-09-20T09:00:00Z","targetUrl":null}
]}}}}}}}"#,
    )
    .unwrap();
    let gh = program(
        &bin,
        "gh",
        &format!(
            "if \"%1 %2\"==\"api graphql\" goto checks\nif \"%1 %2\"==\"release view\" goto view\nif \"%1 %2\"==\"release list\" goto list\nif \"%1 %2\"==\"run list\" goto runs\nexit /b 1\n:checks\ntype \"{}\"\nexit /b 0\n:view\necho release not found 1>&2\nexit /b 1\n:list\necho [{{\"tagName\":\"v0.0.9\"}}]\nexit /b 0\n:runs\necho []\nexit /b 0",
            checks.display()
        ),
        &format!(
            "case \"$1 $2\" in\n\"api graphql\") cat '{}'; exit 0 ;;\n\"release view\") echo 'release not found' >&2; exit 1 ;;\n\"release list\") echo '[{{\"tagName\":\"v0.0.9\"}}]'; exit 0 ;;\n\"run list\") echo '[]'; exit 0 ;;\nesac\nexit 1",
            checks.display()
        ),
    );
    // What nooma says of alpha's code, whatever it is asked.
    let summary = bin.join("summary.json");
    std::fs::write(
        &summary,
        r#"{"commit":"0000000000000000000000000000000000000001","dirty":false,"modules":[
  {"path":"src/read.rs","language":"rust","header":"Reads a sheet, cell by cell.","text":"","entries":[],"public":1},
  {"path":"src/main.rs","language":"rust","header":null,"text":"","entries":[],"public":0}
]}"#,
    )
    .unwrap();
    let nooma = program(
        &bin,
        "nooma",
        &format!("type \"{}\"", summary.display()),
        &format!("cat '{}'", summary.display()),
    );
    let editor = program(&bin, "editor", "exit /b 0", "exit 0");
    let assistant = program(&bin, "assistant", "exit /b 0", "exit 0");
    r.with("RIGGER_KASL", &kasl);
    r.with("RIGGER_NOOMA", &nooma);
    r.with("RIGGER_GH", &gh);
    r.with("RIGGER_EDITOR", editor.as_os_str());
    r.with("RIGGER_ASSISTANT", &assistant);
    r.with("RIGGER_FFMPEG", ffmpeg(&bin));
    let current = concat!("v", env!("CARGO_PKG_VERSION"));
    r.with("RIGGER_RELEASES", releases(current, &[current, "v99.0.0-alpha.1"], &bin));

    // ---- the record and its projects ------------------------------------
    r.json("init", &["init"]);
    r.json("init", &["init"]);
    // An assistant that takes every part, one that finds them, and one that
    // refuses what it is told.
    r.json("connect", &["connect", "claude"]);
    r.json("connect", &["connect", "claude"]);
    let codex = program(&bin, "codex-at-work", "exit /b 0", "exit 0");
    r.with("RIGGER_ASSISTANT", &codex);
    r.json("connect", &["connect", "codex"]);
    r.with("RIGGER_ASSISTANT", &assistant);
    std::fs::write(data.join("assistant").join("settings.json"), "[]").unwrap();
    std::fs::write(data.join("skills").join("line").join("SKILL.md"), "by hand").unwrap();
    let refusing = program(&bin, "refusing", "if \"%1\"==\"--version\" exit /b 0\nexit /b 1", "[ \"$1\" = --version ]");
    r.with("RIGGER_ASSISTANT", &refusing);
    r.json("connect", &["connect", "claude"]);
    r.with("RIGGER_ASSISTANT", &assistant);
    std::fs::remove_dir_all(data.join("skills")).unwrap();
    // Every theme has a mockup, so that each document that names one shows it.
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER themes_are_drawn AFTER INSERT ON themes BEGIN
                 INSERT INTO mockups (theme_id, url, approved_at) VALUES (NEW.id, 'https://example.com/drawn', '2026-09-01T00:00:00Z');
             END;",
        )
        .unwrap();

    let echo = data.join("echo");
    std::fs::create_dir(&echo).unwrap();
    let repos = data.join("repos");
    let alpha = repos.join("alpha");
    let beta = repos.join("beta");
    for root in [&alpha, &beta] {
        std::fs::create_dir_all(root).unwrap();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
    }
    git(&alpha, &["remote", "add", "origin", "https://github.com/acme/alpha.git"]);
    std::fs::write(
        alpha.join("Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\ndescription = \"Reads every spreadsheet you have\"\n",
    )
    .unwrap();
    // A release of it ends with an install and a deploy, so a version can owe both.
    std::fs::write(alpha.join("release.toml"), "[post.install]\n\n[post.deploy]\n").unwrap();
    commit(&alpha, "a.txt", "feat: read the first file");
    // A tag no stage of the plan names, right beside a version the plan
    // closed without one: the plan and the tags one step apart.
    git(&alpha, &["tag", "v0.0.4"]);
    git(&alpha, &["tag", "v0.1.0"]);
    commit(&alpha, "b.txt", "fix: keep the footer");
    git(&alpha, &["tag", "v0.2.0"]);
    // An early build of the stage being built, and one of a version still to
    // come when that stage has shipped.
    git(&alpha, &["tag", "v0.3.0-alpha.1"]);
    git(&alpha, &["tag", "v1.0.0-alpha.1"]);
    commit(&alpha, "c.txt", "feat(ACME-7310): export the footer");
    git(&alpha, &["branch", "fix/ACME-7310-footer"]);
    git(&alpha, &["update-ref", "refs/remotes/origin/feat/ACME-7311-sheet", "HEAD"]);
    commit(&beta, "a.txt", "feat: start");
    git(&beta, &["tag", "v0.1.0"]);
    // A repository whose git went after it was recorded: never synced, and
    // a warning on every sync. (A directory that never had git is a folder.)
    let notes = repos.join("notes");
    std::fs::create_dir_all(notes.join(".git")).unwrap();

    r.json("project add", &["project", "add", alpha.to_str().unwrap()]);
    r.json("project add", &["project", "add", beta.to_str().unwrap()]);
    r.json("project add", &["project", "add", notes.to_str().unwrap()]);
    std::fs::remove_dir_all(notes.join(".git")).unwrap();
    r.json("project service", &["project", "service", "line"]);

    let hub = data.join("hubs").join("alpha");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(
        hub.join("План.md"),
        "# План\n\n## v0.3.0 · Third stage\n\n- [ ] export the footer\n- [ ] read the sheet\n- [ ] draw the header\n- [ ] keep the margins\n\n## v0.3.1 · A patch\n\n- [ ] fix the margins\n\n## v0.4.0 · Fourth stage\n\n- [ ] later work\n- [ ] sleep on the colours\n- [ ] set the fonts aside\n",
    )
    .unwrap();
    std::fs::write(
        hub.join("Изменения.md"),
        "# Изменения\n\n## v0.2.0 · Second stage — выпущен 2026-09-25\n\n## v0.1.0 · First stage — выпущен 2026-09-11\n\n## v0.0.5 · Before the tags — выпущен 2026-09-01\n",
    )
    .unwrap();
    std::fs::write(
        hub.join("Хотелки.md"),
        "# Хотелки\n\nWhat to sort later.\n\n---\n\n- A reader for sheets by name\n",
    )
    .unwrap();
    // Files of the hub that are not texts, which the record keeps whole.
    std::fs::create_dir_all(hub.join("Исследования").join("bench")).unwrap();
    std::fs::write(hub.join("Исследования").join("bench").join("queries.json"), "[\"a sheet by name\"]").unwrap();
    std::fs::write(hub.join("Исследования").join("bench").join("scratch.bin"), [0u8, 1, 2, 255]).unwrap();
    r.json("import", &["import", "alpha", "--hub", hub.to_str().unwrap()]);
    let answers = data.join("answers.json");
    std::fs::write(
        &answers,
        r#"{"questionnaire":"plan review","answered":"2026-09-11",
  "forks":[{"question":"Where the code knowledge comes from","chosen":"a library","against":["an index of its own"],"why":"One index for the line."}],
  "ideas":[{"idea":"A registry as public JSON","taken":true},{"idea":"A second binary","taken":false,"why":"An alias is a link."}]}"#,
    )
    .unwrap();
    r.json("import", &["import", "alpha", "--answers", answers.to_str().unwrap(), "--check"]);
    r.json("import", &["import", "alpha", "--answers", answers.to_str().unwrap()]);

    r.json("sync", &["sync"]);
    // Its repository has another spelling of its address since.
    git(&alpha, &["remote", "set-url", "origin", "https://github.com/acme/alpha"]);
    r.json("sync", &["sync", "alpha"]);

    r.json(
        "project set",
        &["project", "set", "alpha", "--gate", "git --version", "--on-session-end", "git --version"],
    );
    r.json("project set", &["project", "set", "alpha"]);
    r.json(
        "project mark",
        &[
            "project",
            "mark",
            "alpha",
            "--code",
            "al",
            "--accent",
            "#3366ff",
            "--accent2",
            "#ff6633",
            "--form",
            "cli",
            "--docs",
            "https://example.com/alpha/",
        ],
    );
    r.json("project mark", &["project", "mark", "alpha"]);
    r.json("priority", &["priority", "alpha", "3"]);
    r.json("priority", &["priority", "beta", "up"]);
    r.json("priority", &["priority", "notes", "down"]);
    r.json("priority", &["priority", "notes"]);
    r.json("priority", &["priority"]);
    r.json("project list", &["project", "list"]);
    r.json("project show", &["project", "show", "alpha"]);
    r.json("project show", &["project", "show", "line"]);

    // ---- what is said about them -----------------------------------------
    r.json(
        "note",
        &[
            "note",
            "alpha",
            "Read git through one library",
            "--kind",
            "decision",
            "--principle",
            "one truth per thing",
        ],
    );
    r.json("note", &["note", "alpha", "The footer is drawn twice", "--kind", "finding"]);
    r.json("ask", &["ask", "alpha", "Which registry first?", "--due", "+3d"]);
    r.json("ask", &["ask", "beta", "Which registry first?"]);
    // What there is to choose, asked and then said of a question put off.
    let choice = [
        "ask",
        "beta",
        "Which paper?",
        "--option",
        "White",
        "--option",
        "Grey",
        "--advice",
        "grey",
        "--opens",
        "the page",
    ];
    let choice = r.json("ask", &choice)["event"]["id"].to_string();
    let icon = r.json(
        "ask",
        &["ask", "beta", "Which icon?", "--option", "A", "--opens", "it", "--advice", "a", "--due", "+9d"],
    );
    let icon = icon["event"]["id"].to_string();
    // Enough is decided about other things for the rare words to be known.
    let record = rusqlite::Connection::open(data.join("profiles/line/rigger.db")).unwrap();
    for at in 0..45 {
        let decided = format!("Drawer{at} holds spoon{at} and lamp{at}");
        let add =
            "INSERT INTO events (project_id, kind, body, created_at) SELECT id, 'decision', ?1, '2026-01-01T12:00:00Z' FROM projects WHERE name = 'notes'";
        record.execute(add, [decided]).unwrap();
    }
    drop(record);
    let running = "Does the installer replace a copy that is running?";
    let first = r.json("ask", &["ask", "beta", running, "--at", "desk"])["event"]["id"].to_string();
    let again = ["ask", "beta", "Does the installer replace a running copy? Try it twice."];
    let second = r.json("ask", &again)["event"]["id"].to_string();
    r.json("resolve", &["resolve", &second, "--into", &first]);
    r.json("event", &["event", &second]);
    r.json("event", &["event", &first]);
    r.json("ask", &["ask", "beta", running, "--advice", "yes"]);
    let smaller = r.json("ask", &["ask", "beta", "Which of the small icons?"])["event"]["id"].to_string();
    r.json("resolve", &["resolve", &smaller, "--into", &icon]);
    r.json("correct", &["correct", &icon, "--at", "desk"]);
    r.json("inbox", &["inbox", "--at", "desk", "--md", data.join("desk.md").to_str().unwrap()]);
    r.json("resolve", &["resolve", &icon, "--later", "+7d"]);
    r.json("event", &["event", &icon]);
    r.json("note", &["note", "alpha", "Export works, import next", "--kind", "state"]);
    r.json(
        "note",
        &["note", "alpha", "--kind", "shipped", "--tag", "v0.2.0", "--release", "--registry", "crates.io"],
    );
    r.json("note", &["note", "alpha", "Start from the sheet reader", "--kind", "next"]);
    r.json("note", &["note", "notes", "The first page of notes", "--kind", "change"]);
    let wish = r.json("wish", &["wish", "alpha", "Read the sheet by name", "--from", "beta"]);
    r.json("wish", &["wish", "alpha", "Keep the margins wide", "--from", "beta"]);
    r.json("wish", &["wish", "alpha", "A second wish to sort"]);
    let wish_id = wish["event"]["id"].as_i64().unwrap_or_default().to_string();
    r.json("correct", &["correct", &wish_id, "Read the sheet by its name or its number"]);
    r.json("event", &["event", &wish_id]);
    r.json("resolve", &["resolve", &wish_id]);
    let question = r.json("ask", &["ask", "beta", "Is the reader public?"]);
    let question_id = question["event"]["id"].as_i64().unwrap_or_default().to_string();
    r.json("resolve", &["resolve", &question_id, "Yes, from the start"]);
    let answered = r.json("event", &["event", &question_id]);
    r.json("event", &["event", &answered["event"]["answer"]["id"].to_string()]);
    r.json("ask", &["ask", "beta", "Which colour?", "--due", "2026-01-01"]);

    r.json("link add", &["link", "add", "alpha@v0.3.0", "beta@v0.1.0", "--note", "the shared reader"]);
    let uses = r.json("link add", &["link", "add", "beta", "alpha", "--kind", "consumer"]);
    let uses_id = uses["link"]["id"].as_i64().unwrap_or_default().to_string();
    r.json("link reads", &["link", "reads", &uses_id, "version", "src/api.rs"]);
    // The same tie anchored, read with what it waits for: the tie above is
    // alike it, with what that one reads. It goes again, so the lists below
    // read the record they always did.
    let anchored = r.json("link add", &["link", "add", "beta@v0.1.0", "alpha", "--kind", "consumer", "--reads", "note"]);
    let anchored_id = anchored["link"]["id"].as_i64().unwrap_or_default().to_string();
    r.json("link remove", &["link", "remove", &anchored_id]);
    r.json("link add", &["link", "add", "alpha", "notes", "--note", "the notes of a release"]);
    r.json(
        "link add",
        &["link", "add", "beta@v0.1.0", "alpha@v0.4.0", "--note", "the reader and its next writer"],
    );
    // The same pair bare: both anchored ties are alike it, and it goes again
    // so the lists and the drift below read the record they always did.
    let bare = r.json("link add", &["link", "add", "alpha", "beta"]);
    let bare_id = bare["link"]["id"].as_i64().unwrap_or_default().to_string();
    r.json("link remove", &["link", "remove", &bare_id]);
    let spare = r.json("link add", &["link", "add", "alpha", "line", "--kind", "donor"]);
    r.json("link list", &["link", "list"]);
    r.json("link list", &["link", "list", "alpha"]);
    r.json("link drift", &["link", "drift"]);
    let spare_id = spare["link"]["id"].as_i64().unwrap_or_default().to_string();
    r.json("link remove", &["link", "remove", &spare_id]);

    // ---- documents ----------------------------------------------------------
    r.json(
        "doc add",
        &[
            "doc",
            "add",
            "alpha",
            "Vision",
            "--kind",
            "vision",
            "--body",
            "# Vision\n\nRead every spreadsheet.",
        ],
    );
    r.json(
        "doc add",
        &["doc", "add", "alpha", "Scratch", "--kind", "research", "--body", "# Scratch\n\nNotes."],
    );
    r.json(
        "doc add",
        &[
            "doc",
            "add",
            "line",
            "Rituals",
            "--kind",
            "rituals",
            "--body",
            "# Rituals\n\nA stage ends in a tag.",
        ],
    );
    r.json(
        "doc add",
        &[
            "doc",
            "add",
            "alpha",
            "Rituals",
            "--kind",
            "rituals",
            "--body",
            "# Rituals of alpha\n\nThe reader first, and before it `rigger doc show alpha vision`.",
        ],
    );
    r.json("doc list", &["doc", "list", "alpha"]);
    r.json("doc show", &["doc", "show", "alpha", "vision"]);
    r.json("doc show", &["doc", "show", "alpha", "vision", "--at", "1"]);
    r.json("doc edit", &["doc", "edit", "alpha", "vision", "--title", "Vision of alpha"]);
    r.json("doc edit", &["doc", "edit", "alpha", "vision", "--title", "Vision of alpha"]);
    r.json("doc remove", &["doc", "remove", "alpha", "scratch"]);
    // And a piece of the prose in the hub's own files, in the same shape.
    r.json("doc show", &["doc", "show", "alpha", "План.md"]);
    let opening = "# План\n\nOne theme per version.\n\n## Потом\n\nLater.";
    r.json("doc edit", &["doc", "edit", "alpha", "План.md", "--body", opening]);
    r.json(
        "doc edit",
        &["doc", "edit", "alpha", "vision", "--body", "Above every heading.\n\n# Vision\n\nWhy it is."],
    );
    r.json("doc history", &["doc", "history", "alpha", "vision"]);
    r.json("doc history", &["doc", "history", "alpha", "vision", "3"]);
    r.json("doc remove", &["doc", "remove", "alpha", "План.md#Потом"]);
    r.json("doc files", &["doc", "files", "alpha"]);
    r.json("doc remove", &["doc", "remove", "alpha", "Исследования/bench/scratch.bin"]);
    r.json("doc template", &["doc", "template", "vision"]);
    r.json("doc template", &["doc", "template", "research", "--write"]);
    r.json("doc template", &["doc", "template", "research"]);
    r.json("rules", &["rules"]);
    r.json("rules", &["rules", "alpha"]);
    r.json("rules", &["rules", "alpha", "heading"]);

    // ---- tasks of a plan, in themes, asleep and set aside --------------------------------
    let stage = r.json("version show", &["version", "show", "alpha"]);
    let task_id = |n: usize| stage["tasks"][n]["id"].as_i64().unwrap_or_default().to_string();
    r.json("theme set", &["theme", "set", "The reader", &task_id(0)]);
    let theme = r.json("theme set", &["theme", "set", "The scratch", &task_id(1)]);
    let theme = theme["theme"]["id"].as_i64().unwrap_or_default().to_string();
    r.json("theme rename", &["theme", "rename", &theme, "A scratch"]);
    r.json("theme clear", &["theme", "clear", &task_id(1)]);
    r.json("task status", &["task", "status", &task_id(1), "active"]);
    // A task whose sleep ended today is back from it: only the day passing
    // does that, so the day is written where a snooze would have put it.
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute("UPDATE tasks SET snoozed_until = date('now', 'localtime') WHERE id = ?1", [task_id(0)])
        .unwrap();
    let later = r.json("version show", &["version", "show", "alpha", "v0.4.0"]);
    let later_id = |n: usize| later["tasks"][n]["id"].as_i64().unwrap_or_default().to_string();
    r.json("theme set", &["theme", "set", "The report", &later_id(0), &later_id(1)]);
    r.json("task snooze", &["task", "snooze", &later_id(1), "--until", "+7d"]);
    r.json("version show", &["version", "show", "alpha", "v0.4.0"]);
    r.json("task freeze", &["task", "freeze", &later_id(2), "--why", "waits for the margins"]);
    let patch = r.json("version show", &["version", "show", "alpha", "v0.3.1"]);
    let patch_id = patch["tasks"][0]["id"].as_i64().unwrap_or_default().to_string();
    r.json("task freeze", &["task", "freeze", &patch_id]);

    r.json(
        "version add",
        &[
            "version",
            "add",
            "beta",
            "v0.2.0",
            "--title",
            "The writer",
            "--notes",
            "After the reader.",
            "--task",
            "write the sheet",
        ],
    );
    r.json(
        "version add",
        &["version", "add", "beta", "v0.2", "--task", "write the sheet", "--task", "keep the format"],
    );

    r.json("version show", &["version", "show", "alpha", "v0.3.0"]);
    r.json("version show", &["version", "show", "alpha", "v0.2.0"]);

    // ---- a sitting -------------------------------------------------------------
    r.json("session start", &["session", "start", "alpha"]);
    // The record keeps moments to the second and a sitting holds what came
    // strictly after it began; a fixture this fast would otherwise put its
    // work in the second the sitting opened.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    r.json("note", &["note", "alpha", "Split the reader from the writer", "--kind", "change"]);
    r.json("note", &["note", "alpha", "Draw the footer once", "--kind", "decision"]);
    r.json("note", &["note", "alpha", "The template owns the footer", "--kind", "finding"]);
    r.json("note", &["note", "alpha", "A footer drawn twice looks right in print", "--kind", "pitfall"]);
    r.json("ask", &["ask", "alpha", "Should the header move too?"]);
    r.json("note", &["note", "alpha", "The reader stands apart from the writer", "--kind", "state"]);
    r.json("task status", &["task", "status", &task_id(0), "done"]);
    // A rigger that took the early build for the version has closed it.
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute(
            "UPDATE versions SET status = 'shipped', shipped_source = 'tag', shipped_at = e.shipped_at, shipped_ts = e.shipped_ts
             FROM early_builds e WHERE e.name = 'v0.3.0-alpha.1' AND versions.name = 'v0.3.0' AND versions.project_id = e.project_id",
            [],
        )
        .unwrap();
    r.json("sync", &["sync", "alpha"]);
    commit(&alpha, "d.txt", "fix: draw the footer once");
    git(&alpha, &["tag", "v0.3.0"]);
    r.json("sync", &["sync", "alpha"]);
    r.json("gate", &["gate", "alpha", "--check"]);
    r.json("gate", &["gate", "alpha"]);
    r.json("session draft", &["session", "draft", "alpha", "--heading", "The reader"]);
    let entry = data.join("entry.md");
    std::fs::write(&entry, "### The reader\n\nSplit the reader from the writer.\n").unwrap();
    let diary = data.join("diary.md");
    r.json(
        "session end",
        &[
            "session",
            "end",
            "alpha",
            "--entry",
            entry.to_str().unwrap(),
            "--diary",
            diary.to_str().unwrap(),
        ],
    );
    // A kasl that refuses: the sitting opens all the same, and says why.
    let refusing = program(
        &bin,
        "kasl-refusing",
        "echo focus is not enabled 1>&2\nexit /b 2",
        "echo 'focus is not enabled' >&2; exit 2",
    );
    r.with("RIGGER_KASL", &refusing);
    r.json("session start", &["session", "start", "beta"]);
    r.json("session end", &["session", "end", "beta"]);
    r.with("RIGGER_KASL", &kasl);

    // ---- reading the record ----------------------------------------------------
    r.json("context", &["context", "alpha"]);
    r.json("plan", &["plan", "alpha"]);
    r.json("context", &["context", "beta", "--budget", "400"]);
    r.json("context", &["context", "alpha", "--explain", "--budget", "300"]);
    r.json("show", &["show", "alpha"]);
    r.json("show", &["show", "notes"]);
    // What it owed, paid: said after the screens above have shown the debt.
    r.json("note", &["note", "alpha", "--kind", "shipped", "--tag", "v0.2.0", "--installed", "--deployed"]);
    r.json("version show", &["version", "show", "alpha", "v0.2.0"]);
    r.json("version add", &["version", "add", "beta", "v0.9.0", "--theme", "A screen", "--task", "rows"]);
    let screens = r.json("version show", &["version", "show", "beta", "v0.9.0"]);
    let screen = screens["tasks"][0]["theme"]["id"].to_string();
    r.json("theme mockup", &["theme", "mockup", &screen]);
    r.json("theme mockup", &["theme", "mockup", &screen, "--url", "https://example.com/m"]);
    r.json("inbox", &["inbox"]);
    r.json("inbox", &["inbox", "alpha"]);
    r.json("theme mockup", &["theme", "mockup", &screen, "--none"]);
    r.json("version drop", &["version", "drop", "beta", "v0.9.0"]);
    r.json("resolve", &["resolve", &choice, "--option", "2"]);
    let chosen = r.json("context", &["context", "beta"])["answers"][0]["id"].to_string();
    r.json("resolve", &["resolve", &chosen]);
    r.json("digest", &["digest", "--since", "3650d"]);
    r.json(
        "digest",
        &["digest", "alpha", "--since", "3650d", "--md", data.join("daily.md").to_str().unwrap()],
    );
    r.json("find", &["find", "footer"]);
    r.json("find", &["find", "spreadsheet"]);
    r.json("find", &["find", "footer AND"]);
    r.json("find", &["find", "footer", "zeppelin"]);
    r.json("find", &["find", "1"]);
    r.json("find", &["find", "footer", "--whole"]);
    // The prose of the hub's own files: edited above, so with a day, and as
    // it was read, without one.
    r.json("find", &["find", "\"one theme per version\""]);
    r.json("find", &["find", "Изменения", "--since", "30d"]);
    r.json("find", &["find", "Изменения"]);
    r.json("find", &["find", "reader", "--project", "alpha", "--kind", "change"]);
    r.json(
        "find",
        &["find", "--project", "alpha", "--kind", "decision", "--kind", "change", "--since", "3650d"],
    );
    r.json("why", &["why", "alpha", "v0.3.0"]);
    r.json("why", &["why", "--principles"]);
    r.json("why", &["why", "--principle", "one truth per thing"]);

    // ---- cards -------------------------------------------------------------------
    r.json(
        "task new",
        &[
            "task",
            "new",
            "Export drops the footer",
            "--id",
            "ACME-7310",
            "--alias",
            "OPS-512",
            "--project",
            "alpha",
            "--branch",
            "fix/ACME-7310-footer",
            "--summary",
            "The footer is lost on export.",
        ],
    );
    let local = r.json("task new", &["task", "new", "Read the sheet by name", "--alias", "sheet-reader"]);
    let local_key = local["card"]["key"].as_str().unwrap_or_default().to_string();
    r.json(
        "task link",
        &["task", "link", &local_key, "beta", "--branch", "feat/ACME-7311", "--role", "only read"],
    );
    r.json("task link", &["task", "link", &local_key, "alpha"]);
    r.json("task rename", &["task", "rename", &local_key, "ACME-7311"]);
    r.json("task alias", &["task", "alias", "ACME-7311", "sheet-by-name"]);
    r.json(
        "task summary",
        &["task", "summary", "ACME-7311", "Follows ACME-7310: sheets are read by position, case 561207."],
    );
    r.json(
        "task note",
        &["task", "note", "ACME-7310", "The footer is drawn by the template", "--kind", "finding"],
    );
    r.json("task find", &["task", "find", "ACME-7310"]);
    r.json("task find", &["task", "find", "the footer on export"]);
    r.json(
        "task note",
        &["task", "note", "ACME-7311", "The same report as case 561207", "--kind", "finding"],
    );
    r.json("task find", &["task", "find", "case 561207"]);
    r.json("task open", &["task", "open", "ACME-7310"]);
    r.json("task active", &["task", "active"]);
    r.json("sync", &["sync", "alpha"]);
    r.json("task show", &["task", "show", "ACME-7310"]);
    r.json("task context", &["task", "context", "ACME-7310"]);
    r.json("task list", &["task", "list"]);
    r.json("task status", &["task", "status", "ACME-7311", "active"]);
    r.json("task snooze", &["task", "snooze", "ACME-7311", "--until", "+7d"]);
    r.json("task list", &["task", "list", "--status", "all", "--snoozed"]);
    r.json("task unsnooze", &["task", "unsnooze", "ACME-7311"]);
    r.json("task freeze", &["task", "freeze", "ACME-7311", "--why", "waits for the sheet format"]);
    r.json("task incoming", &["task", "incoming"]);
    r.json("task incoming", &["task", "incoming", "--all"]);
    r.json("task take", &["task", "take", "ACME-2", "--project", "alpha", "--branch", "fix/ACME-2"]);
    r.json("task alias", &["task", "alias", "ACME-2", "wrong-sheet"]);
    r.json("task take", &["task", "take", "ACME-2"]);
    r.json("task new", &["task", "new", "Old import bug", "--id", "ACME-3"]);
    r.json("task incoming", &["task", "incoming", "--all"]);
    r.json("task show", &["task", "show", "ACME-2"]);

    // ---- the tray of a card ----------------------------------------------------
    let drop = data.join("drop");
    std::fs::create_dir_all(&drop).unwrap();
    std::fs::write(drop.join("screen.png"), [0u8; 64]).unwrap();
    std::fs::write(drop.join("notes.txt"), "what the tester saw").unwrap();
    std::fs::write(drop.join("recording.mp4"), [0u8; 64]).unwrap();
    r.json("tray show", &["tray", "show", "ACME-7310"]);
    r.json("tray fetch", &["tray", "fetch", "ACME-7310", "--from", drop.to_str().unwrap()]);
    r.json("tray show", &["tray", "show", "ACME-7310"]);
    r.json("task show", &["task", "show", "ACME-7310"]);
    r.json("tray edit", &["tray", "edit", "ACME-7310"]);
    let intake = data.join("intake");
    std::fs::create_dir_all(&intake).unwrap();
    std::fs::write(intake.join("shot.png"), [0u8; 64]).unwrap();
    std::fs::write(intake.join("capture.mp4"), [0u8; 64]).unwrap();
    r.with("RIGGER_INTAKE_DIRS", &intake);
    r.json("tray intake", &["tray", "intake", "ACME-7310", "--since", "1d"]);
    r.json("tray video", &["tray", "video", drop.join("recording.mp4").to_str().unwrap(), "ACME-7310"]);
    r.json("tray list", &["tray", "list"]);
    let form = r.json("task handoff", &["task", "handoff", "ACME-7310", "--to", "alerts-api"]);
    if let Some(form) = form["files"]["form"].as_str() {
        let text = std::fs::read_to_string(form).unwrap();
        let filled = text
            .replace("## Ask (required)\n", "## Ask (required)\n\nPlease keep the footer on export.\n")
            .replace("## Now (required)\n", "## Now (required)\n\nThe exported file has no footer.\n")
            .replace("## Needed (required)\n", "## Needed (required)\n\nThe footer, as the template draws it.\n")
            .replace(
                "## Why (required)\n",
                "## Why (required)\n\nWhy: a document without its footer cannot be filed.\n",
            );
        std::fs::write(form, filled).unwrap();
    }
    r.json("task handoff", &["task", "handoff", "ACME-7310", "--to", "alerts-api"]);
    r.json("tray done", &["tray", "done", "ACME-7310"]);
    r.json("tray show", &["tray", "show", "ACME-7310"]);
    r.json("tray edit", &["tray", "edit", "ACME-7310"]);
    r.json("task show", &["task", "show", "ACME-7310"]);
    r.json("task close", &["task", "close", "ACME-7310"]);
    r.json("task active", &["task", "active"]);

    // ---- writing it back out ---------------------------------------------------
    let skills = data.join("skills");
    r.json("skill", &["skill"]);
    // Both take away the skill an older rigger wrote for one project.
    let single = skills.join("alpha");
    for (leaf, args) in [
        ("connect", vec!["connect", "claude"]),
        ("skill", vec!["skill", "--dir", skills.to_str().unwrap()]),
    ] {
        std::fs::create_dir_all(&single).unwrap();
        std::fs::write(
            single.join("SKILL.md"),
            "<!-- generated by rigger skill; edit the template, not this file -->\n",
        )
        .unwrap();
        r.json(leaf, &args);
    }
    r.json("skill", &["skill", "--dir", skills.to_str().unwrap()]);
    r.json("skill", &["skill", "--print-template"]);
    let out_hub = data.join("out").join("alpha");
    std::fs::create_dir_all(&out_hub).unwrap();
    r.json("export", &["export", "alpha", "--move", "--hub", out_hub.to_str().unwrap(), "--docs"]);
    r.json("export", &["export", "alpha", "--hub", out_hub.to_str().unwrap(), "--check"]);
    // A hub the record wrote: read back, its files are untouched and not
    // taken in; then a sitting ends and brings it up to date, past the one
    // file somebody wrote in.
    r.json("import", &["import", "alpha", "--hub", out_hub.to_str().unwrap()]);
    let changes = out_hub.join("Изменения.md");
    std::fs::write(&changes, format!("{}\nWritten in by hand.\n", std::fs::read_to_string(&changes).unwrap())).unwrap();
    r.json("session start", &["session", "start", "alpha"]);
    r.json("note", &["note", "alpha", "Read the hub back as a view.", "--kind", "decision"]);
    r.json("session end", &["session", "end", "alpha"]);
    r.json("export", &["export", "--line"]);
    r.json("export", &["export", "--line", "--to", data.join("line.json").to_str().unwrap()]);
    r.json("export", &["export", "--all", "--check"]);
    r.json("export", &["export", "--forget", "--all", "--check"]);
    r.json("export", &["export", "--all", "--docs", "--adopt"]);
    r.json("go", &["go", "alpha"]);
    r.json("go", &["go", "--force"]);

    let others = data.join("others");
    let others_hubs = data.join("others-hubs");
    std::fs::create_dir_all(others.join("gamma")).unwrap();
    std::fs::create_dir_all(others.join("delta")).unwrap();
    std::fs::create_dir_all(others_hubs.join("gamma")).unwrap();
    std::fs::write(others_hubs.join("gamma").join("План.md"), "# План\n\n## v0.1.0 · First\n\n- [ ] begin\n").unwrap();
    git(&others.join("gamma"), &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::create_dir_all(others.join("alpha")).unwrap();
    std::fs::create_dir_all(others_hubs.join("alpha")).unwrap();
    git(&others.join("alpha"), &["init", "--quiet", "--initial-branch", "main"]);
    commit(&others.join("gamma"), "a.txt", "feat: begin");
    r.json(
        "adopt",
        &["adopt", others.to_str().unwrap(), "--hubs", others_hubs.to_str().unwrap(), "--check"],
    );
    r.json("adopt", &["adopt", others.to_str().unwrap(), "--hubs", others_hubs.to_str().unwrap()]);
    let late = repos.join("late");
    std::fs::create_dir_all(&late).unwrap();
    git(&late, &["init", "--quiet", "--initial-branch", "main"]);
    r.json("project add", &["project", "add", late.to_str().unwrap()]);
    // Taken out of the work, brought back, and taken out for good: the
    // project, its packet and its screen say so.
    r.json("project retire", &["project", "retire", "late", "--why", "Folded into alpha"]);
    r.json("project unretire", &["project", "unretire", "late", "--why", "Split out again"]);
    r.json("project retire", &["project", "retire", "late", "--why", "Folded into alpha for good"]);
    r.json("context", &["context", "late"]);
    r.json("plan", &["plan", "late"]);
    r.json("show", &["show", "late"]);

    for dir in [&hub, &out_hub] {
        std::fs::write(dir.join("Хотелки.md"), "# Хотелки\n\nWhat to sort later.\n\n---\n\n- Still kept here by hand\n").unwrap();
    }
    r.json("backup", &["backup"]);
    r.json("backup", &["backup", "--keep", "1"]);
    r.json("backup", &["backup", "--list"]);
    // The record moves past a file it wrote: the plan gains a stage.
    r.json("version add", &["version", "add", "alpha", "v0.9.0", "--title", "Later", "--task", "one more"]);
    // And the same text in the next stage: a copy for the doctor to name,
    // struck once it has.
    r.json(
        "version add",
        &["version", "add", "alpha", "v0.9.1", "--title", "Later still", "--task", "one more"],
    );
    // A stage given a theme whole, and the theme done.
    let extras = ["version", "add", "alpha", "v0.9.0", "--theme", "The extras", "--task", "an extra"];
    let extras = r.json("version add", &extras)["tasks"][1]["theme"]["id"]
        .as_i64()
        .unwrap_or_default()
        .to_string();
    r.json("theme close", &["theme", "close", &extras]);
    // Why a task was done: one that names a wish, beside another line of its
    // theme, closed long enough after a task before it to have had days of its
    // own. And a decision of the project, about nothing in particular.
    let before = r.json(
        "version add",
        &["version", "add", "alpha", "v0.9.0", "--theme", "Old days", "--task", "done long ago"],
    );
    let before = before["tasks"]
        .as_array()
        .and_then(|t| t.last())
        .map(|t| t["id"].to_string())
        .unwrap_or_default();
    r.json("task status", &["task", "status", &before, "done"]);
    let wide = r.json("wish", &["wish", "alpha", "Sheets wider than the page"]);
    let wide = format!("read wide sheets (wish {})", wide["event"]["id"]);
    let wide = r.json(
        "version add",
        &[
            "version",
            "add",
            "alpha",
            "v0.9.0",
            "--theme",
            "Wide sheets",
            "--task",
            &wide,
            "--task",
            "print them",
        ],
    );
    let lines: Vec<String> = wide["tasks"].as_array().unwrap().iter().rev().take(2).map(|t| t["id"].to_string()).collect();
    r.json(
        "task note",
        &[
            "task",
            "note",
            &lines[0],
            "A wide sheet is cut by columns",
            "--kind",
            "decision",
            "--principle",
            "one truth per thing",
        ],
    );
    r.json("note", &["note", "alpha", "The page is measured, not guessed", "--kind", "decision"]);
    r.json("task status", &["task", "status", &lines[0], "done"]);
    r.json("task status", &["task", "status", &lines[1], "done"]);
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute("UPDATE tasks SET closed_at = '2026-01-01T00:00:00Z' WHERE id = ?1", [&before])
        .unwrap();
    r.json("why", &["why", &lines[0]]);
    r.json("why", &["why", &lines[1]]);
    r.json("why", &["why", &before]);
    r.json("why", &["why", "alpha"]);
    let checked = r.json("doctor", &["doctor"]);
    r.json("doctor", &["doctor", "--hubs"]);
    let copy = checked["doubled_tasks"][0]["tasks"][1]["id"].as_i64().unwrap_or_default().to_string();
    r.json("task status", &["task", "status", &copy, "dropped"]);

    // ---- the pick ----------------------------------------------------------------
    // gamma has a change no release has taken.
    r.json("queue", &["queue"]);
    r.json("update", &["update", "--check"]);
    r.json("update", &["update", "--check", "--channel", "alpha"]);
    r.json("today", &["today"]);
    // With its neighbours blocked, gamma itself is first, with all it carries,
    // and a sitting open on it stops `go`.
    let blocked = [
        r.json("note", &["note", "alpha", "The runner is down.", "--kind", "blocker", "--waits-for", "service"]),
        r.json(
            "note",
            &["note", "beta", "The signing key has expired.", "--kind", "blocker", "--waits-for", "owner"],
        ),
    ];
    // Beta's waits for the owner, so it is in the inbox with the tag it holds.
    r.json("inbox", &["inbox"]);
    r.json("context", &["context", "beta"]);
    r.json("plan", &["plan", "beta"]);
    r.json("queue", &["queue"]);
    r.json("today", &["today"]);
    r.json("go", &["go"]);
    r.json("session start", &["session", "start", "gamma"]);
    r.json("go", &["go"]);

    // ---- milestones, one built beside the stable line -----------------------------
    // A project with a version waiting for its release, a milestone being built
    // and another beside it, both with conditions met and not.
    let delta = data.join("delta");
    std::fs::create_dir_all(&delta).unwrap();
    git(&delta, &["init", "--quiet"]);
    r.json("project add", &["project", "add", delta.to_str().unwrap()]);
    let id = |shown: &Value, path: &str| shown.pointer(path).and_then(Value::as_i64).unwrap_or_default().to_string();
    let done = r.json("version add", &["version", "add", "delta", "v0.1.0", "--title", "First", "--task", "the table"]);
    r.json("task status", &["task", "status", &id(&done, "/tasks/0/id"), "done"]);
    r.json("context", &["context", "delta"]);
    r.json("plan", &["plan", "delta"]);
    let untitled = r.json("version add", &["version", "add", "delta", "v0.2.0", "--task", "the ruler"]);
    r.json("task status", &["task", "status", &id(&untitled, "/tasks/0/id"), "done"]);
    for version in ["v1.0.0", "v2.0.0"] {
        r.json("version add", &["version", "add", "delta", version, "--task", "the lamp"]);
        r.json(
            "version add",
            &["version", "add", "delta", version, "--task", "the shade", "--theme", "The light"],
        );
        r.json("version add", &["version", "add", "delta", version, "--task", "the bulb", "--task", "the plug"]);
        r.json("milestone set", &["milestone", "set", "delta", version, "--condition", "It shines"]);
        r.json("context", &["context", "delta"]);
        r.json("plan", &["plan", "delta"]);
        r.json("show", &["show", "delta"]);
        if version == "v2.0.0" {
            r.json("milestone alpha", &["milestone", "alpha", "delta", version]);
            r.json("context", &["context", "delta"]);
            r.json("plan", &["plan", "delta"]);
            r.json("show", &["show", "delta"]);
            r.json("queue", &["queue"]);
            r.json("today", &["today"]);
        }
        let set = [
            "milestone",
            "set",
            "delta",
            version,
            "--promise",
            "Light in the evening",
            "--condition",
            "It turns off",
        ];
        r.json("milestone set", &set);
        let shown = r.json("version show", &["version", "show", "delta", version]);
        r.json("milestone met", &["milestone", "met", &id(&shown, "/milestone/conditions/0/id")]);
        r.json("milestone met", &["milestone", "met", &id(&shown, "/milestone/conditions/1/id"), "--not"]);
        r.json("version add", &["version", "add", "delta", version, "--title", "A lamp"]);
        r.json("theme set", &["theme", "set", "The light", &id(&shown, "/tasks/2/id")]);
        for task in ["/tasks/2/id", "/tasks/3/id"] {
            r.json("task snooze", &["task", "snooze", &id(&shown, task), "--until", "+7d"]);
        }
        rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
            .unwrap()
            .execute(
                "UPDATE tasks SET snoozed_until = date('now', 'localtime') WHERE id = ?1",
                [id(&shown, "/tasks/0/id")],
            )
            .unwrap();
    }
    r.json("version show", &["version", "show", "delta", "v2.0.0"]);
    r.json("version list", &["version", "list", "delta"]);
    r.json("version move", &["version", "move", "delta", "v2.0.0", "v3.0.0"]);
    r.json("context", &["context", "delta"]);
    r.json("plan", &["plan", "delta"]);
    r.json("show", &["show", "delta"]);
    r.json("queue", &["queue"]);
    r.json("today", &["today"]);
    r.json("go", &["go", "delta"]);
    let struck = r.json("milestone set", &["milestone", "set", "delta", "v3.0.0", "--condition", "It hums"]);
    r.json("milestone drop", &["milestone", "drop", &id(&struck, "/milestone/conditions/2/id")]);
    r.json("milestone alpha", &["milestone", "alpha", "delta", "--off"]);

    // ---- numbers, and what a release left behind ----------------------------------
    // Two versions wait and go out as one; a third went out in the next one's
    // release, with a task of a theme left open in it.
    r.json("version add", &["version", "add", "delta", "--title", "Wiring", "--task", "the cable"]);
    let cable = r.json("version show", &["version", "show", "delta", "v0.3.0"])["tasks"][0]["id"].to_string();
    r.json("version take", &["version", "take", "delta", "v0.3.0", &cable, "--at", "1"]);
    r.json("version drop", &["version", "drop", "delta", "v0.3.0"]);
    r.json("version add", &["version", "add", "delta", "v0.9.0", "--task", "the fuse"]);
    r.json("version renumber", &["version", "renumber", "delta"]);
    r.json("version fold", &["version", "fold", "delta", "v0.2.0", "--into", "v0.1.0"]);
    r.json("version add", &["version", "add", "delta", "v0.5.0", "--title", "Sockets"]);
    r.json("version fold", &["version", "fold", "delta", "v0.5.0", "--into", "v0.1.0"]);
    std::fs::write(delta.join("lamp.txt"), "on").unwrap();
    git(&delta, &["add", "."]);
    git(&delta, &["commit", "--quiet", "-m", "feat: light"]);
    for (version, task) in [("v0.0.1", "the box"), ("v0.0.2", "the lid")] {
        r.json("version add", &["version", "add", "delta", version, "--task", task, "--theme", task]);
    }
    r.json(
        "version add",
        &["version", "add", "delta", "v0.0.2", "--title", "The lid", "--task", "the hinge"],
    );
    let db = rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db")).unwrap();
    db.execute("UPDATE versions SET status = 'shipped' WHERE name IN ('v0.0.1', 'v0.0.2')", [])
        .unwrap();
    git(&delta, &["tag", "v0.0.3"]);
    r.json("sync", &["sync", "delta"]);
    // Rules longer than one answer, for `doctor` to have some to list.
    let long = "Nothing is released on a red check.\n\n".repeat(780);
    r.json("doc edit", &["doc", "edit", "alpha", "rituals", "--body", &long]);
    r.json("doctor", &["doctor"]);
    r.json("version fold", &["version", "fold", "delta", "v0.0.2", "--into", "v0.0.3"]);
    r.json("version show", &["version", "show", "delta", "v0.0.2"]);
    r.json("version list", &["version", "list", "delta", "--all"]);
    r.json("version leftovers", &["version", "leftovers"]);

    // ---- what waits outside the plan ----------------------------------------------
    r.json(
        "version add",
        &["version", "add", "delta", "v5.0.0", "--title", "A chandelier", "--task", "the hook"],
    );
    let crystal = ["version", "add", "delta", "v5.0.0", "--task", "the crystal", "--theme", "Glass"];
    let chandelier = r.json("version add", &crystal);
    for task in ["/tasks/0/id", "/tasks/1/id"] {
        r.json("task snooze", &["task", "snooze", &id(&chandelier, task), "--until", "+7d"]);
        db.execute(
            "UPDATE tasks SET snoozed_until = date('now', 'localtime') WHERE id = ?1",
            [id(&chandelier, task)],
        )
        .unwrap();
    }
    let promise = [
        "milestone",
        "set",
        "delta",
        "v5.0.0",
        "--promise",
        "Light for a hall",
        "--condition",
        "It hangs",
    ];
    let promised = r.json("milestone set", &promise);
    r.json("milestone set", &["milestone", "set", "delta", "v5.0.0", "--condition", "It holds"]);
    r.json("milestone met", &["milestone", "met", &id(&promised, "/milestone/conditions/0/id")]);
    db.execute("UPDATE versions SET notes = 'A hall is dark.' WHERE name = 'v5.0.0'", []).unwrap();
    let kept = r.json("later put", &["later", "put", "delta", "v5.0.0", "--kind", "candidate"]);
    r.json(
        "later add",
        &["later", "add", "delta", "A chandelier", "--kind", "candidate", "--task", "the chain"],
    );
    r.json("version add", &["version", "add", "delta", "v5.0.0", "--title", "A plain bulb"]);
    r.json("later put", &["later", "put", "delta", "v5.0.0", "--kind", "event"]);
    r.json("later add", &["later", "add", "delta", "Spares", "--kind", "reserve", "--task", "a bulb"]);
    let opening = r.json("later add", &["later", "add", "delta", "The opening", "--kind", "event"]);
    r.json("later list", &["later", "list"]);
    r.json("version list", &["version", "list", "delta"]);
    r.json("later move", &["later", "move", &id(&opening, "/later/id"), "1"]);
    r.json("later done", &["later", "done", &id(&opening, "/later/id")]);
    r.json("later plan", &["later", "plan", &id(&kept, "/later/id")]);
    let spares = r.json("later add", &["later", "add", "delta", "Spares", "--kind", "reserve"]);
    r.json("later drop", &["later", "drop", &id(&spares, "/later/id")]);
    r.json("version leftovers", &["version", "leftovers", "delta", "v0.0.2", "--done"]);
    r.json("session end", &["session", "end", "gamma"]);
    // Nobody has looked at the runner for days: alpha is back, to look first.
    let runner = blocked[0]["event"]["id"].as_i64().unwrap();
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute("UPDATE events SET looked_at = '2026-01-01T09:00:00Z' WHERE id = ?1", [runner])
        .unwrap();
    r.json("queue", &["queue"]);
    r.json("today", &["today"]);
    r.json("resolve", &["resolve", &runner.to_string(), "--still"]);
    for note in &blocked {
        let id = note["event"]["id"].as_i64().unwrap().to_string();
        r.json("resolve", &["resolve", &id]);
    }
    // A lesson learnt twice, and a stage something is known about.
    r.json("project add", &["project", "add", echo.to_str().unwrap()]);
    learnt_before(data);
    r.json("note", &["note", "beta", LESSON, "--kind", "pitfall"]);
    let again = r.json(
        "task note",
        &["task", "note", "ACME-7310", &format!("{LESSON}, on every page"), "--kind", "finding"],
    );
    r.json("event", &["event", &again["event"]["id"].to_string()]);
    r.json("find", &["find", "--again"]);
    r.json("version add", &["version", "add", "echo", "v0.1.0", "--task", "the ruler between two margins"]);
    r.json("context", &["context", "echo"]);
    r.json("plan", &["plan", "echo"]);
    // A sitting that wrote about a neighbour, and one nobody closed.
    r.with("CLAUDE_CODE_SESSION_ID", "a conversation");
    r.json("session start", &["session", "start", "echo"]);
    r.json("note", &["note", "beta", "The margin is counted twice", "--kind", "finding"]);
    r.json("session start", &["session", "start", "echo"]);
    r.json("session draft", &["session", "draft", "echo"]);
    r.json("session end", &["session", "end", "echo"]);
    r.json("session start", &["session", "start", "echo"]);
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute(
            "UPDATE sessions SET started_at = '2026-03-11T12:00:00Z' WHERE ended_at IS NULL AND conversation IS NOT NULL",
            [],
        )
        .unwrap();
    r.json("session start", &["session", "start", "echo"]);
    r.json("session end", &["session", "end", "echo"]);
    // Work on two projects told back: one put out a version and was left, the
    // other has one waiting for its release and the next begun.
    r.with("CLAUDE_CODE_SESSION_ID", "another conversation");
    r.json("session start", &["session", "start", "beta"]);
    r.json("version add", &["version", "add", "beta", "v0.90.0", "--task", "the last ruler"]);
    r.json("note", &["note", "beta", "--kind", "shipped", "--tag", "v0.90.0", "--release"]);
    r.json("session end", &["session", "end", "beta"]);
    let foxtrot = data.join("foxtrot");
    std::fs::create_dir_all(&foxtrot).unwrap();
    git(&foxtrot, &["init", "-q"]);
    r.json("project add", &["project", "add", foxtrot.to_str().unwrap()]);
    r.json("session start", &["session", "start", "foxtrot"]);
    r.json("note", &["note", "foxtrot", "Carry on with the ruler", "--kind", "next"]);
    // Left before the release, and not in its second.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    r.json("note", &["note", "foxtrot", "--kind", "shipped", "--tag", "v0.1.0", "--release"]);
    let rulers = ["version", "add", "foxtrot", "v0.2.0", "--title", "Rulers", "--task", "a ruler"];
    let ruler = r.json("version add", &rulers)["tasks"][0]["id"].to_string();
    r.json("task status", &["task", "status", &ruler, "done"]);
    r.json("version add", &["version", "add", "foxtrot", "v0.3.0", "--task", "a longer ruler"]);
    r.json("ask", &["ask", "foxtrot", "Which ruler?"]);
    r.json("note", &["note", "foxtrot", "The ruler is in points", "--kind", "decision"]);
    r.json("note", &["note", "foxtrot", "The ruler has no end", "--kind", "finding"]);
    let shut = ["note", "foxtrot", "The shop is shut", "--kind", "blocker", "--waits-for", "service"];
    r.json("note", &shut);
    r.json("wish", &["wish", "foxtrot", "A longer ruler"]);
    r.json("session report", &["session", "report"]);
    r.json("session report", &["session", "report", "--all", "--since", "2026-01-01"]);
    r.json("session recall", &["session", "recall"]);
    r.with("CLAUDE_CODE_SESSION_ID", "");
    // A neighbour's stage waiting, and what it was waiting for built.
    let waited = r.json("wish", &["wish", "beta", "A reader block", "--from", "alpha", "--waits"]);
    r.json("context", &["context", "beta"]);
    r.json("plan", &["plan", "beta"]);
    r.json("queue", &["queue"]);
    r.json("today", &["today"]);
    // Its release commit is being checked.
    let release = std::fs::read_to_string(&checks).unwrap();
    let release = release
        .replace("feat: read the first file", "chore(release): v0.3.0")
        .replace(r#""COMPLETED","conclusion":"FAILURE""#, r#""IN_PROGRESS","conclusion":null"#)
        .replace(r#""state":"ERROR""#, r#""state":"SUCCESS""#);
    std::fs::write(&checks, release).unwrap();
    r.json("sync", &["sync", "alpha"]);
    r.json("today", &["today"]);
    let id = waited["event"]["id"].as_i64().unwrap().to_string();
    r.json("resolve", &["resolve", &id, "--built"]);
    r.json("link uses", &["link", "uses"]);
    r.json("link uses", &["link", "uses", "beta"]);
    // A plan's tail, the numbers that steer it, and big ideas.
    r.json("tail", &["tail"]);
    r.json("tail", &["tail", "alpha"]);
    r.json("tail ritual", &["tail", "ritual"]);
    r.json("tail done", &["tail", "done", "alpha", "Sorted what had piled up"]);
    r.json("config", &["config"]);
    r.json("config", &["config", "tail.floor"]);
    r.json("config", &["config", "tail.floor", "4"]);
    r.json("config", &["config", "tail.floor", "1", "--project", "alpha"]);
    r.json("config", &["config"]);
    r.json("config", &["config", "tail.floor", "--clear"]);
    r.json("ideas add", &["ideas", "add", "alpha", "A companion for the phone"]);
    r.json("ideas add", &["ideas", "add", "alpha", "Another language"]);
    let ideas = r.json("ideas", &["ideas"]);
    let idea = |n: usize| ideas["ideas"][n]["id"].as_i64().unwrap().to_string();
    r.json("ideas take", &["ideas", "take", &idea(0)]);
    r.json("ideas drop", &["ideas", "drop", &idea(1), "--note", "Not this year"]);
    r.json("ideas asked", &["ideas", "asked"]);
    // The queue played forward.
    r.json("queue", &["queue", "--ahead", "12"]);
    r.json("queue", &["queue", "--ahead"]);
    r.json("version list", &["version", "list", "alpha"]);
    r.json("version list", &["version", "list", "alpha", "--all"]);
    r.json("version move", &["version", "move", "alpha", "v0.9.0", "v0.10.0"]);
    r.json("version move", &["version", "move", "alpha", "v0.10.0", "v0.10.0"]);
    // Whose turn it is to be refactored.
    r.json("refactor", &["refactor"]);
    r.json("refactor ritual", &["refactor", "ritual"]);
    r.json("refactor done", &["refactor", "done", "alpha", "The loader: 900 lines to 300"]);
    r.json("refactor", &["refactor"]);
    r.json("config", &["config", "refactor.per_week", "0"]);
    r.json("refactor", &["refactor"]);
    r.json("config", &["config", "refactor.per_week", "--clear"]);
    // Moved up, and put back.
    r.json("queue first", &["queue", "first", "beta", "--why", "It cannot wait"]);
    r.json("queue back", &["queue", "back", "beta"]);

    // ---- profiles, last: `use` moves every command after it ------------------
    r.json("profile list", &["profile", "list"]);
    r.json("profile show", &["profile", "show"]);
    r.json(
        "profile add",
        &[
            "profile",
            "add",
            "desk",
            "--kind",
            "tickets",
            "--root",
            repos.to_str().unwrap(),
            "--hubs",
            data.join("desk-hubs").to_str().unwrap(),
        ],
    );
    r.json("profile set", &["profile", "set", "desk", "--trays", data.join("desk-trays").to_str().unwrap()]);
    r.json("profile use", &["profile", "use", "desk"]);
    r.json("profile show", &["profile", "show", "desk"]);
    // A ticket profile's inbox reads kasl's for the tickets taken without a card.
    r.json("inbox", &["inbox"]);
    a_desk(r, &repos.join("alpha"));
    r.json("profile use", &["profile", "use", "line"]);

    // ---- a second place for the copies, and another computer ------------------
    let second = data.join("second");
    std::fs::create_dir(&second).unwrap();
    let mut set = vec!["profile", "set", "--root", repos.to_str().unwrap(), "--copies", second.to_str().unwrap()];
    let (hubs, trays) = (data.join("hubs"), data.join("desk-trays"));
    set.extend(["--hubs", hubs.to_str().unwrap(), "--trays", trays.to_str().unwrap()]);
    r.json("profile set", &set);
    r.json("session start", &["session", "start", "alpha"]);
    r.json("session end", &["session", "end", "alpha"]);
    r.json("doctor", &["doctor"]);
    let copy = r.json("backup", &["backup"])["elsewhere"]["path"].as_str().unwrap_or_default().to_string();
    r.json("backup", &["backup", "--list"]);
    r.json("restore", &["restore", &copy, "--check"]);
    r.json("restore", &["restore", &copy]);
    let elsewhere = data.join("elsewhere");
    std::fs::rename(&repos, &elsewhere).unwrap();
    r.env.push(("RIGGER_DATA_DIR".to_string(), data.join("away").into_os_string()));
    r.json("restore", &["restore", &copy]);
    r.json("doctor", &["doctor"]);
    r.json("project moved", &["project", "moved", repos.to_str().unwrap(), elsewhere.to_str().unwrap()]);

    // On another computer the record it was copied from is not there.
    rusqlite::Connection::open(data.join("away").join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute("UPDATE settings SET value = 'nowhere' WHERE key = 'record.home'", [])
        .unwrap();

    // A second place the day's copy does not get to.
    let cloud = data.join("cloud");
    std::fs::create_dir(&cloud).unwrap();
    r.json("profile set", &["profile", "set", "--copies", cloud.to_str().unwrap()]);
    std::fs::remove_dir(&cloud).unwrap();
    // And settings with a line too many.
    let config = data.join("away").join("config.toml");
    let settings = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("speed = 3\n{settings}")).unwrap();
    r.red("doctor", &["doctor"]);
    std::fs::write(&config, settings).unwrap();
    r.json("backup", &["backup"]);
    r.json("today", &["today"]);
    r.json("context", &["context", "alpha"]);
    r.json("doctor", &["doctor"]);

    // The record damaged, and put back with what was written since.
    r.json("backup", &["backup"]);
    r.json("version add", &["version", "add", "alpha", "v9.9.0", "--task", "after the copy"]);
    let record = data.join("away").join("profiles").join("line").join("rigger.db");
    let whole = std::fs::read(&record).unwrap();
    std::fs::write(&record, &whole[..whole.len() / 2]).unwrap();
    let hurt = r.red("doctor", &["doctor"]);
    let listed = r.json("restore", &["restore"]);
    assert_eq!(listed["record"]["state"], "damaged");
    let copy = hurt["record"]["newest_whole_copy"].as_str().unwrap_or_default().to_string();
    r.json("restore", &["restore", &copy]);
    let torn = record.with_file_name("rigger.v1-20200101-000000.bak.gz");
    std::fs::write(&torn, "not packed at all").unwrap();
    r.json("restore", &["restore"]);
}
