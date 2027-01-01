//! The record outlives the disk it is on: its copies are proven, go to a second
//! place, stay long enough to matter, and come back on another computer.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{git, init, json, output, refusal, rigger};
use crate::old_record;

/// The files of a folder that are copies, by name.
fn copies(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".bak"))
        .collect();
    names.sort();
    names
}

fn beside_the_record(data: &Path) -> PathBuf {
    data.join("profiles").join("line")
}

/// Everything in a folder and under it, to see that nothing is left lying.
fn names_under(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
        names.push(entry.file_name().to_string_lossy().into_owned());
        if entry.path().is_dir() {
            names.extend(names_under(&entry.path()));
        }
    }
    names
}

/// The files of a folder and of those in it.
fn files_under(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| if path.is_dir() { files_under(&path) } else { vec![path] })
        .collect()
}

/// A record with two repositories in one folder, and a second place that is
/// there.
fn line(home: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let (data, code, cloud) = (home.join("data"), home.join("code"), home.join("cloud"));
    for dir in [&data, &cloud] {
        std::fs::create_dir_all(dir).unwrap();
    }
    init(&data);
    for name in ["sample", "widget"] {
        std::fs::create_dir_all(code.join(name)).unwrap();
        git(&code.join(name), &["init", "-q"]);
        output(&data, &["project", "add", code.join(name).to_str().unwrap()]);
    }
    output(
        &data,
        &["profile", "set", "--root", code.to_str().unwrap(), "--copies", cloud.to_str().unwrap()],
    );
    (data, code, cloud)
}

/// The one folder of the second place.
fn only_folder(cloud: &Path) -> PathBuf {
    let mut found: Vec<PathBuf> = std::fs::read_dir(cloud).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

#[test]
fn a_copy_is_a_database_anyone_can_unpack() {
    let data = tempfile::tempdir().unwrap();
    init(data.path());
    let copy = json(data.path(), &["backup"])["backup"].as_str().unwrap().to_string();
    let plain = data.path().join("unpacked.db");
    let mut from = flate2::read::GzDecoder::new(std::fs::File::open(&copy).unwrap());
    std::io::copy(&mut from, &mut std::fs::File::create(&plain).unwrap()).unwrap();
    let conn = rusqlite::Connection::open(&plain).unwrap();
    let projects: i64 = conn.query_row("SELECT COUNT(*) FROM projects", [], |row| row.get(0)).unwrap();
    assert_eq!(projects, 0);
    // What it was made through is gone: only the record and its copy are there.
    assert_eq!(names_under(&beside_the_record(data.path())).len(), 2);
}

#[test]
fn a_copy_goes_to_the_second_place_into_a_folder_of_its_own() {
    let home = tempfile::tempdir().unwrap();
    let (data, _, cloud) = line(home.path());
    // Another computer keeps its copies there too, older than any that stay.
    let other = cloud.join("line-00000000");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("rigger.v1-20200101-000000.bak"), "another record").unwrap();

    let taken = json(&data, &["backup"]);
    let there = PathBuf::from(taken["elsewhere"]["path"].as_str().unwrap());
    assert_eq!(std::fs::read(&there).unwrap(), std::fs::read(taken["backup"].as_str().unwrap()).unwrap());
    assert_ne!(there.parent(), Some(other.as_path()));
    assert_eq!(copies(&other).len(), 1, "the copies of another record are not this one's to thin out");

    let listed = json(&data, &["backup", "--list"]);
    assert_eq!(listed["elsewhere"]["reachable"], true);
    assert_eq!(listed["elsewhere"]["backups"].as_array().unwrap().len(), 1);
    assert!(output(&data, &["doctor"]).contains("elsewhere: today, 1 copy kept"));
}

