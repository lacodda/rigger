//! The two screens the owner reads, rather than the assistant.
//!
//! Everything before this release was a door for the assistant: a packet, a
//! protocol, a search. This is the first pair of commands meant for the
//! person who has to decide things - and the thing they most need is not
//! more detail but less of it.
//!
//! `inbox` is the queue of questions waiting for an answer, gathered from
//! every project at once. It exists because the questions were never in one
//! place: twenty-two of them sat in nine separate hubs, and three projects
//! turned out to be asking the same thing without knowing it.
//!
//! `digest` is the other direction - what moved, in five lines.

use serde::Serialize;

use crate::commands::plural;
use crate::db::{DigestFacts, Waiting};

/// A group of questions that appear to ask the same thing.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Shared {
    pub subject: String,
    pub projects: Vec<String>,
}

/// What waits, as a list shows it and as it is read once opened.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Said {
    pub subject: String,
    /// The rest of the text; empty when the subject is all there is.
    pub detail: String,
}

impl Said {
    /// Told from the text alone. These are written as `**Subject.** Then the
    /// detail`, so a bold opening is the subject and the rest is argument;
    /// without one it is the first sentence.
    pub fn of(body: &str) -> Said {
        let text = body.trim();
        // Hubs mark a waiting question with a checkbox or a status glyph before
        // the heading; neither is part of what the question is about.
        // An opening bracket is kept: stripping every non-alphanumeric leader
        // turned `(пусто) — ...` into `пусто) — ...`, an orphaned bracket that
        // sat in the owner's inbox looking like a corrupted record.
        let text = text
            .trim_start_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '*' | '`' | '(' | '«' | '"'))
            .trim_start_matches("[ ]")
            .trim_start_matches("[x]")
            .trim_start();
        let first = text.lines().next().unwrap_or("").trim_end();

        // `**Subject**` or `**Subject:**` - take what is between the markers.
        if let Some(rest) = first.strip_prefix("**")
            && let Some(end) = rest.find("**")
        {
            let heading = tidy(&rest[..end]);
            if !heading.is_empty() {
                return Said::new(heading, &text[end + 4..]);
            }
        }
        let end = subject_end(first);
        match tidy(&first[..end]) {
            "" => Said::new(tidy(first), &text[first.len()..]),
            subject => Said::new(subject, &text[end..]),
        }
    }

    fn new(subject: &str, rest: &str) -> Said {
        Said {
            subject: subject.to_string(),
            detail: rest
                .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ':' | ',' | '—'))
                .trim_start_matches("- ")
                .trim_end()
                .to_string(),
        }
    }
}

/// A heading without the mark it ends in.
fn tidy(heading: &str) -> &str {
    heading.trim().trim_end_matches([':', '.', ',', '—', '-']).trim()
}

/// How long a first sentence can be and still be read whole in a list.
const SUBJECT_CHARS: usize = 100;

/// Where the subject ends in a line without a heading: with its first
/// sentence, or, when that is too long for a list, at the colon or the dash
/// inside it.
///
/// Counted in characters, because these are written in Russian as often as
/// English and a byte index lands inside a dash - which is how this panicked
/// the first time it met a real hub. A dot is only an end when a space
/// follows: `crates.io` and `v0.9.0` are not sentences ending mid-word.
fn subject_end(line: &str) -> usize {
    let mut turn = None;
    let mut chars = line.char_indices().enumerate().peekable();
    while let Some((count, (at, c))) = chars.next() {
        if count > SUBJECT_CHARS
            && let Some(turn) = turn
        {
            return turn;
        }
        let next = chars.peek().map(|(_, (_, c))| *c);
        let closes = next.is_none_or(char::is_whitespace);
        match c {
            '?' | '!' => return at + c.len_utf8(),
            '.' if closes => return at,
            ':' | '—' if closes && at > 0 => turn = turn.or(Some(at)),
            _ => {}
        }
    }
    line.len()
}

/// The heading of a question, which is what identifies it in a list.
pub fn subject(body: &str) -> String {
    Said::of(body).subject
}

