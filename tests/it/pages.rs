//! The pages a first day is read from, run as they are written.
//!
//! A page that shows what a command prints is right on the day it is written,
//! and nobody reads it again after the command has changed. Here every console
//! block of such a page is typed in its order, on a record of its own, and what
//! it prints has to be what the page says. `RIGGER_BLESS=1 cargo test --test it
//! pages::` writes what was printed into the page.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use crate::common::{commit, git, program, rigger};

/// Where the pages say the reader keeps things, and the day they were there.
const DEV: &str = r"C:\dev";
const WORK: &str = r"C:\work";
const DATA: &str = r"C:\Users\you\AppData\Local\lacodda\rigger\data";
const DAY: &str = "2026-10-07";

/// What the tracker has for the reader of the day with tickets.
const TICKETS: &str = r#"{"issues":[
  {"key":"ACME-4131","summary":"Export drops the footer","status":"In Progress","priority":"High","score":8.0,"taken_at":"2026-10-06T08:00:00"},
  {"key":"ACME-4200","summary":"Import skips empty rows","status":"Open","priority":"Medium","score":5.0},
  {"key":"ACME-4212","summary":"The report header wraps on A4","status":"Open","priority":"Low","score":2.0}
]}"#;

/// The machine a page is read on: a record, and a repository beside it.
struct Machine {
    _home: tempfile::TempDir,
    dev: PathBuf,
    data: PathBuf,
    /// Where the pages say `dev` is.
    told: &'static str,
    /// The folder the reader is in, once a page has said `cd`.
    at: RefCell<PathBuf>,
    kasl: Option<PathBuf>,
}

impl Machine {
    fn new() -> Machine {
        let home = tempfile::tempdir().unwrap();
        // The way the program names a directory: no short names and no links.
        let root = home.path().canonicalize().unwrap();
        let root = PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
        let (dev, data) = (root.join("dev"), root.join("data"));
        let sample = dev.join("sample");
        std::fs::create_dir_all(&sample).unwrap();
        git(&sample, &["init", "--quiet", "--initial-branch", "main"]);
        git(&sample, &["remote", "add", "origin", "https://github.com/acme/sample.git"]);
        let about = "[package]\nname = \"sample\"\ndescription = \"Reads every spreadsheet you have\"\n";
        std::fs::write(sample.join("Cargo.toml"), about).unwrap();
        Machine {
            _home: home,
            at: RefCell::new(sample),
            dev,
            data,
            told: DEV,
            kasl: None,
        }
    }

    /// The machine at work: two repositories in one folder, and a kasl with
    /// three tickets.
    fn at_work() -> Machine {
        let mut machine = Machine::new();
        let dev = machine.dev.with_file_name("work");
        for name in ["webapp", "api"] {
            let repo = dev.join(name);
            std::fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
            git(&repo, &["remote", "add", "origin", &format!("https://git.example.com/acme/{name}.git")]);
            commit(&repo, "page.txt", "feat: a page");
        }
        let answer = machine.dev.with_file_name("tickets.json");
        std::fs::write(&answer, TICKETS).unwrap();
        machine.kasl = Some(program(
            answer.parent().unwrap(),
            "kasl",
            &format!("type \"{}\"", answer.display()),
            &format!("cat '{}'", answer.display()),
        ));
        machine.dev = dev;
        machine.told = WORK;
        machine
    }

    /// The path a page means by one of its own.
    fn here(&self, word: &str) -> String {
        match word.strip_prefix(self.told) {
            Some(rest) => format!("{}{}", self.dev.display(), rest.replace('\\', std::path::MAIN_SEPARATOR_STR)),
            None => word.to_string(),
        }
    }

    fn sample(&self) -> PathBuf {
        self.dev.join("sample")
    }

    /// Types a line of a page, and gives back what it prints in the page's own
    /// places and on its day.
    fn types(&self, line: &str) -> String {
        let words = words(line);
        let printed = match words[0].as_str() {
            "rigger" => {
                let mut cmd = rigger(&self.data);
                if let Some(kasl) = &self.kasl {
                    cmd.env("RIGGER_KASL", kasl).env("CLAUDE_CODE_SESSION_ID", "a day");
                    cmd.current_dir(&*self.at.borrow());
                }
                let out = cmd.args(words[1..].iter().map(|word| self.here(word))).output().unwrap();
                assert!(out.status.success(), "{line}\n{}", String::from_utf8_lossy(&out.stderr));
                String::from_utf8(out.stdout).unwrap()
            }
            "git" => {
                let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
                git(&self.at.borrow(), &args)
            }
            "cd" => {
                *self.at.borrow_mut() = PathBuf::from(self.here(&words[1]));
                String::new()
            }
            _ => panic!("a page types something else than rigger and git: {line}"),
        };
        let printed = told_from(&printed, &self.dev, self.told);
        let printed = told_from(&printed, &self.data, DATA);
        on_the_day(&printed)
    }
}