#[test]
fn a_second_place_out_of_reach_is_said_and_holds_nothing_up() {
    let home = tempfile::tempdir().unwrap();
    let (data, _, cloud) = line(home.path());
    std::fs::remove_dir(&cloud).unwrap();

    let taken = rigger(&data).args(["backup", "--json"]).assert().success();
    let taken: Value = serde_json::from_slice(&taken.get_output().stdout).unwrap();
    assert!(taken["elsewhere"]["path"].is_null() && taken["elsewhere"]["error"].is_string(), "{taken}");
    assert!(!cloud.exists(), "a disk that is not there must not become a folder of its name");
    assert!(output(&data, &["doctor"]).contains("elsewhere: out of reach"));

    // The session closes all the same, and the copy goes there once it is back,
    // today's copy beside the record being enough to carry.
    output(&data, &["session", "start", "sample"]);
    let ended = rigger(&data).args(["session", "end", "sample"]).assert().success();
    let said = String::from_utf8_lossy(&ended.get_output().stderr).into_owned();
    assert!(said.contains("no copy went to the second place"), "{said}");
    std::fs::create_dir(&cloud).unwrap();
    output(&data, &["session", "start", "sample"]);
    let ended = json(&data, &["session", "end", "sample"]);
    assert!(ended["elsewhere"]["path"].is_string(), "{ended}");
    assert_eq!(copies(&beside_the_record(&data)).len(), 1);
    output(&data, &["session", "start", "sample"]);
    assert!(json(&data, &["session", "end", "sample"])["backup"].is_null(), "both places have today's");
}

/// Has the last copies be of `days` ago: the one beside the record by its name,
/// the one in the second place by what the record knows of it.
fn age_the_copies(data: &Path, days: i64) -> String {
    let day = jiff::Timestamp::now() - jiff::SignedDuration::from_hours(24 * days);
    let folder = beside_the_record(data);
    for name in copies(&folder) {
        let schema = name.split('-').next().unwrap();
        let aged = format!("{schema}-{}.bak.gz", day.strftime("%Y%m%d-%H%M%S"));
        std::fs::rename(folder.join(&name), folder.join(aged)).unwrap();
    }
    let conn = rusqlite::Connection::open(folder.join("rigger.db")).unwrap();
    conn.execute(
        "UPDATE settings SET value = ?1 WHERE key = 'copy.elsewhere.arrived'",
        [day.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()],
    )
    .unwrap();
    day.strftime("%Y-%m-%d").to_string()
}

#[test]
fn a_second_place_no_copy_gets_to_is_said_until_one_does() {
    let home = tempfile::tempdir().unwrap();
    let (data, _, cloud) = line(home.path());
    output(&data, &["backup"]);
    let missed = |args: &[&str]| json(&data, args)["copies_missed"].clone();
    assert_eq!(missed(&["today"]), serde_json::json!([]));
    assert!(!output(&data, &["context", "sample"]).contains("No copy"));

    // The folder goes, and three days later so does the day's copy.
    let since = age_the_copies(&data, 3);
    let away = home.path().join("away");
    std::fs::rename(&cloud, &away).unwrap();
    output(&data, &["session", "start", "sample"]);
    output(&data, &["session", "end", "sample"]);
    let said = missed(&["today"]);
    assert_eq!(said.as_array().unwrap().len(), 1, "the one beside the record was taken: {said}");
    assert_eq!(said[0]["place"], "elsewhere");
    assert!(said[0]["since"].as_str().unwrap().starts_with(&since), "{said}");
    assert!(said[0]["why"].as_str().unwrap().starts_with("cannot reach "), "{said}");
    let line = format!(" in the second place since {since}: cannot reach ");
    assert!(output(&data, &["today"]).contains(&format!("\nno copy    {line}")));
    assert!(output(&data, &["context", "sample"]).contains(&format!("\nNo copy{line}")));
    assert!(output(&data, &["doctor"]).contains(&format!("\nno copy   {line}")));

    // Back it is, and nothing is left to say.
    std::fs::rename(&away, &cloud).unwrap();
    output(&data, &["backup"]);
    assert_eq!(missed(&["today"]), serde_json::json!([]));
}

#[test]
fn days_with_sittings_and_no_copy_are_counted_when_nobody_knows_why() {
    let home = tempfile::tempdir().unwrap();
    let (data, _, cloud) = line(home.path());
    output(&data, &["session", "start", "sample"]);
    output(&data, &["session", "end", "sample"]);
    let since = age_the_copies(&data, 2);
    let said = output(&data, &["context", "sample"]);
    assert!(
        said.contains(&format!(
            "\nNo copy of the record since {since}, though sittings ended: `rigger backup` takes one, or says why not\nNo copy in the second place since {since}, "
        )),
        "{said}"
    );

    // A line that has rested since its last copy has missed none.
    let conn = rusqlite::Connection::open(beside_the_record(&data).join("rigger.db")).unwrap();
    conn.execute("UPDATE sessions SET ended_at = ?1", [format!("{since}T00:00:00Z")]).unwrap();
    drop(conn);
    assert!(!output(&data, &["context", "sample"]).contains("No copy"));

    // Put back, the record goes by the copies there are and not by those there
    // were when this one was taken.
    let copy = json(&data, &["backup"])["elsewhere"]["path"].as_str().unwrap().to_string();
    std::fs::remove_dir_all(&data).unwrap();
    std::fs::create_dir(&data).unwrap();
    output(&data, &["restore", &copy]);
    output(&data, &["profile", "set", "--copies", cloud.to_str().unwrap()]);
    assert_eq!(json(&data, &["today"])["copies_missed"], serde_json::json!([]));
}