/// Questions that several projects are asking in the same words.
///
/// Grouped by the subject line rather than by meaning: rigger does not guess
/// what two questions have in common, it notices that they are spelt alike.
/// That is enough for the case this exists for - the same question copied
/// into several hubs, which is how three projects came to be waiting on one
/// answer about the release calendar.
pub fn shared_subjects(waiting: &[Waiting]) -> Vec<Shared> {
    // Matched on a normalised key, but shown as a person wrote it: hubs
    // differ in case and punctuation, and the reader wants the wording.
    let mut groups: Vec<(String, String, Vec<String>)> = Vec::new();
    for question in waiting {
        let shown = subject(&question.body);
        let key = normalise(&shown);
        if key.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(k, _, _)| *k == key) {
            Some((_, _, projects)) => {
                if !projects.iter().any(|name| name == question.whose()) {
                    projects.push(question.whose().to_string());
                }
            }
            None => groups.push((key, shown, vec![question.whose().to_string()])),
        }
    }

    let mut shared: Vec<Shared> = groups
        .into_iter()
        .filter(|(_, _, projects)| projects.len() > 1)
        .map(|(_, subject, projects)| Shared { subject, projects })
        .collect();
    // Most-shared first: one answer that settles four projects is worth
    // seeing before one that settles two.
    shared.sort_by(|a, b| b.projects.len().cmp(&a.projects.len()).then(a.subject.cmp(&b.subject)));
    shared
}

