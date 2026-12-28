//! The titles of a resume as they are meant there: a title that names two works is two, and one that can mean several means
//! what the rest of the resume speaks of.

use crate::skills::{Shown, Skill, skills_in_name};
use crate::title::{Sure, Title, halves, nearest};
use crate::words::{stem, words};
use crate::work::{Kind, LEXICON, closeness};
use contract::ResumeFacts;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// A title of a resume, or one of the two that it names.
#[derive(Debug, Clone)]
pub struct Own {
    pub written: String,
    pub title: Title,
    /// How many titles are newer. Both halves of "Accountant / Office Manager" are as old as the whole.
    pub age: usize,
    /// It can mean several works, and the rest of the resume says which one.
    pub was_open: bool,
}

/// Something a resume speaks of, and the kinds of work that it goes with.
struct Told {
    stems: Vec<String>,
    kinds: Vec<Kind>,
    /// 1 when a sentence says it, and 2 when it stands among the skills, where people put what they work with.
    weight: f32,
}

/// The titles of a resume, the newest first.
pub fn own_titles(facts: &ResumeFacts, shown: &Shown) -> Vec<Own> {
    let of_title = |(age, title): (usize, &String)| {
        let own = halves(title).into_iter().map(|half| Own {
            written: half.to_owned(),
            title: Title::read(half),
            age,
            was_open: false,
        });
        own.collect::<Vec<_>>()
    };
    let mut titles: Vec<Own> = facts.titles.iter().enumerate().flat_map(of_title).collect();
    let is_open = |own: &Own| own.title.sure != Sure::Named && own.title.kinds.len() > 1;
    let open: Vec<bool> = titles.iter().map(is_open).collect();
    settle_beside_others(&mut titles);
    if titles.iter().any(is_open) {
        let told = all_told(facts, shown);
        for own in titles.iter_mut().filter(|own| is_open(own)) {
            let said = stems(&own.written);
            // That an architect speaks of architecture does not say which.
            let is_echo = |told: &Told| {
                told.stems
                    .iter()
                    .all(|stem| said.iter().any(|own| stem.starts_with(own)))
            };
            let telling: Vec<&Told> = told.iter().filter(|told| !is_echo(told)).collect();
            own.title
                .meant_by(|kind| telling.iter().map(|told| told.speaks_for(kind)).sum());
        }
        settle_beside_others(&mut titles);
    }
    for (own, was_open) in titles.iter_mut().zip(open) {
        own.was_open = was_open && own.title.kinds.len() == 1;
    }
    titles
}

fn settle_beside_others(titles: &mut [Own]) {
    let others: Vec<Title> = titles.iter().map(|own| own.title.clone()).collect();
    titles.iter_mut().for_each(|own| own.title.meant_beside(&others));
}

impl Told {
    /// What goes with a kind of work says something of those that are close to it: who knows Revit is no software architect.
    fn speaks_for(&self, kind: Kind) -> f32 {
        let closeness = nearest(kind, &self.kinds);
        if closeness >= closeness::SAME_GROUP {
            closeness * self.weight
        } else {
            0.0
        }
    }
}

/// Skills with the kinds of work that they go with: what everyone in one can do, and what stands in a name of it, as in "Python
/// engineer", "AWS architect" and "CAD designer".
static GOES_WITH: LazyLock<BTreeMap<Skill, Vec<Kind>>> = LazyLock::new(|| {
    let mut goes_with: BTreeMap<Skill, Vec<Kind>> = BTreeMap::new();
    for kind in LEXICON.all() {
        for skill in LEXICON.knows_first(kind).filter_map(Skill::called) {
            goes_with.entry(skill).or_default().push(kind);
        }
    }
    for name in LEXICON.names.values().flatten().filter(|name| name.words.len() > 1) {
        for skill in skills_in_name(&name.words.join(" ")) {
            goes_with.entry(skill).or_default().extend(&name.kinds);
        }
    }
    goes_with
});

/// All that a resume says of the lines of work and the skills that go with some of them.
fn all_told(facts: &ResumeFacts, shown: &Shown) -> Vec<Told> {
    let listed = Shown::listed(facts);
    let weight =
        |is_there: &dyn Fn(&Shown) -> bool| [shown, &listed].into_iter().filter(|shown| is_there(shown)).count();
    let lines_of_work = LEXICON.clues.values().flatten().map(|clue| {
        let stems: Vec<String> = clue.words.iter().map(|word| stem(word)).collect();
        (weight(&|shown| shown.says(&stems)), stems, &clue.kinds)
    });
    let skills = GOES_WITH
        .iter()
        .map(|(skill, kinds)| (weight(&|shown| shown.has(*skill)), stems(skill.name()), kinds));
    let told = lines_of_work.chain(skills).filter(|(weight, ..)| *weight > 0);
    let told = told.map(|(weight, stems, kinds)| Told {
        stems,
        // "Java" goes with the backend, and so with all software.
        kinds: kinds.iter().flat_map(|kind| LEXICON.with_wider(*kind)).collect(),
        weight: weight as f32,
    });
    told.collect()
}

fn stems(text: &str) -> Vec<String> {
    words(text).iter().map(|word| stem(&word.plain)).collect()
}
