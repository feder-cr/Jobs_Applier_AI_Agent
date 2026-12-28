//! What to type into a search for the work of a title: the part that names it, without its level, without whom it is done for,
//! and without what is there for the reader only, such as "full time" or "(m/w/d)".

use super::names::{Found, named};
use super::parts::Placed;
use super::{HEADS, Parsed, Sure, Title};
use crate::skills::{Skill, names_a_skill};
use crate::studies::work_after;
use crate::work::{Head, LEXICON, is_small};
use std::ops::Range;

/// The works that one title names: "Barista / Shift Supervisor" is two, and someone with both is right for either. "Senior /
/// Lead Engineer" is one, and so are "CNC Operator / Programmer" and "Développeuse / Développeur - Stage".
pub fn halves(title: &str) -> Vec<&str> {
    let halves: Vec<&str> = title.split(" / ").map(str::trim).collect();
    let read: Vec<Title> = halves.iter().map(|half| Title::read(half)).collect();
    let says_the_work = |(half, title): (&&str, &Title)| {
        // A "programmer" behind a slash can be one of machines.
        title.sure == Sure::Named && !title.is_general && half.to_lowercase() != "programmer"
    };
    let are_titles = halves
        .iter()
        .zip(&read)
        .enumerate()
        .all(|(at, (half, title))| says_the_work((half, title)) || at > 0 && half.split_whitespace().count() > 1);
    let are_several = read.iter().any(|title| title.kinds != read[0].kinds);
    if are_titles && are_several { halves } else { vec![title] }
}

/// A title as one would type it into a search.
pub fn searched(title: &str) -> String {
    let parsed = Parsed::new(without_what_follows(title));
    // One of "Barista / Cashier" is enough: the other is a search of its own when it was a job of its own.
    let mut names: Vec<&Found> = parsed.found.iter().collect();
    names.sort_by_key(|name| name.first());
    let end = parsed.words.len();
    let Some(name) = names.first() else {
        return parsed.written(parsed.wanted(None, 0..end, 0));
    };
    let is_of_one_part = |place: &usize| parsed.words[*place].part == parsed.words[name.first()].part;
    if !name.places.iter().all(is_of_one_part) {
        return parsed.of_several_parts(name);
    }
    let next = names
        .iter()
        .map(|other| other.first())
        .find(|first| *first > name.first());
    // The "line" of "Pizza Cook/Line Cook" is of the second one.
    let is_slash = |at: &usize| parsed.words[*at].word.gap.contains('/');
    let end = next.map_or(end, |next| (name.last() + 1..=next).find(is_slash).unwrap_or(next));
    let wanted = parsed.wanted(
        Some(name),
        parsed.start_of_work(name)..end,
        parsed.words[name.first()].part,
    );
    match parsed.subject_of(name, &wanted) {
        Some(subject) if name.head == Head::Last => parsed.written(subject) + " " + &parsed.written(wanted),
        Some(subject) => parsed.written(wanted) + " " + &parsed.written(subject),
        None => parsed.written(wanted),
    }
}

/// Only the name of the work, for a title that says more: "Truck Driver" for "OTR Truck Driver". Few ads have all the words of
/// the long one. Nothing when the title is that name, or when the name alone would mean another work or anything at all.
pub fn plain_name(title: &str) -> Option<String> {
    let parsed = Parsed::new(title);
    let name = parsed.found.iter().min_by_key(|name| name.first())?;
    let is_of_it = |at: &usize| {
        let is_between = (name.first()..name.last()).contains(at) && is_small(&parsed.words[*at].word.plain);
        name.places.contains(at) || is_between
    };
    let plain = parsed.written((0..parsed.words.len()).filter(is_of_it).collect());
    let (whole, read) = (Title::read(title), Title::read(&plain));
    let is_the_same_work = read.sure == Sure::Named && read.kinds == whole.kinds;
    // "Accounts Payable" is what a clerk does, and no title.
    let says_enough = !read.is_general && !read.is_of_any_subject() && Skill::called(&plain).is_none();
    (plain != title && is_the_same_work && says_enough).then_some(plain)
}

/// Words that only the one people work for stands behind.
pub const FOR_WHOM: [&str; 5] = ["at", "bei", "chez", "presso", "bij"];

/// Words that a place or an employer can stand behind.
const WHERE: [&str; 6] = ["a", "au", "na", "no", "aan", "from"];

/// Words that a customer or an employer can stand behind, but also what the work is about: "for Medical Devices".
const FOR: [&str; 5] = ["for", "pour", "para", "per", "voor"];

