//! The prose of a hub's own files, read and written through `doc`.
//!
//! The plan, the changelog, the diary and the README are written out of the
//! record, and the words between their versions and sittings - a preamble, a
//! block heading, a README section - had no pen: the files refuse edits, and
//! `doc` knew other texts. What is held here is the promise of that pen: the
//! text given at an address is the text in the file, an edit reaches the
//! file, and an import of what was written finds nothing to change - with
//! everything that cannot keep that promise refused.
//!
//! Fixtures are synthetic: a made-up project and a made-up hub.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{json, output, refusal, rigger};
use crate::old_record;

const PLAN: &str = "\
# План разработки

Переименование токена - это мажор 2.

## Ждёт решения владельца

1. Какой знак выбрать?

*Закрыто раньше: имя.*

---

## Блок «Ядро»

## v0.2.0 · Второй

Зачем он.

- [ ] сделать одно

## Блок «Наружу»

Что видно снаружи.

---
## v0.3.0 · Третий

- [ ] сделать другое

## Бэклог без версии

- когда-нибудь
";

const CHANGES: &str = "\
# Изменения

Закрытые этапы, новые сверху.

## v0.1.0 · Первый — выпущена 2026-09-01

Сделано.

## Предыстория

До первого выпуска.
";

const README: &str = "\
# sample — хаб проекта

Что это.

## Состояние

- **2026-09-03** — третье
- **2026-09-02** — второе
- **2026-09-01** — первое

## Запуск

```
# не заголовок
cargo run
```
";

const DIARY: &str = "# Дневник\n\nНовые сверху.\n\n## 2026-09-01 · Начало\n\nНачали.\n";

/// A recorded project whose hub has been handed over to the record.
fn setup() -> (tempfile::TempDir, PathBuf) {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let root = data.path().join("work").join("sample");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    let hub = data.path().join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    for (name, text) in [("План.md", PLAN), ("Изменения.md", CHANGES), ("README.md", README), ("Дневник.md", DIARY)] {
        std::fs::write(hub.join(name), text).unwrap();
    }
    rigger(data.path()).args(["import", "sample", "--hub"]).arg(&hub).assert().success();
    rigger(data.path()).args(["export", "sample", "--adopt"]).assert().success();
    (data, hub)
}

fn read(hub: &Path, name: &str) -> String {
    std::fs::read_to_string(hub.join(name)).unwrap()
}

fn files(hub: &Path) -> Vec<String> {
    ["План.md", "Изменения.md", "README.md", "Дневник.md"]
        .iter()
        .map(|name| read(hub, name))
        .collect()
}

/// Writes the hub, then has an import read every file of it again: a file
/// touched since the export is read whole, and what it says has to be what
/// the record holds.
fn nothing_to_take_in(data: &Path, hub: &Path) {
    output(data, &["export", "sample"]);
    let report = output(data, &["import", "sample", "--check"]);
    assert!(report.contains("nothing changed"), "{report}");
    for name in ["План.md", "Изменения.md", "README.md", "Дневник.md"] {
        // A space after the mark: another file to the digest, the same text.
        let text = read(hub, name);
        std::fs::write(hub.join(name), text.replacen("-->", "--> ", 1)).unwrap();
    }
    let report = json(data, &["import", "sample", "--check"]);
    assert_eq!(report["untouched"].as_array().unwrap().len(), 0, "the files were not read again: {report}");
    assert_eq!(report["prose_files"], 0, "an import would change the prose just written: {report}");
    assert_eq!(report["versions_updated"], 0, "an import would move a version: {report}");
    output(data, &["export", "sample"]);
}

