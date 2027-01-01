//! A record outlives what happens to its file: damage is found and named, the
//! copy to go back to with it, and what was written after that copy comes out
//! of the damaged file.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use rusqlite::config::DbConfig;
use serde_json::Value;

use crate::common::{git, init, json, output, refusal, rigger};
use crate::old_record;

fn folder(data: &Path) -> PathBuf {
    data.join("profiles").join("line")
}

fn record(data: &Path) -> PathBuf {
    folder(data).join("rigger.db")
}

/// A record of one project with so much written in it that it is many pages.
fn written(home: &Path) -> PathBuf {
    let (data, repo) = (home.join("data"), home.join("sample"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    init(&data);
    output(&data, &["project", "add", repo.to_str().unwrap()]);
    write(&data, 1..=400);
    data
}

/// Events by their numbers, each long enough that a dozen fill a page.
fn write(data: &Path, numbers: impl IntoIterator<Item = i64>) {
    let conn = Connection::open(record(data)).unwrap();
    conn.execute_batch("BEGIN").unwrap();
    for number in numbers {
        let body = format!("The parser took case{number} {}", "and went on with the next one ".repeat(10));
        conn.execute(
            "INSERT INTO events (id, project_id, kind, body, created_at) VALUES (?1, 1, 'finding', ?2, '2026-12-30T08:00:00Z')",
            (number, body),
        )
        .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
}

/// Takes a copy, and gives back its name.
fn copied(data: &Path) -> String {
    let copy = json(data, &["backup"])["backup"].as_str().unwrap().to_string();
    Path::new(&copy).file_name().unwrap().to_str().unwrap().to_string()
}

/// Writes noise over the pages a table or an index keeps its rows in: over
/// those `meant` picks by their place and how many there are.
fn spoil(data: &Path, name: &str, meant: impl Fn(usize, usize) -> bool) {
    let conn = Connection::open(record(data)).unwrap();
    let mut stmt = conn
        .prepare("SELECT pageno, pgoffset, pgsize FROM dbstat WHERE name = ?1 AND pagetype = 'leaf' ORDER BY path")
        .unwrap();
    let leaves: Vec<(i64, i64, i64)> = stmt
        .query_map([name], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    drop(stmt);
    drop(conn);
    let mut bytes = std::fs::read(record(data)).unwrap();
    let mut spoilt = 0;
    for (at, (_, from, size)) in leaves.iter().enumerate().filter(|(at, _)| meant(*at, leaves.len())) {
        let page = &mut bytes[*from as usize..(from + size) as usize];
        for (n, byte) in page.iter_mut().enumerate() {
            *byte = (n * 31 + at * 7 + 129) as u8;
        }
        spoilt += 1;
    }
    assert!(spoilt > 0, "{name} has {} leaves, and none was meant", leaves.len());
    std::fs::write(record(data), bytes).unwrap();
}

fn numbers(data: &Path) -> Vec<i64> {
    let conn = Connection::open(record(data)).unwrap();
    let mut stmt = conn.prepare("SELECT id FROM events WHERE body LIKE '%case%' ORDER BY id").unwrap();
    stmt.query_map([], |row| row.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

/// What `doctor --json` prints of a record it leaves with 1 for.
fn unfit(data: &Path) -> Value {
    let out = rigger(data).args(["doctor", "--json"]).assert().code(1);
    serde_json::from_slice(&out.get_output().stdout).unwrap()
}

fn doctor(data: &Path) -> (String, String) {
    let out = rigger(data).arg("doctor").assert().code(1).get_output().clone();
    (String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

#[test]
fn a_record_that_is_whole_is_said_to_be() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    assert!(output(&data, &["doctor"]).contains("\nrecord:    sound\n"));
    let said = json(&data, &["doctor"]);
    assert_eq!(
        said["record"],
        serde_json::json!({ "state": "sound", "faults": [], "newest_whole_copy": null, "read_only": false })
    );
}

#[test]
fn a_damaged_record_is_copied_no_more_and_the_morning_says_so() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    copied(&data);
    // Where nothing is read before somebody edits a document.
    spoil(&data, "earlier_texts_by_document", |_, _| true);
    let copy = std::fs::read_dir(folder(&data))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().ends_with(".bak.gz"));
    std::fs::rename(copy.unwrap(), folder(&data).join("rigger.v60-20260102-080000.bak.gz")).unwrap();

    output(&data, &["session", "start", "sample"]);
    let ended = rigger(&data).args(["session", "end", "sample"]).assert().success();
    let said = String::from_utf8_lossy(&ended.get_output().stderr).into_owned();
    assert!(
        said.contains("the database could not be copied") && said.contains("`rigger doctor` names the copy"),
        "{said}"
    );
    let said = output(&data, &["today"]);
    assert!(
        said.contains("\nno copy     of the record since 2026-01-02: ") && said.contains("rigger.db is damaged: "),
        "{said}"
    );

    // And nothing of what was tried is left lying.
    let mut left: Vec<String> = std::fs::read_dir(folder(&data))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["rigger.db", "rigger.v60-20260102-080000.bak.gz"]);
}

#[test]
fn damage_is_named_with_the_copy_to_go_back_to() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    spoil(&data, "events", |_, _| true);

    let (said, why) = doctor(&data);
    assert!(
        said.contains("record:    damaged, ") && said.contains("backup:    1 copy kept, the newest whole one taken on "),
        "{said}"
    );
    assert!(!said.contains("events:"), "counts of what is left are not the record's: {said}");
    assert!(why.contains(&format!("`rigger restore {copy}`")), "{why}");
    let said = unfit(&data);
    assert_eq!((said["record"]["state"].as_str(), said["initialised"].as_bool()), (Some("damaged"), Some(true)));
    assert!(!said["record"]["faults"].as_array().unwrap().is_empty(), "{said}");
    assert!(said["record"]["newest_whole_copy"].as_str().unwrap().ends_with(&copy), "{said}");

    // Whatever met it says the same, and nobody's question is to blame.
    for args in [
        &["find", "parser"][..],
        &["note", "sample", "One more", "--kind", "finding"],
        &["context", "sample"],
    ] {
        let said = refusal(&data, args);
        assert!(
            said.contains("the record is damaged") && said.contains(&format!("`rigger restore {copy}`")),
            "{args:?}: {said}"
        );
        assert!(!said.contains("not a search"), "{said}");
    }
}

#[test]
fn an_assistant_is_told_of_the_damage_in_the_same_words() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    spoil(&data, "events", |_, _| true);
    let call = serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "record_finding", "arguments": { "project": "sample", "text": "One more" } },
    });
    let said = rigger(&data).arg("mcp").write_stdin(format!("{call}\n")).output().unwrap();
    let said = String::from_utf8(said.stdout).unwrap();
    assert!(said.contains("the record is damaged") && said.contains(&copy), "{said}");
}

