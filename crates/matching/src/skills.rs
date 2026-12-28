//! Skills: which ones a resume shows, and which of those a job asks for are among them.

use crate::own::Own;
use crate::title::{Sure, Title};
use crate::words::{Phrases, Word, entries, lines, plain, root, stem, words};
use crate::work::{LEXICON, is_small};
use contract::ResumeFacts;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// A skill of the list, by its place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Skill(u16);

/// What a section of the list says of all its skills.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Kind {
    /// A thing with a name of its own: a title that names it means it.
    tool: bool,
    /// A language people speak.
    spoken: bool,
    /// An everyday word too, which counts in a sentence only with a capital.
    capital: bool,
    /// So many people say it of themselves that it tells little.
    little: bool,
}

impl Kind {
    /// Whether its skills are names, which have a capital in the middle of a sentence too.
    fn is_name(self) -> bool {
        self.tool || self.spoken || self.capital
    }
}

#[derive(Debug, Default)]
struct Known {
    names: Vec<&'static str>,
    kinds: Vec<Kind>,
    /// What someone with this skill can do as well.
    with: Vec<Vec<Skill>>,
    phrases: Phrases<Skill>,
    /// How the list writes a name, by the name in small letters.
    written: HashMap<String, &'static str>,
}

static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    let mut known = Known::default();
    let mut section = Kind::default();
    let mut with = Vec::new();
    for line in lines(include_str!("words/skills.txt")) {
        if let Some(heading) = line.strip_prefix("== ") {
            let said: Vec<&str> = heading
                .split_once(": ")
                .map_or(vec![], |(_, said)| entries(said).collect());
            section = Kind {
                tool: said.contains(&"tool"),
                spoken: said.contains(&"spoken"),
                capital: said.contains(&"capital"),
                little: said.contains(&"little"),
            };
            continue;
        }
        let (names, as_well) = line.split_once(" > ").unwrap_or((line, ""));
        let skill = Skill(known.names.len() as u16);
        known.names.push(entries(names).next().expect("the name of a skill"));
        known.kinds.push(section);
        with.push(as_well);
        for name in entries(names) {
            if name.contains(char::is_uppercase) {
                known.written.entry(name.to_lowercase()).or_insert(name);
            }
            let roots = roots_of(&words(name));
            if known
                .phrases
                .at_start_of(&roots)
                .is_none_or(|(count, _)| count < roots.len())
            {
                known.phrases.add(roots, skill);
            }
        }
    }
    let named = |name: &str| {
        let place = known.names.iter().position(|other| *other == name);
        Skill(place.unwrap_or_else(|| panic!("no skill is called {name:?}")) as u16)
    };
    known.with = with
        .into_iter()
        .map(|names| entries(names).map(named).collect())
        .collect();
    known
});

impl Skill {
    fn kind(self) -> Kind {
        KNOWN.kinds[usize::from(self.0)]
    }

    pub fn name(self) -> &'static str {
        KNOWN.names[usize::from(self.0)]
    }

    pub fn is_tool(self) -> bool {
        self.kind().tool
    }

    pub fn is_spoken(self) -> bool {
        self.kind().spoken
    }

    pub fn called(name: &str) -> Option<Self> {
        let roots = roots_of(&words(name));
        KNOWN
            .phrases
            .at_start_of(&roots)
            .filter(|(count, _)| *count == roots.len())
            .map(|(_, skill)| *skill)
    }

    /// How much it tells that someone has it, from 0 to 1.
    fn weight(self) -> f32 {
        let kind = self.kind();
        match kind {
            Kind { little: true, .. } => weight::LITTLE,
            Kind { tool: true, .. } | Kind { spoken: true, .. } => weight::TOOL,
            _ => weight::CRAFT,
        }
    }
}

/// How much a skill counts among the others of a job.
mod weight {
    pub const TOOL: f32 = 1.0;
    pub const CRAFT: f32 = 0.8;
    /// Words that no list knows: they may say a lot or nothing.
    pub const OTHER: f32 = 0.4;
    pub const LITTLE: f32 = 0.25;
}