#[test]
fn a_mistyped_second_place_is_refused_while_the_one_who_named_it_is_there() {
    let home = tempfile::tempdir().unwrap();
    let (data, ..) = line(home.path());
    let said = refusal(&data, &["profile", "set", "--copies", home.path().join("clowd").to_str().unwrap()]);
    assert!(said.contains("no folder at"), "{said}");
}

#[test]
fn a_mistake_is_undone_by_putting_a_copy_back() {
    let home = tempfile::tempdir().unwrap();
    let (data, ..) = line(home.path());
    output(&data, &["version", "add", "sample", "v0.2.0", "--title", "Kept", "--task", "one"]);
    let copy = json(&data, &["backup"])["backup"].as_str().unwrap().to_string();
    output(&data, &["version", "drop", "sample", "v0.2.0"]);
    let name = Path::new(&copy).file_name().unwrap().to_str().unwrap();

    let looked = json(&data, &["restore", name, "--check"]);
    assert_eq!((looked["restored"].as_bool(), looked["holds"]["versions"].as_u64()), (Some(false), Some(1)));

    let back = json(&data, &["restore", name]);
    assert_eq!(back["restored"], true);
    assert_eq!(back["holds"]["tasks"], 1);
    assert_eq!(json(&data, &["version", "show", "sample", "v0.2.0"])["status"], "planned");
    // What stood there is a copy like any other, so this is undone as well.
    let aside = back["aside"].as_str().unwrap();
    output(&data, &["restore", aside]);
    assert_eq!(json(&data, &["version", "show", "sample", "v0.2.0"])["status"], "dropped");
}

/// What an older rigger copied, before copies were packed and before the
/// record had the schema it has now.
#[test]
fn a_copy_an_older_rigger_took_is_put_back_too() {
    let home = tempfile::tempdir().unwrap();
    let (data, ..) = line(home.path());
    let old = beside_the_record(&data).join("rigger.v1-20260904-084102.bak");
    let conn = old_record::at(&old, 1);
    conn.execute(
        "INSERT INTO projects (name, path, created_at) VALUES ('attic', '/attic', '2026-09-04T08:00:00Z')",
        [],
    )
    .unwrap();
    drop(conn);
    let back = json(&data, &["restore", "rigger.v1-20260904-084102.bak"]);
    assert_eq!(back["holds"]["projects"], 1);
    assert_eq!(back["was"]["projects"], 2);
    assert_eq!(json(&data, &["project", "list"])[0]["name"], "attic");
    assert_eq!(copies(&beside_the_record(&data)).len(), 2, "the copy and what stood in its place, and no third");
}

#[test]
fn a_copy_that_cannot_be_trusted_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (data, ..) = line(home.path());
    let copy = json(&data, &["backup"])["backup"].as_str().unwrap().to_string();
    let bytes = std::fs::read(&copy).unwrap();

    let cut = home.path().join("cut.bak.gz");
    std::fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
    assert!(refusal(&data, &["restore", cut.to_str().unwrap()]).contains("damaged"));

    let other = home.path().join("other.bak");
    std::fs::write(&other, "a text that somebody named so").unwrap();
    refusal(&data, &["restore", other.to_str().unwrap()]);

    let newer = home.path().join("newer.bak");
    let conn = old_record::at(&newer, 1);
    conn.pragma_update(None, "user_version", 9999).unwrap();
    drop(conn);
    assert!(refusal(&data, &["restore", newer.to_str().unwrap()]).contains("update rigger"));

    assert_eq!(json(&data, &["project", "list"]).as_array().unwrap().len(), 2);
    assert_eq!(copies(&beside_the_record(&data)).len(), 1, "nothing was changed, so nothing was kept aside");
}

