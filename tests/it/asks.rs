//! What a question asks of the owner, and the mockups they say yes to.

use std::path::Path;

use crate::common::{init, json, output, refusal};
use crate::old_record;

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
    // The answer, with the question beside it: a list shows one line of it.
    assert!(decided.starts_with(&format!("Live with the warning - {question} [{id}]")), "{decisions}");
    let decision = decisions["events"][0]["id"].to_string();
    let whole = output(data.path(), &["event", &decision]);
    assert!(whole.contains("\n\nAsk again in spring."), "{whole}");
    assert!(whole.contains(&format!("[{id}] answered · whole:\n\n{question}")), "{whole}");
    let asked = output(data.path(), &["event", &id]);
    assert!(asked.contains(&format!("answered in [{decision}]: Live with the warning")), "{asked}");
    // The two are one thing in the packet, and the answer is the one to read.
    let packet = output(data.path(), &["context", "sample"]);
    assert!(
        packet.contains("· decision · Live with the warning") && !packet.contains("· answered ·"),
        "{packet}"
    );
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

/// Asks, and gives the id of the question.
fn asked(data: &Path, args: &[&str]) -> String {
    json(data, &[&["ask"], args].concat())["event"]["id"].to_string()
}

fn also(data: &Path, project: &str) {
    let root = data.join(project);
    std::fs::create_dir(&root).unwrap();
    output(data, &["project", "add", root.to_str().unwrap()]);
}

#[test]
fn questions_of_one_place_wait_together() {
    let data = record();
    let data = data.path();
    also(data, "widget");
    let anywhere = asked(data, &["sample", "Which icon?"]);
    let first = asked(data, &["sample", "Does the installer run there?\n\nStart it twice.", "--at", "Work machine"]);
    let said = output(data, &["ask", "sample", "Does the tray icon show?", "--kind", "check", "--at", "work MACHINE"]);
    assert!(said.contains(&format!("at Work machine, where sample waits already with [{first}]")), "{said}");
    let said = output(data, &["ask", "widget", "Does the cable fit?", "--at", "workshop"]);
    assert!(said.contains("at workshop, where nothing waited; the other places are Work machine"), "{said}");
    output(data, &["ask", "widget", "Is the report read?", "--at", "Work machine"]);

    let inbox = output(data, &["inbox"]);
    let at = |text: &str| inbox.find(text).unwrap_or_else(|| panic!("no {text:?} in {inbox}"));
    assert!(at("To decide") < at("At Work machine") && at("At Work machine") < at("At workshop"), "{inbox}");
    assert!(at("Which icon?") < at("At Work machine"), "{inbox}");
    assert_eq!(inbox.matches("At Work machine").count(), 1, "{inbox}");

    // Whoever is there reads the questions whole, and nothing else.
    let here = output(data, &["inbox", "--at", "work machine"]);
    assert!(here.starts_with("3 questions at Work machine\n"), "{here}");
    assert!(
        here.contains("Start it twice.") && !here.contains("Which icon?") && !here.contains("cable"),
        "{here}"
    );
    let found = json(data, &["inbox", "sample", "--at", "work machine"]);
    let ids: Vec<String> = found["waiting"].as_array().unwrap().iter().map(|q| q["id"].to_string()).collect();
    assert!(ids.contains(&first) && ids.len() == 2 && !ids.contains(&anywhere), "{found}");
    refused(
        data,
        &["inbox", "--at", "work"],
        "nothing waits at 'work'; did you mean Work machine or workshop?",
    );
    refused(data, &["inbox", "--at", "the moon"], "questions wait at Work machine (3), workshop (1)");
}

#[test]
fn a_place_is_taken_along_in_a_file() {
    let data = record();
    let data = data.path();
    let id = asked(
        data,
        &[
            "sample",
            "Does it start?\n\nTwice, by `run.exe`.",
            "--at",
            "desk",
            "--option",
            "Yes",
            "--option",
            "No",
        ],
    );
    let note = data.join("desk.md");
    std::fs::write(&note, "Buy bread.\n").unwrap();
    let write = ["inbox", "--at", "desk", "--md", note.to_str().unwrap()];
    assert!(output(data, &write).starts_with("Added 1 question to "));
    let text = std::fs::read_to_string(&note).unwrap();
    assert!(text.starts_with("Buy bread.\n"), "{text}");
    for part in ["## At desk: 1 question", &format!("### [{id}] sample"), "Twice, by `run.exe`.", "1. Yes  2. No"] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }
    assert!(output(data, &write).contains("already holds these questions"));
    output(data, &["ask", "sample", "Does it stop?", "--at", "desk"]);
    assert!(output(data, &write).contains("2 questions now"));
    let text = std::fs::read_to_string(&note).unwrap();
    assert_eq!((text.matches("Does it start?").count(), text.matches("Buy bread.").count()), (1, 1), "{text}");
    assert_eq!(json(data, &write)["note"]["changed"], false);
}

