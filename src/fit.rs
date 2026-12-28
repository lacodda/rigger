//! A long answer for a reader who is shown only so much of one.
//!
//! An assistant's shell hands back an answer up to a length. Past it the
//! assistant gets the first two thousand bytes and the name of a file with the
//! rest, and whether it opens the file is its own affair. Measured over 45 days
//! of this line, 46 answers of rigger came back that way, 27 of them the rules
//! of the house, and 11 times nobody read on.
//!
//! So an answer that would be cut says less at a time instead: whole pieces of
//! it, and the command that reads the next. Nothing is held back from anybody
//! else - a terminal scrolls, and what goes down a pipe goes to a program, which
//! would take a part of a text for the text.

use anyhow::{Result, bail};

use crate::db::Writer;
use crate::search::as_typed;

/// How much of an answer is certain to arrive, in bytes: the shortest one seen
/// cut was 29.4 KB, and the shell counts bytes, of which a Cyrillic letter is two.
pub const SHOWN: usize = 28_000;

/// What the lines over a part may take of it.
const HEAD: usize = 2_400;

/// Whether a long answer printed now would reach its reader cut.
pub fn is_cut_long() -> bool {
    Writer::of_command() == Writer::Assistant && stdout_is_a_file()
}

/// Whether what is printed is kept in a file, which is how an assistant's shell
/// takes an answer; what goes to `grep` or into another command goes down a pipe.
#[cfg(windows)]
fn stdout_is_a_file() -> bool {
    use std::os::windows::{fs::MetadataExt as _, io::AsHandle as _};
    // A pipe calls itself a file here too, but was never made on any disk.
    let handle = std::io::stdout().as_handle().try_clone_to_owned();
    handle.is_ok_and(|handle| std::fs::File::from(handle).metadata().is_ok_and(|it| it.is_file() && it.creation_time() != 0))
}

#[cfg(unix)]
fn stdout_is_a_file() -> bool {
    use std::os::fd::AsFd as _;
    let handle = std::io::stdout().as_fd().try_clone_to_owned();
    handle.is_ok_and(|handle| std::fs::File::from(handle).metadata().is_ok_and(|it| it.is_file()))
}

/// A long text as it is to be printed: all of it, or the part asked for, or -
/// to a reader it would reach cut - its first part. `command` prints the text,
/// and a part of it with `--part`.
pub fn in_parts(text: &str, part: Option<usize>, command: &str) -> Result<String> {
    let text = text.trim_end();
    if part.is_none() && (text.len() <= SHOWN || !is_cut_long()) {
        return Ok(text.to_string());
    }
    let parts = split(text, SHOWN - HEAD);
    let number = part.unwrap_or(1);
    let Some(shown) = number.checked_sub(1).and_then(|at| parts.get(at)) else {
        bail!(
            "`{command}` comes in {}, and there is no part {number}",
            crate::commands::plural(parts.len(), "part", "parts")
        );
    };
    if parts.len() == 1 {
        return Ok(shown.clone());
    }
    Ok(format!("{}\n{shown}", head(&parts, number, command)))
}

/// How many answers a text takes to reach an assistant whole.
pub fn answers(text: &str) -> usize {
    match text.trim_end() {
        short if short.len() <= SHOWN => 1,
        long => split(long, SHOWN - HEAD).len(),
    }
}

/// What stands over a part: which it is, what the others hold and how each is
/// read.
fn head(parts: &[String], number: usize, command: &str) -> String {
    let mut out = format!(
        "Part {number} of {}: the whole is {} KB, and an assistant is shown {} KB of an answer.\n",
        parts.len(),
        parts.iter().map(String::len).sum::<usize>().div_ceil(1000),
        SHOWN / 1000
    );
    let room = (HEAD - out.len()) / (parts.len() - 1);
    for (at, part) in parts.iter().enumerate().filter(|(at, _)| at + 1 != number) {
        let how = format!("`{command} --part {}`", at + 1);
        let mut names = String::new();
        for name in headings(part) {
            if names.len() + name.len() + how.len() + 16 > room {
                names.push_str(" · …");
                break;
            }
            if !names.is_empty() {
                names.push_str(" · ");
            }
            names.push_str(name);
        }
        let colon = if names.is_empty() { "" } else { ": " };
        out.push_str(&format!("{how}{colon}{names}\n"));
    }
    out
}

