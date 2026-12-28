//! What a conversation is told of its own work: whole, for the report it ends
//! with, and in short, when its beginning has been cut off.

use std::path::Path;

use serde_json::{Value, json};

use crate::common::{git, init, output, rigger};

/// A command of an assistant, in one of its conversations.
fn said(data: &Path, conversation: &str, args: &[&str]) -> String {
    let mut cmd = rigger(data);
    cmd.env("CLAUDECODE", "1").env("CLAUDE_CODE_SESSION_ID", conversation);
    let out = cmd.args(args).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

fn told(data: &Path, conversation: &str, args: &[&str]) -> Value {
    serde_json::from_str(&said(data, conversation, &[args, &["--json"]].concat())).unwrap()
}

/// What the hook of a conversation's start prints, run by the assistant.
fn hooked(data: &Path, conversation: &str, source: &str) -> String {
    let input = json!({ "session_id": conversation, "hook_event_name": "SessionStart", "source": source, "cwd": "/" });
    let out = rigger(data).args(["session", "recall"]).write_stdin(input.to_string()).assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

fn two_projects() -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    for name in ["sample", "widget"] {
        let root = data.path().join(name);
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q"]);
        output(data.path(), &["project", "add", root.to_str().unwrap()]);
        let first = [
            "version",
            "add",
            name,
            "v0.1.0",
            "--title",
            "Charts",
            "--task",
            "draw a chart",
            "--task",
            "name the axis",
        ];
        output(data.path(), &first);
        output(data.path(), &["version", "add", name, "v0.2.0", "--title", "Export", "--task", "write a file"]);
    }
    data
}

fn project<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["project"] == name)
        .unwrap_or(&Value::Null)
}

/// Several sittings on two projects are one piece of work to whoever reads the
/// report, and what another conversation did beside them is not in it.
#[test]
fn a_report_holds_every_sitting_of_the_conversation_and_no_other() {
    let data = two_projects();
    let data = data.path();
    said(data, "one", &["session", "start", "sample"]);
    said(data, "one", &["note", "sample", "Rows are counted from one.", "--kind", "decision"]);
    said(data, "one", &["task", "status", "1", "2", "done"]);
    said(data, "one", &["note", "sample", "--kind", "shipped", "--tag", "v0.1.0", "--release"]);
    said(data, "one", &["session", "end", "sample"]);
    said(data, "one", &["note", "widget", "The margin is counted twice.", "--kind", "finding"]);
    said(data, "one", &["task", "status", "4", "done"]);
    said(data, "one", &["task", "status", "5", "dropped"]);
    // Moments are kept to the second, and this one is over before the next begins.
    let ago = "strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-1 hour')";
    rusqlite::Connection::open(data.join("profiles").join("line").join("rigger.db"))
        .unwrap()
        .execute_batch(&format!(
            "UPDATE sessions SET started_at = {ago}, ended_at = iif(ended_at IS NULL, NULL, {ago});
             UPDATE events SET created_at = {ago};
             UPDATE tasks SET closed_at = {ago} WHERE closed_at IS NOT NULL;
             UPDATE versions SET shipped_ts = {ago} WHERE shipped_ts IS NOT NULL;"
        ))
        .unwrap();
    said(data, "two", &["session", "start", "sample"]);
    said(data, "two", &["note", "sample", "Not theirs.", "--kind", "decision"]);
    said(data, "two", &["task", "status", "3", "done"]);

    let report = told(data, "one", &["session", "report"]);
    assert_eq!(report["conversation"], true);
    assert_eq!(report["sessions"], 2, "one on each project: {report}");
    let sample = project(&report, "sample");
    assert_eq!(sample["versions"].as_array().unwrap().len(), 1, "{sample}");
    assert_eq!(sample["versions"][0]["version"], "v0.1.0");
    assert_eq!(sample["versions"][0]["state"], "shipped");
    assert_eq!(sample["versions"][0]["done"], json!(["draw a chart", "name the axis"]));
    assert_eq!(sample["decided"].as_array().unwrap().len(), 1, "{sample}");
    assert_eq!(sample["next"]["version"], Value::Null, "the other conversation has built the rest: {sample}");
    let widget = project(&report, "widget");
    assert_eq!(widget["versions"][0]["state"], "assembled", "{widget}");
    assert_eq!(widget["found"][0]["kind"], "finding");
    assert_eq!(widget["next"]["version"], "v0.2.0");

    let other = told(data, "two", &["session", "report"]);
    assert_eq!(project(&other, "sample")["decided"][0]["says"], "Not theirs.");
    assert_eq!(project(&other, "sample")["versions"][0]["version"], "v0.2.0");
    assert!(project(&other, "widget").is_null(), "{other}");

    let text = said(data, "one", &["session", "report"]);
    assert!(text.starts_with("What this conversation has done since "), "{text}");
    assert!(text.contains("  shipped v0.1.0 · Charts, "), "{text}");
    assert!(text.contains("  waits for its release: v0.1.0 · Charts\n    - draw a chart\n"), "{text}");
    let only = said(data, "one", &["session", "report", "widget"]);
    assert!(only.contains("over 1 session.") && !only.contains("Rows are counted"), "{only}");
}