#[test]
fn a_question_is_put_right_part_by_part() {
    let data = record();
    let data = data.path();
    let parts = [
        "sample",
        "The key",
        "--kind",
        "give",
        "--opens",
        "v0.9.0",
        "--advice",
        "today",
        "--due",
        "2999-01-02",
    ];
    let id = asked(data, &parts);
    let right = json(data, &["correct", &id, "--opens", "every release", "--at", "home", "--advice", "", "--due", ""]);
    assert_eq!(right["changed"], true, "{right}");
    let (event, ask) = (&right["event"], &right["event"]["ask"]);
    assert_eq!(
        (&ask["kind"], &ask["advice"], &event["due"]),
        (&"give".into(), &serde_json::Value::Null, &serde_json::Value::Null)
    );
    assert_eq!((&ask["opens"], &ask["place"]), (&serde_json::json!(["every release"]), &"home".into()));
    assert_eq!(event["body"], "The key");
    assert_eq!(event["corrected"][0]["said"], "advice: today\nopens: v0.9.0\nat: nothing\ndue: 2999-01-02");

    // The same again is nothing new, and words and parts go together.
    assert!(output(data, &["correct", &id, "--at", "HOME"]).contains("says that already"));
    output(data, &["correct", &id, "The key of the registry", "--kind", "decide"]);
    let whole = output(data, &["event", &id]);
    assert!(whole.contains("The key of the registry") && whole.contains("asks: give"), "{whole}");

    output(data, &["resolve", &id, "Done."]);
    refused(data, &["correct", &id, "--opens", "nothing"], "is no open question");
    refused(data, &["correct", &id], "required");
    assert!(output(data, &["correct", &id, "The key of the shop"]).contains("Corrected"));
}

#[test]
fn a_question_put_into_another_is_answered_there() {
    let data = record();
    let data = data.path();
    also(data, "widget");
    let [first, second, third] = ["Does v1 start?", "Does v2 start?", "Does v3 start?"].map(|text| asked(data, &["sample", text]));
    let theirs = asked(data, &["widget", "Does it start?"]);
    refused(data, &["resolve", &first, "--into", &first], "cannot be put into itself");
    refused(data, &["resolve", &first, "--into", &theirs], "an answer is written down in one project");

    let said = output(data, &["resolve", &first, "--into", &second]);
    assert!(said.contains(&format!("Asked in [{second}] now: [{first}]")), "{said}");
    // What was put into the second goes along with it.
    assert_eq!(json(data, &["resolve", &second, "--into", &third])["resolved"]["asked_in"].to_string(), third);
    let inbox = output(data, &["inbox", "sample"]);
    assert!(
        inbox.contains("1 question") && inbox.contains(&format!("asks what [{first}], [{second}] asked")),
        "{inbox}"
    );
    assert!(output(data, &["event", &first]).contains(&format!("asked in [{third}] now")));
    for args in [
        vec!["resolve", &first, "Yes"],
        vec!["resolve", &first, "--later", "+3d"],
        vec!["correct", &first, "--at", "desk"],
    ] {
        refused(data, &args, &format!("is asked in [{third}] now; that is the one to answer"));
    }
    // Nothing was decided until the third was answered.
    assert_eq!(json(data, &["find", "start", "--kind", "decision"])["events"], serde_json::json!([]));
    output(data, &["resolve", &third, "Yes"]);
    assert!(output(data, &["inbox", "sample"]).contains("waiting on nothing"));
}

#[test]
fn a_question_asked_again_names_the_one_that_waits() {
    let data = record();
    let data = data.path();
    also(data, "widget");
    for at in 0..45 {
        output(
            data,
            &["note", "sample", &format!("Drawer{at} holds spoon{at} and lamp{at}"), "--kind", "decision"],
        );
    }
    let first = asked(data, &["sample", "Does the installer replace a copy that is running? Try release one."]);
    let again = "Does the installer replace a running copy? Try release two.";
    let said = output(data, &["ask", "sample", again]);
    assert!(
        said.contains("asked already, and waiting still:") && said.contains(&format!("  [{first}] sample")),
        "{said}"
    );
    let second = json(data, &["ask", "sample", again])["event"]["id"].to_string();
    assert!(said.contains(&format!("`rigger resolve {second} --into {first}`")), "{said}");

    // A neighbour's is another question, and an answered one waits no longer.
    assert_eq!(json(data, &["ask", "widget", again])["known"], serde_json::json!([]));
    output(data, &["resolve", &second, "--into", &first]);
    output(data, &["resolve", &first, "It does."]);
    let third = json(data, &["ask", "sample", "Does the installer replace a running copy? Try release three."]);
    assert_eq!(third["known"], serde_json::json!([]), "{third}");
}

