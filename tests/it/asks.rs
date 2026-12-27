//! What a question asks of the owner, and the mockups they say yes to.

use std::path::Path;

use crate::common::{json, output, refusal};

/// A record with a project in it.
fn record() -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    crate::common::init(data.path());
    let root = data.path().join("sample");
    std::fs::create_dir(&root).unwrap();
    output(data.path(), &["project", "add", root.to_str().unwrap()]);
    data
}

fn refused(data: &Path, args: &[&str], why: &str) {
    let said = refusal(data, args);
    assert!(said.contains(why), "{said}");
}

#[test]
fn a_question_offers_what_there_is_to_choose() {
    let data = record();
    let question = "How is the archive signed?";
    let ask = ["ask", "sample", question, "--option", "Pay for a key", "--option", "Live with the warning"];
    output(data.path(), &ask);
    output(data.path(), &["ask", "sample", "The key of the registry", "--kind", "give"]);

    // The same words are the same question, and what is said of it adds up.
    let more = ["ask", "sample", question, "--advice", "the warning, until people come", "--opens", "v0.9.0"];
    let more = json(data.path(), &more);
    assert_eq!(more["changed"], true, "{more}");
    let ask = &more["event"]["ask"];
    assert_eq!(ask["options"], serde_json::json!(["Pay for a key", "Live with the warning"]));
    assert_eq!(ask["advice"], "the warning, until people come");
    assert_eq!(ask["opens"], serde_json::json!(["v0.9.0"]));

    let inbox = output(data.path(), &["inbox"]);
    assert!(inbox.contains("2 questions in 1 project"), "{inbox}");
    let (decide, give) = (inbox.find("To decide").unwrap(), inbox.find("To give").unwrap());
    assert!(decide < give, "{inbox}");
    assert!(inbox.contains("1. Pay for a key  2. Live with the warning"), "{inbox}");
    assert!(inbox.contains("opens: v0.9.0"), "{inbox}");

    let id = more["event"]["id"].to_string();
    refused(data.path(), &["resolve", &id, "--option", "3"], "has no option 3; there are 2");
    output(data.path(), &["resolve", &id, "--option", "2", "Ask again in spring."]);
    // Of one answered already, and of one nobody asked, nothing is said that is
    // true only of a question.
    for answer in [["--option", "2"], ["--later", "+7d"]] {
        refused(data.path(), &["resolve", &id, answer[0], answer[1]], "is no open question");
        refused(data.path(), &["resolve", "999", answer[0], answer[1]], "no event [999]");
    }
    refused(data.path(), &["resolve", "999", "--approve"], "no event [999]");
    let decisions = json(data.path(), &["find", "warning", "--kind", "decision"]);
    let decided = decisions["events"][0]["body"].as_str().unwrap_or_default();
    assert!(decided.starts_with(question), "{decisions}");
    let whole = output(data.path(), &["event", &decisions["events"][0]["id"].to_string()]);
    assert!(whole.contains("Live with the warning\n\nAsk again in spring."), "{whole}");
}

#[test]
fn a_question_put_off_is_out_of_sight_and_still_open() {
    let data = record();
    let asked = json(data.path(), &["ask", "sample", "Which icon?"]);
    let id = asked["event"]["id"].to_string();
    refused(data.path(), &["resolve", &id, "--later", "2026-01-01"], "2026-01-01 is gone");
    output(data.path(), &["resolve", &id, "--later", "+7d"]);

    let inbox = json(data.path(), &["inbox"]);
    assert_eq!(inbox["waiting"], serde_json::json!([]));
    assert_eq!(inbox["put_off"][0]["id"], asked["event"]["id"]);
    let told = output(data.path(), &["inbox"]);
    assert!(told.contains("1 question put off, the first back"), "{told}");
    // Put off by mistake, it comes back on the owner's word.
    let back = output(data.path(), &["resolve", &id, "--later", "today"]);
    assert!(back.contains("is back in the inbox"), "{back}");
    assert_eq!(json(data.path(), &["inbox"])["waiting"][0]["id"], asked["event"]["id"]);
    output(data.path(), &["resolve", &id, "--later", "+7d"]);

    // Whoever works on the project still knows that it was asked.
    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("Which icon?"), "{packet}");

    // Its day comes, and nothing has to wake it.
    let db = rusqlite::Connection::open(data.path().join("profiles/line/rigger.db")).unwrap();
    db.execute("UPDATE asks SET put_off_until = date('now', 'localtime')", []).unwrap();
    let inbox = json(data.path(), &["inbox"]);
    assert_eq!(inbox["waiting"][0]["id"], asked["event"]["id"]);
}

