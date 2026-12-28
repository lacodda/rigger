//! What a hub says day by day: the sittings, the decisions, and where the
//! project stands.

use super::files::decisions_preamble;
use super::lines::{heading, looks_like_a_date, trailing_date};
use super::{Decision, DiaryEntry, Journal, StateLine};

/// Reads a decisions journal the way an import reads it.
pub fn journal(text: &str) -> Journal {
    Journal {
        preamble: decisions_preamble(text),
        decisions: parse_decisions(text),
    }
}

/// The "Состояние" block of a README: one dated line per thing worth
/// telling, newest first.
///
/// Nineteen of the twenty hubs of this line write it as `- **date** — what
/// happened`; the twentieth writes prose under that heading, and prose is
/// not a line, so it yields none and the file stays handwritten.
pub fn parse_state(text: &str) -> Vec<StateLine> {
    let mut out: Vec<StateLine> = Vec::new();
    let mut inside = false;
    let mut blank = 0usize;
    for line in text.lines() {
        if let Some((_, head)) = heading(line) {
            inside = head.starts_with("Состояние");
            continue;
        }
        if !inside {
            continue;
        }
        // Blank lines belong to the item above them, and are only counted
        // once another item follows - the ones before the next heading
        // separate the block, not its entries.
        if line.trim().is_empty() {
            blank += 1;
            continue;
        }
        let Some(rest) = line.trim().strip_prefix("- ") else { continue };
        // `- **2026-09-05 (ночь)** — что случилось`, or a line with no date
        // at all, which one hub uses to close the block.
        let line = match rest.strip_prefix("**").and_then(|r| r.split_once("**")) {
            Some((stamp, body)) if looks_like_a_date(stamp) => StateLine {
                stamp: Some(stamp.trim().to_string()),
                body: body.trim_start().trim_start_matches(['—', '-', '–']).trim().to_string(),
                gap_after: 0,
            },
            _ => StateLine {
                stamp: None,
                body: rest.trim().to_string(),
                gap_after: 0,
            },
        };
        if line.body.is_empty() {
            continue;
        }
        if let Some(previous) = out.last_mut() {
            previous.gap_after = blank;
        }
        blank = 0;
        out.push(line);
    }
    out
}

/// The diary, newest entry first: `## 2026-09-05 · Title` and its prose.
pub fn parse_diary(text: &str) -> Vec<DiaryEntry> {
    let mut entries: Vec<DiaryEntry> = Vec::new();
    let mut body = String::new();
    for line in text.lines() {
        if let Some((depth, head)) = heading(line) {
            // Only the entry headings themselves start an entry; a deeper
            // heading inside one is part of what was written.
            if depth <= 2
                && let Some(date) = trailing_date(head)
            {
                if let Some(last) = entries.last_mut() {
                    settle_entry(last, &body);
                }
                body.clear();
                entries.push(DiaryEntry {
                    heading: Some(head.to_string()),
                    date,
                    body: String::new(),
                    followed_by_rule: false,
                    gap_after: 1,
                    rank: entries.len(),
                });
                continue;
            }
        }
        if !entries.is_empty() {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(last) = entries.last_mut() {
        settle_entry(last, &body);
    }
    entries
}

/// Hands a diary entry the lines written under it, and the separator that
/// followed them.
///
/// A rule between two entries belongs to neither: it separates them, and it
/// is kept off the body as a flag so the export can put it back where it
/// stood. The blank lines after that rule are part of the separator too,
/// and they have to be counted here, on the body as it was read - both
/// hand-overs trim it, and trimming is what destroys them.
fn settle_entry(entry: &mut DiaryEntry, body: &str) {
    let trimmed = body.trim();
    match trimmed.strip_suffix("---") {
        Some(rest) => {
            entry.body = rest.trim_end().to_string();
            entry.followed_by_rule = true;
            // What stood between the rule and whatever came next: the tail
            // the outer trim would have thrown away.
            let after = &body[body.rfind("---").map(|at| at + 3).unwrap_or(body.len())..];
            entry.gap_after = after.matches('\n').count().saturating_sub(1);
        }
        None => {
            entry.body = trimmed.to_string();
            // A diary that separates its entries with blank lines and no
            // rule chooses how many just as one with a rule does: this
            // line has a diary that leaves two.
            let at = body.find(trimmed).unwrap_or(0) + trimmed.len();
            entry.gap_after = body[at..].matches('\n').count().saturating_sub(1);
        }
    }
}

pub(super) fn parse_decisions(text: &str) -> Vec<Decision> {
    let mut decisions: Vec<Decision> = Vec::new();
    let mut body = String::new();
    for line in text.lines() {
        if let Some((_, head)) = heading(line)
            && let Some(date) = trailing_date(head)
        {
            if let Some(last) = decisions.last_mut() {
                last.body = body.trim().to_string();
            }
            body.clear();
            let title = head
                .split_once(['·', '—'])
                .map(|(_, t)| t.trim())
                .filter(|t| !t.is_empty())
                .unwrap_or(head)
                .to_string();
            decisions.push(Decision {
                date,
                title,
                body: String::new(),
            });
            continue;
        }
        // A heading with no date inside an entry is a part of the entry.
        // It used to end it, and the next dated heading then wrote the
        // text under it over the body of the entry before - one entry's
        // words lost, another's put in their place.
        if !decisions.is_empty() && line.trim() != "---" {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(last) = decisions.last_mut() {
        last.body = body.trim().to_string();
    }
    decisions
}