#[test]
fn a_copy_that_is_damaged_too_is_passed_over() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let older = copied(&data);
    let newer = copied(&data);
    assert_ne!(older, newer);
    let bytes = std::fs::read(folder(&data).join(&newer)).unwrap();
    std::fs::write(folder(&data).join(&newer), &bytes[..bytes.len() / 2]).unwrap();
    spoil(&data, "events", |_, _| true);
    let (_, why) = doctor(&data);
    assert!(why.contains(&format!("`rigger restore {older}`")), "{why}");

    std::fs::remove_file(folder(&data).join(&older)).unwrap();
    assert!(doctor(&data).1.contains("the one copy of it is damaged too"));
    std::fs::remove_file(folder(&data).join(&newer)).unwrap();
    assert!(doctor(&data).1.contains("there is no copy of it to put back"));
}

#[test]
fn a_link_to_nothing_is_damage() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let conn = Connection::open(record(&data)).unwrap();
    conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
    conn.execute(
        "INSERT INTO tasks (id, project_id, title, created_at) VALUES (77, 999, 'Of no project', '2026-12-30T08:00:00Z')",
        [],
    )
    .unwrap();
    drop(conn);
    let (said, _) = doctor(&data);
    assert!(said.contains("row 77 of tasks names one of projects that is not there"), "{said}");
}

#[test]
fn a_search_index_that_misses_what_is_written_is_damage_and_is_made_anew() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    write(&data, 401..=402);
    let conn = Connection::open(record(&data)).unwrap();
    conn.execute("INSERT INTO events_fts (events_fts) VALUES ('delete-all')", []).unwrap();
    drop(conn);
    assert!(doctor(&data).0.contains("the search index events_fts does not say what the texts do"));

    let back = json(&data, &["restore", &copy]);
    assert_eq!(
        (&back["salvaged"]["written"]["events"], &back["salvaged"]["gone"]),
        (&2.into(), &0.into()),
        "{back}"
    );
    assert!(output(&data, &["find", "case402"]).contains("The parser took case402"));
    assert!(output(&data, &["doctor"]).contains("record:    sound"));
}

