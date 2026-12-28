//! Finds in a title the names of the work it is for.

use super::parts::Placed;
use super::{HEADS, QUIET, Sure};
use crate::work::{Head, Kind, LEXICON, Name, closeness, is_and, is_small, together};
use std::cmp::Reverse;
use std::collections::HashMap;

/// A name found in a title.
#[derive(Debug, Clone)]
pub struct Found {
    /// Which words of the title it is made of.
    pub places: Vec<usize>,
    pub kinds: Vec<Kind>,
    pub head: Head,
}

impl Found {
    fn of(places: Vec<usize>, name: &Name) -> Self {
        Self {
            places,
            kinds: name.kinds.clone(),
            head: name.head,
        }
    }

    pub fn first(&self) -> usize {
        self.places[0]
    }

    pub fn last(&self) -> usize {
        self.places[self.places.len() - 1]
    }

    fn holds(&self, other: &Self) -> bool {
        other.places.iter().all(|place| self.places.contains(place))
    }

    /// It has all the words of the other one, and more.
    fn says_more_than(&self, other: &Self) -> bool {
        self.places.len() > other.places.len() && self.holds(other)
    }

    fn shares_a_word(&self, other: &Self) -> bool {
        other.places.iter().any(|place| self.places.contains(place))
    }

    fn is_near(&self, other: &Self) -> bool {
        self.kinds
            .iter()
            .any(|kind| nearest(*kind, &other.kinds) >= closeness::NEAR)
    }
}

