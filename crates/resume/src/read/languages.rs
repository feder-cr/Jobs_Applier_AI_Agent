//! Spoken languages.

use crate::document::Spoken;
use crate::letters::is_letter;
use crate::pattern::patterns;
use std::collections::HashSet;
use std::sync::LazyLock;

/// So that a "Languages" list of Java and Python stays with the skills.
static SPOKEN: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    "english spanish french german italian portuguese chinese mandarin cantonese japanese korean hindi arabic russian \
     dutch swedish norwegian danish finnish polish czech slovak hungarian romanian bulgarian greek turkish hebrew persian \
     farsi urdu bengali bangla punjabi tamil telugu marathi gujarati kannada malayalam vietnamese thai indonesian malay \
     tagalog filipino swahili ukrainian serbian croatian bosnian slovenian lithuanian latvian estonian catalan basque \
     galician irish welsh afrikaans amharic yoruba hausa igbo zulu nepali sinhala burmese khmer mongolian kazakh uzbek \
     azerbaijani georgian armenian albanian macedonian icelandic maltese luxembourgish latin español espanol français \
     francais deutsch italiano português portugues nederlands englisch französisch spanisch italienisch portugiesisch \
     polnisch russisch türkisch arabisch chinesisch niederländisch tschechisch ukrainisch rumänisch ungarisch griechisch \
     schwedisch dänisch inglés anglais inglese"
        .split(' ')
        .collect()
});

patterns! {
    FLUENCY = r"(?i)^(native|speaker|fluent|fluency|basic|conversational|intermediate|advanced|professional|elementary|beginner|working|bilingual|proficient|proficiency|limited|full|mother|tongue|level|good|excellent|muttersprache|muttersprachler|fließend|verhandlungssicher|grundkenntnisse|gut|[abc][12])$";
    FLUENCY_FIRST = r"(?i)^(native|fluent|basic|conversational|intermediate|advanced|professional|elementary|beginner)\s+(.+)$";
    LANGUAGE = r"^(\p{L}+(?: \p{L}+)?)\s*(?:\(([^)]+)\)|[:–—-]\s*(.+))?$";
    JOINS = r"(?i)^(and|&|or|und|y|et|e)$";
    FLUENT_IN = r"(?i)^(?:i am |i'm )?(fluent|native|proficient|conversational)(?: speaker)? in (.+)$";
    AND = r"\s*,\s*|\s+and\s+";
}

fn is_spoken(name: &str) -> bool {
    name.to_lowercase().split_whitespace().any(|word| SPOKEN.contains(word))
}

/// "Native speaker", "C1", not "Basic Python".
fn is_fluency(text: &str) -> bool {
    let words = text.split(|one: char| one.is_whitespace() || "()[],.:;–—-".contains(one));
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    (1..=4).contains(&words.len()) && words.iter().all(|word| FLUENCY.is_match(word))
}

fn spoken(language: &str, fluency: Option<&str>) -> Spoken {
    Spoken {
        language: language.to_owned(),
        fluency: fluency.map(|fluency| fluency.trim().to_owned()),
    }
}

/// "English (Native)", "Spanish – B2", "German: basic", "Native English", "German Native speaker".
fn language_of(raw: &str) -> Option<Spoken> {
    let item = raw.trim_end_matches(['.', ';']).trim();
    if let Some(found) = FLUENCY_FIRST.captures(item).filter(|found| is_spoken(&found[2])) {
        return Some(spoken(&found[2], Some(&found[1])));
    }
    if let Some(found) = LANGUAGE.captures(item).filter(|found| is_spoken(&found[1])) {
        let fluency = found.get(2).or(found.get(3));
        return Some(spoken(&found[1], fluency.map(|fluency| fluency.as_str())));
    }
    let (first, rest) = item.split_once(' ')?;
    (is_spoken(first) && is_fluency(rest)).then(|| spoken(first, Some(rest)))
}

/// "German — Native speaker English — Full professional": split before each language after the first.
fn apart(item: &str) -> Vec<String> {
    let words: Vec<_> = item.split(' ').collect();
    let starts = |at: &usize| {
        let word = words[*at];
        is_spoken(&word.chars().filter(|one| is_letter(*one)).collect::<String>())
            && !word.starts_with(['(', ':', '–', '—', '-'])
            && !JOINS.is_match(words[at - 1])
    };
    let mut ends: Vec<_> = (1..words.len()).filter(starts).collect();
    ends.push(words.len());
    let mut from = 0;
    let parts: Vec<_> = ends
        .into_iter()
        .map(|end| words[std::mem::replace(&mut from, end)..end].join(" "))
        .collect();
    let all = is_spoken(words[0]) && parts.iter().all(|part| language_of(part).is_some());
    if all { parts } else { vec![item.to_owned()] }
}

/// The items of a "Languages" section that are spoken, and the rest (Java, Python) for the skills.
pub(super) fn languages_of<'a>(items: impl IntoIterator<Item = &'a str>) -> (Vec<Spoken>, Vec<String>) {
    let (mut languages, mut rest) = (Vec::<Spoken>::new(), Vec::new());
    for item in items {
        if let Some(found) = FLUENT_IN.captures(item.trim_end_matches('.'))
            && let Some(all) = AND.split(&found[2]).map(language_of).collect::<Option<Vec<_>>>()
        {
            languages.extend(all.into_iter().map(|one| spoken(&one.language, Some(&found[1]))));
            continue;
        }
        for part in apart(item) {
            if let Some(one) = language_of(&part) {
                languages.push(one);
                continue;
            }
            // "German", then "Native speaker" on the next line.
            match languages
                .last_mut()
                .filter(|last| last.fluency.is_none() && is_fluency(&part))
            {
                Some(last) => last.fluency = Some(part),
                None => rest.push(part),
            }
        }
    }
    (languages, rest)
}
