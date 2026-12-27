//! How a text is seen when two resumes are compared: its words, and where they come from.

use std::collections::HashSet;
use std::sync::LazyLock;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

pub(crate) fn is_letter(one: char) -> bool {
    one.general_category_group() == GeneralCategoryGroup::Letter
}

pub(crate) fn is_capital(one: char) -> bool {
    one.general_category() == GeneralCategory::UppercaseLetter
}

#[cfg(feature = "read")]
pub(crate) fn is_small(one: char) -> bool {
    one.general_category() == GeneralCategory::LowercaseLetter
}

/// A letter, or a digit of any script.
pub(crate) fn is_solid(one: char) -> bool {
    is_letter(one) || one.is_numeric()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Word<'a> {
    /// As written: "Node.js".
    pub text: &'a str,
    /// To compare with: "nodejs".
    pub key: String,
    /// The first word of a sentence has a capital whatever it means.
    pub first: bool,
}

/// The same word however it is written: "Node.js" and "NodeJS", "API" and "APIs", "Ana" and "Ana's".
pub(crate) fn key_of(word: &str) -> String {
    let word = word
        .strip_suffix("'s")
        .or_else(|| word.strip_suffix("’s"))
        .unwrap_or(word);
    let singular = word
        .strip_suffix('s')
        .filter(|rest| rest.chars().nth(1).is_some() && rest.chars().all(is_capital));
    singular
        .unwrap_or(word)
        .to_lowercase()
        .chars()
        .filter(|one| is_solid(*one) || matches!(one, '+' | '#'))
        .collect()
}

pub(crate) fn words_of(text: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut at = 0;
    let mut inside = false;
    while let Some(one) = text[at..].chars().next() {
        let length = if inside { 0 } else { word_length(&text[at..]) };
        if length > 0 {
            let written = &text[at..at + length];
            words.push(Word {
                text: written,
                key: key_of(written),
                first: begins_sentence(&text[..at]),
            });
        }
        at += length.max(one.len_utf8());
        inside = text[..at].ends_with(is_solid);
    }
    words
}

/// How long the word is that a text begins with: ".NET", "C++", "O’Neill", "Node.js". 0 when it begins with none.
fn word_length(text: &str) -> usize {
    let word = text.strip_prefix('.').unwrap_or(text);
    if !word.starts_with(is_solid) {
        return 0;
    }
    let inner = ['.', '\'', '’'];
    let run = word
        .find(|one| !is_solid(one) && !inner.contains(&one))
        .unwrap_or(word.len());
    let word = &word[word[..run].trim_end_matches(inner).len()..];
    text.len() - word.trim_start_matches(['+', '#']).len()
}

/// Whether what comes after this text begins a sentence.
fn begins_sentence(before: &str) -> bool {
    let near = before
        .char_indices()
        .nth_back(5)
        .map_or(before, |(at, _)| &before[at..]);
    let end = near.trim_end_matches(|one: char| one.is_whitespace() || matches!(one, '"' | '“' | '„' | '('));
    end.is_empty() || (end.ends_with(['.', '!', '?']) && near[end.len()..].starts_with(char::is_whitespace))
}

static FEW: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "a an the and or of in on at to for from with by as is are was were be been it its this that these those their our my \
     i we they he she his her who which while when than then so into over per via also not no but all each every more most \
     both through across within between using used new including \
     der die das den dem des ein eine einer eines einem einen und oder von vom mit für in im an am auf aus bei beim bis zu \
     zur zum als ist sind war wurde wurden sich nach vor über unter durch sowie auch nicht pro je ich wir"
        .split_whitespace()
        .collect()
});

/// "training", "trained" and "trains" are one word here. Rough, and good enough to see where a sentence comes from.
fn stem(key: &str) -> String {
    let stem = ["ing", "ed", "es", "en", "er", "e", "s", "n"]
        .iter()
        .filter_map(|end| key.strip_suffix(end))
        .find(|stem| stem.chars().nth(2).is_some());
    stem.unwrap_or(key).chars().take(6).collect()
}

/// The words that carry a text's meaning, each once.
pub(crate) fn stems_of(text: &str) -> HashSet<String> {
    let words = words_of(text).into_iter().map(|word| word.key);
    words
        .filter(|key| !key.is_empty() && !FEW.contains(key.as_str()))
        .map(|key| stem(&key))
        .collect()
}

/// Whether at least half of a text's words are found in a source.
pub(crate) fn comes_from(text: &HashSet<String>, source: &HashSet<String>) -> bool {
    !text.is_empty() && text.intersection(source).count() * 2 >= text.len()
}