/// The words of a line as a shell gives them: spaces apart, unless in quotes.
fn words(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// The text with the paths under `here` told as paths under `there`.
fn told_from(text: &str, here: &Path, there: &str) -> String {
    let here = here.display().to_string();
    let mut parts = text.split(here.as_str());
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let end = part.find(|c: char| c.is_whitespace() || ")`'".contains(c)).unwrap_or(part.len());
        out += there;
        out += &part[..end].replace('/', r"\");
        out += &part[end..];
    }
    out
}

/// The text with today told as the day of the page: the date alone, a moment
/// of it, and the name of a copy made on it.
fn on_the_day(text: &str) -> String {
    let today = jiff::ZonedDateTime::now().date();
    // Kept in UTC, a moment is of the day before or after here for some hours.
    let days = [today, today.yesterday().unwrap(), today.tomorrow().unwrap()];
    let mut out = text.to_string();
    for day in days {
        let dashed = day.to_string();
        while let Some(at) = out.find(&format!("{dashed}T")) {
            out.replace_range(at..at + "2026-10-07T13:14:59Z".len(), &format!("{DAY}T13:14:59Z"));
        }
        out = out.replace(&dashed, DAY);
        let plain = dashed.replace('-', "");
        while let Some(at) = out.find(&format!("-{plain}-")) {
            out.replace_range(at..at + "-20261007-131500".len(), "-20261007-131500");
        }
        // Not to be found again by the days that follow.
        if dashed == DAY {
            break;
        }
    }
    out
}

/// A line without the numbers that change with every release and say nothing of
/// what the page is about: the schema of the record, how many tools a server has.
fn but_for_counts(line: &str) -> String {
    let mut out = String::new();
    for word in line.split(' ') {
        let counted = ["(schema", "schema:", "tools,", "tools"].iter().any(|near| line.contains(near)) || line.contains(".bak.gz");
        match counted {
            true => out.extend(word.chars().filter(|c| !c.is_ascii_digit())),
            false => out.push_str(word),
        }
        out.push(' ');
    }
    out.trim_end().to_string()
}

/// Whether what was printed is what the page says; `...` on a line of its own
/// stands for whatever is there.
fn is_said(page: &[&str], printed: &[&str]) -> bool {
    match (page.first(), printed.first()) {
        (None, None) => true,
        (Some(&"..."), _) => (0..=printed.len()).any(|skipped| is_said(&page[1..], &printed[skipped..])),
        (Some(said), Some(line)) => but_for_counts(said) == but_for_counts(line) && is_said(&page[1..], &printed[1..]),
        _ => false,
    }
}

/// Goes through the console blocks of a page. `before` is told each command
/// ahead of its being typed, and does what the page says in words.
fn walk(path: &str, machine: &Machine, before: impl Fn(&str, &Machine)) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    let page = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
    let (mut out, mut wrong) = (String::new(), Vec::new());
    let mut rest = page.as_str();
    while let Some(at) = rest.find("```console\n") {
        let start = at + "```console\n".len();
        let end = start + rest[start..].find("```").unwrap();
        out += &rest[..start];
        out += &block(&rest[start..end], machine, &before, &mut wrong);
        rest = &rest[end..];
        // The fence that closes it, so that it is not taken for one that opens.
        out += "```";
        rest = &rest["```".len()..];
    }
    out += rest;
    if std::env::var_os("RIGGER_BLESS").is_some() {
        std::fs::write(&file, out).unwrap();
        return;
    }
    assert!(wrong.is_empty(), "{path} shows what is printed no more:\n\n{}", wrong.join("\n\n"));
}

fn block(text: &str, machine: &Machine, before: &impl Fn(&str, &Machine), wrong: &mut Vec<String>) -> String {
    // What starts the assistant, or belongs to another program, is not typed.
    if !text.starts_with("$ ") || text.starts_with("$ rigger go") || text.starts_with("$ rigger connect") {
        return text.to_string();
    }
    let mut out = String::new();
    let mut left = text.split("$ ").skip(1).count();
    for typed in text.split("$ ").skip(1) {
        left -= 1;
        let (mut line, mut said) = typed.split_once('\n').unwrap();
        // A long command goes on after a backslash.
        let whole;
        if line.ends_with('\\') {
            let (more, after) = said.split_once('\n').unwrap();
            whole = format!("{}{}", line.trim_end_matches('\\'), more.trim_start());
            (line, said) = (&whole, after);
        }
        before(line, machine);
        let printed = machine.types(line);
        let shown: Vec<&str> = said.trim_end().lines().collect();
        let lines: Vec<&str> = printed.trim_end().lines().map(str::trim_end).collect();
        let command = typed[..typed.len() - said.len()].to_string();
        // The blank lines between a command and the next are the page's.
        let gap = match (&said[said.trim_end().len()..], left) {
            // Typed for the first time: what it prints is still to come.
            ("", 0) => "\n",
            ("", _) => "\n\n",
            (gap, _) => gap,
        };
        if is_said(&shown, &lines) {
            out += &format!("$ {command}{said}");
        } else {
            wrong.push(format!("$ {line}\n--- the page\n{}\n--- printed\n{}", shown.join("\n"), lines.join("\n")));
            out += &format!(
                "$ {command}{}{}",
                lines.join("\n"),
                if lines.is_empty() { &gap[1.min(gap.len())..] } else { gap }
            );
        }
    }
    out
}

