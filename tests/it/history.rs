//! What a document said before, and whose hand each edit was by.

use serde_json::Value;
use tempfile::tempdir;

use crate::common::{init, json, output, refusal, rigger};
use crate::old_record;

const FIRST: &str = "# Vision\n\nA light that turns.\n\n## Boundaries\n\nNot a lamp.";
const SECOND: &str = "# Vision\n\nA light that turns.\n\n## Boundaries\n\nNot a lamp.\nNot a torch.";

/// A record with one vision, written and edited once by a person.
fn edited(data: &std::path::Path) {
    init(data);
    let root = data.join("sample");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data).args(["project", "add"]).arg(&root).assert().success();
    output(
        data,
        &["doc", "add", "sample", "Vision", "--kind", "vision", "--slug", "vision", "--body", FIRST],
    );
    output(data, &["doc", "edit", "sample", "vision", "--body", SECOND]);
}

fn edits(data: &std::path::Path) -> Vec<Value> {
    json(data, &["doc", "history", "sample", "vision"]).as_array().unwrap().clone()
}

#[test]
fn an_edit_keeps_the_text_it_replaced() {
    let data = tempdir().unwrap();
    edited(data.path());
    let printed = output(data.path(), &["doc", "history", "sample", "vision"]);
    assert!(printed.starts_with("Vision, 2 edits:\n    2  "), "{printed}");
    assert!(printed.contains("person     Boundaries (+1 -0)"), "{printed}");
    assert!(printed.contains("person     the text it begins with"), "{printed}");

    let one = output(data.path(), &["doc", "history", "sample", "vision", "2"]);
    assert!(one.ends_with("\n\nBoundaries\n+ Not a torch.\n"), "{one}");
    assert_eq!(output(data.path(), &["doc", "show", "sample", "vision", "--at", "1"]).trim_end(), FIRST);
    assert_eq!(output(data.path(), &["doc", "show", "sample", "vision"]).trim_end(), SECOND);

    let refused = refusal(data.path(), &["doc", "show", "sample", "vision", "--at", "3"]);
    assert!(
        refused.contains("vision has no edit 3; `rigger doc history sample vision` lists them"),
        "{refused}"
    );
}

#[test]
fn the_same_words_again_are_no_edit() {
    let data = tempdir().unwrap();
    edited(data.path());
    output(data.path(), &["doc", "edit", "sample", "vision", "--body", SECOND]);
    assert_eq!(edits(data.path()).len(), 2);
    output(data.path(), &["doc", "edit", "sample", "vision", "--title", "The vision"]);
    let told = edits(data.path());
    assert_eq!(told.len(), 3);
    assert_eq!(told[0]["renamed"], true);
    assert_eq!(told[0]["sections"], serde_json::json!([]));
}

#[test]
fn an_edit_says_whose_hand_it_is_by() {
    let data = tempdir().unwrap();
    edited(data.path());
    // The terminal of an assistant says that it is one.
    rigger(data.path())
        .env("AI_AGENT", "some_agent")
        .args(["doc", "edit", "sample", "vision", "--body", "# Vision\n\nA beam."])
        .assert()
        .success();
    let hands: Vec<Value> = edits(data.path()).iter().map(|edit| edit["by"].clone()).collect();
    assert_eq!(hands, ["assistant", "person", "person"]);
    let shown = json(data.path(), &["doc", "show", "sample", "vision"]);
    assert_eq!(shown["written_by"], "assistant");
}

#[test]
fn a_text_from_before_the_record_kept_them_is_the_first() {
    let data = tempdir().unwrap();
    init(data.path());
    let db = old_record::path(data.path());
    let conn = old_record::at(&db, old_record::before("CREATE TABLE earlier_texts"));
    conn.execute_batch(
        "INSERT INTO projects (id, name, path, created_at) VALUES (1, 'sample', 'C:/sample', '2026-09-01T10:00:00Z');
         INSERT INTO documents (project_id, kind, slug, title, body, created_at, updated_at)
         VALUES (1, 'vision', 'vision', 'Vision', 'A light.', '2026-09-01T10:00:00Z', '2026-11-02T10:00:00Z');",
    )
    .unwrap();
    drop(conn);
    output(data.path(), &["doc", "edit", "sample", "vision", "--body", "A beam."]);
    let told = edits(data.path());
    assert_eq!(told.len(), 2);
    assert_eq!(told[1]["at"], "2026-11-02T10:00:00Z");
    assert_eq!(told[1]["by"], Value::Null);
}

#[test]
fn the_prose_of_a_hubs_files_has_no_history() {
    let data = tempdir().unwrap();
    edited(data.path());
    output(data.path(), &["doc", "edit", "sample", "README.md", "--body", "What it is."]);
    let refused = refusal(data.path(), &["doc", "history", "sample", "README.md"]);
    assert!(refused.contains("the earlier texts of documents"), "{refused}");
}
