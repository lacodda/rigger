//! A word as it is looked for: in any case, and with whatever ending it has.
//!
//! Neither FTS5 nor a search of a text knows that `публичным` and `публичный`
//! are one word. What is cut off here is an ending and nothing more: a stem that
//! goes further finds words of another meaning, and those stand among the
//! answers as if they were some.

/// The endings of Russian words by which one is told from its stem, the longest
/// first. Those a noun's own stem often ends with are left out - `-ет` of
/// `макет`, `-ла` of `правила`: the verbs lose less than the nouns would.
const RUSSIAN: &[&str] = &[
    "иться",
    "аться",
    "яться",
    "еться",
    "ется",
    "ится",
    "утся",
    "ются",
    "атся",
    "ятся",
    "ями",
    "ами",
    "ого",
    "его",
    "ому",
    "ему",
    "ыми",
    "ими",
    "ешь",
    "ишь",
    "ить",
    "ать",
    "ять",
    "еть",
    "ует",
    "ает",
    "яет",
    "ый",
    "ий",
    "ой",
    "ей",
    "ая",
    "яя",
    "ое",
    "ее",
    "ые",
    "ие",
    "ую",
    "юю",
    "ым",
    "им",
    "ом",
    "ем",
    "ам",
    "ям",
    "ах",
    "ях",
    "ых",
    "их",
    "ов",
    "ев",
    "ью",
    "а",
    "я",
    "о",
    "е",
    "ы",
    "и",
    "у",
    "ю",
    "ь",
    "й",
];

/// The endings a short noun is looked for with, one by one: as the beginning of
/// a word its stem would be the beginning of too many - `тем` of `температура`.
/// A noun has these or the soft ones, and the others make a word of their own:
/// `теми` is not of `тема`.
const HARD: &[&str] = &["", "а", "о", "е", "ы", "у", "ой", "ом", "ам", "ами", "ах", "ов"];
const SOFT: &[&str] = &["", "я", "е", "и", "ю", "ь", "ей", "ем", "ью", "ям", "ями", "ях", "ев", "ий"];

/// The fewest letters a stem has to be looked for as the beginning of a word.
const LONG_ENOUGH: usize = 4;

/// One word somebody looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// As it was typed, folded.
    typed: String,
    /// What is left of it without its ending, when that is enough to go by.
    stem: Option<String>,
    /// The forms of a word too short for that.
    forms: Vec<String>,
}

impl Word {
    pub fn new(word: &str) -> Word {
        let typed = folded(word);
        let (stem, forms) = match cut(&typed) {
            Some(stem) if stem.chars().count() >= LONG_ENOUGH => (Some(stem.to_string()), Vec::new()),
            Some(stem) if stem.is_ascii() => (None, vec![stem.to_string()]),
            Some(stem) => (None, noun(stem, &typed[stem.len()..])),
            None => (None, Vec::new()),
        };
        Word { typed, stem, forms }
    }

    /// Whether a text says it, by any part of a word. The text is `folded`.
    pub fn is_in(&self, text: &str) -> bool {
        text.contains(self.stem.as_deref().unwrap_or(&self.typed))
            || !self.forms.is_empty()
                && text
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| self.forms.iter().any(|form| form == word))
    }

    /// The word as FTS5 is asked for it: as the beginning of a word, so that
    /// what was typed counts for more than another form of it.
    pub fn query(&self) -> String {
        let mut any: Vec<String> = with_yo(&self.typed).into_iter().map(|word| format!("{word}*")).collect();
        if let Some(stem) = &self.stem {
            any.extend(with_yo(stem).into_iter().map(|word| format!("{word}*")));
        }
        any.extend(self.forms.iter().filter(|form| **form != self.typed).cloned());
        match any.as_slice() {
            [one] => one.clone(),
            _ => format!("({})", any.join(" OR ")),
        }
    }
}

/// A text as words are looked for in it: whatever its case, and with `ё` typed
/// as `е`.
pub fn folded(text: &str) -> String {
    text.to_lowercase().replace('ё', "е")
}

