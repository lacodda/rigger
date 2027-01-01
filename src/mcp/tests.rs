use super::*;

/// What a session works with, and nothing else: every tool is paid for at the
/// start of every conversation, used or not. A new one takes the place of
/// something, or the budget is raised by whoever can say what it is worth.
#[test]
fn the_tools_are_worth_what_a_conversation_pays_for_them() {
    const BUDGET: usize = 20_000;
    let mut heaviest: Vec<(usize, String)> = listed()
        .iter()
        .map(|tool| (tool.to_string().chars().count(), tool["name"].to_string()))
        .collect();
    heaviest.sort_unstable_by(|a, b| b.cmp(a));
    let whole: usize = heaviest.iter().map(|(weight, _)| weight).sum();
    assert!(
        whole <= BUDGET,
        "{} tools weigh {whole} characters, over {BUDGET}: {:?}",
        heaviest.len(),
        &heaviest[..8]
    );
}

/// A description that sends to a tool sends to one there is.
#[test]
fn a_tool_named_in_a_description_is_served() {
    let listed = listed();
    let served: Vec<&str> = listed.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    for tool in &listed {
        let arguments = tool["inputSchema"]["properties"].as_object().unwrap();
        for word in tool.to_string().split('`').skip(1).step_by(2) {
            let is_name = word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            assert!(
                !is_name || served.contains(&word) || arguments.contains_key(word),
                "{} speaks of `{word}`, which is not served",
                tool["name"]
            );
        }
    }
}

/// A tool whose schema is wrong is called wrong, and the model has no way
/// to find out why: the schema is the only documentation it gets.
#[test]
fn every_tool_declares_the_shape_of_its_arguments() {
    assert_eq!(server(None).faults(), Vec::<String>::new());
}

#[test]
fn close_task_takes_an_id_because_a_title_is_not_a_name() {
    let close = tools().into_iter().find(|tool| tool.name() == "close_task").unwrap();
    let mut args = json!({ "project": "sample", "task": "draw a chart" }).as_object().unwrap().clone();
    assert_eq!(close.check(&mut args).unwrap_err(), "`task` is a whole number; got \"draw a chart\"");
}

/// What decides whether the sitting is taken is that the client is at
/// work, and one whose call was refused is.
#[test]
fn a_call_that_is_refused_is_still_the_client_asking() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::create(&dir.path().join("rigger.db")).unwrap();
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "context", "arguments": { "projct": "x" } } });
    let answer = server(None).session().answer(&mut &db, &call).unwrap();
    assert_eq!(answer["result"]["isError"], true, "{answer}");
    assert!(asked_since(ASKED.load(Ordering::Relaxed), "2026-11-22T10:00:00Z"));
}

#[test]
fn an_empty_record_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::create(&dir.path().join("rigger.db")).unwrap();
    db.add_project("sample", "/tmp/sample", None, crate::db::Kind::Repo).unwrap();
    let mut args = serde_json::Map::new();
    args.insert("project".into(), json!("sample"));
    args.insert("text".into(), json!("   "));
    let err = run_tool(&db, "record_finding", &args).unwrap_err().to_string();
    assert!(err.contains("empty"), "{err}");
}

#[test]
fn a_resource_uri_names_a_project() {
    assert_eq!(parse_uri("rigger://sample/context"), Some("sample"));
    assert_eq!(parse_uri("rigger:///context"), None);
    assert_eq!(parse_uri("https://example.com/context"), None);
    assert_eq!(parse_uri("rigger://sample"), None);
}

/// A record with one project, for the attendant to sit at.
fn sitting_record(dir: &Path) -> (Db, Project) {
    let db = Db::create(&dir.join("rigger.db")).unwrap();
    let project = db
        .add_project("sample", &dir.join("sample").to_string_lossy(), None, crate::db::Kind::Repo)
        .unwrap();
    (db, project)
}

