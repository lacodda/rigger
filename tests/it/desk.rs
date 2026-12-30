//! A desk: work told by tickets rather than by versions.
//!
//! What the release promises: a ticket is named wherever a project is, and in a
//! repository on its branch it need not be named at all; a session is about a
//! ticket, and everything written in it is the ticket's; `queue`, `today` and
//! `go` lead tickets, with one reason to each; and the skill speaks of tickets.

use std::path::{Path, PathBuf};

use assert_cmd::Command as TestCommand;
use serde_json::Value;

use crate::common::{commit, git, program, rigger};

/// The ticket desk of a person: two repositories in one folder, and a kasl that
/// lists five tickets.
struct Desk {
    data: tempfile::TempDir,
    kasl: PathBuf,
}

const INBOX: &str = r#"{"issues":[
  {"key":"ACME-1","summary":"Export drops the footer","status":"In Progress","priority":"High","score":8.0,"taken_at":"2026-09-21T10:00:00"},
  {"key":"ACME-2","summary":"Import skips empty rows","status":"Open","priority":"Medium","score":5.0},
  {"key":"ACME-3","summary":"Login page logo","status":"Closed","gone_at":"2026-09-24T10:00:00"},
  {"key":"ACME-8","summary":"Locale of the invoice","status":"Open","taken_at":"2026-09-20T10:00:00"},
  {"key":"ACME-9","summary":"The header wraps","status":"Open","score":2.0}
]}"#;

impl Desk {
    fn new() -> Desk {
        let data = tempfile::tempdir().unwrap();
        let answer = data.path().join("inbox.json");
        std::fs::write(&answer, INBOX).unwrap();
        let kasl = program(
            data.path(),
            "kasl",
            &format!("type \"{}\"", answer.display()),
            &format!("cat '{}'", answer.display()),
        );
        let desk = Desk { data, kasl };
        desk.run(&["init"]);
        for name in ["webapp", "api"] {
            let repo = desk.repo(name);
            std::fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "--quiet", "--initial-branch", "main"]);
            commit(&repo, "a.txt", "chore: start");
        }
        let root = desk.root();
        desk.run(&["profile", "add", "work", "--kind", "tickets", "--root", root.to_str().unwrap(), "--use"]);
        desk.run(&["project", "add", desk.repo("webapp").to_str().unwrap()]);
        desk.run(&["project", "add", desk.repo("api").to_str().unwrap()]);
        desk
    }

    fn root(&self) -> PathBuf {
        self.data.path().join("work")
    }

    fn repo(&self, name: &str) -> PathBuf {
        self.root().join(name)
    }

    fn command(&self) -> TestCommand {
        let mut cmd = rigger(self.data.path());
        cmd.env("RIGGER_KASL", &self.kasl).current_dir(self.data.path());
        cmd
    }

    fn run(&self, args: &[&str]) -> String {
        said(self.command().args(args))
    }

    /// The same in a directory, as a conversation of an assistant.
    fn run_in(&self, dir: &Path, conversation: &str, args: &[&str]) -> String {
        said(self.command().current_dir(dir).env("CLAUDE_CODE_SESSION_ID", conversation).args(args))
    }

    fn json(&self, args: &[&str]) -> Value {
        let args: Vec<&str> = args.iter().copied().chain(["--json"]).collect();
        serde_json::from_str(&self.run(&args)).unwrap()
    }

    fn refusal(&self, args: &[&str]) -> String {
        let out = self.command().args(args).assert().failure();
        String::from_utf8(out.get_output().stderr.clone()).unwrap()
    }

    fn status(&self, card: &str) -> String {
        self.json(&["task", "show", card])["card"]["status"].as_str().unwrap().to_string()
    }
}

fn said(cmd: &mut TestCommand) -> String {
    String::from_utf8(cmd.assert().success().get_output().stdout.clone()).unwrap()
}

