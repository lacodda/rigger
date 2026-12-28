use super::diary::{journal, parse_decisions, parse_diary, parse_state};
use super::files::{path_slug, unique_slug};
use super::lines::leading_version;
use super::plan::parse_stages;
use super::prose::parse_prose;
use super::waiting::parse_questions;
use super::{Condition, Stage, Task, read};

#[test]
fn a_version_heading_starts_a_stage_at_any_level() {
    let stages = parse_stages("# Plan\n### v0.4.0 · Title\n- [ ] one\n## v0.5.0 · Next\n- [x] two\n");
    assert_eq!(stages.len(), 2);
    assert_eq!(stages[0].version, "v0.4.0");
    assert_eq!(stages[0].title.as_deref(), Some("Title"));
    assert_eq!(
        stages[0].tasks,
        vec![Task {
            title: "one".into(),
            done: false,
            theme: None
        }]
    );
    assert_eq!(
        stages[1].tasks,
        vec![Task {
            title: "two".into(),
            done: true,
            theme: None
        }]
    );
}

/// A quoted line and a numbered list of boxes open a milestone, and are
/// prose in a stage that is none.
#[test]
fn a_milestone_opens_with_its_promise_and_its_conditions() {
    let body = "\n> One window.\n\n1. [ ] It opens\n2. [x] It closes\n\nSaid by hand.\n\n- [ ] one\n1. [ ] not a condition\n";
    let stages = parse_stages(&format!("## v2.0.0 · A\n{body}## v2.1.0 · B\n{body}"));
    assert_eq!(stages[0].promise.as_deref(), Some("One window."));
    let condition = |text: &str, met: bool| Condition { text: text.into(), met };
    assert_eq!(stages[0].conditions, [condition("It opens", false), condition("It closes", true)]);
    assert_eq!(stages[0].notes, "Said by hand.");
    assert_eq!(stages[0].tasks.len(), 1);
    assert_eq!((stages[1].promise.as_deref(), stages[1].conditions.len()), (None, 0));
    assert!(stages[1].notes.starts_with("> One window.\n\n1. [ ] It opens"), "{}", stages[1].notes);
    // A quotation of several lines is not a promise.
    let quoted = parse_stages("## v2.0.0 · A\n\n> One.\n> Two.\n");
    assert_eq!((quoted[0].promise.as_deref(), quoted[0].notes.as_str()), (None, "> One.\n> Two."));
}

/// Bold text is a theme when tasks are indented beneath it, and otherwise
/// what it always was.
#[test]
fn a_bold_line_with_tasks_beneath_it_is_a_theme() {
    let plan =
        "## v0.1.0 · A\n- **Read**\n  - [ ] one\n    - [ ] deeper\n- [ ] two\n- **Read** more\n  - [ ] three\n- **Alone**\n## v0.2.0 · B\n  - [ ] four\n";
    let stages = parse_stages(plan);
    let read = |stage: &Stage| -> Vec<(String, Option<String>)> { stage.tasks.iter().map(|t| (t.title.clone(), t.theme.clone())).collect() };
    let under = |title: &str, theme: Option<&str>| (title.to_string(), theme.map(str::to_string));
    assert_eq!(
        read(&stages[0]),
        [
            under("one", Some("Read")),
            under("deeper", Some("Read")),
            under("two", None),
            under("three", None)
        ]
    );
    assert_eq!(read(&stages[1]), [under("four", None)]);
}

#[test]
fn a_heading_at_or_above_the_stage_level_ends_it() {
    // The backlog list must not become tasks of the last stage.
    let stages = parse_stages("## v0.1.0 · A\n- [ ] real\n## Бэклог без версии\n- [ ] someday\n");
    assert_eq!(stages.len(), 1);
    assert_eq!(stages[0].tasks.len(), 1);
}

#[test]
fn a_deeper_heading_does_not_end_a_stage() {
    let stages = parse_stages("## v0.1.0 · A\n- [ ] before\n### Подробности\n- [ ] after\n");
    assert_eq!(stages[0].tasks.len(), 2);
}

#[test]
fn the_release_note_is_not_part_of_the_title() {
    let stages = parse_stages("## v0.2.0 · Три формы и лесенка — выпущена 2026-09-03\n");
    assert_eq!(stages[0].title.as_deref(), Some("Три формы и лесенка"));
    assert_eq!(stages[0].shipped_on.as_deref(), Some("2026-09-03"));
}