/// An older rigger kept an answer as its question with the answer under it.
#[test]
fn answers_kept_under_their_questions_become_answers() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let db = old_record::path(data.path());
    let conn = old_record::at(&db, old_record::before("ADD COLUMN answers"));
    let asked = "Which day is the release?\n\nIt decides the notes.";
    conn.execute(
        "INSERT INTO projects (name, path, kind, created_at) VALUES ('sample', 'C:/dev/sample', 'folder', '2026-12-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let event = |kind: &str, body: &str, at: &str, resolved: Option<&str>| {
        conn.execute(
            "INSERT INTO events (project_id, kind, body, author, created_at, resolved_at) VALUES (1, ?1, ?2, 'owner', ?3, ?4)",
            rusqlite::params![kind, body, at, resolved],
        )
        .unwrap();
        conn.last_insert_rowid().to_string()
    };
    let question = event("answered", asked, "2026-12-01T10:00:00Z", Some("2026-12-02T10:00:00Z"));
    let answer = event("decision", &format!("{asked}\n\nFriday"), "2026-12-02T10:00:01Z", None);
    // The same words by themselves, written another day, are nobody's answer.
    let other = event("decision", &format!("{asked}\n\nNobody knows"), "2026-12-20T10:00:00Z", None);
    drop(conn);

    let answer = json(data.path(), &["event", &answer]);
    assert_eq!(answer["event"]["body"], format!("Friday - Which day is the release? [{question}]"));
    assert_eq!(answer["event"]["answers"]["body"], asked);
    let other = json(data.path(), &["event", &other]);
    assert!(
        other["event"]["answers"].is_null() && other["event"]["body"].as_str().unwrap().starts_with(asked),
        "{other}"
    );
    // Found by the words it says now.
    assert!(output(data.path(), &["find", "Friday", "--kind", "decision"]).contains("Friday - Which day"));
}

/// A question says what an answer to it lets through. Answered, it left every
/// list of what waits, and what the owner had said was one decision among the
/// others until somebody came upon it.
#[test]
fn an_answer_that_opens_something_waits_to_be_taken_up() {
    let data = record();
    let data = data.path();
    let ask = |question: &str, opens: &[&str]| {
        let mut args = vec!["ask", "sample", question];
        args.extend(opens.iter().flat_map(|what| ["--opens", what]));
        json(data, &args)["event"]["id"].to_string()
    };
    let place = ask("Where does the second copy go?", &["a copy off this disk", "a copy each day"]);
    let colour = ask("Which colour?", &[]);
    assert!(!output(data, &["context", "sample"]).contains("to be taken up"));
    output(data, &["resolve", &place, "Beside the notes, which are carried away already."]);
    output(data, &["resolve", &colour, "Blue."]);
    let id = |question: &str| json(data, &["event", question])["event"]["answer"]["id"].to_string();
    let (said, blue) = (id(&place), id(&colour));

    let packet = output(data, &["context", "sample"]);
    let line = "- it opens: a copy off this disk; a copy each day";
    assert!(packet.contains("## Answered by the owner, to be taken up"), "{packet}");
    assert!(packet.contains(line), "{packet}");
    assert!(packet.contains(&format!("`rigger resolve {said}`")), "{packet}");
    assert!(!packet.contains(&format!("- [{blue}] {}", "Blue - Which colour? - it opens")), "{packet}");
    // Whatever else is left out of the packet, this is not.
    assert!(output(data, &["context", "sample", "--budget", "1"]).contains(line));
    let queue = output(data, &["queue"]);
    assert!(queue.contains("the owner's answer opens: a copy off this disk; a copy each day"), "{queue}");

    // The question is not what is taken up, and neither is an answer that
    // opens nothing.
    refused(data, &["resolve", &place, "Done"], "is a question answered on ");
    refused(data, &["resolve", &blue], "is a decision, not a question");
    let taken = json(data, &["resolve", &said, "A copy lies there from today."]);
    assert_eq!(taken["resolved"]["was"], "answer", "{taken}");
    let packet = output(data, &["context", "sample"]);
    assert!(!packet.contains("to be taken up"), "{packet}");
    assert!(packet.contains("change · A copy lies there from today."), "{packet}");
    assert!(!output(data, &["queue"]).contains("the owner's answer opens"));
    refused(data, &["resolve", &said], "was taken up on ");
}
