//! What a long text says of something: the passages with the words in them.
//!
//! The rules of a line run to hundreds of lines, and one thing is asked of
//! them at a time. Cut out by lines, an answer is half a sentence of a list
//! nobody named; so a passage is given whole, under its heading.

/// One heading of a text and what stands under it, up to the next heading of
/// any level.
struct Section<'a> {
    /// How deep it is; none for what stands before the first heading.
    level: Option<usize>,
    heading: &'a str,
    blocks: Vec<String>,
}

/// The passages of a markdown text that say all of these words, in any order
/// and by any part of a word: a paragraph, a list item with what is under it, a
/// row of a table under the table's head, a block of code. A section whose heading says them is given whole.
/// The title of the text stands over them, to say whose they are. Empty when
/// nothing says them.
pub fn about(text: &str, words: &[String]) -> String {
    let words: Vec<String> = words.iter().flat_map(|word| word.split_whitespace()).map(folded).collect();
    let says = |text: &str| {
        let text = folded(text);
        words.iter().all(|word| text.contains(word.as_str()))
    };
    let mut sections = sections(text).into_iter().peekable();
    // The title names the text and not a part of it: said by it, a word would
    // be an answer of the whole text.
    let title = sections.next_if(|first| first.level == Some(1));
    let mut out: Vec<String> = Vec::new();
    if let Some(title) = &title {
        let said: Vec<String> = title.blocks.iter().filter_map(|block| said_in(block, &says)).collect();
        if !said.is_empty() {
            out.push(laid_out(&said));
        }
    }
    // How deep the section taken whole is: what is under it goes with it.
    let mut whole: Option<usize> = None;
    for section in sections {
        if whole.is_some_and(|above| section.level.is_none_or(|level| level <= above)) {
            whole = None;
        }
        if whole.is_none() && says(section.heading) {
            whole = section.level;
        }
        let said: Vec<String> = match whole {
            Some(_) => section.blocks,
            None => section.blocks.iter().filter_map(|block| said_in(block, &says)).collect(),
        };
        if said.is_empty() && whole.is_none() {
            continue;
        }
        let head = Some(section.heading.to_string()).filter(|heading| !heading.is_empty());
        out.extend(head);
        if !said.is_empty() {
            out.push(laid_out(&said));
        }
    }
    if out.is_empty() {
        return String::new();
    }
    let title = title.map(|title| title.heading.to_string());
    title.into_iter().chain(out).collect::<Vec<_>>().join("\n\n")
}

/// What of a block says it: all of it, or of a table its head and those rows.
fn said_in(block: &str, says: impl Fn(&str) -> bool) -> Option<String> {
    let lines: Vec<&str> = block.lines().collect();
    let [names, rule, rows @ ..] = lines.as_slice() else {
        return says(block).then(|| block.to_string());
    };
    if !names.starts_with('|') || !rule.starts_with('|') || !rule.contains("---") || says(names) {
        return says(block).then(|| block.to_string());
    }
    let rows: Vec<&str> = rows.iter().copied().filter(|row| says(row)).collect();
    (!rows.is_empty()).then(|| [&[*names, *rule], rows.as_slice()].concat().join("\n"))
}

/// As a word is looked for: whatever its case, and with `ё` typed as `е`.
fn folded(text: &str) -> String {
    text.to_lowercase().replace('ё', "е")
}

/// Blocks as they stood: the items of a list one under another, the rest apart.
fn laid_out(blocks: &[String]) -> String {
    let mut out = String::new();
    for (at, block) in blocks.iter().enumerate() {
        if at > 0 {
            out.push_str(if is_item(&blocks[at - 1]) && is_item(block) { "\n" } else { "\n\n" });
        }
        out.push_str(block);
    }
    out
}

/// Whether a line opens an item of a list, at the left edge.
fn is_item(line: &str) -> bool {
    let after_number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let numbered = after_number.len() < line.len() && (after_number.starts_with(". ") || after_number.starts_with(") "));
    numbered || ["- ", "* ", "+ "].iter().any(|mark| line.starts_with(mark))
}

fn level_of(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with(' ')).then_some(level)
}