/// The work the first release is made of, done and pushed.
fn work(machine: &Machine) {
    let sample = machine.sample();
    commit(&sample, "src/sheet.rs", "feat: read a sheet");
    commit(&sample, "src/report.rs", "feat: write the report");
    git(&sample, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    // A release holds what was recorded up to its second: what comes after it
    // in the story is of the next one.
    std::thread::sleep(std::time::Duration::from_millis(1100));
}

#[test]
fn getting_started_is_what_happens() {
    walk("docs/src/content/docs/getting-started.md", &Machine::new(), |_, _| {});
}

#[test]
fn the_first_week_is_what_happens() {
    walk("docs/src/content/docs/guides/first-week.md", &Machine::new(), |line, machine| {
        if line == "git tag v0.1.0" {
            work(machine);
        }
    });
}

#[test]
fn a_day_with_tickets_is_what_happens() {
    walk("docs/src/content/docs/guides/tickets.md", &Machine::at_work(), |line, machine| {
        if line.starts_with("git commit") {
            std::fs::write(machine.at.borrow().join("page.txt"), "the footer, once").unwrap();
        }
    });
}

/// The front page tells the same week in fewer commands: what it leaves out is
/// typed for it.
#[test]
fn a_day_on_the_front_page_is_what_happens() {
    walk("README.md", &Machine::new(), |line, machine| {
        let unsaid: &[&str] = match line {
            line if line.starts_with("rigger version add") => &["rigger init", r"rigger project add C:\dev\sample"],
            line if line.starts_with("rigger ask") => &[
                r#"rigger version add sample v0.2.0 --title "Charts" --task "draw a chart""#,
                r#"rigger note sample "Read sheets with one library, not two" --kind decision"#,
            ],
            line if line.starts_with("rigger sync") => &[
                "rigger session start sample",
                r#"rigger note sample "A merged cell is read as its first cell" --kind finding"#,
                "rigger task status 1 2 done",
                "git tag v0.1.0",
            ],
            line if line.starts_with("rigger session end") => &[r#"rigger note sample "Start the charts from the report's table" --kind next"#],
            _ => &[],
        };
        for line in unsaid {
            if *line == "git tag v0.1.0" {
                work(machine);
            }
            machine.types(line);
        }
    });
}

/// The hub of the guide: a plan, a changelog, a decision and a wish, and a
/// repository with the release the changelog tells of.
fn hub(machine: &Machine) {
    let notes = machine.dev.join("notes").join("sample");
    std::fs::create_dir_all(&notes).unwrap();
    for (file, text) in [
        (
            "План.md",
            "# План\n\n## v0.2.0 · Charts\n\n- [x] draw the chart\n- [ ] label the axes\n\n## v0.3.0 · Formats\n\n- [ ] read a CSV\n",
        ),
        (
            "Изменения.md",
            "# Изменения\n\n## v0.1.0 · First light — выпущена 2026-10-07\n\nReads a sheet.\n",
        ),
        (
            "Решения.md",
            "# Решения\n\n## 2026-09-04 · One library for every format\n\nTwo readers drifted apart within a week.\n",
        ),
        (
            "Хотелки.md",
            "# Хотелки\n\n---\n\n- **05.09.2026 · Read ODS too**\n\n  Some of the sheets arrive from LibreOffice.\n",
        ),
    ] {
        std::fs::write(notes.join(file), text).unwrap();
    }
    let sample = machine.sample();
    commit(&sample, "src/sheet.rs", "feat: read a sheet");
    commit(&sample, "src/cells.rs", "fix: keep merged cells");
    git(&sample, &["tag", "v0.1.0"]);
    commit(&sample, "README.md", "docs: say how");
}

#[test]
fn a_hub_moves_in_as_the_guide_says() {
    walk("docs/src/content/docs/guides/from-a-hub.md", &Machine::new(), |line, machine| {
        if line.starts_with("rigger project add") {
            hub(machine);
            machine.types("rigger init");
        }
    });
}