#[test]
fn what_was_written_after_the_copy_comes_out_of_the_damaged_record() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let gone_later = json(&data, &["version", "add", "sample", "v0.1.0", "--task", "one"]);
    let copy = copied(&data);

    write(&data, 401..=450);
    output(&data, &["version", "drop", "sample", "v0.1.0"]);
    let conn = Connection::open(record(&data)).unwrap();
    conn.execute("UPDATE events SET body = 'case7 was another' WHERE id = 7", []).unwrap();
    conn.execute("DELETE FROM tasks", []).unwrap();
    drop(conn);
    assert!(gone_later["version"].is_object() || gone_later["tasks"].is_array(), "{gone_later}");
    // A page of the middle: what was on it the copy has.
    spoil(&data, "events", |at, all| at == all / 2);

    let out = rigger(&data).args(["restore", &copy]).assert().success();
    let said = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(said.contains("and what was written after it."), "{said}");
    assert!(
        said.contains("Taken from the damaged record, written after the copy: ") && said.contains("50 events"),
        "{said}"
    );
    assert!(!said.contains("could not be read"), "{said}");
    assert!(
        said.contains("What stood here until now is kept in ") && said.contains("rigger.damaged-"),
        "{said}"
    );

    assert_eq!(numbers(&data), (1..=450).collect::<Vec<_>>());
    let conn = Connection::open(record(&data)).unwrap();
    let body: String = conn.query_row("SELECT body FROM events WHERE id = 7", [], |row| row.get(0)).unwrap();
    assert_eq!(body, "case7 was another", "the later of the two is the one that counts");
    // A table that was whole is as it was, with what was deleted from it.
    let tasks: i64 = conn.query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0)).unwrap();
    assert_eq!(tasks, 0);
    drop(conn);
    assert!(output(&data, &["doctor"]).contains("record:    sound"));
    assert!(output(&data, &["find", "case450"]).contains("case450"));
    // A second time it is sound, and the copy is put back as it was taken.
    assert_eq!(json(&data, &["restore", &copy])["salvaged"], Value::Null);
    assert_eq!(numbers(&data).len(), 400);
}

#[test]
fn what_is_in_no_page_and_in_no_copy_is_counted() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    write(&data, 401..=450);
    // The end of the table, which is where it was written last.
    spoil(&data, "events", |at, all| at + 2 >= all);
    let back = json(&data, &["restore", &copy]);
    let (written, gone) = (
        back["salvaged"]["written"]["events"].as_i64().unwrap(),
        back["salvaged"]["gone"].as_i64().unwrap(),
    );
    assert!(gone > 0 && written > 0, "{back}");
    assert_eq!(written + gone, 50, "{back}");
    assert_eq!(numbers(&data).len() as i64, 400 + written);
    assert_eq!(back["salvaged"]["cut_short"], serde_json::json!([]));
    let holds = |when: &str| back[when]["events"].as_i64().unwrap();
    assert_eq!(holds("holds"), holds("was") - gone, "{back}");
}

#[test]
fn half_of_a_file_is_read_as_far_as_it_goes() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    let conn = Connection::open(record(&data)).unwrap();
    conn.execute("UPDATE events SET body = 'case7 was another' WHERE id = 7", []).unwrap();
    drop(conn);
    write(&data, 401..=900);
    let bytes = std::fs::read(record(&data)).unwrap();
    std::fs::write(record(&data), &bytes[..bytes.len() * 2 / 3]).unwrap();

    let out = rigger(&data).args(["restore", &copy]).assert().success();
    let said = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    assert!(said.contains("could not be read: what was written there last may be gone"), "{said}");
    let numbers = numbers(&data);
    assert!(
        numbers.len() > 400 && numbers[..400] == (1..=400).collect::<Vec<_>>(),
        "{} events",
        numbers.len()
    );
    assert!(output(&data, &["doctor"]).contains("record:    sound"));
}

/// A server of an assistant or the window holds the file open all day.
#[test]
fn a_file_that_is_no_database_any_more_is_replaced_under_whoever_has_it_open() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    let held = Connection::open(record(&data)).unwrap();
    let before: i64 = held.query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0)).unwrap();
    let mut bytes = std::fs::read(record(&data)).unwrap();
    bytes[..64].copy_from_slice(&[b'x'; 64]);
    {
        use std::io::Write as _;
        let mut file = std::fs::OpenOptions::new().write(true).open(record(&data)).unwrap();
        file.write_all(&bytes).unwrap();
    }
    let out = rigger(&data).args(["restore", &copy, "--json"]).assert().success();
    let said = String::from_utf8_lossy(&out.get_output().stderr).into_owned();
    assert!(said.contains("nothing could be taken out of the damaged record"), "{said}");
    assert_eq!(numbers(&data).len(), 400);
    let after: i64 = held.query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0)).unwrap();
    assert_eq!(after, before, "whoever has it open goes on with what is in it now");
}

