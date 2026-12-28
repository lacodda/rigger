//! A record that proved wrong is put right.
//!
//! What the release promises: the event says the new words under its own id,
//! on its own day; the old ones are kept and shown under it; a search, `why`
//! and the packet know only what is true; a hub that still says the old words
//! does not bring them back; and a commit goes on saying what it says.

use std::path::Path;

use crate::common::{commit, git, json, output, refusal, rigger};

fn project(data: &Path) -> std::path::PathBuf {
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    commit(&root, "a.txt", "feat: read a sheet");
    rigger(data).arg("init").assert().success();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    root
}

#[test]
fn a_record_put_right_says_the_new_words_and_keeps_the_old() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let noted = json(data, &["note", "sample", "The reader is slow: 9 seconds", "--kind", "decision"]);
    let id = noted["event"]["id"].to_string();

    let said = output(data, &["correct", &id, "The reader is quick: 90 milliseconds"]);
    assert_eq!(said, format!("Corrected [{id}] of sample; what it said before is kept under it.\n"));
    let event = output(data, &["event", &id]);
    let (now, before) = event.split_once("\nCorrected on ").expect(&event);
    assert!(now.ends_with("\nThe reader is quick: 90 milliseconds\n"), "{event}");
    assert!(before.ends_with("Until then it said:\n\nThe reader is slow: 9 seconds\n"), "{event}");

    // Only what is true is found, and it is one record and not two.
    assert!(output(data, &["find", "slow"]).contains("Nothing matches"));
    assert!(output(data, &["find", "milliseconds"]).contains(&format!("[{id}]")));
    assert!(output(data, &["why", "sample"]).contains("90 milliseconds"));
    let packet = output(data, &["context", "sample"]);
    assert!(packet.contains("90 milliseconds") && !packet.contains("9 seconds"), "{packet}");

    // Put right again, it keeps every word it had, and the same words are no
    // correction.
    let again = json(data, &["correct", &id, "The reader takes 90 milliseconds"]);
    let kept = again["event"]["corrected"].as_array().unwrap();
    let kept: Vec<&str> = kept.iter().map(|one| one["said"].as_str().unwrap()).collect();
    assert_eq!(kept, ["The reader is slow: 9 seconds", "The reader is quick: 90 milliseconds"]);
    assert_eq!(json(data, &["correct", &id, "The reader takes 90 milliseconds"])["changed"], false);
}

#[test]
fn a_hub_does_not_bring_back_what_was_put_right() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    let hub = data.join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    std::fs::write(hub.join("План.md"), "# План\n\n## v0.2.0 · Export\n\n- [ ] write a file\n").unwrap();
    std::fs::write(hub.join("Хотелки.md"), "# Хотелки\n\n---\n\n- Read ODS too\n").unwrap();
    let import = || output(data, &["import", "sample", "--hub", hub.to_str().unwrap()]);
    import();
    let wishes = || json(data, &["find", "--project", "sample", "--kind", "wish"]);
    let id = wishes()["events"][0]["id"].to_string();
    output(data, &["correct", &id, "Read ODS and FODS"]);
    import();
    assert_eq!(wishes()["events"].as_array().unwrap().len(), 1, "{}", wishes());
}

#[test]
fn a_commit_goes_on_saying_what_it_says() {
    let data = tempfile::tempdir().unwrap();
    let data = data.path();
    project(data);
    output(data, &["sync", "sample"]);
    let change = json(data, &["find", "--project", "sample", "--kind", "change"])["events"][0]["id"].to_string();
    let refused = refusal(data, &["correct", &change, "feat: read a sheet by name"]);
    assert!(
        refused.contains("was read from the commit") && refused.contains("rigger note sample"),
        "{refused}"
    );
    assert!(refusal(data, &["correct", "9000", "x"]).contains("no [9000]"));
    assert!(refusal(data, &["correct", &change, " - "]).contains("no words in it"));
}