/// The headings of a text, without their marks.
fn headings(text: &str) -> Vec<&str> {
    lines(text)
        .filter(|(_, opens)| *opens)
        .map(|(line, _)| line.trim_start_matches('#').trim())
        .collect()
}

/// The lines of a markdown text, each with whether it opens a section: a
/// heading of the first two levels, and not a comment in a block of code.
fn lines(text: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut code = false;
    text.split_inclusive('\n').map(move |line| {
        let fence = line.trim_start().starts_with("```");
        let opens = !code && (line.starts_with("# ") || line.starts_with("## "));
        code ^= fence;
        (line, opens)
    })
}

/// A text in parts of no more than `room` bytes, broken between sections. A
/// section longer than that is broken between its paragraphs, and a paragraph
/// between its lines; a line is never broken.
fn split(text: &str, room: usize) -> Vec<String> {
    let mut sections: Vec<String> = Vec::new();
    for (line, opens) in lines(text) {
        match sections.last_mut() {
            // A title with nothing under it goes with the section it is over.
            Some(last) if !opens || last.lines().skip(1).all(|line| line.trim().is_empty()) => last.push_str(line),
            _ => sections.push(line.to_string()),
        }
    }
    let pieces = sections.into_iter().flat_map(|section| match section.len() <= room {
        true => vec![section],
        false => paragraphs(&section, room),
    });
    let mut parts: Vec<String> = Vec::new();
    for piece in pieces {
        match parts.last_mut() {
            Some(last) if last.len() + piece.len() <= room => last.push_str(&piece),
            _ => parts.push(piece),
        }
    }
    for part in &mut parts {
        part.truncate(part.trim_end().len());
    }
    parts
}

fn paragraphs(section: &str, room: usize) -> Vec<String> {
    section
        .split_inclusive("\n\n")
        .flat_map(|paragraph| match paragraph.len() <= room {
            true => vec![paragraph.to_string()],
            false => paragraph.split_inclusive('\n').map(str::to_string).collect(),
        })
        .collect()
}

/// Several answers of one command, as many as arrive whole, and the command
/// that reads the others: `rest` makes it from how many were shown. The first
/// is always one of them.
pub fn several(answers: &[String], between: &str, rest: impl Fn(usize) -> String) -> String {
    several_in(answers, between, rest, if is_cut_long() { SHOWN } else { usize::MAX })
}

fn several_in(answers: &[String], between: &str, rest: impl Fn(usize) -> String, room: usize) -> String {
    let whole = answers.join(between);
    if whole.len() <= room {
        return whole;
    }
    let mut out = String::new();
    let mut shown = 0;
    for answer in answers {
        // The line that says what was left out has to arrive too.
        if shown > 0 && out.len() + between.len() + answer.len() + rest(shown).len() + 120 > room {
            break;
        }
        if shown > 0 {
            out.push_str(between);
        }
        out.push_str(answer);
        shown += 1;
    }
    if shown < answers.len() {
        let left = answers.len() - shown;
        out.push_str(&format!(
            "{between}{left} of {} not shown, for the answer to arrive whole: `{}`\n",
            answers.len(),
            rest(shown)
        ));
    }
    out
}

/// A list by its lines, as many as arrive whole, and the command that reads the
/// others: down a pipe the list is whole, so its end is `tail` of it.
pub fn list(text: &str) -> String {
    match text.len() > SHOWN && is_cut_long() {
        true => list_in(text, &as_asked(), SHOWN),
        false => text.to_string(),
    }
}

/// The command this program was started with, as it would be typed again.
fn as_asked() -> String {
    let words = std::env::args().skip(1).map(|word| as_typed(&word));
    std::iter::once("rigger".to_string()).chain(words).collect::<Vec<_>>().join(" ")
}

fn list_in(text: &str, command: &str, room: usize) -> String {
    if text.len() <= room {
        return text.to_string();
    }
    let total = text.lines().count();
    let rest = |left: usize| format!("({left} lines of {total} not shown, for the answer to arrive whole: `{command} | tail -n {left}`)\n");
    let mut out = String::new();
    for (at, line) in text.split_inclusive('\n').enumerate() {
        if out.len() + line.len() + rest(total - at).len() > room {
            out.push_str(&rest(total - at));
            break;
        }
        out.push_str(line);
    }
    out
}