#[test]
fn a_ticket_is_named_wherever_a_project_is() {
    let desk = Desk::new();
    desk.run(&["task", "take", "ACME-1"]);
    let started = desk.run(&["session", "start", "acme-1"]);
    assert!(started.starts_with("Session open on ACME-1."), "{started}");
    assert!(started.contains("# ACME-1 · Export drops the footer"), "{started}");

    let noted = desk.run(&["note", "ACME-1", "The footer is a template.", "--kind", "finding"]);
    assert!(noted.starts_with("Recorded a finding on ACME-1"), "{noted}");
    desk.run(&["note", "ACME-1", "Look at the rtf.", "--kind", "next"]);
    let asked = desk.run(&["ask", "ACME-1", "Is the invoice in scope?"]);
    assert!(asked.starts_with("Asked the owner about ACME-1"), "{asked}");

    let packet = desk.run(&["context", "ACME-1"]);
    assert_eq!(packet, desk.run(&["task", "context", "ACME-1"]));
    assert!(packet.contains("The footer is a template.") && packet.contains("Look at the rtf."), "{packet}");
    assert!(desk.run(&["show", "ACME-1"]).contains("Export drops the footer"));

    // What is about a ticket goes by its key, and not by the place cards are kept.
    let inbox = desk.run(&["inbox"]);
    assert!(inbox.starts_with("1 question on 1 ticket"), "{inbox}");
    assert!(inbox.contains("ACME-1 ") && !inbox.contains("desk "), "{inbox}");
    assert_eq!(desk.json(&["inbox"])["waiting"][0]["card"], "ACME-1");
    assert!(desk.run(&["find", "template"]).starts_with("ACME-1 "));

    // An answer is a decision about the same ticket.
    let id = desk.json(&["inbox"])["waiting"][0]["id"].as_i64().unwrap().to_string();
    desk.run(&["resolve", &id, "Yes, both."]);
    assert!(desk.run(&["context", "ACME-1"]).contains("Yes, both - Is the invoice in scope?"));

    let ended = desk.run(&["session", "end", "ACME-1"]);
    assert!(ended.starts_with("Session on ACME-1 closed"), "{ended}");
    assert!(ended.contains("recorded 1 decision, 1 finding"), "{ended}");
    assert!(!ended.contains("--diary"), "a desk has no hub to write into: {ended}");

    // What only a project takes says so, and what is no ticket is told apart.
    assert!(
        desk.refusal(&["note", "ACME-1", "no key", "--kind", "blocker", "--waits-for", "owner"])
            .contains("ACME-1 is a card")
    );
    assert!(desk.refusal(&["version", "list", "ACME-1"]).contains("ACME-1 is a card"));
    assert!(desk.refusal(&["session", "start", "ACME-77"]).contains("no card named 'ACME-77'"));
    assert!(desk.refusal(&["session", "start", "webap"]).contains("webapp"));
}

#[test]
fn a_repository_on_the_branch_of_a_ticket_is_that_ticket() {
    let desk = Desk::new();
    let webapp = desk.repo("webapp");
    git(&webapp, &["checkout", "--quiet", "-b", "fix/ACME-1-footer"]);
    let taken = desk.run(&["task", "take", "ACME-1"]);
    assert!(taken.contains("on fix/ACME-1-footer"), "the branch is known at once: {taken}");
    desk.run(&["task", "take", "ACME-2"]);

    let at = |dir: &Path| desk.run_in(dir, "talk", &["context"]).lines().next().unwrap().to_string();
    assert!(at(&webapp).starts_with("# ACME-1 "), "{}", at(&webapp));
    // Above the repositories it is the card in hand, and on another branch the
    // repository is itself.
    assert!(at(&desk.root()).starts_with("# ACME-2 "), "{}", at(&desk.root()));
    assert!(at(&desk.repo("api")).starts_with("# api"), "{}", at(&desk.repo("api")));

    // A branch linked by hand names a ticket it does not spell.
    git(&desk.repo("api"), &["checkout", "--quiet", "-b", "empty-rows"]);
    desk.run(&["task", "link", "ACME-2", "api", "--branch", "empty-rows"]);
    assert!(at(&desk.repo("api")).starts_with("# ACME-2 "));

    // One that names two is neither.
    git(&webapp, &["checkout", "--quiet", "-b", "ACME-1-and-ACME-2"]);
    assert!(at(&webapp).starts_with("# webapp"), "{}", at(&webapp));
}

