//! What a title says: which work it is, how far along one has to be, and which words of it are worth a search.

mod names;
mod parts;

pub use names::nearest;

use crate::level::{Said, Step, said_in};
use crate::words::{entries, lines, root, spelled_alike};
use crate::work::{Kind, LEXICON, is_small};
use contract::Field;
use names::{Found, keep_closest, once, said_again, sure_of, work_of};
use parts::{Placed, placed};
use std::collections::HashSet;
use std::sync::LazyLock;

/// How sure it is which work a title means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sure {
    /// It has the name of a kind of work.
    Named,
    /// It has words for the line of work only, or a name that goes for a few kinds that are close to each other.
    Guessed,
    /// It has a name that goes for kinds that have little to do with each other: an "account executive" sells, or does
    /// accounts.
    Torn,
    /// None of the lists knows it.
    Unknown,
}

/// A title, read.
#[derive(Debug, Clone)]
pub struct Title {
    /// The kinds of work it can mean. More than one for "Barista / Cashier", and for a name with several meanings.
    pub kinds: Vec<Kind>,
    pub sure: Sure,
    /// The level it says, when it says one.
    pub step: Option<Step>,
    /// One of its words says that this one leads others, whatever the work is: "supervisor".
    says_to_lead: bool,
    /// The words that say more of the work than its name does, as they are compared: "Java", "pediatric".
    pub telling: Vec<String>,
    /// All that names it, in one order: the words of its name and the telling ones. Empty when they only say what someone
    /// is, such as "engineer".
    pub all: Vec<String>,
    /// All that names the work is one word that goes with many kinds, or a few letters: "analyst", "developer", "RN".
    pub is_general: bool,
}

/// Words that say what someone is, and nothing of the work: "specialist".
static HEADS: LazyLock<HashSet<String>> = LazyLock::new(|| roots_in(include_str!("words/heads.txt")));

/// Words that do not say which work it is: "full time", "urgent".
static QUIET: LazyLock<HashSet<String>> = LazyLock::new(|| roots_in(include_str!("words/quiet.txt")));

fn roots_in(list: &'static str) -> HashSet<String> {
    let words = lines(list).flat_map(entries).flat_map(spelled_alike);
    words.map(|word| root(&word.plain)).collect()
}

/// A title taken apart: its words, and what was found in them.
struct Parsed<'a> {
    words: Vec<Placed<'a>>,
    said: Vec<Said>,
    found: Vec<Found>,
    sure: Sure,
}

impl<'a> Parsed<'a> {
    fn new(title: &'a str) -> Self {
        let words = placed(title);
        let roots: Vec<String> = words.iter().map(|placed| placed.root.clone()).collect();
        let (found, sure) = work_of(&words);
        Self {
            said: said_in(&roots),
            words,
            found,
            sure,
        }
    }

    /// Whether a word is one of the name of the work.
    fn is_of_the_name(&self, at: usize) -> bool {
        self.found.iter().any(|name| name.places.contains(&at))
    }

    fn is_level(&self, at: usize) -> bool {
        self.said
            .iter()
            .any(|said| (said.first..said.first + said.count).contains(&at))
    }

    /// Whether a word says when, where or how, or is a small one such as "of".
    fn is_quiet(&self, at: usize) -> bool {
        is_small(&self.words[at].word.plain) || QUIET.contains(&self.words[at].root)
    }

    fn is_telling(&self, at: usize) -> bool {
        let Placed { word, root, .. } = &self.words[at];
        let says_nothing = self.is_quiet(at) || HEADS.contains(root) || word.plain.len() < 2;
        !says_nothing && !word.plain.starts_with(char::is_numeric) && !self.is_of_the_name(at) && !self.is_level(at)
    }

    fn all(&self) -> Vec<String> {
        let is_said = |at: &usize| self.is_of_the_name(*at) || self.is_telling(*at);
        let mut all: Vec<String> = (0..self.words.len())
            .filter(is_said)
            .map(|at| self.words[at].root.clone())
            .collect();
        if all.iter().all(|root| HEADS.contains(root)) {
            all.clear();
        }
        all.sort();
        all.dedup();
        all
    }

