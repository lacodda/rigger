//! What a mistyped name was meant to be.
//!
//! Said as a question and never acted on: a wrong guess carried out is worse
//! than none.

/// The known names nearest to one that is not among them, in the order they
/// are known: those that begin with what was typed, else those fewest slips
/// away - a letter more, less, wrong or out of its place. Empty when nothing is
/// near enough to be what was meant.
pub fn nearest<'a>(typed: &str, known: &[&'a str]) -> Vec<&'a str> {
    let typed = typed.to_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }
    let begun: Vec<&str> = known.iter().copied().filter(|name| name.to_lowercase().starts_with(&typed)).collect();
    if !begun.is_empty() {
        return begun;
    }
    // A slip in three letters: `kls` may be `kasl`, `xyz` is nobody.
    let allowed = typed.chars().count().div_ceil(3);
    let slips: Vec<(usize, &str)> = known
        .iter()
        .map(|name| (strsim::damerau_levenshtein(&typed, &name.to_lowercase()), *name))
        .filter(|(slips, _)| *slips <= allowed)
        .collect();
    let fewest = slips.iter().map(|(slips, _)| *slips).min();
    slips.iter().filter(|(slips, _)| Some(*slips) == fewest).map(|(_, name)| *name).collect()
}

/// `; did you mean alpha or beta?` - or nothing, when nothing is near, or when
/// so much is that naming it would be a list of everything.
pub fn did_you_mean(typed: &str, known: &[&str]) -> String {
    match nearest(typed, known).as_slice() {
        [] => String::new(),
        [only] => format!("; did you mean {only}?"),
        [rest @ .., last] if rest.len() < 4 => format!("; did you mean {} or {last}?", rest.join(", ")),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: [&str; 6] = ["sample", "widget", "gadget", "delta", "delta-server", "acme"];

    #[test]
    fn a_slip_is_told_from_another_name() {
        assert_eq!(nearest("smaple", &KNOWN), ["sample"]);
        assert_eq!(nearest("Sampel", &KNOWN), ["sample"]);
        assert_eq!(nearest("delat", &KNOWN), ["delta"]);
        // Begun and left off, it may be either of them.
        assert_eq!(nearest("delt", &KNOWN), ["delta", "delta-server"]);
        assert_eq!(nearest("wadget", &KNOWN), ["widget", "gadget"]);
        for nobody in ["ghost", "xyz", ""] {
            assert!(nearest(nobody, &KNOWN).is_empty(), "{nobody}");
        }
    }

    #[test]
    fn what_was_meant_is_asked_and_a_crowd_is_not_named() {
        assert_eq!(did_you_mean("smaple", &KNOWN), "; did you mean sample?");
        assert_eq!(did_you_mean("wadget", &KNOWN), "; did you mean widget or gadget?");
        assert_eq!(did_you_mean("ghost", &KNOWN), "");
        let crowd = ["note-1", "note-2", "note-3", "note-4", "note-5"];
        assert_eq!(did_you_mean("note", &crowd), "");
    }
}