/// Each kind of work once.
pub fn once(kinds: impl Iterator<Item = Kind>) -> Vec<Kind> {
    let mut kinds: Vec<Kind> = kinds.collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

/// How close a kind of work comes to the closest of others.
pub fn nearest(kind: Kind, others: &[Kind]) -> f32 {
    others
        .iter()
        .map(|other| LEXICON.closeness(kind, *other))
        .fold(closeness::NONE, f32::max)
}

/// Keeps of several kinds of work the ones that come closest to others. False when none is in the same line.
pub fn keep_closest(kinds: &mut Vec<Kind>, others: &[Kind]) -> bool {
    let closest = kinds
        .iter()
        .map(|kind| nearest(*kind, others))
        .fold(closeness::NONE, f32::max);
    let has_any = closest >= closeness::SAME_GROUP;
    if has_any {
        kinds.retain(|kind| nearest(*kind, others) == closest);
    }
    has_any
}

/// The names of the work a title is for, and how sure that is.
pub fn work_of(words: &[Placed]) -> (Vec<Found>, Sure) {
    let clues = named(words, &LEXICON.clues);
    let mut names = named(words, &LEXICON.names);
    names.extend(by_ending(words, &names));
    names.retain(|name| !is_torn(name, &clues));
    let Some(mut found) = in_first_part(words, &names) else {
        let guessed = in_first_part(words, &clues).unwrap_or_default();
        let sure = if guessed.is_empty() {
            Sure::Unknown
        } else {
            Sure::Guessed
        };
        return (guessed, sure);
    };
    let across = across_parts(words);
    let mut sure = Sure::Named;
    for name in &mut found {
        // "Engineer, Software" is a software engineer, though the first part says less. So is a "service technician" with "HVAC"
        // behind it one of that trade.
        let says_more = |longer: &&Found| {
            longer.says_more_than(name)
                || is_only_what(words, name) && !says_no_trade(words, longer) && longer.shares_a_word(name)
        };
        if let Some(longer) = across.iter().find(says_more) {
            *name = longer.clone();
        } else if let Some(more) = with_a_clue(words, name, &clues).filter(|_| name.places.len() == 1) {
            *name = more;
            sure = Sure::Guessed;
        }
        narrow(words, name, &names, &clues);
        match sure_of(&name.kinds) {
            Sure::Named => {}
            other => sure = other,
        }
    }
    (found, sure)
}

/// The words that say the work once more: the "CNA" of "Certified Nursing Assistant (CNA)".
pub fn said_again(words: &[Placed], found: &[Found]) -> Vec<usize> {
    let is_of_the_same = |kind: &Kind| found.iter().any(|name| name.kinds.contains(kind));
    let names = named(words, &LEXICON.names).into_iter();
    let again = names.filter(|name| name.places.len() == 1 && name.kinds.iter().all(is_of_the_same));
    again.map(|name| name.first()).collect()
}

/// How sure it is what a name means that goes for these kinds of work.
pub fn sure_of(kinds: &[Kind]) -> Sure {
    let is_close = |kind: &Kind| {
        kinds
            .iter()
            .all(|other| LEXICON.closeness(*kind, *other) >= closeness::SIBLINGS)
    };
    match kinds {
        [_] => Sure::Named,
        _ if kinds.iter().all(is_close) => Sure::Guessed,
        _ => Sure::Torn,
    }
}

/// Of the first part of a title that has any of these, the ones that say what the work is.
fn in_first_part(words: &[Placed], found: &[Found]) -> Option<Vec<Found>> {
    let parts = words.last().map_or(0, |last| last.part + 1);
    let of_part = |part: usize| {
        let here = found
            .iter()
            .filter(|name| name.places.iter().all(|place| words[*place].part == part));
        meant(words, here.cloned().collect())
    };
    (0..parts).map(of_part).find(|here| !here.is_empty())
}

/// Words that say how or where people work, whatever it is they work at.
const HOW: [&str; 5] = ["service", "field", "repair", "installation", "site"];

/// What someone makes, which is work of its own beside any other: a "marketing designer" designs.
const MAKES: [&str; 4] = ["designer", "developer", "engineer", "architect"];

/// Whether a name says what someone is, and not at what: "operator", "foreman", "service technician".
fn says_no_trade(words: &[Placed], name: &Found) -> bool {
    let roots = name.places.iter().map(|place| &words[*place].root);
    let roots: Vec<&String> = roots.filter(|root| !HOW.contains(&root.as_str())).collect();
    matches!(roots[..], [what] if HEADS.contains(what))
}

/// Whether a name says no trade, and what they make neither: a "service technician", and not a "service engineer".
fn is_only_what(words: &[Placed], name: &Found) -> bool {
    says_no_trade(words, name) && !MAKES.contains(&words[name.last()].root.as_str())
}

/// "Consultant" and "operator" say little, so what "marketing consultant" says is "marketing".
fn with_a_clue(words: &[Placed], name: &Found, clues: &[Found]) -> Option<Found> {
    if !says_no_trade(words, name) {
        return None;
    }
    let beside: Vec<Found> = clues.iter().filter(|clue| !name.holds(clue)).cloned().collect();
    let mut clue = in_first_part(words, &beside)?.swap_remove(0);
    clue.places.extend(&name.places);
    Some(clue)
}

/// Makes the kinds of work a name stands for fewer, by what else the title says.
fn narrow(words: &[Placed], name: &mut Found, names: &[Found], clues: &[Found]) {
    let beside: Vec<&Found> = names.iter().chain(clues).filter(|other| !name.holds(other)).collect();
    let others: Vec<Kind> = beside.iter().flat_map(|other| other.kinds.iter().copied()).collect();
    // "Software Engineer - Android" and "Java Software Engineer" say which part of the work it is.
    let is_part = |kind: &Kind| name.kinds.iter().any(|wider| LEXICON.is_part_of(*kind, *wider));
    let parts = once(others.iter().copied().filter(is_part));
    if !parts.is_empty() {
        name.kinds = parts;
        return;
    }
    // "Nurse (LPN)" says in brackets which one it is.
    if name.places.len() == 1 {
        let part = |name: &Found| words[name.first()].part;
        let begins_brackets = |other: &&Found| words[other.first()].word.gap.ends_with('(');
        let in_brackets = names
            .iter()
            .filter(begins_brackets)
            .filter(|other| part(other) != part(name));
        let in_brackets = in_brackets.flat_map(|other| other.kinds.iter().copied());
        let same_work = once(in_brackets.filter(|kind| nearest(*kind, &name.kinds) >= closeness::NEAR));
        if !same_work.is_empty() {
            name.kinds = same_work;
            return;
        }
    }
    // What else a title says tells which of several meanings it has: "Analyst - Payroll".
    if name.kinds.len() > 1 {
        keep_closest(&mut name.kinds, &others);
    }
}

/// Whether words that say another work stand between the ones of a name: "assurance qualité développement" is about
/// quality, and has no "assurance développement" in it.
fn is_torn(name: &Found, clues: &[Found]) -> bool {
    let is_between = |place: &usize| (name.first()..name.last()).contains(place) && !name.places.contains(place);
    clues.iter().any(|clue| clue.places.iter().all(is_between))
}

/// Whether another title begins between these words of a name: the "assistant" of "Sales Executive / Assistant Manager" is no
/// part of "executive". A "CNC operator / programmer" is a CNC programmer all the same.
fn begins_another(words: &[Placed], before: usize, at: usize) -> bool {
    before + 1 == at && words[at].or || before + 2 == at && is_and(&words[at - 1].word.plain)
}

/// Whether a "chef" is the head of something, as a French "chef de service" is, and no cook.
fn is_head_of_something(words: &[Placed], at: usize) -> bool {
    let next = words.get(at + 1).map_or("", |next| &next.word.plain);
    words[at].root == "chef" && ["de", "d", "des", "du"].contains(&next)
}

/// Every name whose words stand in one part of the title, in their order. Other words may stand in between.
pub fn named(words: &[Placed], names: &HashMap<String, Vec<Name>>) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for (at, placed) in words
        .iter()
        .enumerate()
        .filter(|(_, placed)| !is_small(&placed.word.plain))
    {
        let of_several = names
            .get(together(&placed.root))
            .into_iter()
            .flatten()
            .filter(|name| name.words.len() > 1);
        let alone = names
            .get(&placed.root)
            .into_iter()
            .flatten()
            .filter(|name| name.words.len() == 1 && !is_head_of_something(words, at));
        for name in of_several.chain(alone) {
            let mut places = vec![at];
            for word in &name.words[1..] {
                let before = places[places.len() - 1];
                let rest = words.iter().enumerate().skip(before + 1);
                let mut rest = rest.take_while(|(_, other)| other.part == placed.part);
                let is_next = |(place, other): &(usize, &Placed)| {
                    together(&other.root) == word && (name.joins || !begins_another(words, before, *place))
                };
                match rest.find(is_next) {
                    Some((place, _)) => places.push(place),
                    None => break,
                }
            }
            if places.len() == name.words.len() {
                found.push(Found::of(places, name));
            }
        }
    }
    found
}