#[test]
fn every_wording_of_a_closed_stage_yields_its_date() {
    for head in [
        "## v1.0.0 · A — закрыт 2026-08-12",
        "## v1.0.0 · A — выпущен 2026-08-12",
        "## v1.0.0 · A — выпущена 2026-08-12",
        "## v1.0.0 · A — 2026-08-12",
        "## v1.0.0 · A — 12.08.2026",
    ] {
        let stages = parse_stages(head);
        assert_eq!(stages[0].shipped_on.as_deref(), Some("2026-08-12"), "{head}");
    }
}

#[test]
fn a_stage_takes_the_number_it_shipped_as() {
    // Some number stages and releases apart; git will carry the release.
    let stages = parse_stages("## v1.9 · Очередь и backfill — закрыт 2026-09-03, выпущен **v1.9.0**\n");
    assert_eq!(stages[0].version, "v1.9.0");
    assert_eq!(stages[0].title.as_deref(), Some("Очередь и backfill"));
    assert_eq!(stages[0].shipped_on.as_deref(), Some("2026-09-03"));
}

#[test]
fn a_version_is_read_without_the_sentence_around_it() {
    let stages = parse_stages("## v0.11.0 · Charts — выпущен 2026-08-27 (как v0.11.2)\n");
    assert_eq!(stages[0].version, "v0.11.2");
    for head in ["v0.4.0: Charts", "v0.4.0, Charts", "v0.4.0. Charts", "v0.4.0) Charts"] {
        assert_eq!(leading_version(head), Some("v0.4.0"), "{head}");
    }
}

#[test]
fn a_stage_without_a_separate_release_keeps_its_own_number() {
    let stages = parse_stages("## v0.2.0 · Три формы — выпущена 2026-09-03\n");
    assert_eq!(stages[0].version, "v0.2.0");
}

#[test]
fn an_open_stage_has_no_date() {
    let stages = parse_stages("## v0.9.0 · Inbox and digest\n- [ ] a\n");
    assert_eq!(stages[0].shipped_on, None);
}

#[test]
fn headings_without_a_version_are_not_stages() {
    // A hub that numbers its sessions, S118, has no versions at all.
    let stages = parse_stages("## S118 · Транскрипт (2026-08-06)\n- [ ] a\n## Блок «Читаю»\n");
    assert!(stages.is_empty());
}

/// By its numbers `v2.0.0-alpha.1` is `v2.0.0`: a changelog that wrote the
/// early build up closed the milestone.
#[test]
fn an_early_build_is_not_a_stage() {
    assert_eq!(leading_version("v2.0.0-alpha.1 - out 2026-12-27"), None);
    assert_eq!(leading_version("v2.0.0 · The window"), Some("v2.0.0"));
    assert_eq!(leading_version("v0.19.0+ · Two releases"), Some("v0.19.0+"));
}

#[test]
fn a_bare_major_in_prose_is_not_a_version() {
    assert_eq!(leading_version("v2 is the goal"), None);
    assert_eq!(leading_version("v0.4.0 · Title"), Some("v0.4.0"));
}

#[test]
fn questions_are_read_until_the_next_heading() {
    let text = "# План\n\n## Ждёт решения владельца\n\n1. First thing.\n- Second thing.\n\n## Мажорная карта\n\n- not a question\n";
    assert_eq!(parse_questions(text), vec!["First thing.", "Second thing."]);
}

#[test]
fn the_placeholder_is_not_a_question() {
    assert!(parse_questions("## Ждёт решения владельца\n\n- (пусто)\n").is_empty());
}

#[test]
fn decisions_keep_their_prose() {
    let text = "# Журнал решений\n\n---\n\n## 2026-09-03 · Что на экране, то и оценивается\n\nBody line one.\n\nBody line two.\n\n## 2026-09-02 · Основание\n\nOnly line.\n";
    let decisions = parse_decisions(text);
    assert_eq!(decisions.len(), 2);
    assert_eq!(decisions[0].date, "2026-09-03");
    assert_eq!(decisions[0].title, "Что на экране, то и оценивается");
    assert_eq!(decisions[0].body, "Body line one.\n\nBody line two.");
    assert_eq!(decisions[1].body, "Only line.");
}

#[test]
fn an_undated_heading_is_not_a_decision() {
    assert!(parse_decisions("## Журнал\n\nprose\n").is_empty());
}

