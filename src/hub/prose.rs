//! The words between what the record writes by itself: they are kept as they
//! stand, and found again by their headings.

use super::Prose;
use super::lines::{Fence, heading, later_head, leading_version, trailing_date};

/// Prose of a file that belongs to no stage and no entry: the preamble, and
/// the headings that group stages into blocks.
///
/// Kept by position so the export can put each run back where it was rather
/// than piling it all at the top.
pub fn parse_prose(text: &str, file: &str) -> Vec<Prose> {
    prose_and_positions(text, file).0
}

/// How many runs of prose stood before each line of a file.
///
/// The same walk as `parse_prose`, so the two views of one file cannot
/// disagree about where a stage sits among the blocks. Written as one
/// function with two outputs rather than two functions with one rule.
pub(super) fn prose_positions(text: &str) -> Vec<usize> {
    prose_and_positions(text, "").1
}

/// Whether a heading starts an entry - a stage, a sitting - rather than a
/// run of prose.
///
/// Only if something else will capture it: a version heading becomes a
/// stage, and a dated one in the diary becomes an entry. A dated heading
/// that is *not* a version - `## Этап 0 · Зафиксировать продукт — закрыт
/// 2026-09-02` in a changelog - is captured by nobody, so treating it as an
/// entry dropped the whole section.
fn opens_an_entry(depth: usize, head: &str, file: &str) -> bool {
    // Only a plan has things that wait: `Event · ...` over a paragraph of a
    // README is a heading of its prose.
    let waits = matches!(file, "" | "План.md") && later_head(head).is_some();
    waits || leading_version(head).is_some() || (file.contains("Дневник") && depth <= 2 && trailing_date(head).is_some())
}

/// The first heading of a text that a reading of `file` would take for a
/// stage or a sitting: what keeps the text from being prose.
pub fn entry_heading<'a>(text: &'a str, file: &str) -> Option<&'a str> {
    let mut fence = Fence::default();
    text.lines().find(|line| {
        let fenced = fence.inside(line);
        !fenced && heading(line).is_some_and(|(depth, head)| opens_an_entry(depth, head, file))
    })
}

fn prose_and_positions(text: &str, file: &str) -> (Vec<Prose>, Vec<usize>) {
    let mut runs: Vec<Prose> = Vec::new();
    let mut positions: Vec<usize> = Vec::new();
    let mut body = String::new();
    let mut heading_now: Option<String> = None;
    let mut inside_entry = false;
    // How deep the heading that opened the stage sat, so a deeper one can
    // be told from the one that ends it.
    let mut entry_depth = 0usize;
    let mut fence = Fence::default();

    fn flush(heading: Option<String>, body: &mut String, runs: &mut Vec<Prose>, file: &str) {
        let text = body.trim();
        // The blank lines at the end are the hub's, not padding: they are
        // counted before the body is trimmed, because trimming is what
        // destroys them.
        let gap_after = body[text.len() + body.find(text).unwrap_or(0)..].matches('\n').count().saturating_sub(1);
        if !text.is_empty() || heading.is_some() {
            runs.push(Prose {
                gap_after,
                file: file.to_string(),
                position: runs.len(),
                heading,
                body: text.to_string(),
            });
        }
        body.clear();
    }

    for line in text.lines() {
        // How many runs stand before this line once the one being collected
        // is closed. A stage heading closes the run it stands under, so that
        // pending run counts: the stage belongs after it, not before it.
        positions.push(runs.len() + usize::from(heading_now.is_some() || !body.trim().is_empty()));
        // The mark an export leaves is bookkeeping, not content. Captured as
        // prose it would be written back with a second mark above it, and
        // the record would gain a run on every round trip.
        if line.trim() == crate::export::MARK {
            continue;
        }
        // Inside a fence a  is a shell comment, not a heading.
        let fenced = fence.inside(line);
        if let Some((depth, head)) = heading(line).filter(|_| !fenced) {
            if opens_an_entry(depth, head, file) {
                if !inside_entry {
                    flush(heading_now.take(), &mut body, &mut runs, file);
                }
                inside_entry = true;
                entry_depth = depth;
                heading_now = None;
                body.clear();
                continue;
            }
            // A heading deeper than the one that opened the stage is part
            // of what was written about it, not a run of its own: one
            // changelog closes a stage with `### Патч v0.24.1 — в тот же
            // день` and the account beneath it. `parse_stages` keeps such
            // a heading, so a run kept here too would print it twice.
            if inside_entry && depth > entry_depth {
                continue;
            }
            // A heading that starts nothing is itself part of the prose, and
            // it closes whatever run came before it.
            if !inside_entry {
                flush(heading_now.take(), &mut body, &mut runs, file);
            }
            inside_entry = false;
            heading_now = Some(line.to_string());
            body.clear();
            continue;
        }
        if !inside_entry {
            body.push_str(line);
            body.push('\n');
        }
    }
    if !inside_entry {
        flush(heading_now.take(), &mut body, &mut runs, file);
    }
    (runs, positions)
}