/// Names that are the end of a longer word: "Busfahrer".
fn by_ending(words: &[Placed], found: &[Found]) -> Vec<Found> {
    let ends_with = |(at, placed): (usize, &Placed)| {
        let is_known = found.iter().any(|name| name.places == [at]);
        let ending = LEXICON
            .endings
            .iter()
            .find(|name| placed.root.ends_with(name.words[0].as_str()));
        ending.filter(|_| !is_known).map(|name| Found::of(vec![at], name))
    };
    words.iter().enumerate().filter_map(ends_with).collect()
}

/// Names whose words stand in several parts of the title, in any order, the longest first: "Engineer, Software". One of the
/// parts must say nothing else: "Service Point - Designer Outlet" has no service designer in it.
fn across_parts(words: &[Placed]) -> Vec<Found> {
    let says_nothing_else = |places: &[usize]| {
        let is_other =
            |at: usize| !places.contains(&at) && !is_small(&words[at].word.plain) && !QUIET.contains(&words[at].root);
        let is_whole = |part: usize| !(0..words.len()).any(|at| words[at].part == part && is_other(at));
        places.iter().any(|place| is_whole(words[*place].part))
    };
    // The "assistant" of "Assistant Manager - Sales" is no "sales assistant".
    let is_step_to_the_next = |at: usize| {
        let is_what = |placed: &&Placed| HEADS.contains(&placed.root) || placed.root == "director";
        let next = words.get(at + 1).filter(|next| next.part == words[at].part && !next.or);
        is_what(&&words[at]) && next.is_some_and(|next| is_what(&next))
    };
    let place_of = |word: &String| {
        let is_it = |at: &usize| together(&words[*at].root) == word && !is_step_to_the_next(*at);
        (0..words.len()).find(is_it)
    };
    let mut found = Vec::new();
    for (at, placed) in words.iter().enumerate().filter(|(at, _)| !is_step_to_the_next(*at)) {
        for name in LEXICON.names.get(together(&placed.root)).into_iter().flatten() {
            let rest: Option<Vec<usize>> = name.words[1..].iter().map(place_of).collect();
            let rest = rest.filter(|rest| rest.iter().any(|place| words[*place].part != placed.part));
            let places = rest.map(|rest| [vec![at], rest].concat());
            if let Some(places) = places.filter(|places| says_nothing_else(places)) {
                found.push(Found::of(places, name));
            }
        }
    }
    found.sort_by_key(|name| Reverse(name.places.len()));
    found
}

