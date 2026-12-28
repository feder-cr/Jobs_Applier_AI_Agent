//! What to type into a search for the work of a title: the part that names it, without its level, without whom it is done for,
//! and without what is there for the reader only, such as "full time" or "(m/w/d)".

use super::names::{Found, named};
use super::parts::Placed;
use super::{HEADS, Parsed, Sure, Title};
use crate::skills::names_a_skill;
use crate::studies::work_after;
use crate::work::{Head, LEXICON, is_small};
use std::ops::Range;

/// The works that one title names: "Barista / Shift Supervisor" is two, and someone with both is right for either. "Senior /
/// Lead Engineer" is one, and so is "CNC Operator / Programmer".
pub fn halves(title: &str) -> Vec<&str> {
    let halves: Vec<&str> = title.split(" / ").map(str::trim).collect();
    let says_the_work = |half: &str| {
        let title = Title::read(half);
        // A "programmer" behind a slash can be one of machines.
        title.sure == Sure::Named && !title.is_general && half.to_lowercase() != "programmer"
    };
    let are_titles = says_the_work(halves[0])
        && halves
            .iter()
            .all(|half| says_the_work(half) || half.split_whitespace().count() > 1);
    if are_titles { halves } else { vec![title] }
}

/// A title as one would type it into a search.
pub fn searched(title: &str) -> String {
    let parsed = Parsed::new(without_what_follows(title));
    // One of "Barista / Cashier" is enough: the other is a search of its own when it was a job of its own.
    let mut names: Vec<&Found> = parsed.found.iter().collect();
    names.sort_by_key(|name| name.first());
    let end = parsed.words.len();
    let Some(name) = names.first() else {
        return parsed.written(parsed.wanted(None, 0..end));
    };
    // "Engineer, Software" is looked for as "Software Engineer".
    let is_of_one_part = |place: &usize| parsed.words[*place].part == parsed.words[name.first()].part;
    if !name.places.iter().all(is_of_one_part) {
        return parsed.written(name.places.clone());
    }
    let end = names
        .iter()
        .map(|other| other.first())
        .find(|first| *first > name.first())
        .unwrap_or(end);
    let wanted = parsed.wanted(Some(name), parsed.start_of_work(name)..end);
    match parsed.subject_of(name, &wanted) {
        Some(subject) if name.head == Head::Last => parsed.written(subject) + " " + &parsed.written(wanted),
        Some(subject) => parsed.written(wanted) + " " + &parsed.written(subject),
        None => parsed.written(wanted),
    }
}

/// Words that only the one people work for stands behind.
pub const FOR_WHOM: [&str; 5] = ["at", "bei", "chez", "presso", "bij"];

/// Words that a place or a customer can stand behind, or what the work is about.
const WHERE: [&str; 17] = [
    "in", "within", "from", "for", "im", "am", "fur", "en", "a", "au", "pour", "para", "em", "na", "no", "per", "voor",
];

/// What stands behind these is about the person, or about the one they help.
const ABOUT_THEM: [&str; 24] = [
    "with",
    "to",
    "returning",
    "seeking",
    "looking",
    "searching",
    "available",
    "currently",
    "based",
    "who",
    "specializing",
    "specialising",
    "specialized",
    "specialised",
    "mit",
    "auf",
    "sucht",
    "avec",
    "con",
    "buscando",
    "com",
    "procurando",
    "met",
    "op",
];

/// A title up to where it stops to say what the work is, and begins to say where, for whom, or what else there is to know:
/// "Registered Nurse at Mercy Lakes Hospital", "Registered Nurse returning to work", "Software Engineer / Contract". The
/// name of an employer is never searched for.
fn without_what_follows(title: &str) -> &str {
    let whole = Parsed::new(title);
    let ends = |at: usize| {
        let word = &whole.words[at].word;
        let before = title[..word.end_of_the_one_before()].trim_end();
        let says = |any: &[&str]| any.contains(&word.plain.as_str());
        let is_full_name = || {
            let before = Title::read(before);
            before.sure == Sure::Named && !before.is_general
        };
        let is_the_same_work = || is_full_name() && Title::read(before).kinds == Title::read(title).kinds;
        let is_end = says(&FOR_WHOM) && whole.is_whom(at + 1) && !whole.begins_behind(at)
            || word.gap.contains('/') && is_full_name()
            || says(&ABOUT_THEM) && is_the_same_work()
            || says(&WHERE)
                && whole.is_whom(at + 1)
                && !whole.says_a_subject(at + 1..whole.end_of_part(at))
                && is_the_same_work();
        is_end.then_some(before)
    };
    (1..whole.words.len()).find_map(ends).unwrap_or(title)
}