#[test]
fn a_sitting_is_on_a_ticket_and_holds_its_commits() {
    let desk = Desk::new();
    let webapp = desk.repo("webapp");
    git(&webapp, &["checkout", "--quiet", "-b", "fix/ACME-1-footer"]);
    desk.run(&["task", "take", "ACME-1"]);
    desk.run(&["task", "take", "ACME-2"]);

    desk.run_in(&webapp, "talk", &["session", "start"]);
    desk.run_in(&webapp, "talk", &["note", "ACME-1", "Draw it in the page.", "--kind", "decision"]);
    commit(&webapp, "b.txt", "fix(ACME-1): draw the footer once");
    // Said of the repository, in the same sitting.
    desk.run_in(&webapp, "talk", &["note", "webapp", "The template is shared.", "--kind", "pitfall"]);

    let recall = desk.run_in(&webapp, "talk", &["session", "recall"]);
    assert!(recall.contains("ACME-1 · Export drops the footer · a session is open since"), "{recall}");
    assert!(recall.contains("Draw it in the page."), "{recall}");

    // Another conversation takes up another ticket, and this one stays open.
    desk.run_in(&desk.root(), "other", &["session", "start", "ACME-2"]);
    assert!(desk.run_in(&webapp, "talk", &["session", "draft"]).contains("ACME-1"));

    // The same conversation has one ticket at a time.
    let second = desk.run_in(&webapp, "other", &["session", "start", "ACME-1"]);
    assert!(second.contains("The session on ACME-2 is closed: one ticket at a time."), "{second}");

    let draft = desk.run_in(&webapp, "talk", &["session", "draft"]);
    assert!(draft.contains("ACME-1 Export drops the footer"), "one diary has all the tickets: {draft}");
    assert!(draft.contains("draw the footer once") && draft.contains("Draw it in the page."), "{draft}");
    assert!(
        draft.contains("webapp") && draft.contains("The template is shared."),
        "what it said of the repository is told too: {draft}"
    );
    let ended = desk.run_in(&webapp, "talk", &["session", "end"]);
    assert!(ended.starts_with("Session on ACME-1 closed"), "{ended}");
    assert!(ended.contains("recorded 1 decision\nmade 1 commit\n"), "{ended}");

    let report: Value = serde_json::from_str(&desk.run(&["session", "report", "--all", "--json"])).unwrap();
    let cards = report["cards"].as_array().unwrap();
    let card = cards.iter().find(|one| one["card"] == "ACME-1").unwrap();
    assert_eq!(card["commits"][0], "fix(ACME-1): draw the footer once", "{report:#}");
    assert_eq!(card["worked_in"][0], "webapp on fix/ACME-1-footer");
    assert_eq!(report["projects"][0]["project"], "webapp");
    assert_eq!(report["projects"].as_array().unwrap().len(), 1, "the desk itself is no project: {report:#}");
    let one = desk.run(&["session", "report", "ACME-2", "--all"]);
    assert!(one.contains("ACME-2 · ") && !one.contains("ACME-1 · "), "{one}");
}

#[test]
fn a_copy_that_was_not_taken_is_said_at_a_desk_too() {
    let desk = Desk::new();
    desk.run(&["task", "take", "ACME-1"]);
    let cloud = desk.data.path().join("cloud");
    std::fs::create_dir(&cloud).unwrap();
    desk.run(&["profile", "set", "--copies", cloud.to_str().unwrap()]);
    std::fs::remove_dir(&cloud).unwrap();
    desk.run(&["backup"]);
    assert_eq!(desk.json(&["today"])["copies_missed"][0]["place"], "elsewhere");
    assert!(desk.run(&["today"]).contains("\nno copy     in the second place: cannot reach "));
    assert!(desk.run(&["context", "ACME-1"]).contains("\nNo copy in the second place: cannot reach "));
}

