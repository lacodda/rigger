//! One line of a hub: a heading, a version, a day, a task, an item of a list.

use super::{Condition, Task};
use crate::db::LaterKind;

/// Whether a bold opening is the date of a state line, or just bold text.
///
/// A hub opens most lines with `**2026-09-05 (ночь)**`, and two of them
/// open one with a bold sentence instead - `**Кода пока нет намеренно.**`.
/// Taking that for a stamp put an em dash into the middle of a sentence, so
/// a stamp has to start with digits and a separator, the way a date does.
pub(super) fn looks_like_a_date(text: &str) -> bool {
    let text = text.trim();
    let mut digits = text.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return false;
    }
    // `2026-09-05`, `05.09.2026`, `2026-W36`: digits, a separator, digits.
    let rest = &text[digits..];
    let Some(rest) = rest.strip_prefix(['-', '.', '/']) else { return false };
    digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0
}

/// Splits a heading line into its level and text: `## v0.4.0 · Title`.
/// Tracks whether a walk is inside a fenced code block.
///
/// A `#` inside a fence is a shell comment, not a heading, and reading it
/// as one ends the run of prose it sits in - which lost a line of a real
/// README and the fence that closed it.
#[derive(Default)]
pub(super) struct Fence(bool);

impl Fence {
    /// Feeds a line and says whether it is inside a fence, the opening and
    /// closing fences counting as inside.
    pub(super) fn inside(&mut self, line: &str) -> bool {
        let was = self.0;
        if line.trim_start().starts_with("```") {
            self.0 = !self.0;
        }
        was || self.0
    }
}

pub(super) fn heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.len() - line.trim_start_matches('#').len();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = line[hashes..].strip_prefix(' ')?;
    Some((hashes, rest.trim()))
}

/// A version at the start of a heading: `v0.4.0`, `v1.0`.
///
/// Not `v0.4.0-rc1`: an early build is no stage. By its numbers it is the
/// version it leads to, so a heading about one closed that stage. It stays
/// what it is in the file, a heading of its prose.
pub(super) fn leading_version(text: &str) -> Option<&str> {
    // The sentence around it ends a word too: `(as v0.4.1)`, `v0.4.0: Charts`.
    let word = text.split_whitespace().next()?.trim_end_matches([')', ']', ',', ';', ':', '.']);
    let rest = word.strip_prefix('v')?;
    let mut parts = rest.split('.');
    let first = parts.next()?;
    if first.is_empty() || !first.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // At least one dot, so a bare `v2` in prose is not mistaken for a version.
    parts.next()?;
    if crate::db::is_early(word) {
        return None;
    }
    Some(word)
}

/// What waits outside the plan, by its heading: `Candidate · The window`.
pub(super) fn later_head(head: &str) -> Option<(LaterKind, &str)> {
    let (word, title) = head.split_once(" · ")?;
    let kind = LaterKind::ALL.into_iter().find(|kind| kind.heading() == word)?;
    Some((kind, title.trim())).filter(|(_, title)| !title.is_empty())
}

/// A date anywhere in a heading tail, in the shapes the hubs use:
/// `2026-09-03` and `03.09.2026`. Returned normalised to ISO.
pub(super) fn trailing_date(text: &str) -> Option<String> {
    for word in text.split(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.')) {
        let digits: Vec<&str> = word.split(['-', '.']).collect();
        if digits.len() != 3 || !digits.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        if digits[0].len() == 4 {
            return Some(format!("{}-{}-{}", digits[0], digits[1], digits[2]));
        }
        if digits[2].len() == 4 {
            return Some(format!("{}-{}-{}", digits[2], digits[1], digits[0]));
        }
    }
    None
}

/// The version a stage actually shipped as, when its heading names one after
/// the word "выпущен": `v1.9 · Title — закрыт 2026-09-03, выпущен **v1.9.0**`.
pub(super) fn released_version(tail: &str) -> Option<&str> {
    let at = tail.find("выпущен")?;
    let rest = &tail[at..];
    rest.split(|c: char| c.is_whitespace() || c == '*').find_map(leading_version)
}

/// The text of a heading line without its marks: `## Блок «Ядро»` says
/// `Блок «Ядро»`.
pub fn heading_text(line: &str) -> &str {
    line.trim_start_matches('#').trim()
}

/// A condition of a milestone: a box in a numbered list.
pub(super) fn condition_line(line: &str) -> Option<Condition> {
    let (number, rest) = line.split_once(". ")?;
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let Task { title, done, .. } = parse_task(&format!("- {}", rest.trim_start()))?;
    Some(Condition { text: title, met: done })
}

/// The title of a theme, when a line of a list is nothing but bold text.
pub(super) fn theme_line(line: &str) -> Option<&str> {
    let title = line.trim_end().strip_prefix("- **")?.strip_suffix("**")?.trim();
    (!title.is_empty() && !title.contains("**")).then_some(title)
}

pub(super) fn parse_task(line: &str) -> Option<Task> {
    let rest = line.trim_start();
    let rest = rest.strip_prefix("- ").or_else(|| rest.strip_prefix("* "))?;
    let (mark, title) = rest.split_at(rest.char_indices().nth(3).map(|(i, _)| i)?);
    let done = match mark {
        "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return None,
    };
    let title = title.trim();
    (!title.is_empty()).then(|| Task {
        title: title.to_string(),
        done,
        theme: None,
    })
}

/// What a list line says, without its marker: a bullet, a box or a number.
pub(super) fn list_item(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    // The checkbox forms first: `- [ ] ` is a bullet with a box, and
    // stripping only the bullet left the box standing in front of the
    // question, so an export wrote it twice.
    ["- [ ] ", "- [x] ", "- [X] ", "- ", "* "]
        .iter()
        .find_map(|lead| trimmed.strip_prefix(lead))
        .or_else(|| {
            trimmed
                .split_once(". ")
                .filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
                .map(|(_, rest)| rest)
        })
        .map(str::trim)
}