#[test]
fn every_piece_has_an_address_and_reads_as_its_file_says_it() {
    let (data, hub) = setup();
    let rows = json(data.path(), &["doc", "list", "sample", "--kind", "prose"]);
    let addresses: Vec<&str> = rows.as_array().unwrap().iter().map(|r| r["slug"].as_str().unwrap()).collect();
    assert_eq!(
        addresses,
        [
            "План.md",
            "План.md#Ждёт решения владельца",
            "План.md#Блок «Ядро»",
            "План.md#Блок «Наружу»",
            "План.md#Бэклог без версии",
            "Изменения.md",
            "Изменения.md#Предыстория",
            "Дневник.md",
            "README.md",
            "README.md#Состояние",
            "README.md#Запуск",
        ]
    );
    for row in rows.as_array().unwrap() {
        let address = row["slug"].as_str().unwrap();
        assert_eq!(row["kind"], "prose");
        if address.contains("Ждёт") {
            continue;
        }
        let text = output(data.path(), &["doc", "show", "sample", address]);
        let file = read(&hub, row["file"].as_str().unwrap());
        assert!(file.contains(text.trim_end()), "{address} is not what its file says:\n{text}");
        assert_eq!(row["bytes"].as_u64().unwrap() as usize, text.trim_end().len(), "{address}");
    }
    // The plain list names them beside the documents, and a fence's comment
    // is not a heading.
    let list = output(data.path(), &["doc", "list", "sample"]);
    assert!(list.contains("11 pieces of prose"), "{list}");
    assert!(list.contains("План.md#Блок «Наружу»"), "{list}");

    // The start of a heading is enough while only one begins that way.
    let text = output(data.path(), &["doc", "show", "sample", "План.md#блок «н"]);
    assert!(text.contains("Что видно снаружи."), "{text}");
    let two = refusal(data.path(), &["doc", "show", "sample", "План.md#Блок"]);
    assert!(two.contains("План.md#Блок «Ядро»") && two.contains("План.md#Блок «Наружу»"), "{two}");
    let none = refusal(data.path(), &["doc", "show", "sample", "План.md#Карта"]);
    assert!(none.contains("План.md#Бэклог без версии"), "a wrong address has to name the right ones: {none}");
}

#[test]
fn an_edit_reaches_the_file_and_an_import_finds_nothing_to_change() {
    let (data, hub) = setup();
    let text = output(data.path(), &["doc", "show", "sample", "План.md"]);
    let fixed = text.replace("это мажор 2", "это минор со сроком");
    let written = json(data.path(), &["doc", "edit", "sample", "План.md", "--body", &fixed]);
    assert_eq!(written["changed"], true);
    assert_eq!(written["document"]["body"], fixed.trim_end());
    assert_eq!(written["document"]["id"], Value::Null);

    // The file is behind the record now, not edited: the next export may
    // write it.
    nothing_to_take_in(data.path(), &hub);
    let plan = read(&hub, "План.md");
    assert!(plan.contains("это минор со сроком") && !plan.contains("мажор 2"), "{plan}");
    // Nothing else of the file moved.
    let before = PLAN.replace("это мажор 2", "это минор со сроком");
    assert!(plan.ends_with(&before), "{plan}");

    // The same text again is no edit.
    let again = json(data.path(), &["doc", "edit", "sample", "План.md", "--body", &fixed]);
    assert_eq!(again["changed"], false);

    // Every other file has the same pen.
    for (address, from, to) in [
        ("Изменения.md", "новые сверху", "новые первыми"),
        ("Дневник.md", "Новые сверху", "Новые первыми"),
        ("README.md#Запуск", "cargo run", "cargo run --release"),
        ("План.md#Блок «Наружу»", "## Блок «Наружу»", "## Блок «Наружу и обратно»"),
    ] {
        let text = output(data.path(), &["doc", "show", "sample", address]);
        assert!(text.contains(from), "{address}: {text}");
        output(data.path(), &["doc", "edit", "sample", address, "--body", &text.replace(from, to)]);
        nothing_to_take_in(data.path(), &hub);
        assert!(read(&hub, address.split('#').next().unwrap()).contains(to), "{address}");
    }
}