#[test]
fn a_record_that_cannot_be_read_is_set_aside_and_replaced() {
    let home = tempfile::tempdir().unwrap();
    let (data, ..) = line(home.path());
    let copy = json(&data, &["backup"])["backup"].as_str().unwrap().to_string();
    let record = beside_the_record(&data).join("rigger.db");
    std::fs::write(&record, "not a database any more").unwrap();

    let back = rigger(&data).args(["restore", &copy, "--json"]).assert().success();
    let back: Value = serde_json::from_slice(&back.get_output().stdout).unwrap();
    assert!(back["was"].is_null(), "{back}");
    let aside = back["aside"].as_str().unwrap();
    assert_eq!(std::fs::read_to_string(aside).unwrap(), "not a database any more");
    assert_eq!(json(&data, &["project", "list"]).as_array().unwrap().len(), 2);
}

/// The computer is gone; what is left is the folder the cloud carried away.
#[test]
fn a_record_comes_back_on_another_computer() {
    let home = tempfile::tempdir().unwrap();
    let (data, code, cloud) = line(home.path());
    output(
        &data,
        &["doc", "add", "line", "How we work", "--kind", "rituals", "--body", "Every stage ends in a tag."],
    );
    output(&data, &["note", "sample", "The parser reads twice", "--kind", "finding"]);
    // Its template was a file beside the record, as an older rigger had it.
    std::fs::write(data.join("skill.line.md"), "---\nname: line\ndescription: ours\n---\n\nOur own words.\n").unwrap();
    output(&data, &["backup"]);
    std::fs::remove_dir_all(&data).unwrap();
    std::fs::remove_dir_all(&code).unwrap();

    let (data, code) = (home.path().join("new"), home.path().join("elsewhere"));
    std::fs::create_dir_all(code.join("sample")).unwrap();
    let back = json(&data, &["restore", only_folder(&cloud).to_str().unwrap()]);
    assert!(back["was"].is_null() && back["aside"].is_null(), "{back}");
    assert_eq!(back["settings"]["roots"].as_array().unwrap().len(), 1);
    assert_eq!(back["absent"].as_array().unwrap().len(), 2);
    assert!(output(&data, &["rules", "sample"]).contains("Every stage ends in a tag."));
    assert!(output(&data, &["find", "parser"]).contains("reads twice"));
    assert!(output(&data, &["skill"]).contains("Our own words."));

    let old = home.path().join("code");
    let moved = json(&data, &["project", "moved", old.to_str().unwrap(), code.to_str().unwrap()]);
    let there = |name: &str| moved["projects"].as_array().unwrap().iter().find(|one| one["project"] == name).unwrap().clone();
    assert_eq!(
        (there("sample")["present"].as_bool(), there("widget")["present"].as_bool()),
        (Some(true), Some(false))
    );
    assert_eq!(moved["settings"], serde_json::json!(["roots"]));
    let absent = json(&data, &["doctor"])["absent"].clone();
    assert_eq!(absent.as_array().unwrap().len(), 1, "{absent}");
    assert_eq!(absent[0]["project"], "widget");

    // It is the same record, so it goes on with the copies it had.
    output(&data, &["backup"]);
    assert_eq!(copies(&only_folder(&cloud)).len(), 2);
}

/// A project is recorded by where it truly lies, and named by whatever leads
/// there: on macOS every folder of the system's is behind a link.
#[cfg(unix)]
#[test]
fn a_folder_is_moved_by_the_link_that_led_to_it() {
    let home = tempfile::tempdir().unwrap();
    let (data, code, _) = line(home.path());
    let link = home.path().join("link");
    std::os::unix::fs::symlink(home.path(), &link).unwrap();
    let to = home.path().join("to");
    std::fs::rename(&code, &to).unwrap();
    let from = link.join("code");
    let moved = json(&data, &["project", "moved", from.to_str().unwrap(), to.to_str().unwrap()]);
    let present = |one: &Value| one["present"] == true;
    let projects = moved["projects"].as_array().unwrap();
    assert!(projects.len() == 2 && projects.iter().all(present), "{moved}");
}