    /// The words that say more than the name of the work does, if any one of them says more than the name once again.
    fn telling(&self) -> Vec<String> {
        let telling: Vec<usize> = (0..self.words.len()).filter(|at| self.is_telling(*at)).collect();
        let again = said_again(&self.words, &self.found);
        if telling.iter().all(|at| again.contains(at)) {
            return Vec::new();
        }
        telling.into_iter().map(|at| self.words[at].root.clone()).collect()
    }

    fn is_general(&self) -> bool {
        const LETTERS_OF_A_SHORT_NAME: usize = 3;
        let is_general = |name: &Found| {
            let root = &self.words[name.first()].root;
            name.places.len() == 1 && (HEADS.contains(root) || root.len() <= LETTERS_OF_A_SHORT_NAME)
        };
        !self.found.is_empty() && self.found.iter().all(is_general)
    }

    /// The words that say the level of this very job.
    fn levels(&self) -> impl Iterator<Item = &Said> {
        // The "manager" of a "product manager" leads nobody, but a "technical lead", a "supervisor", a "founder" and an
        // "apprentice" are what they say.
        const ALWAYS: [&str; 3] = ["lead", "supervisor", "foreman"];
        self.said.iter().filter(|said| {
            let Placed { word, root, behind, .. } = &self.words[said.first];
            let is_always = [Step::Learning, Step::OnTop].contains(&said.step) || ALWAYS.contains(&root.as_str());
            let is_meant = said.is_number || is_always || said.count > 1 || !self.is_of_the_name(said.first);
            // "Assistant to the managing director", "leads provided".
            is_meant && !behind && word.plain != "leads"
        })
    }

    /// The level of a title: what its words say, or what the work is when it is to lead others.
    fn step(&self) -> Option<Step> {
        let (numbers, words): (Vec<&Said>, Vec<&Said>) = self.levels().partition(|said| said.is_number);
        let steps: Vec<Step> = words.into_iter().map(|said| said.step).collect();
        let lowest = steps.iter().min().copied().filter(|step| *step <= Step::Starting);
        // "Engineer II" says a level, and "driver, 2 days a week" none.
        let is_behind_the_name = |said: &&Said| {
            said.first > 0 && self.is_of_the_name(said.first - 1) && self.words[said.first].word.gap == " "
        };
        let number = numbers.into_iter().find(is_behind_the_name).map(|said| said.step);
        let mut kinds = self.found.iter().flat_map(|name| &name.kinds);
        let leads = self.sure == Sure::Named && kinds.all(|kind| LEXICON.leads(*kind));
        lowest
            .or(steps.into_iter().max())
            .or(number)
            .or(leads.then_some(Step::Leading))
    }
}

impl Title {
    pub fn read(title: &str) -> Self {
        let parsed = Parsed::new(title);
        let step = parsed.step();
        Self {
            kinds: once(parsed.found.iter().flat_map(|name| name.kinds.iter().copied())),
            sure: parsed.sure,
            step,
            // A "management trainee" does not lead yet.
            says_to_lead: step > Some(Step::Starting) && parsed.levels().any(|said| said.leads),
            telling: parsed.telling(),
            all: parsed.all(),
            is_general: parsed.is_general(),
        }
    }

    /// Keeps of several meanings the ones in the field a job is said to be in. A word such as "developer" means nothing
    /// that is known when it is in none of them: a "job developer" writes no software.
    pub fn meant_in(mut self, field: Option<Field>) -> Self {
        let Some(field) = field else { return self };
        let in_field: Vec<Kind> = self
            .kinds
            .iter()
            .copied()
            .filter(|kind| LEXICON.field(*kind) == Some(field))
            .collect();
        if !in_field.is_empty() {
            self.sure = match self.sure {
                // An "engineer" in software writes it. What an "environment engineer" in software does is a guess.
                Sure::Torn if !self.telling.is_empty() => Sure::Guessed,
                Sure::Torn => sure_of(&in_field),
                Sure::Guessed if in_field.len() < self.kinds.len() => sure_of(&in_field),
                sure => sure,
            };
            self.kinds = in_field;
        } else if self.is_general {
            self.kinds.clear();
            self.sure = Sure::Unknown;
        }
        self
    }