/// A journal that opens with a section of its own keeps it: the preamble
/// runs to the first dated heading, not to the first `## `, which left
/// what stood between them in neither half.
#[test]
fn a_journal_section_before_the_first_entry_is_part_of_the_preamble() {
    let text = "# Решения\n\nКак ведётся.\n\n## Как писать\n\nКоротко.\n\n## 2026-09-01 · Первое\n\nТело.\n";
    let journal = journal(text);
    assert!(journal.preamble.contains("Как ведётся."), "{}", journal.preamble);
    assert!(journal.preamble.contains("## Как писать\n\nКоротко."), "{}", journal.preamble);
    assert!(!journal.preamble.contains("Тело."), "{}", journal.preamble);
    assert_eq!(journal.decisions.len(), 1);
    assert_eq!(journal.decisions[0].event_body(), "Первое\n\nТело.");
}

/// Inside an entry, a heading with no date is the entry's own. It used
/// to end the entry, and the next dated heading wrote what stood under
/// it over the first entry's body: the first entry's words were lost.
#[test]
fn an_undated_heading_inside_an_entry_belongs_to_it() {
    let text = "## 2026-09-01 · First\n\nfirst words\n\n### Details\n\nmore words\n\n## 2026-09-02 · Second\n\nsecond words\n";
    let decisions = parse_decisions(text);
    assert_eq!(decisions.len(), 2, "{decisions:?}");
    assert!(decisions[0].body.contains("first words"), "{:?}", decisions[0].body);
    assert!(decisions[0].body.contains("### Details"), "{:?}", decisions[0].body);
    assert!(decisions[0].body.contains("more words"), "{:?}", decisions[0].body);
    assert_eq!(decisions[1].body, "second words");
}

/// A stage is settled twice - by the block heading that closes it and
/// by the next stage's heading - so an unconditional hand-over let the
/// second, empty one wipe what the first had stored. That lost the
/// closing line of the last stage of every block in a real plan.
#[test]
fn a_stage_keeps_the_prose_that_followed_its_tasks() {
    let text = "# План

# Блок A

## v0.1.0 · One

- [ ] task one

**Результат:** первое.

                    # Блок B

## v0.2.0 · Two

- [ ] task two

**Результат:** второе.
";
    let stages = parse_stages(text);
    assert_eq!(stages.len(), 2);
    // Both, not just the last: the first is the one the defect ate.
    // It followed the tasks, so it is the closing half - an export
    // reading the opening half would move it above its own list.
    assert!(stages[0].notes_after.contains("первое"), "{:?}", stages[0]);
    assert!(stages[1].notes_after.contains("второе"), "{:?}", stages[1]);
    assert!(stages[0].notes.is_empty() && stages[1].notes.is_empty(), "nothing opened either stage");
}

/// Stages of one block are told apart by their rank. `after_prose`
/// names the block, and a changelog is one block holding all of them,
/// so without a rank an export could only fall back on the order the
/// rows came out of the table - and wrote one hub's changelog
/// oldest-first.
#[test]
fn stages_of_one_block_keep_the_order_they_were_written_in() {
    let text = "# Изменения\n\n## v2.2.0 · Third\n\n## v2.1.0 · Second\n\n## v2.0.0 · First\n";
    let stages = parse_stages(text);
    let order: Vec<&str> = stages.iter().map(|s| s.version.as_str()).collect();
    assert_eq!(order, ["v2.2.0", "v2.1.0", "v2.0.0"]);
    // All three follow the same single run, so the rank is what tells
    // them apart.
    assert!(stages.iter().all(|s| s.after_prose == stages[0].after_prose), "one block");
    assert_eq!(stages.iter().map(|s| s.rank).collect::<Vec<_>>(), [0, 1, 2]);
}

/// The blank lines after the rule between two entries are part of the
/// separator, and a diary chooses how many. One hub writes one after
/// most of its rules and two after four of them; another writes none.
/// Writing one for everybody moved every line below the first entry
/// that disagreed.
#[test]
fn the_gap_after_a_rule_is_the_one_the_diary_wrote() {
    let diary = |gap: &str| {
        let text = format!("# Дневник\n\n## 2026-09-05 · Later\n\nЧто делали.\n\n---\n{gap}## 2026-09-04 · Earlier\n\nРаньше.\n");
        parse_diary(&text)
    };
    let one = diary("\n");
    assert!(one[0].followed_by_rule, "the rule is the separator, not the body");
    assert_eq!(one[0].gap_after, 1);
    assert_eq!(diary("\n\n")[0].gap_after, 2);
    assert_eq!(diary("")[0].gap_after, 0);
    // And the rule never lands in what was written.
    assert!(!one[0].body.contains("---"), "{:?}", one[0].body);
}