#[test]
fn two_records_are_not_mixed() {
    let home = tempfile::tempdir().unwrap();
    let (one, other) = (home.path().join("one"), home.path().join("other"));
    let (one, other) = (written(&one), written(&other));
    let copy = folder(&other).join(copied(&other));
    write(&one, 401..=410);
    spoil(&one, "events", |at, _| at == 3);
    let out = rigger(&one).args(["restore", copy.to_str().unwrap(), "--json"]).assert().success();
    let back: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert!(back["salvaged"].is_null(), "{back}");
    assert!(String::from_utf8_lossy(&out.get_output().stderr).contains("not the record the copy was taken of"));
    assert_eq!(numbers(&one).len(), 400);
}

/// An update may be what finds the damage: nothing is migrated until it is
/// mended, and a copy older still comes up to the record first.
#[test]
fn a_record_and_a_copy_of_older_riggers_come_together() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    init(&data);
    let project = "INSERT INTO projects (id, name, path, created_at) VALUES (1, 'attic', '/attic', '2026-09-04T08:00:00Z')";
    let event = "INSERT INTO events (project_id, kind, body, created_at) VALUES (1, 'finding', ?1, '2026-09-04T09:00:00Z')";
    let copy = folder(&data).join("rigger.v20-20260904-084102.bak");
    let conn = old_record::at(&copy, 20);
    conn.execute(project, []).unwrap();
    conn.execute(event, ["The first word"]).unwrap();
    drop(conn);
    let conn = old_record::at(&record(&data), 40);
    conn.execute(project, []).unwrap();
    conn.execute(event, ["The first word"]).unwrap();
    conn.execute(event, ["The last word"]).unwrap();
    conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
    conn.execute(
        "INSERT INTO events (project_id, kind, body, created_at) VALUES (9, 'finding', 'Of nobody', '2026-09-04T09:00:00Z')",
        [],
    )
    .unwrap();
    drop(conn);

    let (_, why) = doctor(&data);
    assert!(why.contains("rigger restore rigger.v20-20260904-084102.bak"), "{why}");
    assert_eq!(std::fs::read_dir(folder(&data)).unwrap().count(), 2, "looking made nothing");
    let back = json(&data, &["restore", "rigger.v20-20260904-084102.bak"]);
    assert_eq!(
        (&back["salvaged"]["written"]["events"], &back["holds"]["events"]),
        (&1.into(), &2.into()),
        "{back}"
    );
    assert!(output(&data, &["find", "last"]).contains("The last word"));
    assert!(output(&data, &["doctor"]).contains("record:    sound"));
}

#[test]
fn an_empty_file_is_no_new_record() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    std::fs::write(record(&data), "").unwrap();
    for args in [&["project", "list"][..], &["today"], &["init"], &["find", "parser"]] {
        let said = refusal(&data, args);
        assert!(
            said.contains("is empty") && said.contains(&format!("`rigger restore {copy}`")),
            "{args:?}: {said}"
        );
    }
    assert!(refusal(&data, &["init"]).contains("To begin a new one instead, move the copies out of "));
    assert_eq!(unfit(&data)["record"]["state"], "empty");
    assert_eq!(std::fs::metadata(record(&data)).unwrap().len(), 0, "it is as it was found");
    let back = json(&data, &["restore", &copy]);
    assert!(back["was"].is_null() && back["aside"].is_null(), "{back}");
    assert_eq!(numbers(&data).len(), 400);
}

#[test]
fn an_empty_file_with_no_copies_is_where_a_record_begins() {
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder(data.path())).unwrap();
    std::fs::write(record(data.path()), "").unwrap();
    let said = refusal(data.path(), &["project", "list"]);
    assert!(said.contains("run `rigger init` to begin one"), "{said}");
    assert!(output(data.path(), &["init"]).contains("Created "));
    assert!(output(data.path(), &["project", "list"]).contains("rigger project add"));
}