/// What stands behind these is a place at times, and more often what the work is about: "in Fashion", "im Hochbau". A capital
/// says nothing here, as German has one for all its nouns.
const IN: [&str; 7] = ["in", "within", "im", "am", "en", "em", "fur"];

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
        let behind = at + 1..whole.end_of_part(at);
        let is_end = says(&FOR_WHOM) && whole.is_whom(at + 1) && !whole.begins_behind(at)
            || word.gap.contains('/') && whole.is_named_before(at) && is_full_name()
            || (says(&ABOUT_THEM)
                || says(&WHERE) && whole.is_whom(at + 1) && !whole.says_a_subject(behind.clone())
                || says(&FOR) && whole.is_one(behind.clone()) && !whole.says_a_subject(behind.clone())
                || says(&IN) && whole.says_an_employer(behind))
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

    /// Whether a whole name of the work stands before this place, as in "CNC Operator / Programmer". "Software" is none in
    /// "Software/Web Developer".
    fn is_named_before(&self, at: usize) -> bool {
        HEADS.contains(&self.words[at - 1].root) || self.found.iter().any(|name| name.last() < at)
    }

    /// "Owner / Head Baker" begins with the baker: what stands before the slash says nothing of the work.
    fn start_of_work(&self, name: &Found) -> usize {
        if self.sure != Sure::Named {
            return 0;
        }
        let is_slash = |at: &usize| self.words[*at].word.gap.contains('/');
        let slash = (1..=name.first()).rev().find(is_slash);
        slash.filter(|at| !(0..*at).any(|at| self.is_telling(at))).unwrap_or(0)
    }

    /// Whether someone or some place is meant from here on, by an article or a capital: "at the Lakeside Clinic", and not "at
    /// sea".
    fn is_whom(&self, at: usize) -> bool {
        const ARTICLES: [&str; 25] = [
            "the", "a", "an", "our", "my", "der", "die", "das", "dem", "den", "einem", "einer", "la", "le", "les", "l",
            "un", "une", "el", "il", "het", "een", "de", "los", "las",
        ];
        // When all of a title is in small letters, they say nothing.
        let has_capitals = self.words.iter().any(|placed| placed.word.has_capital());
        self.words.get(at).is_some_and(|Placed { word, .. }| {
            word.has_capital() || !has_capitals || ARTICLES.contains(&word.plain.as_str())
        })
    }

    /// Whether one word stands here, with an article or without: "for Northwind", and not "for Medical Devices".
    fn is_one(&self, places: Range<usize>) -> bool {
        let telling = places.clone().filter(|at| !is_small(&self.words[*at].word.plain));
        telling.count() == 1 && self.is_whom(places.start)
    }

    fn end_of_part(&self, at: usize) -> usize {
        let part = self.words[at].part;
        let is_other = |other: &usize| self.words[*other].part != part;
        (at..self.words.len()).find(is_other).unwrap_or(self.words.len())
    }

    /// Whether these words have the name of a line of work or of a skill in them: "molecular biology", and not "Mercy Lakes".
    fn says_a_subject(&self, places: Range<usize>) -> bool {
        const SCIENCES: [&str; 5] = ["ology", "ologie", "ologia", "istry", "nomics"];
        let words = &self.words[places.clone()];
        let text: Vec<&str> = words.iter().map(|placed| placed.word.text).collect();
        let text = text.join(" ");
        let is_known = !named(words, &LEXICON.clues).is_empty() || !named(words, &LEXICON.names).is_empty();
        let is_science = |placed: &Placed| SCIENCES.iter().any(|ending| placed.word.plain.ends_with(ending));
        let is_subject =
            is_known || work_after(&text).is_some() || names_a_skill(&text) || words.iter().any(is_science);
        is_subject && !self.says_an_employer(places)
    }

    /// Whether one of these words is what a company or a hospital calls itself.
    fn says_an_employer(&self, places: Range<usize>) -> bool {
        const EMPLOYERS: [&str; 40] = [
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
            "universidade",
            "universita",
            "universiteit",
            "hospital",
            "krankenhaus",
            "hopital",
            "ospedale",
            "ziekenhuis",
            "clinic",
            "klinik",
            "klinikum",
            "universitatsklinikum",
            "clinique",
            "clinica",
            "ehpad",
            "chu",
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
            "bank",
        ];
        let is_one = |placed: &Placed| EMPLOYERS.contains(&placed.word.plain.as_str());
        self.words[places].iter().any(is_one)
    }

    /// A name whose words stand in several parts, with all that its part says: "Clerk, Accounts Payable" is looked for as
    /// "Accounts Payable Clerk".
    fn of_several_parts(&self, name: &Found) -> String {
        const MOST_WORDS: usize = 2;
        let part = |place: usize| self.words[place].part;
        let wanted = |of: usize| self.wanted(Some(name), 0..self.words.len(), part(of));
        // The word that says what someone is stands last in an English name, and first in a French one and in "director of sales".
        let what = match name.head {
            Head::Last => name.last(),
            Head::First => name.first(),
        };
        let is_what = |at: &usize| HEADS.contains(&self.words[*at].root) || self.is_level(*at);
        let mut whats = [what].into_iter().chain(name.places.iter().copied());
        let what = whats.find(is_what).unwrap_or(what);
        let is_elsewhere = |place: &usize| part(*place) != part(what);
        let subject = name.places.iter().copied().find(is_elsewhere).unwrap_or(what);
        let says_what =
            |at: usize| part(at) == part(subject) && !name.places.contains(&at) && HEADS.contains(&self.words[at].root);
        if (0..self.words.len()).any(says_what) {
            // "Consultant | Business Analyst" has a title in one of its parts.
            return self.written(wanted(subject));
        }
        if (0..self.words.len()).any(|at| part(at) == part(what) && self.is_telling(at)) {
            // "Design Engineer (Automotive)" says it all in the part with the "engineer".
            return self.written(wanted(what));
        }
        let of_the_name = |of: usize| name.places.iter().copied().filter(|at| part(*at) == part(of)).collect();
        // Nobody else writes "Student Investment Fund Analyst".
        let all = Some(wanted(subject)).filter(|all| all.len() <= MOST_WORDS);
        let subject = self.written(all.unwrap_or_else(|| of_the_name(subject)));
        let of_what = self.written(of_the_name(what));
        match name.head {
            Head::Last => format!("{subject} {of_what}"),
            Head::First => format!("{of_what} {subject}"),
        }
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

    /// The places of the words of a part to search for, out of these.
    fn wanted(&self, name: Option<&Found>, places: Range<usize>, part: usize) -> Vec<usize> {
        let words = &self.words;
        let first = name.map(Found::first);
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