/// A heading written into a text starts a piece of its own, and the versions
/// below it stay in the blocks they stood in. Taken out again, it leaves the
/// files byte for byte as they were.
#[test]
fn a_section_is_added_and_taken_out_without_moving_a_version() {
    let (data, hub) = setup();
    let before = files(&hub);
    for (address, below) in [
        ("План.md", "## Ждёт решения владельца"),
        ("План.md#Блок «Ядро»", "## v0.2.0 · Второй"),
        ("План.md#Блок «Наружу»", "## v0.3.0 · Третий"),
        ("План.md#Бэклог без версии", ""),
        ("Изменения.md", "## v0.1.0 · Первый"),
        ("README.md#Запуск", ""),
    ] {
        let file = address.split('#').next().unwrap();
        let text = output(data.path(), &["doc", "show", "sample", address]);
        let longer = format!("{}\n\n## Новый раздел\n\nЕго текст.", text.trim_end());
        let said = output(data.path(), &["doc", "edit", "sample", address, "--body", &longer]);
        assert!(said.contains(&format!("{file}#Новый раздел")), "{said}");
        nothing_to_take_in(data.path(), &hub);
        let now = read(&hub, file);
        let at = now.find("## Новый раздел").unwrap_or_else(|| panic!("{address}: {now}"));
        assert!(
            now[at..].contains(below),
            "{address}: what stood below the piece moved above the new one:\n{now}"
        );
        let third = now.find("## v0.3.0");
        assert!(
            third.is_none_or(|v| now.find("## Блок «Наружу»").unwrap() < v && v < now.find("## Бэклог").unwrap()),
            "{address}: a version left its block:\n{now}"
        );

        let removed = json(data.path(), &["doc", "remove", "sample", &format!("{file}#Новый раздел")]);
        assert_eq!(removed["removed"]["kind"], "prose");
        output(data.path(), &["export", "sample"]);
        assert_eq!(files(&hub), before, "{address}: taking the section out did not put the hub back");
    }

    // The last section of a file goes as well, and the version above it
    // becomes the end of the file.
    output(data.path(), &["doc", "remove", "sample", "Изменения.md#Предыстория"]);
    output(data.path(), &["export", "sample"]);
    assert!(
        read(&hub, "Изменения.md").ends_with(
            "выпущена 2026-09-01

Сделано.
"
        ),
        "{}",
        read(&hub, "Изменения.md")
    );
}

/// Two sections of one name are two addresses, and an edit lands on the one
/// it was sent to.
#[test]
fn a_repeated_heading_is_told_from_the_first() {
    let (data, hub) = setup();
    let body = "## Запуск

Первый.

## Запуск

Второй.";
    output(data.path(), &["doc", "edit", "sample", "README.md#Запуск", "--body", body]);
    let list = output(data.path(), &["doc", "list", "sample", "--kind", "prose"]);
    assert!(list.contains("README.md#Запуск~2"), "{list}");
    let second = output(data.path(), &["doc", "show", "sample", "README.md#Запуск~2"]);
    assert_eq!(
        second.trim_end(),
        "## Запуск

Второй."
    );
    output(
        data.path(),
        &[
            "doc",
            "edit",
            "sample",
            "README.md#Запуск~2",
            "--body",
            "## Запуск

Второй, исправленный.",
        ],
    );
    nothing_to_take_in(data.path(), &hub);
    let readme = read(&hub, "README.md");
    assert!(
        readme.ends_with(
            "## Запуск

Первый.

## Запуск

Второй, исправленный.
"
        ),
        "{readme}"
    );
    output(data.path(), &["doc", "remove", "sample", "README.md#Запуск~2"]);
    let first = output(data.path(), &["doc", "show", "sample", "README.md#Запуск"]);
    assert_eq!(
        first.trim_end(),
        "## Запуск

Первый."
    );
}