/// Of the names found in one part of a title, the ones that say what the work is.
fn meant(words: &[Placed], mut found: Vec<Found>) -> Vec<Found> {
    // "Store manager" says it all where "manager" is found as well.
    let all = found.clone();
    found.retain(|name| !all.iter().any(|other| other.says_more_than(name)));
    let has_between = |name: &Found, is_fine: fn(&Placed) -> bool| {
        (name.first()..name.last()).all(|place| name.places.contains(&place) || is_fine(&words[place]))
    };
    // An "HVAC service technician" is an HVAC technician before any service technician.
    let says_how = |word: &Placed| HOW.contains(&word.root.as_str()) || is_small(&word.word.plain);
    let of_a_trade = |name: &&Found| !says_no_trade(words, name) && has_between(name, says_how);
    let trades: Vec<Found> = found.iter().filter(of_a_trade).cloned().collect();
    found.retain(|name| !says_no_trade(words, name) || !trades.iter().any(|trade| name.shares_a_word(trade)));
    // Words side by side are a name before words with others in between: the "test engineer" of "software test engineer".
    let is_tight = |name: &Found| has_between(name, |word| is_small(&word.word.plain));
    let tight: Vec<Found> = found.iter().filter(|name| is_tight(name)).cloned().collect();
    found.retain(|name| is_tight(name) || !tight.iter().any(|other| name.shares_a_word(other)));
    if found.iter().any(|name| !words[name.first()].behind) {
        found.retain(|name| !words[name.first()].behind);
    }
    found.sort_by_key(|name| (name.first(), name.places.len()));
    // "Nurse recruiter" is a recruiter, "infirmier coordinateur" is a nurse, "barista / cashier" is both.
    let mut meant: Vec<Found> = Vec::new();
    for name in found {
        let Some(before) = meant.last_mut() else {
            meant.push(name);
            continue;
        };
        let (from, to) = (before.last() + 1, name.first());
        if from <= to && words[from..=to].iter().any(|word| word.or) {
            meant.push(name);
        } else if to < from && name.is_near(before) {
            // "Digital marketing specialist" is one in digital marketing, and not any marketing specialist.
            before.places.extend(name.places);
        } else {
            // An "electrician foreman" is an electrician, and a "welder operator" welds. A French "commercial" sells, and a
            // "commercial foreman" does not.
            let counts = match (is_only_what(words, before), is_only_what(words, &name)) {
                (true, false) => true,
                (false, true) if before.head == Head::Last => false,
                _ => name.head == Head::Last || before.head == Head::Last,
            };
            if counts {
                *before = name;
            }
        }
    }
    meant
}