    /// Keeps of several meanings the ones that are close to another title of the same resume: beside "sales representative"
    /// an "account executive" sells, and does no accounts.
    pub fn meant_beside(&mut self, others: &[Title]) {
        let certain = others
            .iter()
            .filter(|other| other.sure == Sure::Named)
            .flat_map(|other| other.kinds.iter().copied());
        let certain: Vec<Kind> = certain.collect();
        if matches!(self.sure, Sure::Guessed | Sure::Torn) && keep_closest(&mut self.kinds, &certain) {
            self.sure = Sure::Named;
        }
    }

    /// Whether years of experience say nothing of who can do this work.
    pub fn any_years(&self) -> bool {
        !self.kinds.is_empty() && self.kinds.iter().all(|kind| LEXICON.any_years(*kind))
    }

    /// Whether this work is to lead others.
    pub fn leads(&self) -> bool {
        self.says_to_lead || !self.kinds.is_empty() && self.kinds.iter().all(|kind| LEXICON.leads(*kind))
    }

    /// Whether this is work with software, data or computers, where "Spring" and "Chef" are tools.
    pub fn is_technical(&self) -> bool {
        let fields = [Field::Software, Field::Data, Field::It].map(Some);
        self.kinds.iter().any(|kind| fields.contains(&LEXICON.field(*kind)))
    }

    /// How close the work of another title comes, from 0 to 1.
    pub fn closeness(&self, other: &Title) -> f32 {
        self.kinds
            .iter()
            .map(|kind| nearest(*kind, &other.kinds))
            .fold(0.0, f32::max)
    }
}

/// A title as one would type it into a search: the part that names the work, without its level, and without what is there
/// for the reader only, such as "full time" or "(m/w/d)".
pub fn searched(title: &str) -> String {
    let parsed = Parsed::new(title);
    let words = &parsed.words;
    // One of "Barista / Cashier" is enough: the other is a search of its own when it was a job of its own.
    let mut starts: Vec<usize> = parsed.found.iter().map(Found::first).collect();
    starts.sort_unstable();
    starts.dedup();
    let name = starts.first().copied();
    let part = name.map_or(0, |at| words[at].part);
    let end = starts.get(1).copied().unwrap_or(words.len());
    let in_part: Vec<usize> = (0..end)
        .filter(|at| words[*at].part == part && !words[*at].word.text.is_empty())
        .collect();
    // "3rd Grade Teacher" would find only those, and "Teacher" all.
    let has_number = name.is_some()
        && in_part
            .iter()
            .any(|at| words[*at].word.plain.starts_with(char::is_numeric));
    // "Head of marketing" without its level is no title, and "line supervisor" says nothing without it.
    let is_needed = |at: usize| {
        let is_before_of = words
            .get(at + 1)
            .is_some_and(|next| next.part == part && is_small(&next.word.plain));
        is_before_of || name.is_none() && HEADS.contains(&words[at].root)
    };
    let is_wanted = |at: usize| {
        let is_before_the_name = name.is_some_and(|name| at < name) && !is_small(&words[at].word.plain);
        let is_noise = match parsed.is_level(at) {
            true => !is_needed(at),
            false => has_number || is_before_the_name && parsed.is_quiet(at),
        };
        // The "of" of "chief of staff".
        let joins_the_name =
            is_small(&words[at].word.plain) && at > 0 && parsed.is_of_the_name(at - 1) && parsed.is_of_the_name(at + 1);
        parsed.is_of_the_name(at) || joins_the_name || !is_noise
    };
    let mut wanted: Vec<usize> = in_part.into_iter().filter(|at| is_wanted(*at)).collect();
    while wanted.last().is_some_and(|at| is_small(&words[*at].word.plain)) {
        wanted.pop();
    }
    let mut text = String::new();
    let mut before = None;
    for at in wanted {
        text.push_str(match before {
            None => "",
            Some(before) if before + 1 == at => words[at].word.gap,
            Some(_) => " ",
        });
        text.push_str(words[at].word.text);
        before = Some(at);
    }
    text
}