impl Parsed<'_> {
    /// Whether the name of the work comes only behind this place: "At Northwind as a Baker".
    fn begins_behind(&self, at: usize) -> bool {
        self.sure == Sure::Named
            && self
                .found
                .iter()
                .all(|name| name.places.iter().all(|place| *place > at))
    }

    /// "Owner / Head Baker" begins with the baker: what stands before the slash says nothing of the work.
    fn start_of_work(&self, name: &Found) -> usize {
        let is_slash = |at: &usize| self.words[*at].word.gap.contains('/');
        let slash = (1..=name.first()).rev().find(is_slash);
        slash.filter(|at| !(0..*at).any(|at| self.is_telling(at))).unwrap_or(0)
    }

    /// Whether someone or some place is meant from here on, by an article or a capital: "at the Lakeside Clinic", and not "at
    /// sea".
    fn is_whom(&self, at: usize) -> bool {
        const ARTICLES: [&str; 22] = [
            "the", "a", "an", "our", "my", "der", "die", "das", "dem", "den", "einem", "einer", "la", "le", "les", "l",
            "un", "une", "el", "il", "het", "een",
        ];
        // When all of a title is in small letters, they say nothing.
        let has_capitals = self.words.iter().any(|placed| placed.word.has_capital());
        self.words.get(at).is_some_and(|Placed { word, .. }| {
            word.has_capital() || !has_capitals || ARTICLES.contains(&word.plain.as_str())
        })
    }

    fn end_of_part(&self, at: usize) -> usize {
        let part = self.words[at].part;
        let is_other = |other: &usize| self.words[*other].part != part;
        (at..self.words.len()).find(is_other).unwrap_or(self.words.len())
    }

    /// Whether these words have the name of a line of work or of a skill in them: "molecular biology", and not "Mercy Lakes".
    fn says_a_subject(&self, places: Range<usize>) -> bool {
        const SCIENCES: [&str; 5] = ["ology", "ologie", "ologia", "istry", "nomics"];
        const COMPANIES: [&str; 25] = [
            "lab",
            "labs",
            "laboratory",
            "laboratories",
            "institute",
            "institut",
            "instituto",
            "istituto",
            "university",
            "universitat",
            "universite",
            "universidad",
            "hospital",
            "clinic",
            "center",
            "centre",
            "company",
            "group",
            "inc",
            "llc",
            "ltd",
            "gmbh",
            "ag",
            "biotech",
            "pharma",
        ];
        let words = &self.words[places];
        let text: Vec<&str> = words.iter().map(|placed| placed.word.text).collect();
        let text = text.join(" ");
        let is_known = !named(words, &LEXICON.clues).is_empty() || !named(words, &LEXICON.names).is_empty();
        let is_science = |placed: &Placed| SCIENCES.iter().any(|ending| placed.word.plain.ends_with(ending));
        let is_company = |placed: &Placed| COMPANIES.contains(&placed.word.plain.as_str());
        let is_subject =
            is_known || work_after(&text).is_some() || names_a_skill(&text) || words.iter().any(is_science);
        is_subject && !words.iter().any(is_company)
    }

    /// What a "scientist" is one in, when it stands behind the name: "Senior Scientist, Molecular Biology".
    fn subject_of(&self, name: &Found, wanted: &[usize]) -> Option<Vec<usize>> {
        const MOST_WORDS: usize = 4;
        let is_open = name.kinds.iter().all(|kind| LEXICON.is_of_any_subject(*kind));
        if !is_open || wanted.iter().any(|at| self.is_telling(*at)) {
            return None;
        }
        let from = (name.last() + 1..self.words.len()).find(|at| !self.is_quiet(*at) && !self.is_level(*at))?;
        let subject: Vec<usize> = (from..self.end_of_part(from)).collect();
        (subject.len() <= MOST_WORDS && self.says_a_subject(from..self.end_of_part(from))).then_some(subject)
    }

    /// The places of the words to search for, out of these.
    fn wanted(&self, name: Option<&Found>, places: Range<usize>) -> Vec<usize> {
        let words = &self.words;
        let first = name.map(Found::first);
        let part = first.map_or(0, |at| words[at].part);
        let in_part: Vec<usize> = places
            .filter(|at| words[*at].part == part && !words[*at].word.text.is_empty())
            .collect();
        // "3rd Grade Teacher" would find only those, and "Teacher" all.
        let has_number = first.is_some()
            && in_part
                .iter()
                .any(|at| words[*at].word.plain.starts_with(char::is_numeric));
        // "Head of marketing" without its level is no title, and "line supervisor" says nothing without it.
        let is_needed = |at: usize| {
            let is_before_of = words
                .get(at + 1)
                .is_some_and(|next| next.part == part && is_small(&next.word.plain));
            is_before_of || first.is_none() && HEADS.contains(&words[at].root)
        };
        let is_wanted = |at: usize| {
            let is_before_the_name = first.is_some_and(|first| at < first) && !is_small(&words[at].word.plain);
            let is_noise = match self.is_level(at) {
                true => !is_needed(at),
                false => has_number || is_before_the_name && self.is_quiet(at),
            };
            // The "of" of "chief of staff".
            let joins_the_name =
                is_small(&words[at].word.plain) && at > 0 && self.is_of_the_name(at - 1) && self.is_of_the_name(at + 1);
            self.is_of_the_name(at) || joins_the_name || !is_noise
        };
        let mut wanted: Vec<usize> = in_part.into_iter().filter(|at| is_wanted(*at)).collect();
        // "Registered Nurse Full Time" is looked for as "Registered Nurse".
        let is_full_name = first.is_some() && !self.is_general();
        let says_nothing = |at: usize| {
            is_small(&words[at].word.plain) || is_full_name && self.is_quiet(at) && !self.is_of_the_name(at)
        };
        while wanted.last().is_some_and(|at| says_nothing(*at)) {
            wanted.pop();
        }
        wanted
    }

    /// These words as they are written, with a space where others are left out between them.
    fn written(&self, places: Vec<usize>) -> String {
        let mut text = String::new();
        let mut before: Option<usize> = None;
        for at in places {
            text.push_str(match before {
                None => "",
                Some(before) if before + 1 == at => self.words[at].word.gap,
                Some(_) => " ",
            });
            text.push_str(self.words[at].word.text);
            before = Some(at);
        }
        text
    }
}
