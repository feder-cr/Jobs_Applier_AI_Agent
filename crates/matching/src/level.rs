//! How far along someone is in their work, and how far along a job wants them to be.

use crate::words::{Phrases, entries, lines, plain, root, spelled_alike};
use contract::Level;
use std::sync::LazyLock;

/// The steps of a career, from the first to the last. The numbers in `words/levels.txt` are these, from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Learning,
    Starting,
    Settled,
    Senior,
    Leading,
    Directing,
    OnTop,
}

impl Step {
    const ALL: [Self; 7] = [
        Self::Learning,
        Self::Starting,
        Self::Settled,
        Self::Senior,
        Self::Leading,
        Self::Directing,
        Self::OnTop,
    ];

    /// How many steps it is up from another one. Below 0 when it is down.
    pub fn up_from(self, other: Self) -> i32 {
        self as i32 - other as i32
    }

    /// Where these years bring someone when their title does not say. Years alone make nobody lead others.
    pub fn after(years: i64) -> Self {
        match years {
            ..=1 => Self::Starting,
            2..=4 => Self::Settled,
            _ => Self::Senior,
        }
    }
}

/// A job has a level even where nobody looked closely: "mid" is what many say who do not know, so it says nothing.
pub fn step_of(level: Level) -> Option<Step> {
    match level {
        Level::Internship => Some(Step::Learning),
        Level::Entry => Some(Step::Starting),
        Level::Mid => None,
        Level::Senior => Some(Step::Senior),
    }
}

/// What `words/levels.txt` says.
#[derive(Default)]
struct Levels {
    phrases: Phrases<Step>,
    /// Ends of longer words: "-leiter" in "Projektleiter".
    endings: Vec<(String, Step)>,
}

static LEVELS: LazyLock<Levels> = LazyLock::new(|| {
    let mut levels = Levels::default();
    for line in lines(include_str!("words/levels.txt")) {
        let (number, said) = line.split_once(' ').expect("a number and words");
        let step = Step::ALL[number.parse::<usize>().expect("the number of a step")];
        for phrase in entries(said) {
            let mut words: Vec<_> = spelled_alike(phrase).iter().map(|word| root(&word.plain)).collect();
            if phrase.starts_with('-') {
                levels.endings.push((words.remove(0), step));
            } else {
                levels.phrases.add(words, step);
            }
        }
    }
    levels
});

/// Words of a title that say a level: where they stand, and which.
#[derive(Debug, Clone, Copy)]
pub struct Said {
    pub first: usize,
    pub count: usize,
    pub step: Step,
    /// It is a number, such as "II".
    pub is_number: bool,
}

/// All that a title says of a level. `roots` are its words as they are compared.
pub fn said_in(roots: &[String]) -> Vec<Said> {
    let mut said = Vec::new();
    let mut at = 0;
    while at < roots.len() {
        let ending = || {
            LEVELS
                .endings
                .iter()
                .find(|(ending, _)| roots[at].ends_with(ending.as_str()))
        };
        let phrase = LEVELS.phrases.at_start_of(&roots[at..]);
        let found = phrase
            .map(|(count, step)| (count, *step))
            .or_else(|| ending().map(|(_, step)| (1, *step)));
        if let Some((count, step)) = found {
            let is_number = count == 1 && roots[at].bytes().all(|sign| b"iv0123456789".contains(&sign));
            said.push(Said {
                first: at,
                count,
                step,
                is_number,
            });
        }
        at += found.map_or(1, |(count, _)| count);
    }
    said
}

/// The most years someone asks of another in earnest. A bigger number is the age of a company, or of the applicant.
const MOST_YEARS: i64 = 20;