#[test]
fn a_folder_the_record_knows_nothing_of_is_not_moved() {
    let home = tempfile::tempdir().unwrap();
    let (data, code, _) = line(home.path());
    let to = home.path().join("to");
    std::fs::create_dir(&to).unwrap();
    let said = refusal(&data, &["project", "moved", home.path().join("other").to_str().unwrap(), to.to_str().unwrap()]);
    assert!(said.contains("code"), "it says where the projects lie: {said}");
    // One of two into the place of the other.
    let said = refusal(
        &data,
        &["project", "moved", code.join("sample").to_str().unwrap(), code.join("widget").to_str().unwrap()],
    );
    assert!(said.contains("'widget' in the record already"), "{said}");
    let paths = json(&data, &["project", "list"]);
    assert!(paths[0]["path"].as_str().unwrap().ends_with("sample"), "{paths}");
}

/// A rehearsal on a copy of the record ended a sitting and wrote the hub in the
/// owner's notes; the record that owns it took that for an edit by hand.
#[test]
fn a_copy_of_a_record_leaves_what_is_the_originals_alone() {
    let home = tempfile::tempdir().unwrap();
    let (data, apart) = (home.path().join("data"), home.path().join("apart"));
    let (code, hub, cloud) = (home.path().join("code"), home.path().join("hub"), home.path().join("cloud"));
    for dir in [&data, &code.join("alpha"), &hub, &cloud] {
        std::fs::create_dir_all(dir).unwrap();
    }
    init(&data);
    output(&data, &["profile", "set", "--copies", cloud.to_str().unwrap()]);
    git(&code.join("alpha"), &["init", "-q"]);
    output(&data, &["project", "add", code.join("alpha").to_str().unwrap()]);
    output(&data, &["project", "set", "alpha", "--on-session-end", "echo ran > ran.txt"]);
    output(&data, &["export", "alpha", "--hub", hub.to_str().unwrap()]);
    assert_eq!(json(&data, &["doctor"])["copy_of"], Value::Null);

    // The whole folder, settings and all, as a rehearsal takes it.
    let copied = |from: &Path, to: &Path| {
        for entry in files_under(from) {
            let to = to.join(entry.strip_prefix(from).unwrap());
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(&entry, to).unwrap();
        }
    };
    copied(&data, &apart);
    let hub_before = std::fs::read(hub.join("План.md")).unwrap();
    let in_cloud = || files_under(&cloud).len();
    let clouded = in_cloud();

    // A version in the plan is in the hub whatever second it was written in.
    let sitting = |data: &Path, version: &str| {
        output(data, &["session", "start", "alpha"]);
        output(data, &["version", "add", "alpha", version, "--task", "Tried it on"]);
        output(data, &["session", "end", "alpha"])
    };
    let said = sitting(&apart, "v0.1.0");
    assert!(said.contains("left the hub as it was: this record is a copy of"), "{said}");
    output(&apart, &["backup"]);
    assert_eq!(std::fs::read(hub.join("План.md")).unwrap(), hub_before, "the copy wrote the original's hub");
    assert_eq!(in_cloud(), clouded, "the copy put a copy of itself beside the original's");
    assert!(!code.join("alpha").join("ran.txt").exists(), "the copy ran the project's own command");
    assert!(refusal(&apart, &["export", "alpha"]).contains("is that one's hub"));
    assert!(refusal(&apart, &["export", "--all"]).contains("is that one's hub"));
    let doctor = json(&apart, &["doctor"]);
    assert!(doctor["copy_of"].as_str().is_some_and(|of| Path::new(of).ends_with("rigger.db")), "{doctor}");

    // A hub of its own is the copy's to write.
    let own = home.path().join("own");
    std::fs::create_dir_all(&own).unwrap();
    output(&apart, &["export", "alpha", "--move", "--hub", own.to_str().unwrap()]);
    let said = sitting(&apart, "v0.2.0");
    assert!(said.contains("brought the hub up to date"), "{said}");

    // The original goes on as it was: nobody has edited its hub.
    let said = sitting(&data, "v0.1.0");
    assert!(said.contains("brought the hub up to date") && !said.contains("holds edits"), "{said}");
    assert!(code.join("alpha").join("ran.txt").exists());

    // And where the original is gone, what was a copy is the record.
    std::fs::remove_dir_all(&data).unwrap();
    assert_eq!(json(&apart, &["doctor"])["copy_of"], Value::Null);
}