/// A skill as people write it: "Epic", "POS system operation" and "Cash handling" for a job that has them all in small letters.
fn written(asked: &str) -> String {
    if asked.contains(char::is_uppercase) || KNOWN.names.contains(&asked) {
        return asked.to_owned();
    }
    if let Some(name) = KNOWN.written.get(asked) {
        return (*name).to_owned();
    }
    let words = words(asked);
    let of_names: HashSet<usize> = mentions(&words, &roots_of(&words))
        .iter()
        .filter(|mention| mention.skill.kind().is_name())
        .flat_map(|mention| mention.first..mention.first + mention.count)
        .collect();
    let mut written = String::with_capacity(asked.len());
    let mut end = 0;
    for (at, word) in words.iter().enumerate() {
        written.push_str(word.gap);
        match KNOWN.written.get(word.text) {
            Some(name) if name.chars().skip(1).any(char::is_uppercase) => written.push_str(name),
            _ if of_names.contains(&at) => written.push_str(&with_capital(word.text)),
            _ if word.gap.ends_with('(') && is_short_for(word.text, &asked[..end]) => {
                written.push_str(&word.text.to_uppercase());
            }
            _ => written.push_str(word.text),
        }
        end += word.gap.len() + word.text.len();
    }
    written.push_str(&asked[end..]);
    with_capital(&written)
}

/// Whether a word has the letters of another text in their order: "fbdi" is short for "file-based data import".
fn is_short_for(word: &str, long: &str) -> bool {
    const LONGEST: usize = 6;
    let mut letters = long.trim_start().chars();
    word.len() <= LONGEST
        && letters.clone().next() == word.chars().next()
        && word.chars().all(|letter| letters.any(|other| other == letter))
}

/// "k8s" and "s3" stay as they are.
fn with_capital(text: &str) -> String {
    let first = text.split(' ').next().unwrap_or_default();
    if first.contains(|letter: char| letter.is_ascii_digit()) {
        return text.to_owned();
    }
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// Words that say how someone is, as they are compared.
static SOFT: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let words = lines(include_str!("words/soft.txt")).flat_map(entries);
    words
        .flat_map(crate::words::words)
        .map(|word| root(&word.plain))
        .collect()
});

fn roots_of(words: &[Word]) -> Vec<String> {
    words.iter().map(|word| root(&word.plain)).collect()
}

/// A skill of the list where it stands in a text.
struct Mention {
    skill: Skill,
    first: usize,
    count: usize,
}

/// The skills of the list that a text names, in its order.
fn mentions(words: &[Word], roots: &[String]) -> Vec<Mention> {
    let mut mentions = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let found = KNOWN.phrases.at_start_of(&roots[at..]);
        let found = found.filter(|(count, skill)| !skill.kind().capital || is_meant(words, at, *count));
        if let Some((count, skill)) = found {
            mentions.push(Mention {
                skill: *skill,
                first: at,
                count,
            });
        }
        at += found.map_or(1, |(count, _)| count);
    }
    mentions
}

/// Whether an everyday word is meant as a name here: "Go" and "R", but not "go", "Go-to-market" or "R & D".
fn is_meant(words: &[Word], at: usize, count: usize) -> bool {
    let is_all = count == words.len();
    let joined = |gap: &str| gap.starts_with('-') || gap.contains('&') || gap.starts_with(['\'', '’']);
    let stands_alone =
        !words.get(at + count).is_some_and(|next| joined(next.gap)) && !(at > 0 && joined(words[at].gap));
    is_all || words[at].has_capital() && stands_alone
}