#[test]
fn a_ticket_at_work_is_called_so() {
    let desk = Desk::new();
    for key in ["ACME-1", "ACME-2", "ACME-8", "ACME-9"] {
        desk.run(&["task", "take", key]);
        assert_eq!(desk.status(key), "new", "a card made is not a card begun");
    }
    desk.run(&["session", "start", "ACME-1"]);
    desk.run(&["note", "ACME-2", "The parser drops them.", "--kind", "finding"]);
    desk.run(&["task", "open", "ACME-8"]);
    let api = desk.repo("api");
    git(&api, &["checkout", "--quiet", "-b", "fix/ACME-9-header"]);
    commit(&api, "b.txt", "fix(ACME-9): keep the header on one line");
    desk.run(&["sync"]);
    for key in ["ACME-1", "ACME-2", "ACME-8", "ACME-9"] {
        assert_eq!(desk.status(key), "active", "{key}");
    }

    // What was put aside is taken up again by working on it.
    desk.run(&["task", "freeze", "ACME-2", "--why", "the vendor answers first"]);
    desk.run(&["task", "snooze", "ACME-8", "--until", "2999-01-01"]);
    desk.run(&["session", "start", "ACME-2"]);
    desk.run(&["session", "start", "ACME-8"]);
    assert_eq!(desk.status("ACME-2"), "active");
    assert!(desk.run(&["task", "active"]).starts_with("ACME-8"));
}