#[test]
fn a_record_that_is_gone_is_put_back_and_not_begun_anew() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let copy = copied(&data);
    std::fs::remove_file(record(&data)).unwrap();
    for args in [&["queue"][..], &[], &["init"]] {
        let said = refusal(&data, args);
        assert!(
            said.contains("no database at ") && said.contains(&format!("`rigger restore {copy}`")),
            "{args:?}: {said}"
        );
    }
    assert!(!record(&data).exists());
    assert_eq!(unfit(&data)["record"]["state"], "missing");
    // With the copies moved out of the way a new one begins.
    std::fs::rename(folder(&data).join(&copy), home.path().join(&copy)).unwrap();
    assert_eq!(json(&data, &["doctor"])["record"]["state"], "missing");
    output(&data, &["init"]);
}

/// The disk the record was on took the copies beside it along.
#[test]
fn a_copy_in_the_second_place_is_named_by_its_path() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    let cloud = home.path().join("a cloud");
    std::fs::create_dir(&cloud).unwrap();
    output(&data, &["profile", "set", "--copies", cloud.to_str().unwrap()]);
    let copy = copied(&data);
    std::fs::remove_file(folder(&data).join(&copy)).unwrap();
    std::fs::remove_file(record(&data)).unwrap();
    let said = refusal(&data, &["today"]);
    let ours = std::fs::read_dir(&cloud).unwrap().next().unwrap().unwrap().path().join(&copy);
    assert!(said.contains(&format!("`rigger restore \"{}\"`", ours.display())), "{said}");

    // Another computer keeps its own there: which is this one's, nothing says.
    let theirs = cloud.join("line-00000000");
    std::fs::create_dir(&theirs).unwrap();
    std::fs::copy(&ours, theirs.join("rigger.v1-20990101-000000.bak.gz")).unwrap();
    let said = refusal(&data, &["today"]);
    assert!(
        said.contains("`rigger restore` lists the 2 copies in the second place, of more than one record"),
        "{said}"
    );
    let listed = output(&data, &["restore"]);
    assert_eq!(listed.matches("\nin ").count(), 2, "{listed}");
    json(&data, &["restore", ours.to_str().unwrap()]);
    assert_eq!(numbers(&data).len(), 400);
}

#[test]
fn with_no_copy_named_what_each_holds_is_listed() {
    let home = tempfile::tempdir().unwrap();
    let data = written(home.path());
    assert!(output(&data, &["restore"]).contains("No copies yet"));
    let older = copied(&data);
    write(&data, 401..=410);
    let newer = copied(&data);
    write(&data, 411..=420);
    let torn = folder(&data).join("rigger.v1-20200101-000000.bak.gz");
    std::fs::write(&torn, "not packed at all").unwrap();

    let listed = json(&data, &["restore"]);
    assert_eq!(
        (&listed["record"]["state"], &listed["record"]["holds"]["events"]),
        (&"sound".into(), &420.into()),
        "{listed}"
    );
    let copies = listed["copies"].as_array().unwrap();
    let of = |at: usize| {
        (
            Path::new(copies[at]["path"].as_str().unwrap()).file_name().unwrap().to_str().unwrap(),
            &copies[at]["holds"]["events"],
        )
    };
    assert_eq!((of(0), of(1)), ((newer.as_str(), &410.into()), (older.as_str(), &400.into())), "{listed}");
    assert!(copies[2]["holds"].is_null() && copies[2]["error"].is_string(), "{listed}");
    let said = output(&data, &["restore"]);
    assert!(
        said.lines().any(|line| line.starts_with(&format!("  {newer}")) && line.ends_with(" 410")),
        "{said}"
    );
    assert!(said.lines().any(|line| line.contains("20200101") && line.ends_with(" damaged")), "{said}");
    assert_eq!(numbers(&data).len(), 420, "a list changes nothing");
}

/// The rows of a table are told apart by their key when two records are put
/// together, so each has one.
#[test]
fn every_table_of_the_record_has_a_key() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let conn = Connection::open(record(data.path())).unwrap();
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML, false).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT name FROM pragma_table_list t WHERE schema = 'main' AND type = 'table' AND name NOT LIKE 'sqlite_%'
                AND NOT EXISTS (SELECT 1 FROM pragma_table_info(t.name) WHERE pk > 0) ORDER BY name",
        )
        .unwrap();
    let keyless: Vec<String> = stmt.query_map([], |row| row.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(
        keyless,
        ["identity", "open_to"],
        "`salvage` leaves these two to the copy, and has to be told of another"
    );
}