/// The skills of the list that a text names. An everyday word is one only where `is_tool` says so. "Spring 2027", "Chef de
/// projet" and "Access to a gym" are none in any work.
fn named_in(text: &str, is_tool: impl Fn(Skill) -> bool) -> Vec<Skill> {
    const BEHIND_AN_EVERYDAY_WORD: [&str; 6] = ["de", "d", "du", "des", "of", "to"];
    let words = words(text);
    let mut mentions = mentions(&words, &roots_of(&words));
    mentions.retain(|Mention { skill, first, count }| {
        let is_everyday = skill.kind().capital && words[*first].plain == plain(skill.name()) && *count == 1;
        let next = words.get(first + count).map_or("", |next| &next.plain);
        let is_a_word = next.starts_with("20") || BEHIND_AN_EVERYDAY_WORD.contains(&next);
        !is_everyday || is_tool(*skill) && !is_a_word
    });
    let mut seen = HashSet::new();
    let skills = mentions.into_iter().map(|mention| mention.skill);
    skills.filter(|skill| seen.insert(*skill)).collect()
}

/// The tools and languages that a title names. In a title every word has a capital, so an everyday word is a tool there only
/// when the work is technical: a "Sous Chef" writes no recipes in Chef. And an internship begins in "Spring", unless it is one
/// in Java.
pub fn tools_in_title(title: &str, is_technical: bool) -> Vec<Skill> {
    const OF_A_SEASON: [&str; 9] = [
        "intern",
        "internship",
        "coop",
        "co",
        "semester",
        "term",
        "summer",
        "fall",
        "winter",
    ];
    let words = words(title);
    let says = |any: &[&str]| words.iter().any(|word| any.contains(&word.plain.as_str()));
    let is_season = says(&OF_A_SEASON) && !says(&["java"]);
    let mut named = named_in(title, |_| is_technical);
    // Who teaches English is asked for more than to speak it.
    let is_other = |skill: &Skill| skill.name() == "English" || is_season && skill.name() == "Spring";
    named.retain(|skill| (skill.is_tool() || skill.is_spoken()) && !is_other(skill));
    named
}

/// Whether a text has the name of a skill in it.
pub fn names_a_skill(text: &str) -> bool {
    !named_in(text, |_| false).is_empty()
}

/// Whether a text is written in English, or too short to tell.
pub fn is_in_english(text: &str) -> bool {
    language_of(text).is_none_or(|language| language.name() == "English")
}

/// The skills in a name of a kind of work that tell something: "Python engineer", "CAD designer". The "chef" of a "sous chef"
/// is none.
pub fn skills_in_name(name: &str) -> Vec<Skill> {
    let mut skills = named_in(name, |_| false);
    skills.retain(|skill| !skill.kind().little && !skill.is_spoken());
    skills
}

/// The language a text is written in, by its small words. Nothing for a text that has too few of them.
fn language_of(text: &str) -> Option<Skill> {
    const LEAST: usize = 3;
    static SMALL_WORDS: LazyLock<Vec<(Skill, HashSet<String>)>> = LazyLock::new(|| {
        let languages = lines(include_str!("words/languages.txt")).map(|line| {
            let (language, small) = line.split_once(": ").expect("a language and its small words");
            let language = Skill::called(language).expect("a language of the list of skills");
            (language, entries(small).map(plain).collect())
        });
        languages.collect()
    });
    let words = words(text);
    let count = |small: &HashSet<String>| words.iter().filter(|word| small.contains(&word.plain)).count();
    let counted = SMALL_WORDS.iter().map(|(language, small)| (count(small), *language));
    let (count, language) = counted.max_by_key(|(count, _)| *count)?;
    (count >= LEAST).then_some(language)
}

/// What a resume shows of skills, made ready to be asked.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    skills: HashSet<Skill>,
    /// The language it is written in, when it does not name it.
    own_language: Option<Skill>,
    /// In which of its sentences a word stands, in their order.
    sentences: HashMap<String, Vec<u32>>,
}

/// Whether a resume shows a skill a job asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Has,
    /// It shows a part of it: "SQL" for "SQL in Teradata".
    Partly,
    Lacks,
}

/// A skill a job asks for, and what the resume says to it.
#[derive(Debug, Clone)]
pub struct Asked {
    /// In the words of the job, with the capitals that they have elsewhere.
    pub name: String,
    pub weight: f32,
    pub answer: Answer,
    /// It was found in running text and is a craft, and no name of a tool or a language. "Childcare" can be what the company
    /// offers, and "recruitment" what happens after one applies. So it counts little, and nobody is told that they lack it.
    pub in_passing: bool,
}