#[test]
fn the_order_is_of_tickets_and_has_one_reason_to_each() {
    let desk = Desk::new();
    let none = desk.run(&[]);
    assert!(none.starts_with("No card is open."), "{none}");

    desk.run(&["task", "new", "Totals round twice", "--id", "ACME-5"]);
    desk.run(&["task", "new", "Login page logo", "--id", "ACME-3"]);
    desk.run(&["task", "new", "Old dialog", "--id", "ACME-6"]);
    desk.run(&["task", "freeze", "ACME-6", "--why", "the vendor answers first"]);
    desk.run(&["task", "new", "Slow page", "--id", "ACME-7"]);
    desk.run(&["task", "snooze", "ACME-7", "--until", "2999-01-01"]);
    desk.run(&["task", "take", "ACME-2"]);
    desk.run(&["note", "ACME-5", "They round in the view.", "--kind", "finding"]);
    desk.run(&["task", "take", "ACME-1"]);

    let desk_now = desk.json(&["queue"])["desk"].clone();
    let order: Vec<(&str, &str)> = desk_now["order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["card"].as_str().unwrap(), one["reason"].as_str().unwrap()))
        .collect();
    assert_eq!(order, [("ACME-1", "in-hand"), ("ACME-5", "begun"), ("ACME-2", "new")], "{desk_now:#}");

    let screen = desk.run(&["queue"]);
    assert_eq!(screen, desk.run(&[]), "the bare name shows the same");
    assert!(
        screen.starts_with("Next: ACME-1  Export drops the footer\n  in hand · priority High · score 8\n"),
        "{screen}"
    );
    assert!(screen.contains("ACME-6") && screen.contains("set aside: the vendor answers first"), "{screen}");
    assert!(screen.contains("ACME-7") && screen.contains("asleep until 2999-01-01"), "{screen}");
    assert!(screen.contains("gone 2026-09-24"), "its ticket is closed, and its card is not: {screen}");
    // Taken in kasl first: that one is the person's already.
    let tickets: Vec<&str> = desk_now["without_card"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["key"].as_str().unwrap())
        .collect();
    assert_eq!(tickets, ["ACME-8", "ACME-9"]);
    assert!(screen.contains("No card yet: `rigger task take <KEY>`\n  ACME-8"), "{screen}");

    assert_eq!(
        desk.run(&["queue", "ACME-2"]),
        "ACME-2 comes after 2 cards: not begun · priority Medium · score 5\n"
    );
    assert_eq!(
        desk.run(&["queue", "ACME-6"]),
        "ACME-6 is not in the order: set aside: the vendor answers first\n"
    );
    assert!(desk.refusal(&["queue", "webapp"]).contains("the work here goes by tickets"));
    for of_a_project in [
        &["queue", "first", "webapp"][..],
        &["queue", "back", "webapp"],
        &["queue", "--ahead"],
        &["priority", "webapp", "2"],
    ] {
        assert!(desk.refusal(of_a_project).contains("a project has no turn"), "{of_a_project:?}");
    }

    // Begun without a word: git is read before the order is made.
    let api = desk.repo("api");
    git(&api, &["checkout", "--quiet", "-b", "fix/ACME-2-rows"]);
    commit(&api, "b.txt", "fix(ACME-2): keep empty rows");
    assert!(
        desk.run(&["queue", "ACME-2"]).contains("comes after 1 card: begun"),
        "{}",
        desk.run(&["queue", "ACME-2"])
    );

    // One left open is taken up before a new one is.
    desk.run(&["session", "start", "ACME-2"]);
    desk.run(&["task", "open", "ACME-1"]);
    let second = desk.json(&["queue"])["desk"]["order"][1].clone();
    assert_eq!(
        (second["card"].as_str(), second["reason"].as_str()),
        (Some("ACME-2"), Some("unfinished")),
        "{second:#}"
    );
}

#[test]
fn the_morning_tells_what_waits_and_what_is_closed() {
    let desk = Desk::new();
    desk.run(&["task", "take", "ACME-2"]);
    desk.run(&["task", "close", "ACME-2"]);
    desk.run(&["task", "take", "ACME-1"]);
    desk.run(&["ask", "ACME-1", "Is the invoice in scope?"]);
    let morning = desk.run(&["today"]);
    assert!(morning.contains("Next: ACME-1  Export drops the footer"), "{morning}");
    assert!(morning.contains("] ACME-1 · Is the invoice in scope?"), "{morning}");
    let closed = morning.split("Closed in the last seven days").nth(1).unwrap_or_default();
    assert!(closed.contains("ACME-2  Import skips empty rows"), "{morning}");

    let json = desk.json(&["today"]);
    assert_eq!(json["desk"]["closed"][0]["card"], "ACME-2", "{json:#}");
    assert_eq!(json["desk"]["waiting"][0]["whose"], "ACME-1");
    assert!(json["projects"].as_array().unwrap().is_empty());
}

/// `rigger go` with a stand-in for the assistant, which writes down where it was
/// started and with what, and records something about the ticket.
fn go(desk: &Desk, args: &[&str]) -> (String, String) {
    let log = desk.data.path().join("assistant.log");
    let rig = assert_cmd::cargo::cargo_bin("rigger");
    let (file, rig) = (log.display(), rig.display());
    let assistant = program(
        desk.data.path(),
        "stand-in",
        &format!("echo cwd=%CD%>>\"{file}\"\necho args=%*>>\"{file}\"\n\"{rig}\" note ACME-1 \"Drawn once.\" --kind change >nul"),
        &format!("echo \"cwd=$(pwd)\" >> '{file}'\necho \"args=$*\" >> '{file}'\n'{rig}' note ACME-1 'Drawn once.' --kind change >/dev/null"),
    );
    let _ = std::fs::remove_file(&log);
    let out = said(desk.command().env("RIGGER_ASSISTANT", assistant).arg("go").args(args));
    (out, std::fs::read_to_string(&log).unwrap_or_default())
}

#[test]
fn go_starts_on_a_ticket_in_the_repository_that_is_on_its_branch() {
    let desk = Desk::new();
    let webapp = desk.repo("webapp");
    desk.run(&["task", "take", "ACME-2"]);
    desk.run(&["task", "take", "ACME-1"]);
    desk.run(&["task", "link", "ACME-1", "api"]);
    git(&webapp, &["checkout", "--quiet", "-b", "fix/ACME-1-footer"]);

    let (out, log) = go(&desk, &[]);
    assert!(out.starts_with("Work on ACME-1  Export drops the footer\n  in hand"), "{out}");
    assert!(log.lines().next().unwrap().ends_with("webapp"), "{log}");
    assert!(log.contains("Work on the ticket ACME-1:") && log.contains("`rigger rules webapp`"), "{log}");
    assert!(log.contains("It is worked in api too."), "{log}");
    assert!(!log.contains("footer"), "nothing somebody typed goes through a shell: {log}");
    assert!(out.contains("ACME-1 is active.\n  no next step was left\n"), "{out}");
    assert!(out.contains("`rigger go --force` goes on to ACME-2"), "{out}");
    assert!(desk.json(&["queue"])["desk"]["order"][0]["sitting"].is_null(), "the sitting is closed with it");

    // One worked nowhere yet is begun above all the repositories.
    let next = desk.json(&["go", "--force"]);
    assert_eq!(next["card"], "ACME-2", "{next:#}");
    assert!(next["dir"].as_str().unwrap().ends_with("work") && next["project"].is_null(), "{next:#}");

    // Off the ticket's branch the assistant is told to go over to it.
    git(&webapp, &["checkout", "--quiet", "main"]);
    let moved = desk.json(&["go", "ACME-1"]);
    assert_eq!(moved["project"], "webapp");
    assert!(moved["message"].as_str().unwrap().contains("on another branch than the ticket's"), "{moved:#}");

    // Somebody may be at one that is open.
    desk.run(&["session", "start", "ACME-1"]);
    assert!(desk.refusal(&["go"]).contains("ACME-1 has a sitting open since"));
    assert!(desk.refusal(&["go", "webapp"]).contains("the work here goes by tickets"));
}

#[test]
fn with_no_ticket_to_take_go_says_what_there_is() {
    let desk = Desk::new();
    let out = desk.run(&["go"]);
    assert!(out.contains("ACME-8 is taken in kasl and has none: `rigger task take ACME-8`"), "{out}");
}

#[test]
fn the_skill_of_a_desk_speaks_of_tickets() {
    let desk = Desk::new();
    desk.run(&["task", "take", "ACME-1"]);
    let skill = desk.run(&["skill"]);
    let description = skill.lines().find(|line| line.starts_with("description:")).unwrap();
    assert!(
        description.contains("Triggers on a ticket's key") && description.contains("Keys here begin with ACME-."),
        "{description}"
    );
    assert!(description.contains("api, webapp"), "{description}");
    for of_a_line in ["stage", "theme", "release", "close_task"] {
        assert!(!skill.contains(of_a_line), "a desk has no {of_a_line}: {skill}");
    }
    assert!(desk.run(&["skill", "--print-template"]).contains("# {{line}}"));
    assert_ne!(
        desk.run(&["skill", "--print-template"]),
        said(desk.command().env("RIGGER_PROFILE", "line").args(["skill", "--print-template"]))
    );
}

/// On a line of products nothing of this is asked for: a card may be there, and
/// a repository on any branch is still the project.
#[test]
fn a_line_of_products_goes_by_its_projects() {
    let desk = Desk::new();
    desk.run(&["profile", "use", "line"]);
    let webapp = desk.repo("webapp");
    desk.run(&["project", "add", webapp.to_str().unwrap()]);
    git(&webapp, &["checkout", "--quiet", "-b", "ACME-1"]);
    desk.run(&["task", "new", "Export drops the footer", "--id", "ACME-1"]);
    assert!(desk.run_in(&webapp, "talk", &["context"]).starts_with("# webapp"));
    assert!(desk.run(&["queue"]).contains("webapp"));
    assert!(desk.json(&["queue"])["desk"].is_null());
    assert!(desk.json(&["today"])["desk"].is_null());
    // Named, a card is a card here too.
    assert!(desk.run(&["context", "ACME-1"]).starts_with("# ACME-1 "));
}
