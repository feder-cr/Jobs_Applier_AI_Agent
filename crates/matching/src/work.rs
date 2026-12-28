//! The kinds of work there are, the names they go by, and how close one is to another. All of it stands in the files under
//! `words/work`, which the README explains.

use crate::words::{entries, lines, root, spelled_alike};
use contract::Field;
use std::collections::HashMap;
use std::sync::LazyLock;

/// A kind of work, by its place in the list of all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Kind(u16);

impl Kind {
    pub fn place(self) -> usize {
        usize::from(self.0)
    }
}

/// What a list says of a kind of work.
#[derive(Debug)]
struct About {
    called: &'static str,
    group: usize,
    part_of: Option<Kind>,
    near: Vec<Kind>,
    /// Work that whoever does this can do as well, and not the other way round.
    also: Vec<Kind>,
    leads: bool,
    /// Its names say little without the subject: a "researcher" can be one in law, or in biology.
    of_any_subject: bool,
    /// Skills of the list that everyone who does this work has.
    knows: Vec<&'static str>,
}

/// Kinds of work that have something to do with each other.
#[derive(Debug)]
struct Group {
    field: Option<Field>,
    /// Someone with more years does the same work here, so years make neither more nor less of a match.
    any_years: bool,
}

/// Where the word that says the work stands: "software *engineer*", but "*ingénieur* logiciel".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    First,
    Last,
}

/// A name for one kind of work, or for several: an "analyst" can be one of many.
#[derive(Debug)]
pub struct Name {
    pub words: Vec<String>,
    pub kinds: Vec<Kind>,
    pub head: Head,
    /// It goes over an "and" or a slash itself: "food and beverage manager".
    pub joins: bool,
}

/// Names by their first word.
type Names = HashMap<String, Vec<Name>>;

#[derive(Debug)]
pub struct Lexicon {
    kinds: Vec<About>,
    groups: Vec<Group>,
    /// Names of kinds of work.
    pub names: Names,
    /// Words that say the line of work without a name for it: "nursing", "payroll".
    pub clues: Names,
    /// Ends of longer words that are names, the longest first: "-fahrer" in "Busfahrer".
    pub endings: Vec<Name>,
}

const LISTS: [&str; 6] = [
    include_str!("words/work/technology.txt"),
    include_str!("words/work/engineering.txt"),
    include_str!("words/work/operations.txt"),
    include_str!("words/work/service.txt"),
    include_str!("words/work/business.txt"),
    include_str!("words/work/care.txt"),
];

pub static LEXICON: LazyLock<Lexicon> = LazyLock::new(|| Lexicon::read(&LISTS));

/// How close two kinds of work are, from 0 to 1.
pub mod closeness {
    pub const SAME: f32 = 1.0;
    /// One is a part of the other: a "backend engineer" is a "software engineer".
    pub const PART: f32 = 0.9;
    pub const NEAR: f32 = 0.68;
    /// Both are parts of the same work.
    pub const SIBLINGS: f32 = 0.62;
    pub const SAME_GROUP: f32 = 0.42;
    pub const SAME_FIELD: f32 = 0.25;
    pub const NONE: f32 = 0.0;
}

/// The words of a name as they are compared. "Developer", "programmer", "engineer" and "engineering" are one word when another
/// one stands with them: "web developer", "Java programmer", "director of data engineering".
pub fn compared(roots: Vec<String>) -> Vec<String> {
    if roots.len() < 2 {
        return roots;
    }
    roots.into_iter().map(|root| together(&root).to_owned()).collect()
}

/// A word as it is compared when it is not alone.
pub fn together(root: &str) -> &str {
    match root {
        "developer" | "programmer" | "engineering" => "engineer",
        other => other,
    }
}

/// Whether a word says that another one stands beside it: "cook and waiter", "Koch oder Köchin".
pub fn is_and(plain: &str) -> bool {
    ["and", "or", "und", "oder", "et", "ou", "y", "o", "cum"].contains(&plain)
}

/// Small words, which stand in a name or are left out of it as people like.
pub fn is_small(plain: &str) -> bool {
    const SMALL: [&str; 63] = [
        "the", "a", "an", "and", "or", "of", "for", "in", "at", "to", "with", "by", "und", "oder", "fur", "im", "am",
        "mit", "bei", "von", "vom", "zu", "zum", "zur", "der", "die", "das", "den", "dem", "des", "la", "le", "les",
        "l", "d", "un", "une", "du", "de", "et", "ou", "au", "aux", "en", "sur", "pour", "par", "el", "los", "las",
        "y", "o", "e", "del", "al", "con", "para", "por", "do", "da", "em", "di", "s",
    ];
    plain.len() <= 4 && SMALL.contains(&plain)
}

fn roots_of(name: &str) -> Vec<String> {
    let words = spelled_alike(name);
    let telling = words.iter().filter(|word| !is_small(&word.plain));
    compared(telling.map(|word| root(&word.plain)).collect())
}

