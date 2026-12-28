//! A title in its parts: "Nurse (RN) - Night shift" has three.

use crate::words::{Word, root, spelled_alike};
use crate::work::is_and;

/// A word of a title, and where it stands.
pub struct Placed<'a> {
    pub word: Word<'a>,
    /// As it is compared.
    pub root: String,
    /// Which part of the title it is in, from 0.
    pub part: usize,
    /// It is one of two that stand for each other: a slash, or a word such as "and", comes before it.
    pub or: bool,
    /// The part of the title behind a word such as "for" or "at" says for whom or where, and not what.
    pub behind: bool,
}

/// The words of a title in their parts, without the endings and signs that say it is for women and men.
pub fn placed(title: &str) -> Vec<Placed<'_>> {
    const BEHIND: [&str; 24] = [
        "of", "for", "to", "in", "at", "with", "by", "from", "within", "fur", "im", "am", "mit", "bei", "pour", "chez",
        "para", "con", "sur", "per", "presso", "voor", "met", "bij",
    ];
    let mut placed: Vec<Placed> = Vec::new();
    let mut part = 0;
    let mut behind = false;
    for word in without_gender(spelled_alike(title)) {
        // "$22/hr" is no human resources.
        let is_unit = |before: &Placed| before.word.plain.ends_with(char::is_numeric) && word.plain == "hr";
        if placed.last().is_some_and(is_unit) {
            continue;
        }
        if !placed.is_empty() && is_new_part(word.gap) {
            (part, behind) = (part + 1, false);
        }
        let is_first = placed.last().is_none_or(|before| before.part != part);
        behind |= !is_first && BEHIND.contains(&word.plain.as_str());
        placed.push(Placed {
            root: root(&word.plain),
            or: word.gap.contains(['/', '&', '+']) || is_and(&word.plain),
            word,
            part,
            behind,
        });
    }
    placed
}

/// A comma, a bracket or a dash with room around it begins a new part. A dash inside a word does not.
fn is_new_part(gap: &str) -> bool {
    const SIGNS: [char; 15] = [
        ',', '|', '(', ')', '[', ']', ':', ';', '\u{2013}', '\u{2014}', '•', '·', '@', '\n', '*',
    ];
    gap.contains(SIGNS) || gap.contains(" -") || gap.contains("- ")
}

/// Leaves out what makes a title one for all: "(m/w/d)", "H/F", "Entwickler:in", "ingénieur-e", "vendedor/a".
fn without_gender(words: Vec<Word<'_>>) -> Vec<Word<'_>> {
    const LETTERS: [&str; 14] = [
        "m", "w", "f", "d", "h", "x", "v", "i", "k", "div", "gn", "mwd", "mfd", "fhx",
    ];
    const ENDINGS: [&str; 19] = [
        "e", "ne", "se", "te", "euse", "trice", "rice", "ere", "iere", "ienne", "in", "innen", "a", "o", "as", "os",
        "es", "ra", "fe",
    ];
    let is_letter = |at: usize| words.get(at).is_some_and(|word| LETTERS.contains(&word.plain.as_str()));
    let is_joined = |at: usize| {
        words
            .get(at)
            .is_some_and(|word| ["/", "|", "-"].contains(&word.gap.trim()))
    };
    let is_ending = |at: usize| {
        let word = &words[at];
        let is_joined = match word.gap {
            "/" | "(" | ":" | "*" | "_" | "/-" | "·" => true,
            // "check-in" and "a.m." have these too.
            "-" | "." => word.plain != "in" && word.plain != "a",
            _ => false,
        };
        is_joined && at > 0 && words[at - 1].plain.len() > 3 && ENDINGS.contains(&word.plain.as_str())
    };
    let is_gender = |at: usize| {
        let with_another = at > 0 && is_joined(at) && is_letter(at - 1) || is_joined(at + 1) && is_letter(at + 1);
        is_letter(at) && with_another || is_ending(at)
    };
    let left_out: Vec<bool> = (0..words.len()).map(is_gender).collect();
    let mut kept: Vec<Word> = Vec::with_capacity(words.len());
    for (at, mut word) in words.into_iter().enumerate() {
        // Its bracket goes with it: "Chef(fe) de projet" has one part.
        if at > 0 && left_out[at - 1] {
            word.gap = word.gap.strip_prefix(')').unwrap_or(word.gap);
        }
        if !left_out[at] {
            kept.push(word);
        }
    }
    kept
}