/// A theme with a screen in it: drawn, looked at, and only then built.
#[test]
fn a_screen_goes_into_code_on_the_owners_word() {
    let data = record();
    let plan = |version: &str, title: &str, task: &str| {
        let add = ["version", "add", "sample", version, "--title", title, "--theme", title, "--task", task];
        json(data.path(), &add)
    };
    let screen = plan("v0.2.0", "The inbox", "rows with answers");
    plan("v0.3.0", "Search", "an index");
    let theme = json(data.path(), &["version", "show", "sample", "v0.2.0"])["tasks"][0]["theme"]["id"].to_string();
    let task = screen["tasks"][0]["id"].to_string();
    let stage = || json(data.path(), &["context", "sample"])["current"].clone();

    // Still to be drawn is work to do, and not work in code.
    output(data.path(), &["theme", "mockup", &theme]);
    assert_eq!(stage()["version"], "v0.2.0");
    assert_eq!(stage()["tasks"][0]["theme"]["mockup"]["state"], "needed");
    refused(data.path(), &["task", "status", &task, "active"], "begins with a mockup");
    refused(data.path(), &["theme", "close", &theme], "begins with a mockup");

    // Once it waits for a look, the work goes on past it.
    let shown = json(data.path(), &["theme", "mockup", &theme, "--url", "https://example.com/m"]);
    assert_eq!(stage()["version"], "v0.3.0");
    let packet = output(data.path(), &["context", "sample"]);
    assert!(packet.contains("1 waiting for the owner to look at a mockup"), "{packet}");
    refused(data.path(), &["task", "status", &task, "done"], "waits for the owner");
    let asked = json(data.path(), &["inbox"])["waiting"][0].clone();
    assert_eq!((&asked["kind"], &asked["url"]), (&"look".into(), &"https://example.com/m".into()));
    assert_eq!(asked["id"], shown["question"]);

    // An answer that is no yes sends it back to be drawn again.
    output(data.path(), &["resolve", &shown["question"].to_string(), "Too many buttons."]);
    assert_eq!(stage()["version"], "v0.2.0");
    assert_eq!(stage()["tasks"][0]["theme"]["mockup"]["state"], "needed");

    let first = json(data.path(), &["theme", "mockup", &theme, "--url", "https://example.com/n"]);
    let again = json(data.path(), &["theme", "mockup", &theme, "--url", "https://example.com/o"]);
    let waiting = json(data.path(), &["inbox"])["waiting"].clone();
    assert_eq!(
        waiting.as_array().map(Vec::len),
        Some(1),
        "the picture before it is not to be looked at: {waiting}"
    );
    assert_ne!(first["question"], again["question"]);
    output(data.path(), &["resolve", &again["question"].to_string(), "--approve"]);
    assert_eq!(stage()["tasks"][0]["theme"]["mockup"]["state"], "approved");
    output(data.path(), &["task", "status", &task, "done"]);
}

#[test]
fn a_yes_given_elsewhere_takes_the_question_back() {
    let data = record();
    let add = ["version", "add", "sample", "v0.2.0", "--theme", "Rows", "--task", "one"];
    output(data.path(), &add);
    let add = ["version", "add", "sample", "v0.2.0", "--theme", "Cards", "--task", "two"];
    output(data.path(), &add);
    let card = json(data.path(), &["version", "show", "sample", "v0.2.0"]);
    let ids: Vec<String> = card["tasks"].as_array().unwrap().iter().map(|t| t["theme"]["id"].to_string()).collect();

    // One picture of both, one question about it.
    let shown = json(data.path(), &["theme", "mockup", &ids[0], &ids[1], "--url", "C:/m.html"]);
    let other = json(data.path(), &["ask", "sample", "Which icon?"])["event"]["id"].to_string();
    refused(data.path(), &["resolve", &other, "--approve"], "asks about no mockup");
    let told = output(data.path(), &["inbox"]);
    assert!(told.contains("--approve for a mockup"), "{told}");
    output(data.path(), &["theme", "mockup", &ids[0], "--approved"]);
    let waits = |id: &serde_json::Value| {
        let inbox = json(data.path(), &["inbox"]);
        inbox["waiting"].as_array().unwrap().iter().any(|q| q["id"] == *id)
    };
    assert!(waits(&shown["question"]), "the other theme still waits on it");
    output(data.path(), &["theme", "mockup", &ids[1], "--none"]);
    assert!(!waits(&shown["question"]));
    output(data.path(), &["theme", "close", &ids[0]]);
    output(data.path(), &["theme", "close", &ids[1]]);
}