impl Lexicon {
    fn read(lists: &[&'static str]) -> Self {
        let mut lexicon = Self {
            kinds: Vec::new(),
            groups: Vec::new(),
            names: Names::new(),
            clues: Names::new(),
            endings: Vec::new(),
        };
        let mut by_name = HashMap::new();
        for line in lists.iter().flat_map(|list| lines(list)) {
            if !line.starts_with([' ', '=']) {
                by_name.insert(line.trim(), Kind(by_name.len() as u16));
            }
        }
        let named = |name: &str| {
            *by_name
                .get(name)
                .unwrap_or_else(|| panic!("no kind of work is called {name:?}"))
        };
        for line in lists.iter().flat_map(|list| lines(list)) {
            let kind = Kind(lexicon.kinds.len().saturating_sub(1) as u16);
            if let Some(group) = line.strip_prefix("== ") {
                lexicon.groups.push(group_of(group));
            } else if let Some(said) = line.strip_prefix("  ") {
                let (what, said) = said.split_once(':').unwrap_or_else(|| panic!("no colon in {line:?}"));
                let about = &mut lexicon.kinds[kind.place()];
                match what {
                    "part of" => about.part_of = Some(named(said.trim())),
                    "near" => about.near.extend(entries(said).map(named)),
                    "also" => about.also.extend(entries(said).map(named)),
                    "leads" => about.leads = said.trim() == "yes",
                    "of any subject" => about.of_any_subject = said.trim() == "yes",
                    "knows" => about.knows.extend(entries(said)),
                    "about" => entries(said).for_each(|clue| add(&mut lexicon.clues, clue, kind, Head::Last)),
                    "en" | "de" | "nl" => lexicon.add_names(said, kind, Head::Last),
                    "fr" | "es" | "pt" => lexicon.add_names(said, kind, Head::First),
                    "it" => {
                        lexicon.add_names(said, kind, Head::First);
                        lexicon.add_names(&in_italian_for_a_woman(said), kind, Head::First);
                    }
                    _ => panic!("{what:?} says nothing of a kind of work"),
                }
            } else {
                let group = lexicon.groups.len() - 1;
                let kind = Kind(lexicon.kinds.len() as u16);
                lexicon.kinds.push(About {
                    called: line,
                    group,
                    part_of: None,
                    near: Vec::new(),
                    also: Vec::new(),
                    leads: false,
                    of_any_subject: false,
                    knows: Vec::new(),
                });
                lexicon.add_names(line, kind, Head::Last);
            }
        }
        lexicon
            .endings
            .sort_by_key(|name| std::cmp::Reverse(name.words[0].len()));
        lexicon
    }

    fn add_names(&mut self, names: &str, kind: Kind, head: Head) {
        for name in entries(names) {
            let Some(ending) = name.strip_prefix('-') else {
                add(&mut self.names, name, kind, head);
                continue;
            };
            let words = roots_of(ending);
            match self.endings.iter_mut().find(|other| other.words == words) {
                Some(other) => other.kinds.push(kind),
                None => self.endings.push(Name {
                    words,
                    kinds: vec![kind],
                    head,
                    joins: false,
                }),
            }
        }
    }

    /// What a kind of work is called in the lists: "truck driver".
    pub fn name(&self, kind: Kind) -> &'static str {
        self.about(kind).called
    }

    fn about(&self, kind: Kind) -> &About {
        &self.kinds[kind.place()]
    }

    fn group(&self, kind: Kind) -> &Group {
        &self.groups[self.about(kind).group]
    }

    pub fn field(&self, kind: Kind) -> Option<Field> {
        self.group(kind).field
    }

    pub fn any_years(&self, kind: Kind) -> bool {
        self.group(kind).any_years
    }

    /// Whether this work is to lead others.
    pub fn leads(&self, kind: Kind) -> bool {
        self.about(kind).leads
    }

    /// Whether its names say little without the subject: "researcher".
    pub fn is_of_any_subject(&self, kind: Kind) -> bool {
        self.about(kind).of_any_subject
    }

    /// The kind itself, and all that it is a part of.
    pub fn with_wider(&self, kind: Kind) -> impl Iterator<Item = Kind> {
        std::iter::successors(Some(kind), |kind| self.about(*kind).part_of)
    }

    pub fn is_part_of(&self, kind: Kind, wider: Kind) -> bool {
        self.with_wider(kind).skip(1).any(|parent| parent == wider)
    }

    /// The work that whoever does this can do as well, though who does that cannot do this: a master electrician is an
    /// electrician.
    pub fn also(&self, kind: Kind) -> impl Iterator<Item = Kind> {
        self.with_wider(kind)
            .flat_map(|kind| self.about(kind).also.iter().copied())
    }