fn sections(text: &str) -> Vec<Section<'_>> {
    let mut found = vec![Section {
        level: None,
        heading: "",
        blocks: Vec::new(),
    }];
    let mut block: Vec<&str> = Vec::new();
    let mut fence: Option<&str> = None;
    let mut blank = false;
    for line in text.lines() {
        let here = found.last_mut().expect("one is there from the start");
        let mut close = |block: &mut Vec<&str>| {
            let whole = block.join("\n").trim_end().to_string();
            block.clear();
            if !whole.is_empty() {
                here.blocks.push(whole);
            }
        };
        if let Some(mark) = fence {
            block.push(line);
            if line.trim_start().starts_with(mark) {
                fence = None;
            }
            continue;
        }
        let indented = line.starts_with([' ', '\t']);
        if line.trim().is_empty() {
            blank = true;
            block.push(line);
            continue;
        }
        // What stands under an item belongs to it, a blank line between or not.
        if !(indented && block.first().is_some_and(|first| is_item(first))) && (blank || is_item(line) || level_of(line).is_some()) {
            close(&mut block);
        }
        blank = false;
        if let Some(level) = level_of(line) {
            found.push(Section {
                level: Some(level),
                heading: line,
                blocks: Vec::new(),
            });
            continue;
        }
        fence = ["```", "~~~"].into_iter().find(|mark| line.trim_start().starts_with(mark));
        block.push(line);
    }
    let last = block.join("\n").trim_end().to_string();
    if !last.is_empty() {
        found.last_mut().expect("one is there from the start").blocks.push(last);
    }
    found.retain(|section| section.level.is_some() || !section.blocks.is_empty());
    found
}

#[cfg(test)]
mod tests {
    use super::about;

    const RULES: &str = "\
# Rules of the line

A stage is a version.

## Releasing a version

Tag only on green.

- Push the commit.
- Wait for the checks:
  - all of them,

  the slow one too.
- Tag it.

### What is checked after

The archives are there.

## Stack

Updated once a week:
```
cargo update
# not a heading
```

1. Read the changelog.
2. Push the lock file.

| Crate | Held at |
| --- | --- |
| parser | 3.1 |
| reader | 2.0 |
";

    fn said(words: &[&str]) -> String {
        about(RULES, &words.iter().map(|word| word.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn a_passage_is_given_whole_under_its_heading() {
        assert_eq!(
            said(&["push"]),
            "# Rules of the line\n\n## Releasing a version\n\n- Push the commit.\n\n## Stack\n\n2. Push the lock file."
        );
        assert_eq!(
            said(&["SLOW", "checks"]),
            "# Rules of the line\n\n## Releasing a version\n\n- Wait for the checks:\n  - all of them,\n\n  the slow one too."
        );
        assert_eq!(
            said(&["cargo"]),
            "# Rules of the line\n\n## Stack\n\nUpdated once a week:\n```\ncargo update\n# not a heading\n```"
        );
    }

    #[test]
    fn a_table_is_given_by_its_rows() {
        let head = "# Rules of the line\n\n## Stack\n\n| Crate | Held at |\n| --- | --- |\n";
        assert_eq!(said(&["reader"]), format!("{head}| reader | 2.0 |"));
        assert_eq!(said(&["held"]), format!("{head}| parser | 3.1 |\n| reader | 2.0 |"));
    }

    #[test]
    fn a_section_its_heading_names_is_given_whole_with_what_is_under_it() {
        let section = said(&["releas"]);
        assert!(
            section.starts_with("# Rules of the line\n\n## Releasing a version\n\nTag only on green.\n\n- Push"),
            "{section}"
        );
        assert!(
            section.ends_with("- Tag it.\n\n### What is checked after\n\nThe archives are there."),
            "{section}"
        );
    }

    #[test]
    fn the_title_names_the_text_and_not_a_part_of_it() {
        assert_eq!(said(&["line"]), "");
        assert_eq!(said(&["stage"]), "# Rules of the line\n\nA stage is a version.");
        assert_eq!(said(&["nowhere"]), "");
        assert_eq!(about("Без заголовка: ещё раз.", &["еще".to_string()]), "Без заголовка: ещё раз.");
    }
}