/// A subject reduced to what two spellings of one question share: case and
/// surrounding punctuation differ between hubs, the words do not.
fn normalise(subject: &str) -> String {
    subject
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The name of a stage, without the asides a hub carries.
///
/// A plan heading often trails a parenthetical - `*(deferred from v0.13.0,
/// owner's decision 02.09)*` - which is worth keeping in the hub and is pure
/// noise in a five-line digest.
pub fn stage_name(stage: &str) -> String {
    let cut = stage.find(" *(").or_else(|| stage.find(" (")).unwrap_or(stage.len());
    let name = stage[..cut].trim().trim_end_matches(['*', '—', '-', ',']).trim();
    if name.is_empty() { stage.trim().to_string() } else { name.to_string() }
}

/// The five lines of a digest for one project.
///
/// Five is the whole point: the owner reads this across a line of projects,
/// and a paragraph each would be the hub all over again. What shipped, what
/// was decided, what was learnt, what waits, what is next.
pub fn digest_lines(facts: &DigestFacts, next_stage: Option<&str>, quiet_days: Option<i64>) -> Vec<String> {
    let mut lines = Vec::new();

    if !facts.shipped.is_empty() {
        lines.push(match facts.shipped.len() {
            1 => format!("shipped {}", facts.shipped[0]),
            _ => format!(
                "shipped {} — {} ({} releases)",
                facts.shipped.first().map(String::as_str).unwrap_or(""),
                facts.shipped.last().map(String::as_str).unwrap_or(""),
                facts.shipped.len()
            ),
        });
    }

    let mut recorded = Vec::new();
    if facts.decisions > 0 {
        recorded.push(plural(facts.decisions as usize, "decision", "decisions"));
    }
    if facts.findings > 0 {
        recorded.push(plural(facts.findings as usize, "finding", "findings"));
    }
    if facts.changes > 0 {
        recorded.push(plural(facts.changes as usize, "change", "changes"));
    }
    if !recorded.is_empty() {
        lines.push(format!("recorded {}", recorded.join(", ")));
    }

    if facts.waiting > 0 {
        lines.push(format!("waiting on you: {}", plural(facts.waiting as usize, "question", "questions")));
    }

    if let Some(stage) = next_stage {
        lines.push(format!("next: {}", stage_name(stage)));
    }

    // Silence is a fact too, and the one most worth seeing: a project nobody
    // has touched in a fortnight is not the same as one shipped yesterday.
    if lines.is_empty()
        && let Some(days) = quiet_days
    {
        // Reached only when nothing else had anything to say,
        // included - a project raising one is never merely quiet.
        lines.push(match days {
            0 => "nothing recorded, though something happened today".to_string(),
            1 => "nothing this week; last touched yesterday".to_string(),
            n => format!("nothing this week; last touched {n} days ago"),
        });
    }
    lines
}

/// What is written into a note between marks of its own.
///
/// HTML comments, so a markdown viewer shows nothing of them. They are what
/// makes writing a block a second time a replacement rather than a second
/// copy: a daily note the owner also writes in is not rigger's file, and only
/// the block between the marks is.
#[derive(Debug, Clone, Copy)]
pub enum Block {
    Digest,
    Inbox,
}

impl Block {
    fn marks(self) -> (&'static str, &'static str) {
        match self {
            Block::Digest => ("<!-- rigger digest -->", "<!-- /rigger digest -->"),
            Block::Inbox => ("<!-- rigger inbox -->", "<!-- /rigger inbox -->"),
        }
    }

    fn around(self, text: &str) -> String {
        let (start, end) = self.marks();
        format!("{start}\n{}\n{end}\n", text.trim_end())
    }
}

/// The digest as a markdown block for a note.
pub fn digest_markdown(since: &str, listed: &[(String, Vec<String>)], quiet: &[String]) -> String {
    let mut out = format!("## rigger · since {since}\n\n");
    if listed.is_empty() {
        out.push_str("Nothing moved.\n");
    }
    for (name, lines) in listed {
        out.push_str(&format!("**{name}**\n"));
        for line in lines {
            out.push_str(&format!("- {line}\n"));
        }
        out.push('\n');
    }
    if !quiet.is_empty() {
        out.push_str(&format!("Quiet: {}\n", quiet.join(", ")));
    }
    Block::Digest.around(&out)
}

/// The questions whole, as a markdown block for a note: what is read where the
/// record is not.
pub fn questions_markdown(title: &str, waiting: &[Waiting]) -> String {
    let mut out = format!("## {title}\n");
    for question in waiting {
        out.push_str(&format!(
            "\n### [{}] {} · {}\n\n{}\n",
            question.id,
            question.whose(),
            question.date,
            question.body
        ));
        for line in crate::commands::ask::ask_lines(&question.ask) {
            out.push_str(&format!("\n{line}\n"));
        }
    }
    Block::Inbox.around(&out)
}

/// Puts a block into a note: in place of the one already there, or at the
/// end. The rest of the note is left exactly as it was - it is the owner's.
pub fn write_block(path: &std::path::Path, of: Block, block: &str) -> anyhow::Result<crate::db::Change> {
    use anyhow::Context;
    let (start_mark, end_mark) = of.marks();
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let (text, change) = match existing {
        None => (block.to_string(), crate::db::Change::Added),
        Some(text) => match (text.find(start_mark), text.find(end_mark)) {
            (Some(start), Some(end)) if end > start => {
                let after = end + end_mark.len();
                let rest = text[after..]
                    .strip_prefix("\r\n")
                    .or_else(|| text[after..].strip_prefix('\n'))
                    .unwrap_or(&text[after..]);
                let replaced = format!("{}{block}{rest}", &text[..start]);
                let change = if replaced == text {
                    crate::db::Change::Unchanged
                } else {
                    crate::db::Change::Updated
                };
                (replaced, change)
            }
            _ => {
                let gap = match text.is_empty() || text.ends_with("\n\n") {
                    true => "",
                    false if text.ends_with('\n') => "\n",
                    false => "\n\n",
                };
                (format!("{text}{gap}{block}"), crate::db::Change::Added)
            }
        },
    };
    if change != crate::db::Change::Unchanged {
        std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(change)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting(project: &str, body: &str) -> Waiting {
        Waiting {
            card: None,
            project: project.into(),
            id: 1,
            date: "2026-09-04".into(),
            body: body.into(),
            due: None,
            overdue: false,
            ask: Default::default(),
            url: None,
            said: Said::of(body),
        }
    }

    #[test]
    fn a_bold_heading_is_the_subject() {
        assert_eq!(subject("**Место в календаре:** ярус не назначен."), "Место в календаре");
        assert_eq!(subject("**Social preview** - upload it by hand."), "Social preview");
    }

    #[test]
    fn a_question_without_a_heading_still_has_a_subject() {
        assert_eq!(subject("Which tier is this project? It matters for the rhythm."), "Which tier is this project?");
        assert_eq!(subject("Pick the release day"), "Pick the release day");
    }

    #[test]
    fn a_first_sentence_is_read_whole_until_it_is_too_long_for_a_list() {
        let short = "Voice notes: what should write them down? Two ways are free.";
        assert_eq!(subject(short), "Voice notes: what should write them down?");
        let long = format!(
            "Voice notes: {}. Two ways are free.",
            "what should write them down and where ".repeat(4).trim_end()
        );
        assert_eq!(subject(&long), "Voice notes");
        assert!(Said::of(&long).detail.starts_with("what should write them down"));
    }

    #[test]
    fn the_detail_is_all_the_subject_leaves() {
        let said = |body: &str| {
            let Said { subject, detail } = Said::of(body);
            (subject, detail)
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(said("**Social preview** - upload it by hand."), pair("Social preview", "upload it by hand."));
        assert_eq!(said("- [ ] **Ключ:** он нужен.\n\nИ второе."), pair("Ключ", "он нужен.\n\nИ второе."));
        assert_eq!(said("Which day? Any will do."), pair("Which day?", "Any will do."));
        assert_eq!(said("Pick the release day."), pair("Pick the release day", ""));
        assert_eq!(said("Pick the day\nand say why"), pair("Pick the day", "and say why"));
        assert_eq!(said(""), pair("", ""));
        // What is only marks is still shown as it stands.
        assert_eq!(said("**").0, "**");
    }

    #[test]
    fn a_leading_blank_line_does_not_swallow_the_subject() {
        assert_eq!(subject("\n\n**The subject.** Detail."), "The subject");
    }

    #[test]
    fn questions_spelt_alike_across_projects_are_grouped() {
        // The case this exists for: three hubs carrying one question about
        // the release calendar, and the owner answering it three times.
        let questions = vec![
            waiting("gadget", "**Место в производственном календаре:** ярус не назначен."),
            waiting("widget", "**Место в производственном календаре** — ярус B."),
            waiting("delta", "**Место в производственном календаре:** в какой ярус."),
            waiting("sample", "**Публичный анонс** — привязан к v1.0.0."),
        ];
        let shared = shared_subjects(&questions);
        assert_eq!(shared.len(), 1, "{shared:?}");
        assert_eq!(shared[0].projects.len(), 3);
        assert!(shared[0].projects.contains(&"widget".to_string()));
        // A question only one project asks is not a group.
        assert!(!shared.iter().any(|s| s.subject.contains("анонс")), "{shared:?}");
    }

    #[test]
    fn one_project_asking_twice_is_not_a_group() {
        // Grouping is about an answer that settles several projects at once;
        // two questions in one project are just two questions.
        let questions = vec![
            waiting("widget", "**The same subject.** First."),
            waiting("widget", "**The same subject.** Second."),
        ];
        assert!(shared_subjects(&questions).is_empty());
    }

    #[test]
    fn the_most_shared_question_comes_first() {
        let questions = vec![
            waiting("a", "**Two.** x"),
            waiting("b", "**Two.** x"),
            waiting("c", "**Three.** y"),
            waiting("d", "**Three.** y"),
            waiting("e", "**Three.** y"),
        ];
        let shared = shared_subjects(&questions);
        assert_eq!(shared[0].subject, "Three");
        assert_eq!(shared[0].projects.len(), 3);
    }

    fn facts(shipped: &[&str], decisions: u32, findings: u32, changes: u32, waiting: u32) -> DigestFacts {
        DigestFacts {
            shipped: shipped.iter().map(|s| s.to_string()).collect(),
            decisions,
            findings,
            changes,
            waiting,
        }
    }

    #[test]
    fn a_digest_is_five_lines_at_most() {
        // The threshold is the product: a paragraph each would be the hub
        // all over again, which is what the owner stopped reading.
        let busy = facts(&["v0.6.0", "v0.7.0", "v0.8.0"], 12, 9, 40, 3);
        let lines = digest_lines(&busy, Some("v0.9.0 · Inbox"), Some(0));
        assert!(lines.len() <= 5, "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains("3 releases")), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains("waiting on you: 3 questions")), "{lines:#?}");
    }

    #[test]
    fn a_stage_name_drops_the_hub_aside() {
        // Real headings carry them, and five lines have no room for one.
        assert_eq!(
            stage_name("v0.13.1 · MCP и Agent Skills *(отложено из v0.13.0, решение владельца 02.09)*"),
            "v0.13.1 · MCP и Agent Skills"
        );
        assert_eq!(stage_name("v0.9.0 · Inbox and digest"), "v0.9.0 · Inbox and digest");
        // A heading that is only an aside keeps something rather than nothing.
        assert!(!stage_name("*(pending)*").is_empty());
    }

    #[test]
    fn a_single_release_is_named_rather_than_counted() {
        let lines = digest_lines(&facts(&["v1.0.0"], 0, 0, 0, 0), None, Some(0));
        assert_eq!(lines[0], "shipped v1.0.0");
    }

    #[test]
    fn silence_is_reported_as_a_fact() {
        // A project nobody has touched in a fortnight is not the same as one
        // shipped yesterday, and an empty digest would read the same for both.
        let lines = digest_lines(&facts(&[], 0, 0, 0, 0), None, Some(14));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("14 days ago"), "{lines:?}");
    }

    #[test]
    fn counts_agree_with_their_nouns() {
        let lines = digest_lines(&facts(&[], 1, 0, 1, 1), None, None);
        assert!(lines.iter().any(|l| l.contains("1 decision, 1 change")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("1 question")), "{lines:?}");
    }
}