    /// The names of the skills that everyone who does this work has.
    pub fn knows(&self, kind: Kind) -> impl Iterator<Item = &'static str> {
        self.with_wider(kind)
            .flat_map(|kind| self.about(kind).knows.iter().copied())
    }

    /// The ones of them that a wider kind of work does not have.
    pub fn knows_first(&self, kind: Kind) -> impl Iterator<Item = &'static str> {
        self.about(kind).knows.iter().copied()
    }

    /// All kinds of work there are.
    pub fn all(&self) -> impl Iterator<Item = Kind> + use<> {
        (0..self.kinds.len() as u16).map(Kind)
    }

    pub fn closeness(&self, one: Kind, other: Kind) -> f32 {
        let (first, second) = (self.about(one), self.about(other));
        if one == other {
            closeness::SAME
        } else if self.is_part_of(one, other) || self.is_part_of(other, one) {
            closeness::PART
        } else if first.near.contains(&other) || second.near.contains(&one) {
            closeness::NEAR
        } else if first.part_of.is_some() && first.part_of == second.part_of {
            closeness::SIBLINGS
        } else if first.group == second.group {
            closeness::SAME_GROUP
        } else if self.field(one).is_some() && self.field(one) == self.field(other) {
            closeness::SAME_FIELD
        } else {
            closeness::NONE
        }
    }
}

/// "Educatore" as "educatrice". The endings of words do not do this: they make a French "éducateur" of her, who is not always
/// the same. An "installatrice" stays out, for in French she is a plumber.
fn in_italian_for_a_woman(names: &str) -> String {
    let words = names.split(' ').map(|word| match word.split_once("atore") {
        Some((start, rest)) if start != "install" => format!("{start}atrice{rest}"),
        _ => word.to_owned(),
    });
    words.collect::<Vec<_>>().join(" ")
}

/// "nursing: healthcare, any years"
fn group_of(line: &str) -> Group {
    let (_, said) = line
        .split_once(": ")
        .expect("the name of a group, a colon and its field");
    let mut said = entries(said);
    let field = said.next().expect("a field, or a dash");
    Group {
        field: field_called(field),
        any_years: said.next() == Some("any years"),
    }
}

fn field_called(name: &str) -> Option<Field> {
    Some(match name {
        "software" => Field::Software,
        "data" => Field::Data,
        "product" => Field::Product,
        "design" => Field::Design,
        "it" => Field::It,
        "engineering" => Field::Engineering,
        "research" => Field::Research,
        "marketing" => Field::Marketing,
        "sales" => Field::Sales,
        "operations" => Field::Operations,
        "people" => Field::People,
        "finance" => Field::Finance,
        "consulting" => Field::Consulting,
        "legal" => Field::Legal,
        "healthcare" => Field::Healthcare,
        "education" => Field::Education,
        "-" => return None,
        _ => panic!("{name:?} is no field"),
    })
}

fn add(names: &mut Names, name: &str, kind: Kind, head: Head) {
    let words = roots_of(name);
    let Some(first) = words.first() else {
        panic!("{name:?} has no word that tells");
    };
    let same_start = names.entry(first.clone()).or_default();
    match same_start.iter_mut().find(|other| other.words == words) {
        Some(other) if other.kinds.contains(&kind) => {}
        Some(other) => other.kinds.push(kind),
        None => same_start.push(Name {
            words,
            kinds: vec![kind],
            head,
            joins: spelled_alike(name)
                .iter()
                .any(|word| is_and(&word.plain) || word.gap.contains('/')),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::Skill;
    use std::collections::HashSet;

    fn kind(name: &str) -> Kind {
        let words = roots_of(name);
        let all = &LEXICON.names[&words[0]];
        all.iter().find(|one| one.words == words).expect(name).kinds[0]
    }

    /// Reading them panics on a line that says nothing, or names a kind of work that is not there.
    #[test]
    fn the_lists_are_well_formed() {
        let headings = LISTS
            .iter()
            .flat_map(|list| lines(list))
            .filter(|line| !line.starts_with([' ', '=']));
        let mut seen = HashSet::new();
        for heading in headings {
            assert!(seen.insert(heading), "{heading:?} stands there twice");
        }
        assert_eq!(seen.len(), LEXICON.kinds.len());
        for skill in LEXICON.kinds.iter().flat_map(|about| &about.knows) {
            assert!(Skill::called(skill).is_some(), "no skill is called {skill:?}");
        }
    }

    #[test]
    fn closeness_goes_down_step_by_step() {
        let close = |one, other| LEXICON.closeness(kind(one), kind(other));
        assert_eq!(close("software engineer", "programmer"), closeness::SAME);
        assert_eq!(close("backend engineer", "software engineer"), closeness::PART);
        assert_eq!(close("backend engineer", "frontend engineer"), closeness::SIBLINGS);
        assert_eq!(close("registered nurse", "software engineer"), closeness::NONE);
    }
}