impl Asked {
    /// How much it tells that the work is about the same: nothing when the resume does not show it, or when it is a language,
    /// Excel, or something that running text names.
    pub fn tells_of_the_subject(&self) -> f32 {
        let is_told = self.answer == Answer::Has && !self.in_passing && self.weight > weight::LITTLE;
        match Skill::called(&self.name) {
            Some(skill) if skill.is_spoken() => 0.0,
            _ if is_told => self.weight,
            _ => 0.0,
        }
    }
}

impl Shown {
    /// What a resume says itself.
    pub fn new(facts: &ResumeFacts) -> Self {
        let listed = facts.titles.iter().chain(&facts.skills).map(String::as_str);
        let sentences = facts.text.split(['\n', ';', '•']).flat_map(|line| line.split(". "));
        let mut shown = Self::of(listed.chain(sentences));
        // Who writes a resume in German need not say that they speak it.
        shown.own_language = language_of(&facts.text).filter(|language| shown.skills.insert(*language));
        shown
    }

    /// Only what it says in its titles and among its skills.
    pub fn listed(facts: &ResumeFacts) -> Self {
        Self::of(facts.titles.iter().chain(&facts.skills).map(String::as_str))
    }

    fn of<'a>(sentences: impl Iterator<Item = &'a str>) -> Self {
        let mut shown = Self::default();
        for (number, sentence) in sentences.enumerate() {
            let words = words(sentence);
            let roots = roots_of(&words);
            shown
                .skills
                .extend(mentions(&words, &roots).into_iter().map(|mention| mention.skill));
            for word in &words {
                let of_word = shown.sentences.entry(stem(&word.plain)).or_default();
                if of_word.last() != Some(&(number as u32)) {
                    of_word.push(number as u32);
                }
            }
        }
        shown.add_what_comes_with_them();
        shown
    }

    /// Adds what everyone who does their work can: an accountant need not say that they know accounting.
    pub fn with_what_goes_with(mut self, titles: &[Own]) -> Self {
        let sure = titles.iter().filter(|own| own.title.sure == Sure::Named);
        let kinds = sure.flat_map(|own| &own.title.kinds);
        let known = kinds.flat_map(|kind| LEXICON.knows(*kind)).filter_map(Skill::called);
        self.skills.extend(known);
        self.add_what_comes_with_them();
        self
    }

    fn add_what_comes_with_them(&mut self) {
        let mut left: Vec<Skill> = self.skills.iter().copied().collect();
        while let Some(skill) = left.pop() {
            let with = &KNOWN.with[usize::from(skill.0)];
            left.extend(with.iter().copied().filter(|other| self.skills.insert(*other)));
        }
    }

    pub fn has(&self, skill: Skill) -> bool {
        self.skills.contains(&skill)
    }

    /// Whether it shows this language only by being written in it. That a job wants it tells little then.
    pub fn is_written_in(&self, skill: Skill) -> bool {
        self.own_language == Some(skill)
    }

    pub fn has_word(&self, plain: &str) -> bool {
        self.sentences.contains_key(&stem(plain))
    }

    fn weight_of(&self, skill: Skill) -> f32 {
        match self.is_written_in(skill) {
            true => weight::LITTLE,
            false => skill.weight(),
        }
    }

    /// Whether these words stand together in one of its sentences.
    pub fn says(&self, stems: &[String]) -> bool {
        let Some(places) = stems
            .iter()
            .map(|stem| self.sentences.get(stem))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let Some((first, others)) = places.split_first() else {
            return false;
        };
        first
            .iter()
            .any(|sentence| others.iter().all(|places| places.binary_search(sentence).is_ok()))
    }

    /// What the resume says to something a job asks for. Nothing when it asks for how someone is, as everybody says that
    /// of themselves, or for so many things at once that it is no skill.
    pub fn answer(&self, asked: &str) -> Option<Asked> {
        const MOST_WORDS: usize = 9;
        let asked = asked.trim();
        let words = words(asked);
        if words.len() > MOST_WORDS {
            return None;
        }
        let roots = roots_of(&words);
        let mentions = mentions(&words, &roots);
        let is_named = |at: usize| {
            mentions
                .iter()
                .any(|mention| (mention.first..mention.first + mention.count).contains(&at))
        };
        let others = words.iter().zip(&roots).enumerate().filter(|(at, (word, root))| {
            !is_named(*at)
                && !is_small(&word.plain)
                && !SOFT.contains(*root)
                && !word.plain.starts_with(char::is_numeric)
        });
        let others: Vec<String> = others.map(|(_, (word, _))| stem(&word.plain)).collect();
        if mentions.is_empty() && others.is_empty() {
            return None;
        }
        let had = mentions.iter().filter(|mention| self.has(mention.skill)).count();
        let any_will_do = words
            .iter()
            .any(|word| word.gap.contains('/') || ["or", "oder", "ou", "o"].contains(&word.plain.as_str()));
        let has_named = had == mentions.len() || had > 0 && any_will_do;
        let has_others = others.is_empty() || self.says(&others);
        let answer = match (has_named && has_others, had > 0) {
            (true, _) => Answer::Has,
            (false, true) => Answer::Partly,
            (false, false) => Answer::Lacks,
        };
        let weight = mentions
            .iter()
            .map(|mention| self.weight_of(mention.skill))
            .reduce(f32::max)
            .unwrap_or(weight::OTHER);
        Some(Asked {
            name: written(asked),
            weight,
            answer,
            in_passing: false,
        })
    }

    /// Those of the tools of a title that the resume does not show, unless the job names them anyway. The title has its own
    /// points, so here they count nothing and are only told.
    pub fn lacking(&self, in_title: Vec<Skill>, asked: &[Asked]) -> Vec<Asked> {
        let named: Vec<Skill> = asked.iter().flat_map(|asked| named_in(&asked.name, |_| true)).collect();
        let is_new = |skill: &Skill| !self.has(*skill) && !named.contains(skill);
        let lacking = in_title.into_iter().filter(is_new).map(|skill| Asked {
            name: skill.name().to_owned(),
            weight: 0.0,
            answer: Answer::Lacks,
            in_passing: false,
        });
        lacking.collect()
    }

    /// What the resume says to the skills of the list that a text names, for a job whose skills nobody wrote down.
    /// An economist can need R, but "Series C" and "our Chef" ask nobody for a tool. So outside of technical work an everyday
    /// word is one only when the resume shows it, and a cook has none.
    pub fn answers_to(&self, text: &str, work: &Title) -> Vec<Asked> {
        let is_tool = |skill| work.is_technical() || !work.any_years() && self.has(skill);
        let named = named_in(text, is_tool).into_iter();
        let answer = |skill: Skill| {
            let in_passing = !skill.is_tool() && !skill.is_spoken();
            Asked {
                name: skill.name().to_owned(),
                weight: if in_passing {
                    weight::LITTLE
                } else {
                    self.weight_of(skill)
                },
                answer: if self.has(skill) { Answer::Has } else { Answer::Lacks },
                in_passing,
            }
        };
        named.filter(|skill| !skill.kind().little).map(answer).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Shown {
        Shown::new(&ResumeFacts {
            text: text.into(),
            ..ResumeFacts::default()
        })
    }

    fn answer(text: &str, asked: &str) -> Option<Answer> {
        shown(text).answer(asked).map(|asked| asked.answer)
    }

    #[test]
    fn only_whole_words_count() {
        assert_eq!(answer("A good team with good results", "Go"), Some(Answer::Lacks));
        assert_eq!(answer("Ready to go anywhere", "Go"), Some(Answer::Lacks));
        assert_eq!(answer("Go-to-market plans", "Go"), Some(Answer::Lacks));
        assert_eq!(answer("Services in Go and Python", "Go"), Some(Answer::Has));
        assert_eq!(answer("Led R&D for new paints", "R"), Some(Answer::Lacks));
        assert_eq!(answer("Statistics in R", "R"), Some(Answer::Has));
        assert_eq!(answer("Wrote JavaScript", "Java"), Some(Answer::Lacks));
        assert_eq!(answer("Wrote C++", "C"), Some(Answer::Lacks));
    }

    #[test]
    fn a_skill_goes_by_many_names() {
        assert_eq!(answer("Ran k8s in production", "Kubernetes"), Some(Answer::Has));
        assert_eq!(answer("Postgres", "PostgreSQL"), Some(Answer::Has));
        assert_eq!(answer("JS", "JavaScript"), Some(Answer::Has));
        assert_eq!(answer("PostgreSQL", "SQL"), Some(Answer::Has));
        assert_eq!(answer("SQL", "PostgreSQL"), Some(Answer::Lacks));
    }

    #[test]
    fn how_someone_is_does_not_count() {
        for soft in [
            "Strong communication skills",
            "Teamwork",
            "Ability to work under pressure",
            "Teamfähigkeit",
            "Rigueur",
        ] {
            assert_eq!(answer("Painted walls", soft), None, "{soft}");
        }
    }

    #[test]
    fn words_no_list_knows_must_stand_in_one_sentence() {
        assert_eq!(
            answer("Watered the orchids each morning", "watering orchids"),
            Some(Answer::Has)
        );
        assert_eq!(
            answer("Sold orchids\nWatering cans", "watering orchids"),
            Some(Answer::Lacks)
        );
    }

    #[test]
    fn one_of_two_is_enough_when_either_will_do() {
        assert_eq!(answer("AWS", "AWS or Azure"), Some(Answer::Has));
        assert_eq!(answer("AWS", "AWS and Azure"), Some(Answer::Partly));
    }

    #[test]
    fn a_resume_shows_the_language_it_is_written_in() {
        let german = "Konstrukteur mit fünf Jahren Erfahrung im Maschinenbau.\nBerechnung von Bauteilen und Baugruppen";
        assert_eq!(answer(german, "German"), Some(Answer::Has));
        assert_eq!(answer(german, "Deutschkenntnisse"), Some(Answer::Has));
        assert_eq!(answer(german, "English"), Some(Answer::Lacks));
        let english = "Ran the front desk of a hotel in Las Vegas and Los Angeles, with a team of five";
        assert_eq!(answer(english, "English"), Some(Answer::Has));
        assert_eq!(answer(english, "Spanish"), Some(Answer::Lacks));
        assert_eq!(answer("Python, SQL", "English"), Some(Answer::Lacks));
    }

    #[test]
    fn a_job_that_writes_all_small_gets_its_capitals_back() {
        for (asked, name) in [
            ("epic", "Epic"),
            ("seo", "SEO"),
            ("pos system operation", "POS system operation"),
            ("cash handling", "Cash handling"),
            ("beverage preparation", "Beverage preparation"),
            ("apache kafka (streams)", "Apache Kafka (streams)"),
            ("javascript", "JavaScript"),
            ("rest apis", "REST APIs"),
            ("pl/sql", "PL/SQL"),
            ("file-based data import (fbdi)", "File-based data import (FBDI)"),
            ("dbt", "dbt"),
            ("go", "Go"),
            ("safe food handling", "Safe food handling"),
            ("iPad repair", "iPad repair"),
        ] {
            assert_eq!(shown("").answer(asked).unwrap().name, name);
        }
    }

    #[test]
    fn a_safe_and_a_square_are_no_software() {
        assert_eq!(answer("Safe driving in all weather", "Scrum"), Some(Answer::Lacks));
        assert_eq!(answer("A shop of 900 square feet", "POS"), Some(Answer::Lacks));
    }

    #[test]
    fn everyday_words_need_their_capital_in_the_list_too() {
        assert!(Skill::called("Go").is_some_and(Skill::is_tool));
        assert!(Skill::called("Welding").is_some_and(|skill| !skill.is_tool()));
        assert!(Skill::called("Spanish").is_some_and(Skill::is_spoken));
    }
}
