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

/// What a line of `words/levels.txt` says of its words.
#[derive(Debug, Clone, Copy)]
struct Meaning {
    step: Step,
    leads: bool,
}

/// What `words/levels.txt` says.
#[derive(Default)]
struct Levels {
    phrases: Phrases<Meaning>,
    /// Ends of longer words: "-leiter" in "Projektleiter".
    endings: Vec<(String, Meaning)>,
}

static LEVELS: LazyLock<Levels> = LazyLock::new(|| {
    let mut levels = Levels::default();
    for line in lines(include_str!("words/levels.txt")) {
        let (number, said) = line.split_once(' ').expect("a number and words");
        let leading = said.strip_prefix("leads: ");
        let meaning = Meaning {
            step: Step::ALL[number.parse::<usize>().expect("the number of a step")],
            leads: leading.is_some(),
        };
        for phrase in entries(leading.unwrap_or(said)) {
            let mut words: Vec<_> = spelled_alike(phrase).iter().map(|word| root(&word.plain)).collect();
            if phrase.starts_with('-') {
                levels.endings.push((words.remove(0), meaning));
            } else {
                levels.phrases.add(words, meaning);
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
    /// Who has it leads others: a "supervisor", and not a "senior".
    pub leads: bool,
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
            .map(|(count, meaning)| (count, *meaning))
            .or_else(|| ending().map(|(_, meaning)| (1, *meaning)));
        if let Some((count, Meaning { step, leads })) = found {
            let is_number = count == 1 && roots[at].bytes().all(|sign| b"iv0123456789".contains(&sign));
            said.push(Said {
                first: at,
                count,
                step,
                leads,
                is_number,
            });
        }
        at += found.map_or(1, |(count, _)| count);
    }
    said
}

/// The most years someone asks of another in earnest. A bigger number is the age of a company, or of the applicant.
const MOST_YEARS: i64 = 20;

/// The years of work a job asks for: "3-5 years" goes from three to five.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Years {
    pub least: i64,
    pub most: i64,
}

impl Years {
    fn with(self, years: i64) -> Self {
        Self {
            least: self.least.min(years),
            most: self.most.max(years),
        }
    }

    /// The step of someone with so many years who is right for it, or of the one who comes closest.
    pub fn step(self, own: Option<i64>) -> Step {
        Step::after(own.unwrap_or(self.least).clamp(self.least, self.most))
    }
}

/// The years of work a text asks for, and the most of several, since a job that wants "5 years as a cook, 1 year with a
/// grill" wants five. Nothing when it names none.
pub fn years_asked(text: &str) -> Option<Years> {
    let signs = text.as_bytes();
    let mut asked: Vec<Years> = Vec::new();
    // Where the number before this one ends, and whether it was one of years of work.
    let mut before = None;
    let mut at = 0;
    while let Some(found) = signs[at..].iter().position(u8::is_ascii_digit) {
        let start = at + found;
        let count = signs[start..].iter().take_while(|sign| sign.is_ascii_digit()).count();
        at = start + count;
        let years: Option<i64> = text[start..at].parse().ok().filter(|years| *years <= MOST_YEARS);
        let (between, is_after_one) = before.map_or(("", false), |(end, is_one)| (&text[end..start], is_one));
        let ends_a_range = ends_a_range(between);
        let part_of_a_word =
            start > 0 && (signs[start - 1].is_ascii_alphanumeric() || b".,$-".contains(&signs[start - 1]));
        let is_one = match ends_a_range {
            true => is_after_one,
            false => years.is_some() && !part_of_a_word && are_years_of_work(&text[..start], &text[at..]),
        };
        before = Some((at, is_one));
        let Some(years) = years.filter(|_| is_one) else {
            continue;
        };
        match asked.last_mut() {
            Some(last) if is_after_one && (ends_a_range || is_a_choice(between)) => *last = last.with(years),
            _ => asked.push(Years {
                least: years,
                most: years,
            }),
        }
    }
    asked.into_iter().max_by_key(|years| years.least)
}

const YEARS: [&str; 14] = [
    "year", "yr", "yrs", "jahr", "jahre", "jahren", "ans", "annee", "annees", "ano", "anos", "anni", "jaar", "jaren",
];

const MONTHS: [&str; 8] = ["month", "months", "monat", "monate", "mois", "meses", "mesi", "maanden"];

fn is_year(word: &str) -> bool {
    YEARS.contains(&word) || YEARS.contains(&root(word).as_str())
}

/// Whether two numbers with this between them are the two ends of one: "3–5 years", "3 to 5", "three (3) bis fünf (5)".
fn ends_a_range(between: &str) -> bool {
    const TO: [&str; 8] = ["to", "bis", "a", "and", "und", "y", "et", "tot"];
    const LETTERS: usize = 24;
    if between.len() > LETTERS || between.contains('\n') {
        return false;
    }
    let said = spaced(between);
    let words: Vec<&str> = said.split_whitespace().filter(|word| !is_year(word)).collect();
    match words[..] {
        [] => between.contains(['-', '\u{2013}', '\u{2014}']),
        [to] => TO.contains(&to),
        [to, _] => TO.contains(&to) && between.ends_with('('),
        _ => false,
    }
}

/// Whether one of two numbers with this between them is enough: "4 years with a degree, or 6 without", "a Bachelor's and 5
/// years or a Master's and 3". In "5 years with React or Vue and 3 with Go" both are asked for.
fn is_a_choice(between: &str) -> bool {
    const OR: [&str; 4] = ["or", "oder", "ou", "o"];
    const LITTLE: [&str; 8] = ["at", "least", "minimum", "mindestens", "au", "moins", "al", "menos"];
    const DEGREES: [&str; 8] = [
        "degree",
        "master",
        "bachelor",
        "phd",
        "diploma",
        "doctorate",
        "ms",
        "mba",
    ];
    if between.contains(['\n', '.', ';', '•']) {
        return false;
    }
    let said = spaced(between);
    let words: Vec<&str> = said.split_whitespace().collect();
    let after = words
        .iter()
        .rposition(|word| OR.contains(word))
        .map(|or| &words[or + 1..]);
    after.is_some_and(|after| {
        after.iter().all(|word| LITTLE.contains(word))
            || after.iter().any(|word| DEGREES.contains(&root(word).as_str()))
    })
}

/// Whether the number between these is one of years, and years of work.
fn are_years_of_work(before: &str, after: &str) -> bool {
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
    // "5+ years", "3 to 5 years", "2 (two) years", but not "6 months to 1 year"
    let unit = words
        .by_ref()
        .take(4)
        .find(|word| is_year(word) || MONTHS.contains(word));
    if !unit.is_some_and(is_year) {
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
            ("5+ years of experience in sales", Some((5, 5))),
            ("Minimum 2 (two) years of relevant work", Some((2, 2))),
            ("1 year with a grill, 4 years experience as a cook", Some((4, 4))),
            ("Mindestens 3 Jahre Berufserfahrung", Some((3, 3))),
            ("Expérience de 5 ans minimum", Some((5, 5))),
            ("2 años de experiencia", Some((2, 2))),
            ("2 years of work in sales\n- 5 years of work with cars", Some((5, 5))),
            ("We have 40 years of experience", None),
            ("Must be 18 years old", None),
            ("For the past 10 years our experience shows", None),
            ("Earn $15 a year", None),
            ("No experience needed", None),
            ("6 months to 1 year of experience", Some((1, 1))),
            ("18-24 months of experience, 2 years of college", Some((2, 2))),
            ("Minimaal 3 jaar werkervaring", Some((3, 3))),
        ] {
            let years = years.map(|(least, most)| Years { least, most });
            assert_eq!(years_asked(text), years, "{text}");
        }
    }

    #[test]
    fn a_range_of_years_has_two_ends_however_it_is_written() {
        for text in [
            "At least 3-5 years experience",
            "3\u{2013}5 years of experience in sales",
            "3 \u{2013} 5 years of experience",
            "3 - 5 years of experience",
            "3 to 5+ years of experience",
            "three (3) to five (5) years of experience",
            "Between 3 and 5 years of relevant work",
            "3 bis 5 Jahre Berufserfahrung",
            "3 à 5 ans d'expérience",
            "De 3 a 5 años de experiencia",
            "3 tot 5 jaar ervaring",
            "3 years of experience with a degree, or 5 years of experience without",
            "A Bachelor's and 5 years of experience or a Master's and 3 years of experience",
        ] {
            assert_eq!(years_asked(text), Some(Years { least: 3, most: 5 }), "{text}");
        }
        // Both are asked for here.
        let both = "5 years of experience with React or Vue and 3 years of work with Go";
        assert_eq!(years_asked(both), Some(Years { least: 5, most: 5 }));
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

    #[test]
    fn a_word_for_a_level_says_whether_one_leads_others() {
        let leads = |word: &str| said_in(&[root(word)]).first().is_some_and(|said| said.leads);
        assert!(["supervisor", "foreman", "manager", "director"].into_iter().all(leads));
        assert!(
            !["senior", "expert", "lead", "principal", "junior"]
                .into_iter()
                .any(leads)
        );
    }
}