/// The blank lines a hub leaves after a stage are the hub's own. One
/// changelog of this line puts the next heading straight under the
/// rule and another leaves two blank lines; writing one for everybody
/// moved every line below the first stage that disagreed.
#[test]
fn a_stage_keeps_the_gap_its_hub_left_after_it() {
    let stage = |gap: &str| {
        let text = format!("# Изменения\n\n## v0.2.0 · Second\n\nПро второй.\n\n---\n{gap}## v0.1.0 · First\n\nПро первый.\n");
        parse_stages(&text)
    };
    assert_eq!(stage("\n")[0].gap_after, 1);
    assert_eq!(stage("\n\n")[0].gap_after, 2);
    assert_eq!(stage("")[0].gap_after, 0);
    // The rule belongs to the prose it was written under, not to the
    // stage that follows it.
    assert!(stage("\n")[0].notes.ends_with("---"), "{:?}", stage("\n")[0].notes);
}

/// A version written up twice in one file is said out loud. The record
/// holds one row per version, so an export can only write one of the
/// two entries back, and silently dropping the other would look like a
/// defect of the export rather than a hub to mend.
#[test]
fn a_version_written_up_twice_is_warned_about() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("План.md"), "# План\n").unwrap();
    std::fs::write(
        dir.path().join("Изменения.md"),
        "# Изменения\n\n## v0.1.0 · First — выпущен 2026-08-14\n\nОдин рассказ.\n\n## v0.1.0 · First — выпущен 2026-08-14\n\nДругой рассказ.\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("Дневник.md"), "# Дневник\n").unwrap();
    let hub = read(dir.path()).unwrap();
    assert!(
        hub.warnings.iter().any(|w| w.contains("v0.1.0") && w.contains("more than once")),
        "{:?}",
        hub.warnings
    );
}

/// And a hub that writes each version once is not nagged.
#[test]
fn versions_written_once_raise_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("План.md"), "# План\n").unwrap();
    std::fs::write(
        dir.path().join("Изменения.md"),
        "# Изменения\n\n## v0.2.0 · Second — выпущен 2026-08-15\n\nПро второй.\n\n## v0.1.0 · First — выпущен 2026-08-14\n\nПро первый.\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("Дневник.md"), "# Дневник\n").unwrap();
    let hub = read(dir.path()).unwrap();
    assert!(!hub.warnings.iter().any(|w| w.contains("more than once")), "{:?}", hub.warnings);
}

/// A heading deeper than the stage's own belongs to the stage. One
/// changelog of this line closes a stage with `### Патч v0.24.1` and
/// the account of that patch beneath it: skipping the line lost the
/// heading, and keeping it in both the stage and a run of prose made
/// the export print the whole account twice.
#[test]
fn a_heading_inside_a_stage_belongs_to_the_stage() {
    let text = "# Изменения\n\n## v0.2.0 · Second\n\nПро второй.\n\n### Патч v0.2.1\n\nПро патч.\n\n## v0.1.0 · First\n\nПро первый.\n";
    let stages = parse_stages(text);
    assert_eq!(stages.len(), 2, "the deeper heading is not a stage of its own");
    assert!(stages[0].notes.contains("### Патч v0.2.1"), "the heading is kept: {:?}", stages[0].notes);
    assert!(stages[0].notes.contains("Про патч."), "and so is what it introduced");
    // And no run of prose holds it as well, or the export writes it
    // once for the stage and once for the run.
    let runs = parse_prose(text, "Изменения.md");
    assert!(
        !runs
            .iter()
            .any(|r| r.heading.as_deref().is_some_and(|h| h.contains("Патч")) || r.body.contains("Про патч.")),
        "{runs:?}"
    );
}