/// A folded word and the ways it is written with a `ё`, which the index keeps
/// apart from `е`.
fn with_yo(word: &str) -> Vec<String> {
    let with = word.match_indices('е').map(|(at, e)| format!("{}ё{}", &word[..at], &word[at + e.len()..]));
    std::iter::once(word.to_string()).chain(with).collect()
}

/// The forms of a short noun, by the one that was typed.
fn noun(stem: &str, ending: &str) -> Vec<String> {
    // `ы` is written `и` after these, whichever the noun is.
    let and = stem.ends_with(['г', 'к', 'х', 'ж', 'ч', 'ш', 'щ']).then_some("и");
    let endings = match ending.starts_with(['я', 'ю', 'ь', 'и']) && and.is_none() || matches!(ending, "ей" | "ем" | "ев") {
        true => SOFT,
        false => HARD,
    };
    endings.iter().copied().chain(and).map(|ending| format!("{stem}{ending}")).collect()
}

/// A word without its ending; nothing when it has none to cut.
fn cut(word: &str) -> Option<&str> {
    let left = |ending: &str, fewest: usize| word.strip_suffix(ending).filter(|stem| stem.chars().count() >= fewest);
    if word.chars().all(|c| matches!(c, 'а'..='я')) {
        // An ending that leaves enough to go by before one that does not:
        // `линия` is `лини-` and not `лин-`.
        let cut = |fewest| RUSSIAN.iter().find_map(|ending| left(ending, fewest));
        return cut(LONG_ENOUGH).or_else(|| cut(3));
    }
    let ends = |endings: &[&str]| endings.iter().any(|ending| word.ends_with(ending));
    if !word.chars().all(|c| c.is_ascii_lowercase()) || ends(&["ss", "us", "is", "eed"]) {
        return None;
    }
    ["ing", "ed", "ies"]
        .iter()
        .find_map(|ending| left(ending, LONG_ENOUGH))
        .or_else(|| left("es", 3).filter(|_| ends(&["xes", "ches", "shes", "sses"])))
        .or_else(|| left("s", 3))
}

#[cfg(test)]
mod tests {
    use super::{Word, folded};

    fn finds(typed: &str, text: &str) -> bool {
        Word::new(typed).is_in(&folded(text))
    }

    #[test]
    fn a_word_is_found_in_any_of_its_forms() {
        for (typed, said) in [
            ("публичным", "Публичный репозиторий"),
            ("миграция", "после миграций"),
            ("переводится", "Перевод сделан"),
            ("тема", "две темы"),
            ("тему", "готовых тем нет"),
            ("веха", "до третьей вехи"),
            ("боль", "без боли"),
            ("линия", "по всей линии"),
            ("правила", "правил нет"),
            ("Всё", "все проекты"),
            ("tags", "one tag"),
            ("releases", "a release"),
            ("queries", "one query"),
            ("boxes", "a box"),
            ("building", "The build is red"),
        ] {
            assert!(finds(typed, said), "{typed} in {said:?}: {:?}", Word::new(typed));
        }
    }

    #[test]
    fn a_word_is_not_found_in_another_that_begins_alike() {
        for (typed, other) in [
            ("тема", "температура теми темнее"),
            ("макет", "мак"),
            ("tags", "a stage"),
            ("status", "a statue"),
            ("speed", "a special one"),
        ] {
            assert!(!finds(typed, other), "{typed} in {other:?}: {:?}", Word::new(typed));
        }
    }

    #[test]
    fn fts5_is_asked_for_what_was_typed_and_for_its_other_forms() {
        assert_eq!(Word::new("budget").query(), "budget*");
        assert_eq!(Word::new("публичным").query(), "(публичным* OR публичн*)");
        assert_eq!(Word::new("ещё").query(), "(еще* OR ёще* OR ещё*)");
        assert!(
            Word::new("тема")
                .query()
                .starts_with("(тема* OR тёма* OR тем OR темо OR теме OR темы OR тему OR темой")
        );
    }
}