/// Says, ahead of a text that is printed whole because it is saved and edited,
/// that it will arrive cut, and what does not.
pub fn warn_if_cut(text: &str, command: &str) {
    if text.len() > SHOWN && is_cut_long() {
        eprintln!(
            "note: {} KB, and an assistant is shown {} KB of an answer; `{command} --part 1` comes whole, and so do the passages that say something: `{command} <words>`",
            text.len().div_ceil(1000),
            SHOWN / 1000
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(name: &str, bytes: usize) -> String {
        format!("## {name}\n\n{}\n\n", "word ".repeat(bytes / 5))
    }

    #[test]
    fn a_text_is_broken_between_its_sections_and_loses_nothing() {
        let text = format!("# Rules\n\n{}{}{}", section("One", 400), section("Two", 400), section("Three", 400));
        let parts = split(&text, 900);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].starts_with("# Rules\n\n## One") && parts[1].starts_with("## Three"), "{parts:?}");
        let words = |text: &str| text.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        assert_eq!(words(&parts.join("\n")), words(&text));
    }

    #[test]
    fn a_section_too_long_for_a_part_is_broken_between_paragraphs_and_then_lines() {
        let text = format!("## Long\n\n{}\n\n{}", "a\n".repeat(100), "b\n".repeat(300));
        let parts = split(&text, 250);
        assert!(parts.iter().all(|part| part.len() <= 250), "{parts:?}");
        assert_eq!(parts.iter().map(|part| part.matches('b').count()).sum::<usize>(), 300);
    }

    #[test]
    fn a_heading_in_a_block_of_code_opens_nothing() {
        let text = "## One\n\n```\n# not a heading\n```\n\n## Two\n\nword\n";
        assert_eq!(headings(text), ["One", "Two"]);
    }

    #[test]
    fn the_head_names_the_other_parts_and_leaves_them_room() {
        let text: String = (0..60).map(|n| section(&format!("A section with a long name, number {n}"), 1_500)).collect();
        let parts = split(&text, SHOWN - HEAD);
        assert!(parts.len() > 3);
        for number in 1..=parts.len() {
            let head = head(&parts, number, "rigger rules sample");
            assert!(head.len() + 1 + parts[number - 1].len() <= SHOWN, "part {number} would be cut");
            assert!(head.contains("--part") && !head.contains(&format!("--part {number}`")), "{head}");
        }
    }

    #[test]
    fn a_list_says_how_to_read_its_end() {
        let text: String = (1..=100).map(|n| format!("row {n}\n")).collect();
        assert_eq!(list_in(&text, "rigger find x", usize::MAX), text);
        let said = list_in(&text, "rigger find x", 400);
        assert!(said.len() <= 400);
        let shown = said.lines().count() - 1;
        let left = 100 - shown;
        assert!(said.ends_with(&format!("`rigger find x | tail -n {left}`)\n")), "{said}");
        assert!(said.contains(&format!("row {shown}\n(")), "{said}");
    }

    #[test]
    fn several_answers_stop_where_the_next_would_be_cut() {
        let answers: Vec<String> = (1..=9).map(|n| format!("{n} {}\n", "x".repeat(200))).collect();
        let rest = |shown: usize| format!("rigger event {}", (shown + 1..=9).map(|n| n.to_string()).collect::<Vec<_>>().join(" "));
        assert_eq!(several_in(&answers, "\n", rest, usize::MAX), answers.join("\n"));
        let said = several_in(&answers, "\n", rest, 1_000);
        assert!(said.len() <= 1_000, "{}", said.len());
        assert!(
            said.ends_with("5 of 9 not shown, for the answer to arrive whole: `rigger event 5 6 7 8 9`\n"),
            "{said}"
        );
        // One alone is given whatever its length: there is nothing to give instead.
        assert!(several_in(&answers[..2], "\n", |_| "rigger event 2".to_string(), 50).contains("1 of 2 not shown"));
    }
}