/// A date is not an order. Several sittings share a day - one diary of
/// this line writes three on one date - so entries carry the place
/// they had, and ordering by date alone moved one past its neighbour.
#[test]
fn diary_entries_keep_the_place_they_had() {
    let text =
        "# Дневник\n\n## 2026-08-31 (2) · Later that day\n\nПотом.\n\n## 2026-08-31 · Earlier\n\nСначала.\n\n## 2026-08-30 · The day before\n\nНакануне.\n";
    let entries = parse_diary(text);
    assert_eq!(entries.iter().map(|e| e.rank).collect::<Vec<_>>(), [0, 1, 2]);
    // The two that share a day are told apart by rank alone.
    assert_eq!(entries[0].date, entries[1].date);
    assert!(entries[0].heading.as_deref().is_some_and(|h| h.contains("(2)")), "{:?}", entries[0].heading);
}

/// The state block is a list of dated lines, and a bold opening is not
/// a date. Two hubs of this line open a line with a bold sentence, and
/// reading that as a stamp put an em dash into the middle of it.
#[test]
fn a_bold_sentence_is_not_the_date_of_a_state_line() {
    let text = "# Хаб\n\n## Состояние\n\n- **2026-09-05 (ночь)** — что-то случилось\n- **Кода пока нет намеренно.** Хаб заведён авансом.\n- Основание — см. Изменения.\n";
    let state = parse_state(text);
    assert_eq!(state.len(), 3);
    assert_eq!(state[0].stamp.as_deref(), Some("2026-09-05 (ночь)"));
    assert_eq!(state[0].body, "что-то случилось");
    // The bold sentence stays part of what was written.
    assert_eq!(state[1].stamp, None);
    assert_eq!(state[1].body, "**Кода пока нет намеренно.** Хаб заведён авансом.");
    // And a line with no date at all survives.
    assert_eq!(state[2].stamp, None);
}

/// Each state line keeps the blank lines that followed it. One hub of
/// this line spaces its newest entries and packs the rest, so a single
/// flag for the list cannot hold it.
#[test]
fn a_state_line_keeps_the_gap_that_followed_it() {
    let text = "## Состояние\n\n- **2026-09-05** — новее\n\n- **2026-09-04** — старее\n- **2026-09-03** — ещё старее\n";
    let state = parse_state(text);
    assert_eq!(state.iter().map(|l| l.gap_after).collect::<Vec<_>>(), [1, 0, 0]);
}

/// A `#` inside a fenced block is a shell comment. One README writes
/// one inside a fence, and reading it as a heading ended the run of
/// prose there - losing that line and the fence that closed it.
#[test]
fn a_hash_inside_a_fence_is_not_a_heading() {
    let text = "# Хаб\n\n## Запуск\n\n```\ncargo build\n# и потом\n```\n\nПосле блока.\n";
    let runs = parse_prose(text, "README.md");
    let all: String = runs.iter().map(|r| r.body.as_str()).collect::<Vec<_>>().join("\n");
    assert!(all.contains("# и потом"), "the comment is kept: {all:?}");
    assert!(all.contains("cargo build"), "{all:?}");
    // And the fence did not start a heading of its own.
    assert!(!runs.iter().any(|r| r.heading.as_deref() == Some("# и потом")), "{runs:?}");
}

/// A text of no kind is addressed by its path, in whatever script the
/// path is written: every such file of this line is named in Russian,
/// and the ASCII slug gave them no address at all.
#[test]
fn a_path_makes_an_address_in_any_script() {
    assert_eq!(path_slug("Макет веб-морды.md"), "макет-веб-морды");
    assert_eq!(path_slug("Сиды-данные/README.md"), "сиды-данные-readme");
    let mut seen = vec!["vision".to_string()];
    assert_eq!(unique_slug("vision".into(), "other", &mut seen), "vision-2");
    assert_eq!(unique_slug(String::new(), "other", &mut seen), "other");
    assert_eq!(unique_slug(String::new(), "other", &mut seen), "other-2");
}

#[test]
fn a_missing_file_is_a_warning_not_a_failure() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("План.md"), "## v0.1.0 · A\n- [ ] task\n").unwrap();
    let hub = read(dir.path()).unwrap();
    assert_eq!(hub.open_stages.len(), 1);
    // Named rather than counted: a count says nothing about which file
    // the reader failed to find, and this test exists to prove the
    // reader reports rather than fails.
    let missing: Vec<&str> = ["Изменения.md", "Решения.md", "Дневник.md"]
        .into_iter()
        .filter(|name| !hub.warnings.iter().any(|w| w.contains(name)))
        .collect();
    assert!(missing.is_empty(), "not warned about: {missing:?} in {:?}", hub.warnings);
    assert!(!hub.warnings.iter().any(|w| w.contains("План.md")), "{:?}", hub.warnings);
}