/// The questions stand in the plan and are not its prose: a mark keeps their
/// place, and only the words around them are edited.
#[test]
fn the_questions_keep_their_place_and_are_not_edited_as_text() {
    let (data, hub) = setup();
    let address = "План.md#Ждёт";
    let text = output(data.path(), &["doc", "show", "sample", address]);
    assert!(!text.contains("Какой знак"), "a question was given out as text: {text}");
    let mark = text
        .lines()
        .find(|l| l.starts_with("<!--"))
        .expect("no mark where the questions stand")
        .to_string();

    let around = text
        .replace(&mark, &format!("Отвечает владелец.\n\n{mark}"))
        .replace("*Закрыто раньше: имя.*", "*Закрыто раньше: имя и цвет.*");
    output(data.path(), &["doc", "edit", "sample", address, "--body", &around]);
    output(data.path(), &["export", "sample"]);
    let plan = read(&hub, "План.md");
    let places: Vec<usize> = ["## Ждёт", "Отвечает владелец.", "1. Какой знак выбрать?", "имя и цвет", "## Блок «Ядро»"]
        .iter()
        .map(|words| plan.find(words).unwrap_or_else(|| panic!("{words}: {plan}")))
        .collect();
    assert!(places.is_sorted(), "{plan}");
    assert!(!plan.contains("<!-- the open"), "the mark reached the file: {plan}");

    let no_mark = refusal(data.path(), &["doc", "edit", "sample", address, "--body", &around.replace(&mark, "")]);
    assert!(no_mark.contains(&mark), "{no_mark}");
    let item = refusal(data.path(), &["doc", "edit", "sample", address, "--body", &format!("{around}\n- Ещё вопрос?")]);
    assert!(item.contains("--kind question"), "{item}");
    let renamed = refusal(
        data.path(),
        &["doc", "edit", "sample", address, "--body", &around.replace("Ждёт решения владельца", "Вопросы")],
    );
    assert!(renamed.contains("the open questions"), "{renamed}");
    rigger(data.path()).args(["doc", "remove", "sample", address]).assert().failure();
    assert_eq!(read(&hub, "План.md"), plan);
    assert!(output(data.path(), &["export", "sample", "--check"]).contains("already what the record says"));
}

/// A question answered leaves the plan. The prose taken in beside the list
/// still holds the list as it stood, and its first line used to be written
/// in the place of an empty queue.
#[test]
fn an_answered_question_does_not_stay_in_the_plan() {
    let (data, hub) = setup();
    let inbox = json(data.path(), &["inbox"]);
    let id = inbox["waiting"].as_array().unwrap()[0]["id"].as_i64().unwrap().to_string();
    output(data.path(), &["resolve", &id, "Гекс."]);
    output(data.path(), &["export", "sample"]);
    let plan = read(&hub, "План.md");
    assert!(!plan.contains("Какой знак выбрать?"), "{plan}");
    assert!(plan.contains("- (пусто)\n\n*Закрыто раньше: имя.*"), "{plan}");
}

/// The state lines are text with no other pen: a line is corrected where it
/// stands.
#[test]
fn a_state_line_is_corrected_where_it_stands() {
    let (data, hub) = setup();
    let address = "README.md#Состояние";
    output(data.path(), &["note", "sample", "--kind", "state", "четвёртое"]);
    let text = output(data.path(), &["doc", "show", "sample", address]);
    assert!(text.contains("четвёртое"), "a line recorded since is not shown: {text}");
    let fixed = text.replace("второе", "второе, исправленное").replace("- **2026-09-01** — первое\n", "");
    output(data.path(), &["doc", "edit", "sample", address, "--body", &fixed]);
    nothing_to_take_in(data.path(), &hub);
    let readme = read(&hub, "README.md");
    for (words, there) in [("четвёртое", true), ("второе, исправленное", true), ("третье", true), ("первое", false)] {
        assert_eq!(readme.contains(words), there, "{words}: {readme}");
    }
    let folded = format!("{}\n- **2026-08-31** — нулевое,\n  в две строки\n- последнее", fixed.trim_end());
    let refused = refusal(data.path(), &["doc", "edit", "sample", address, "--body", &folded]);
    assert!(refused.contains("one line"), "{refused}");
}

/// A README whose list was never taken in keeps it when the first state line
/// is recorded: the block is written from the record from then on.
#[test]
fn the_first_state_line_does_not_wipe_the_ones_in_the_prose() {
    let (data, hub) = setup();
    let record = rusqlite::Connection::open(data.path().join("profiles/line/rigger.db")).unwrap();
    record.execute("DELETE FROM state_lines", []).unwrap();
    output(data.path(), &["note", "sample", "--kind", "state", "четвёртое"]);
    output(data.path(), &["export", "sample"]);
    let readme = read(&hub, "README.md");
    let places: Vec<usize> = ["четвёртое", "третье", "второе", "первое", "## Запуск"]
        .iter()
        .map(|words| readme.find(words).unwrap_or_else(|| panic!("{words} is gone: {readme}")))
        .collect();
    assert!(places.is_sorted(), "{readme}");

    // A block written in paragraphs is not a list, and stays as prose under
    // the lines.
    record.execute("DELETE FROM state_lines", []).unwrap();
    record
        .execute("UPDATE hub_prose SET body = 'Всё спокойно.' WHERE heading = '## Состояние'", [])
        .unwrap();
    output(data.path(), &["note", "sample", "--kind", "state", "пятое"]);
    output(data.path(), &["export", "sample"]);
    let readme = read(&hub, "README.md");
    assert!(readme.contains("пятое\n\nВсё спокойно.\n\n## Запуск"), "{readme}");
}