/// A question is told of whenever the project is: one asked long ago waits as
/// much as one asked now.
#[test]
fn a_report_says_what_waits_and_what_was_asked_now() {
    let data = two_projects();
    let data = data.path();
    output(data, &["ask", "sample", "Which name?"]);
    said(data, "one", &["session", "start", "sample"]);
    said(data, "one", &["ask", "sample", "Which icon?", "--kind", "look"]);
    let report = told(data, "one", &["session", "report"]);
    let waiting = project(&report, "sample")["waiting"].as_array().unwrap().clone();
    let asked: Vec<_> = waiting
        .iter()
        .map(|w| (w["says"].as_str().unwrap(), w["asked_now"].as_bool().unwrap()))
        .collect();
    assert_eq!(asked, [("Which name?", false), ("Which icon?", true)]);
    let text = said(data, "one", &["session", "report"]);
    assert!(text.contains("to look at, asked now · Which icon?"), "{text}");
}

/// A person has no conversation to be told about: theirs is everybody's work,
/// of today or from the day they name.
#[test]
fn a_person_is_told_of_everybodys_work() {
    let data = two_projects();
    let data = data.path();
    said(data, "one", &["note", "sample", "Rows are counted from one.", "--kind", "decision"]);
    said(data, "two", &["note", "widget", "The margin is counted twice.", "--kind", "finding"]);
    let text = output(data, &["session", "report"]);
    assert!(
        text.starts_with("What has been done since ") && text.contains("Rows are") && text.contains("The margin"),
        "{text}"
    );
    let text = said(data, "one", &["session", "report", "--all"]);
    assert!(text.contains("The margin"), "{text}");
    let none = output(data, &["session", "report", "--since", "2040-01-10"]);
    assert!(none.contains("nothing that was written down"), "{none}");
    let stranger = said(data, "three", &["session", "report"]);
    assert!(stranger.contains("No session of this conversation"), "{stranger}");
}

#[test]
fn a_conversation_cut_down_is_told_what_it_is_in_the_middle_of() {
    let data = two_projects();
    let data = data.path();
    said(data, "one", &["session", "start", "widget"]);
    said(data, "one", &["task", "status", "4", "5", "done"]);
    said(data, "one", &["note", "widget", "--kind", "shipped", "--tag", "v0.1.0", "--release"]);
    let ended = said(data, "one", &["session", "end", "widget"]);
    assert!(!ended.contains("session report"), "what it did is all above: {ended}");
    said(data, "one", &["session", "start", "sample"]);
    said(data, "one", &["task", "status", "1", "done"]);
    said(data, "one", &["note", "sample", "Rows are counted from one.", "--kind", "decision"]);

    let text = hooked(data, "one", "compact");
    assert!(text.contains("sample · a session is open since "), "{text}");
    assert!(
        text.contains("  in the works: v0.1.0 · Charts, 1 task done, 1 open\n    [2] name the axis\n"),
        "{text}"
    );
    assert!(text.contains("decision · Rows are counted from one."), "{text}");
    assert!(text.contains("Earlier in it: widget, v0.1.0\n"), "{text}");
    assert!(text.contains("`rigger session report`"), "{text}");
    assert_eq!(hooked(data, "one", "resume"), text);

    let recall = told(data, "one", &["session", "recall"]);
    assert_eq!(recall["projects"][0]["building"]["open"][0]["id"], 2);
    assert_eq!(recall["earlier"][0]["shipped"], json!(["v0.1.0"]));

    // A session closed at the end of a turn is still what it was at.
    let ended = said(data, "one", &["session", "end", "sample"]);
    assert!(ended.contains("This conversation has been 2 sessions: `rigger session report`"), "{ended}");
    let text = hooked(data, "one", "compact");
    assert!(
        text.contains("sample · its session is closed; `rigger session start sample` opens one"),
        "{text}"
    );
}

/// The hook runs in every conversation there is, and most are not about any
/// project of the record.
#[test]
fn a_conversation_the_record_does_not_know_is_told_nothing() {
    let data = two_projects();
    let data = data.path();
    said(data, "one", &["session", "start", "sample"]);
    assert_eq!(hooked(data, "stranger", "compact"), "");
    assert_eq!(hooked(data, "one", "startup"), "", "nothing of it is lost");
}

/// The assistant cuts what a hook says at ten thousand characters, wherever
/// that falls.
#[test]
fn what_a_hook_says_is_short_enough_to_arrive() {
    let data = two_projects();
    let data = data.path();
    for name in ["sample", "widget"] {
        said(data, "one", &["session", "start", name]);
        let long = "a name that goes on and on, ".repeat(6);
        for n in 0..12 {
            said(data, "one", &["ask", name, &format!("{n} {long}")]);
            said(data, "one", &["note", name, &format!("{n} {long}"), "--kind", "decision"]);
            said(data, "one", &["version", "add", name, "v0.1.0", "--task", &format!("{n} {long}")]);
        }
    }
    let text = hooked(data, "one", "compact");
    assert!(text.chars().count() <= 9_000, "{}", text.chars().count());
    assert!(text.trim_end().ends_with("`rigger event <id>`."), "{text}");
    assert!(text.contains("and 6 more: `rigger version show sample v0.1.0`"), "{text}");
}
