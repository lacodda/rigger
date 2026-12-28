//! What was written before about the same thing.
//!
//! A search finds the words somebody thought of. This is for when nobody asks:
//! a lesson is being written down that the record has already, a stage begins
//! that three decisions are about. Two texts are held side by side by the words
//! they share, a rare word counting for more than a common one, and each word
//! by its beginning, so that an ending does not part them.
//!
//! The floors are not a guess: they were set on a large record in two
//! languages, by reading what each of them let through. At `SAME` most matches
//! were one lesson learnt again; at `ABOUT` a line of a plan met what had been
//! decided about it. Lower than that, chance has its say.

use std::collections::HashMap;

/// Two texts of a few sentences say the same thing.
pub const SAME: f64 = 0.45;

/// A line and a text are about one thing.
pub const ABOUT: f64 = 0.30;

/// With fewer texts than this, which words are rare is not known yet, and
/// everything resembles everything.
const FEWEST: usize = 40;

/// Two words shared by chance are no likeness, however rare they are.
const SHARED: usize = 3;

/// The letters a word is known by.
const BEGINNING: usize = 6;

/// Texts to hold others against, each under a key of the caller's.
pub struct Texts<K> {
    keys: Vec<K>,
    /// How many of the texts say each word.
    said_in: HashMap<Word, usize>,
    /// By word, the texts that say it and how much it counts for in each.
    by_word: HashMap<Word, Vec<(usize, f64)>>,
}

impl<K: Copy> Texts<K> {
    pub fn new<'a>(texts: impl IntoIterator<Item = (K, &'a str)>) -> Texts<K> {
        let (keys, words): (Vec<K>, Vec<Vec<(Word, usize)>>) = texts.into_iter().map(|(key, text)| (key, counted(text))).unzip();
        let mut said_in: HashMap<Word, usize> = HashMap::new();
        for (word, _) in words.iter().flatten() {
            *said_in.entry(*word).or_default() += 1;
        }
        let mut texts = Texts {
            keys,
            said_in,
            by_word: HashMap::new(),
        };
        for (at, words) in words.iter().enumerate() {
            for (word, weight) in texts.weighed(words) {
                texts.by_word.entry(word).or_default().push((at, weight));
            }
        }
        texts
    }

    /// How much each word of a text counts for, to a length of one.
    fn weighed(&self, words: &[(Word, usize)]) -> Vec<(Word, f64)> {
        let all = self.keys.len();
        // What every sixth text says tells none of them apart.
        let common = all * 3 / 20;
        let mut weighed: Vec<(Word, f64)> = words
            .iter()
            .filter_map(|(word, times)| {
                let in_texts = *self.said_in.get(word)?;
                let weight = (1.0 + (*times as f64).ln()) * (all as f64 / in_texts as f64).ln();
                (in_texts <= common).then_some((*word, weight))
            })
            .collect();
        let length = weighed.iter().map(|(_, weight)| weight * weight).sum::<f64>().sqrt();
        weighed.iter_mut().for_each(|(_, weight)| *weight /= length);
        weighed
    }

    /// The texts nearest to this one, from `floor` up, the nearest first; of
    /// two as near, the one given earlier.
    pub fn nearest(&self, text: &str, floor: f64) -> Vec<(K, f64)> {
        if self.keys.len() < FEWEST {
            return Vec::new();
        }
        let mut near: HashMap<usize, (f64, usize)> = HashMap::new();
        for (word, weight) in self.weighed(&counted(text)) {
            for (at, theirs) in self.by_word.get(&word).into_iter().flatten() {
                let (how, shared) = near.entry(*at).or_default();
                *how += weight * theirs;
                *shared += 1;
            }
        }
        let mut near: Vec<(usize, f64)> = near
            .into_iter()
            .filter(|(_, (how, shared))| *how >= floor && *shared >= SHARED)
            .map(|(at, (how, _))| (at, how))
            .collect();
        near.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        near.into_iter().map(|(at, how)| (self.keys[at], how)).collect()
    }
}

/// A word by its beginning: six letters of 21 bits each, so that a record of
/// millions of words is read without a string for every one of them.
type Word = u128;

/// The words of a text, and how many times it says each.
fn counted(text: &str) -> Vec<(Word, usize)> {
    let mut words: Vec<Word> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| word.chars().nth(2).is_some())
        .map(beginning)
        .collect();
    words.sort_unstable();
    words.chunk_by(|a, b| a == b).map(|same| (same[0], same.len())).collect()
}

/// The beginning of a word as `words::folded` spells it.
fn beginning(word: &str) -> Word {
    let letters = word.chars().flat_map(char::to_lowercase).map(|c| if c == 'ё' { 'е' } else { c });
    letters.take(BEGINNING).fold(0, |word, letter| word << 21 | Word::from(u32::from(letter)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Enough texts about other things for a rare word to be rare.
    fn others() -> Vec<String> {
        let things = [
            "footer",
            "invoice",
            "calendar",
            "search",
            "export",
            "печать",
            "оплата",
            "отчёт",
            "поиск",
            "меню",
        ];
        let verbs = ["breaks", "opens", "loses", "repeats", "hides", "теряет", "двоит", "скрывает"];
        let mut out = Vec::new();
        for (i, thing) in things.iter().enumerate() {
            for (j, verb) in verbs.iter().enumerate() {
                out.push(format!("The {thing} {verb} row{} after the column{} is sorted", i * 7 + j, i + j * 11));
            }
        }
        out
    }

    fn nearest(texts: &[&str], asked: &str, floor: f64) -> Vec<usize> {
        let others = others();
        let all = texts.iter().copied().chain(others.iter().map(String::as_str)).enumerate();
        Texts::new(all).nearest(asked, floor).into_iter().map(|(at, _)| at).collect()
    }

    #[test]
    fn a_lesson_written_in_other_words_is_the_same_lesson() {
        let known = "`gh run list --commit` takes the full hash only: given a short one it answers with an empty list and no error";
        let again = "gh run list -c accepts only a full hash; a short one silently gives an empty list, and the waiting loop never ends";
        assert_eq!(nearest(&[known], again, SAME), [0]);
    }

    #[test]
    fn an_ending_does_not_part_two_texts() {
        let known = "Резервная копия базы снимается перед миграцией схемы";
        assert_eq!(nearest(&[known], "Снимать резервные копии базы до каждой миграции схемы", SAME), [0]);
    }

    #[test]
    fn a_text_about_another_thing_is_not_near() {
        let known = "`gh run list --commit` takes the full hash only: given a short one it answers with an empty list and no error";
        assert!(nearest(&[known], "The list of invoices is empty after a month is closed", ABOUT).is_empty());
        assert!(nearest(&[known], "", ABOUT).is_empty());
    }

    #[test]
    fn a_line_of_a_plan_meets_what_was_decided_about_it() {
        let decided = "The reader tells homographs apart: a word that is two words counts as known when either is, and the coverage says which it took";
        let near = nearest(&["Tokens live for a day", decided], "Homographs in the reader and the coverage", ABOUT);
        assert_eq!(near, [1]);
    }

    #[test]
    fn a_record_that_has_only_begun_resembles_nothing() {
        let few = ["The footer is lost", "The footer is lost again"];
        assert!(Texts::new(few.into_iter().enumerate()).nearest("The footer is lost", ABOUT).is_empty());
    }
}