/// What the file could not hold is refused before it is kept: the record and
/// the hub stay as they were.
#[test]
fn a_text_the_file_would_not_give_back_is_refused() {
    let (data, hub) = setup();
    let before = files(&hub);
    let refused = |address: &str, body: &str, why: &str| {
        let said = refusal(data.path(), &["doc", "edit", "sample", address, "--body", body]);
        assert!(said.contains(why), "{address} <- {body:?}: {said}");
        output(data.path(), &["export", "sample"]);
        assert_eq!(files(&hub), before, "{address} <- {body:?}: a refused edit was kept");
    };
    refused("План.md", "# План\n\n## v0.9.0 · Девятый\n\nТекст.", "version add");
    refused("README.md", "# sample\n\n## v0.9.0 · Девятый\n\nТекст.", "opens a version");
    refused("Дневник.md", "# Дневник\n\n## 2026-09-02 · День\n\nТекст.", "session end");
    refused("План.md#Бэклог", "- без заголовка", "## Бэклог без версии");
    refused("План.md", "Без заголовка.", "# План разработки");
    // Deeper than the version above it, a heading is part of that version.
    refused("План.md#Бэклог", "### Бэклог без версии\n\nТекст.", "v0.3.0");
    refused("План.md#Блок «Ядро»", "## Блок «Ядро»\n\n```\nне закрыт", "code fence");
    refused(
        "README.md",
        "# sample

```
не закрыт",
        "code fence",
    );
    refused("План.md", "   ", "doc remove");
    // One section for the state lines is there already.
    refused("README.md", "# sample\n\n## Состояние\n\n- **2026-09-09** — ещё", "twice");

    // Without its opening the changelog would begin with the version, and
    // the section below would come to stand above it.
    let gone = refusal(data.path(), &["doc", "remove", "sample", "Изменения.md"]);
    assert!(gone.contains("another block"), "{gone}");
    output(data.path(), &["export", "sample"]);
    assert_eq!(files(&hub), before);

    let title = refusal(data.path(), &["doc", "edit", "sample", "План.md", "--title", "Plan"]);
    assert!(title.contains("heading"), "{title}");
    let taken = refusal(data.path(), &["doc", "add", "sample", "Plan", "--slug", "План.md", "--body", "x"]);
    assert!(taken.contains("doc edit"), "{taken}");
    let unknown = refusal(data.path(), &["doc", "list", "sample", "--kind", "plan"]);
    assert!(unknown.contains("prose"), "{unknown}");
}

/// A project that never had a hub gets its first words the same way, and the
/// version already planned stands below them.
#[test]
fn a_plan_begun_in_the_record_gets_its_opening() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let root = data.path().join("fresh");
    std::fs::create_dir_all(&root).unwrap();
    rigger(data.path()).args(["project", "add"]).arg(&root).assert().success();
    output(data.path(), &["version", "add", "fresh", "v0.1.0", "--title", "First", "--task", "one"]);

    let none = refusal(data.path(), &["doc", "show", "fresh", "План.md"]);
    assert!(none.contains("doc edit fresh План.md"), "{none}");
    output(
        data.path(),
        &[
            "doc",
            "edit",
            "fresh",
            "План.md",
            "--body",
            "# Plan\n\nOne theme per version.\n\n## The core\n\nWhat comes first.",
        ],
    );
    // Written here, and so on a day the record knows, unlike the first words
    // read out of a hub.
    let opening = json(data.path(), &["doc", "show", "fresh", "План.md"]);
    assert!(opening["updated_at"].is_string(), "{opening}");
    let hub = data.path().join("hub");
    std::fs::create_dir_all(&hub).unwrap();
    rigger(data.path()).args(["export", "fresh", "--hub"]).arg(&hub).assert().success();
    let plan = read(&hub, "План.md");
    let places: Vec<usize> = ["# Plan", "## The core", "What comes first.", "## v0.1.0 · First", "- [ ] one"]
        .iter()
        .map(|words| plan.find(words).unwrap_or_else(|| panic!("{words}: {plan}")))
        .collect();
    assert!(places.is_sorted(), "{plan}");
    let report = output(data.path(), &["import", "fresh", "--check"]);
    assert!(report.contains("nothing changed"), "{report}");

    // The last words of a file end with it, and are kept as they will read.
    output(
        data.path(),
        &[
            "doc",
            "edit",
            "fresh",
            "README.md",
            "--body",
            "# fresh

What it is.",
        ],
    );
    output(data.path(), &["export", "fresh"]);
    let readme = read(&hub, "README.md");
    assert!(
        readme.ends_with(
            "# fresh

What it is.
"
        ),
        "{readme}"
    );
    std::fs::write(hub.join("README.md"), readme.replacen("-->", "--> ", 1)).unwrap();
    let report = json(data.path(), &["import", "fresh", "--check"]);
    assert!(!report["untouched"].to_string().contains("README.md"), "the file was not read again: {report}");
    assert_eq!(report["prose_files"], 0, "{report}");
}

/// The day of every piece, by its address: nothing where the record says it
/// does not know.
fn days(data: &Path) -> std::collections::BTreeMap<String, Option<String>> {
    json(data, &["doc", "list", "sample", "--kind", "prose"])
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let day = row["updated_at"].as_str().map(|at| at.split('T').next().unwrap().to_string());
            (row["slug"].as_str().unwrap().to_string(), day)
        })
        .collect()
}

/// The pieces whose day is not the one given.
fn moved_from(day: Option<&str>, data: &Path) -> Vec<String> {
    days(data)
        .into_iter()
        .filter(|(_, at)| at.as_deref() != day)
        .map(|(address, _)| address)
        .collect()
}

/// Says every piece was last changed long ago.
fn age(data: &Path) {
    let record = rusqlite::Connection::open(old_record::path(data)).unwrap();
    record.execute("UPDATE hub_prose SET updated_at = '2025-01-02T10:00:00Z'", []).unwrap();
}

const LONG_AGO: Option<&str> = Some("2025-01-02");

/// A preamble kept a cancelled rule for a year, and nothing on any screen
/// said how old it was. A piece now says when it last changed, by itself:
/// not when the file around it did.
#[test]
fn a_piece_knows_the_day_it_was_last_changed() {
    let (data, hub) = setup();
    let data = data.path();
    // The first reading of a hub finds words written on any day before it.
    assert_eq!(moved_from(None, data), Vec::<String>::new(), "a day was made up for what was only read");
    let list = output(data, &["doc", "list", "sample"]);
    assert!(list.contains("day unknown  План.md#Блок «Ядро»"), "{list}");
    assert!(list.contains("(day unknown: not changed since the record began to keep the day"), "{list}");
    assert_eq!(json(data, &["doc", "show", "sample", "План.md"])["updated_at"], Value::Null);

    // An edit dates the piece it was made in, and no other of the file.
    let edit = |address: &str, from: &str, to: &str| {
        let text = output(data, &["doc", "show", "sample", address]);
        assert!(text.contains(from), "{address}: {text}");
        json(data, &["doc", "edit", "sample", address, "--body", &text.replace(from, to)])
    };
    let written = edit("План.md", "мажор 2", "минор");
    let at = written["document"]["updated_at"].as_str().expect("the edit gave no day").to_string();
    assert_eq!(json(data, &["doc", "show", "sample", "План.md"])["updated_at"], at.as_str());
    assert_eq!(moved_from(None, data), ["План.md"]);
    let list = output(data, &["doc", "list", "sample"]);
    assert!(list.contains("today        План.md\n"), "{list}");

    age(data);
    let list = output(data, &["doc", "list", "sample"]);
    assert!(list.contains(" days ago"), "{list}");
    assert!(!list.contains("day unknown"), "{list}");

    // A section added is of today, and those it pushes down are not.
    edit(
        "План.md#Блок «Ядро»",
        "## Блок «Ядро»",
        "## Блок «Ядро»\n\nПервое.\n\n## Новый раздел\n\nЕго текст.",
    );
    assert_eq!(moved_from(LONG_AGO, data), ["План.md#Блок «Ядро»", "План.md#Новый раздел"]);
    age(data);
    output(data, &["doc", "remove", "sample", "План.md#Новый раздел"]);
    assert_eq!(moved_from(LONG_AGO, data), Vec::<String>::new(), "a piece taken out dated its neighbours");

    // An edit made in the file is dated by the import that finds it.
    output(data, &["export", "sample"]);
    let plan = read(&hub, "План.md");
    std::fs::write(hub.join("План.md"), plan.replace("Что видно снаружи.", "Что видно изнутри.")).unwrap();
    output(data, &["import", "sample"]);
    assert_eq!(moved_from(LONG_AGO, data), ["План.md#Блок «Наружу»"]);
}

/// The questions and the state lines stand in the prose and are the
/// record's. A question answered is no change to the words around it; a
/// state line written is one to the block, which is made of such lines.
#[test]
fn the_lists_date_a_piece_only_when_it_shows_them() {
    let (data, hub) = setup();
    let data = data.path();
    age(data);
    let id = json(data, &["inbox"])["waiting"][0]["id"].as_i64().unwrap().to_string();
    output(data, &["resolve", &id, "Гекс."]);
    // Read back, the file has another list under that heading than the copy
    // the record holds.
    read_back(data, &hub, "План.md");
    assert_eq!(
        moved_from(LONG_AGO, data),
        Vec::<String>::new(),
        "an answer dated the words around the question"
    );

    output(data, &["note", "sample", "--kind", "state", "четвёртое"]);
    assert_eq!(moved_from(LONG_AGO, data), ["README.md#Состояние"]);
    age(data);
    read_back(data, &hub, "README.md");
    assert_eq!(moved_from(LONG_AGO, data), Vec::<String>::new(), "a line read back dated the block again");

    // A line corrected in the file changes the block and nothing else.
    let readme = read(&hub, "README.md");
    std::fs::write(hub.join("README.md"), readme.replace("второе", "второе, исправленное")).unwrap();
    output(data, &["import", "sample"]);
    assert_eq!(moved_from(LONG_AGO, data), ["README.md#Состояние"]);
}

/// Exports the hub and has an import read one file of it whole.
fn read_back(data: &Path, hub: &Path, name: &str) {
    output(data, &["export", "sample"]);
    let text = read(hub, name);
    std::fs::write(hub.join(name), text.replacen("-->", "--> ", 1)).unwrap();
    let report = json(data, &["import", "sample"]);
    assert!(!report["untouched"].to_string().contains(name), "{name} was not read again: {report}");
}

/// What a record held before it kept the day has none: the day of the
/// migration is not the day anybody wrote it.
#[test]
fn prose_from_an_older_record_says_its_day_is_unknown() {
    let data = tempfile::tempdir().unwrap();
    rigger(data.path()).arg("init").assert().success();
    let root = data.path().join("sample");
    std::fs::create_dir_all(&root).unwrap();
    let schema = old_record::before("ALTER TABLE hub_prose ADD COLUMN updated_at");
    let record = old_record::at(&old_record::path(data.path()), schema);
    record
        .execute(
            "INSERT INTO projects (id, name, path, created_at) VALUES (1, 'sample', ?1, '2026-09-01T00:00:00Z')",
            [root.to_str().unwrap()],
        )
        .unwrap();
    record
        .execute(
            "INSERT INTO hub_prose (project_id, file, position, heading, body, gap_after) VALUES (1, 'План.md', 0, '# План', 'Одна тема.', 1)",
            [],
        )
        .unwrap();
    drop(record);

    assert_eq!(days(data.path())["План.md"], None);
    let list = output(data.path(), &["doc", "list", "sample"]);
    assert!(list.contains("day unknown  План.md"), "{list}");
    // Its next change is known.
    output(data.path(), &["doc", "edit", "sample", "План.md", "--body", "# План\n\nДве темы."]);
    assert!(days(data.path())["План.md"].is_some());
}