/// The years of work a text asks for: the least of "3-5 years", and the most of several, since a job that wants "5 years
/// as a cook, 1 year with a grill" wants five. Nothing when it names none.
pub fn years_asked(text: &str) -> Option<i64> {
    let signs = text.as_bytes();
    let mut most = None;
    let mut at = 0;
    while let Some(found) = signs[at..].iter().position(u8::is_ascii_digit) {
        let start = at + found;
        let count = signs[start..].iter().take_while(|sign| sign.is_ascii_digit()).count();
        at = start + count;
        let part_of_a_word =
            start > 0 && (signs[start - 1].is_ascii_alphanumeric() || b".,$-".contains(&signs[start - 1]));
        let Some(years) = text[start..at].parse().ok().filter(|years| *years <= MOST_YEARS) else {
            continue;
        };
        if !part_of_a_word && are_years_of_work(&text[..start], &text[at..]) {
            most = most.max(Some(years));
        }
    }
    most
}

/// Whether the number between these is one of years, and years of work.
fn are_years_of_work(before: &str, after: &str) -> bool {
    const YEARS: [&str; 12] = [
        "year", "yr", "yrs", "jahr", "jahre", "jahren", "ans", "annee", "annees", "ano", "anos", "anni",
    ];
    const OF_WORK: [&str; 11] = [
        "experi",
        "erfahrung",
        "berufs",
        "esperienz",
        "ervaring",
        "work",
        "track",
        "practice",
        "hands",
        "relevant",
        "proven",
    ];
    const NOT_OF_WORK: [&str; 9] = [
        "old",
        "age",
        "alt",
        "over the",
        "past",
        "last",
        "history",
        "founded",
        "for more than",
    ];
    let after = words_near(after);
    let mut words = after.split(' ').filter(|word| !word.is_empty());
    // "5+ years", "3 to 5 years", "2 (two) years"
    let mut in_between = words.by_ref().take(4);
    if !in_between.any(|word| YEARS.contains(&root(word).as_str()) || YEARS.contains(&word)) {
        return false;
    }
    let before = words_near_the_end(before);
    let is_old =
        NOT_OF_WORK.iter().any(|word| before.contains(word)) || after.contains(" old") || after.contains(" of age");
    !is_old && OF_WORK.iter().any(|word| after.contains(word) || before.contains(word))
}

const LETTERS_NEAR: usize = 70;

fn words_near(text: &str) -> String {
    let near: String = text
        .chars()
        .take(LETTERS_NEAR)
        .take_while(|sign| *sign != '\n')
        .collect();
    spaced(&near)
}

fn words_near_the_end(text: &str) -> String {
    let near: Vec<char> = text
        .chars()
        .rev()
        .take(LETTERS_NEAR / 2)
        .take_while(|sign| *sign != '\n')
        .collect();
    spaced(&near.into_iter().rev().collect::<String>())
}

fn spaced(text: &str) -> String {
    plain(text).replace(|sign: char| !sign.is_alphabetic(), " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_of_work_are_told_from_other_years() {
        for (text, years) in [
            ("5+ years of experience in sales", Some(5)),
            ("At least 3-5 years experience", Some(3)),
            ("Minimum 2 (two) years of relevant work", Some(2)),
            ("1 year with a grill, 4 years experience as a cook", Some(4)),
            ("Mindestens 3 Jahre Berufserfahrung", Some(3)),
            ("Expérience de 5 ans minimum", Some(5)),
            ("2 años de experiencia", Some(2)),
            ("We have 40 years of experience", None),
            ("Must be 18 years old", None),
            ("For the past 10 years our experience shows", None),
            ("Earn $15 a year", None),
            ("No experience needed", None),
        ] {
            assert_eq!(years_asked(text), years, "{text}");
        }
    }

    #[test]
    fn a_title_says_its_level() {
        let step = |title: &str| {
            let roots: Vec<_> = spelled_alike(title).iter().map(|word| root(&word.plain)).collect();
            said_in(&roots).first().map(|said| said.step)
        };
        assert_eq!(step("Junior Developer"), Some(Step::Starting));
        assert_eq!(step("Senior Manager"), Some(Step::Directing));
        assert_eq!(step("Praktikantin"), Some(Step::Learning));
        assert_eq!(step("Nurse"), None);
    }
}