/// A sitting opened while the server runs - by `session start` from the
/// assistant - is held from the second look on, which is what the hook,
/// the queue and `go` read as an assistant at work. Closed, it is let go
/// of, and the next one is held in its turn.
#[test]
fn a_sitting_nobody_holds_is_held_until_it_closes() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = sitting_record(dir.path());
    let mut attendant = Attendant::new(Some(project.clone()));
    attendant.look(&db, 0);
    assert_eq!(attendant.holding(), None, "nothing is open");

    let (sitting, _) = db.start_session(project.id, "2026-11-22T10:00:00Z").unwrap();
    attendant.look(&db, 0);
    assert_eq!(attendant.holding(), None, "a sitting seen free once may be a `go` about to lock it");
    assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Unknown);
    attendant.look(&db, 0);
    assert_eq!(attendant.holding(), Some(sitting.id));
    assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Live);

    db.end_session(sitting.id, "2026-11-22T11:00:00Z").unwrap();
    attendant.look(&db, 0);
    assert_eq!(attendant.holding(), None, "a closed sitting is let go of");
    assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Unknown);

    // One opened after that is this conversation's only if it is still
    // being talked to: idle, it stood in the way of whoever opened it.
    let (next, _) = db.start_session(project.id, "2026-11-22T12:00:00Z").unwrap();
    let before = "2026-11-22T11:59:00Z".parse::<jiff::Timestamp>().unwrap().as_second();
    attendant.look(&db, before);
    attendant.look(&db, before);
    assert_eq!(attendant.holding(), None, "an idle conversation took the sitting opened after its own");
    attendant.look(&db, before + 120);
    attendant.look(&db, before + 120);
    assert_eq!(attendant.holding(), Some(next.id));
    // Leaving names the sitting still open, so the holder closes it.
    assert_eq!(attendant.leave(&db).map(|open| open.id), Some(next.id));
    assert_eq!(hold::presence(db.path(), next.id), hold::Presence::Unknown, "left, it is nobody's");
}

/// A sitting someone else holds when it is first seen - a `go`, another
/// assistant in the same tree - is theirs, and stays theirs after they
/// let go: closing it is their business, and taking it then would keep
/// it open past the end that holder came to make.
#[test]
fn a_sitting_held_by_another_is_never_taken() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = sitting_record(dir.path());
    let (sitting, _) = db.start_session(project.id, "2026-11-22T10:00:00Z").unwrap();
    let theirs = hold::take(db.path(), sitting.id, hold::Holder::Go).unwrap();

    let mut attendant = Attendant::new(Some(project));
    attendant.look(&db, 0);
    attendant.look(&db, 0);
    assert_eq!(attendant.holding(), None);
    drop(theirs);
    attendant.look(&db, 0);
    attendant.look(&db, 0);
    assert_eq!(attendant.holding(), None, "a sitting first seen held was taken once its holder let go");
    assert!(attendant.leave(&db).is_none(), "nothing held, nothing to close");
}

/// A sitting left by a holder that died - a `go` killed, a server whose
/// client never said goodbye - is free, and this assistant is the one in
/// the tree now: it is taken over, as `go` takes such a sitting over.
#[test]
fn a_sitting_whose_holder_died_is_taken_over() {
    let dir = tempfile::tempdir().unwrap();
    let (db, project) = sitting_record(dir.path());
    let (sitting, _) = db.start_session(project.id, "2026-11-22T10:00:00Z").unwrap();
    // What a killed holder leaves behind: its file, and no lock on it,
    // because the operating system let go of the lock with the process.
    let sittings = dir.path().join("sittings");
    std::fs::create_dir_all(&sittings).unwrap();
    std::fs::write(sittings.join(format!("{}.lock", sitting.id)), "").unwrap();
    assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Gone);

    let mut attendant = Attendant::new(Some(project));
    attendant.look(&db, 0);
    attendant.look(&db, 0);
    assert_eq!(attendant.holding(), Some(sitting.id));
    assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Live);

    // Closed by someone else - the assistant's own `session end` - it is
    // not this one's to close again.
    db.end_session(sitting.id, "2026-11-22T11:00:00Z").unwrap();
    assert!(attendant.leave(&db).is_none());
}

/// Five pages show what `doctor` says of the server, and each had stayed at
/// the number of tools there were when it was written.
#[test]
fn the_pages_say_how_many_tools_there_are() {
    let said = format!(", {} tools, 1 prompt", listed().len());
    let mut shown = 0;
    for folder in ["", "guides", "reference"] {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/src/content/docs").join(folder);
        for page in std::fs::read_dir(folder)
            .unwrap()
            .map(|page| page.unwrap().path())
            .filter(|page| page.is_file())
        {
            let text = std::fs::read_to_string(&page).unwrap();
            for line in text.lines().filter(|line| line.contains("answers - protocol")) {
                assert!(line.ends_with(&said), "{}: {line}", page.display());
                shown += 1;
            }
        }
    }
    assert!(shown >= 5, "{shown} pages show it");
}
