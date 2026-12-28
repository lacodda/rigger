//! The versions of a plan or of a changelog, with their tasks.

use super::Stage;
use super::lines::{condition_line, heading, later_head, leading_version, parse_task, released_version, theme_line, trailing_date};
use super::prose::prose_positions;

/// The title of a stage: what follows the version, minus the release note.
///
/// Hub headings read `v0.2.0 · Three forms — shipped 2026-09-03`; the title
/// is the middle, and the tail after the em dash is bookkeeping.
fn stage_title(text: &str, version: &str) -> Option<String> {
    let rest = text[version.len()..].trim();
    let rest = rest.trim_start_matches(['·', '-', '—', ':']).trim();
    let title = rest.split(['—', '–']).next().unwrap_or(rest).trim();
    (!title.is_empty()).then(|| title.to_string())
}

pub fn parse_stages(text: &str) -> Vec<Stage> {
    let mut stages: Vec<Stage> = Vec::new();
    let mut level = 0usize;
    let mut notes = String::new();
    // How many runs of prose have gone by, counted exactly as `parse_prose`
    // counts them so the two views of one file agree about where a stage
    // sits among the blocks.
    let runs = prose_positions(text);
    let mut theme: Option<String> = None;
    let mut lines = text.lines().enumerate().peekable();
    while let Some((at_line, line)) = lines.next() {
        if let Some((depth, head)) = heading(line) {
            theme = None;
            let waits = later_head(head);
            match leading_version(head).or(waits.map(|_| "")) {
                Some(version) => {
                    settle(&mut stages, &mut notes);
                    let tail = &head[version.len()..];
                    stages.push(Stage {
                        // A stage may be numbered differently from the release
                        // it became: a hub writes `v1.9 · Title - closed, shipped
                        // **v1.9.0**`. The tag is what git will confirm, so the
                        // released number wins when the heading names one.
                        version: released_version(tail).unwrap_or(version).to_string(),
                        title: match waits {
                            Some((_, title)) => Some(title.to_string()),
                            None => stage_title(head, version),
                        },
                        later: waits.map(|(kind, _)| kind),
                        shipped_on: trailing_date(tail).filter(|_| waits.is_none()),
                        promise: None,
                        conditions: Vec::new(),
                        tasks: Vec::new(),
                        notes: String::new(),
                        depth,
                        notes_after: String::new(),
                        heading: head.to_string(),
                        after_prose: runs[at_line],
                        gap_after: 1,
                        rank: stages.len(),
                    });
                    level = depth;
                }
                // A heading at the stage's level or above ends it: tasks under
                // "Backlog" or the next block do not belong to the last stage.
                None if depth <= level => {
                    settle(&mut stages, &mut notes);
                    level = 0;
                }
                // A deeper heading inside a stage is part of what was
                // written about it. One changelog of this line closes a
                // stage with `### Патч v0.24.1 — в тот же день` and the
                // account of that patch beneath it; skipping the line kept
                // the account and lost the heading over it, which read as
                // the patch having been written into the release.
                None if level > 0 => {
                    notes.push_str(line);
                    notes.push('\n');
                }
                None => {}
            }
            continue;
        }
        if level == 0 {
            continue;
        }
        // What opens a milestone is its promise and its conditions. The same
        // marks anywhere else are prose, as they always were.
        if let Some(stage) = stages.last_mut()
            && (crate::db::is_milestone(&stage.version) || stage.later.is_some())
            && stage.tasks.is_empty()
            && stage.notes.is_empty()
            && notes.trim().is_empty()
        {
            let next = lines.peek().map_or("", |(_, next)| *next);
            if let Some(promise) = line.strip_prefix("> ").map(str::trim).filter(|said| !said.is_empty())
                && stage.promise.is_none()
                && stage.conditions.is_empty()
                && !next.starts_with('>')
            {
                stage.promise = Some(promise.to_string());
                notes.clear();
                continue;
            }
            if let Some(condition) = condition_line(line) {
                stage.conditions.push(condition);
                notes.clear();
                continue;
            }
        }
        if let Some(title) = theme_line(line)
            && lines
                .peek()
                .is_some_and(|(_, next)| next.starts_with([' ', '\t']) && parse_task(next).is_some())
        {
            theme = Some(title.to_string());
            continue;
        }
        if let Some(mut task) = parse_task(line) {
            // A task back at the margin is out of the theme above it.
            if !line.starts_with([' ', '\t']) {
                theme = None;
            }
            task.theme.clone_from(&theme);
            if let Some(stage) = stages.last_mut() {
                // The first task closes the opening prose. Whatever was
                // collected up to here explains the stage; whatever comes
                // after its list concludes it, and both halves are kept,
                // because most stages of this line have both.
                if stage.tasks.is_empty() && !notes.trim().is_empty() {
                    stage.notes = notes.trim().to_string();
                    notes.clear();
                }
                stage.tasks.push(task);
            }
            continue;
        }
        // Everything under a stage that is not a task is the prose written
        // about it, and the record has to hold it for an export to put it
        // back. Kept verbatim, blank lines and all, so the shape survives.
        notes.push_str(line);
        notes.push('\n');
    }
    settle(&mut stages, &mut notes);
    stages
}

/// Hands the collected prose to the stage it was written under.
///
/// Which half it becomes follows from the list: a stage that has already
/// taken its opening prose, or that has tasks, is being handed its closing
/// prose; one that has neither is being handed its opening.
fn settle(stages: &mut [Stage], notes: &mut String) {
    // Only when there is something to hand over. A stage is settled twice -
    // once by the block heading that closes it, once by the next stage's
    // heading - and an unconditional write let the second, empty call wipe
    // what the first had just stored. That lost the closing line of the
    // last stage of every block in a real plan.
    if !notes.trim().is_empty()
        && let Some(stage) = stages.last_mut()
    {
        let settled = notes.trim().to_string();
        // The blank lines at the end are the hub's, not padding, and they
        // have to be counted here on the buffer as it was read - trimming
        // is what destroys them.
        let at = notes.find(&settled).unwrap_or(0) + settled.len();
        stage.gap_after = notes[at..].matches('\n').count().saturating_sub(1);
        match stage.tasks.is_empty() && stage.notes.is_empty() {
            true => stage.notes = settled,
            false => stage.notes_after = settled,
        }
    }
    notes.clear();
}
