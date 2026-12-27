//! What an AI may change in a resume that it fits to a job: the words, the order and what is left out. Never a fact. It
//! notices new names and numbers. It cannot notice every sentence that says too much in plain words, so the person still
//! reads each change before it is used.

use crate::amounts::{Amount, Bound, amounts_of};
use crate::changes::origins;
use crate::document::{clean_text, each_text, json, texts};
use crate::names::{ALSO_WORDS, CLAIMS, TOOLS, opens};
use crate::pattern::patterns;
use crate::words::{Word, comes_from, is_capital, key_of, stems_of, words_of};
use contract::{Place, Problem, ResumeDocument, Work};
use serde::Serialize;
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

/// Everything in `proposed` that `base` does not say. An empty list means that it can be shown to the person.
pub fn check_tailored(base: &ResumeDocument, proposed: &ResumeDocument) -> Vec<Problem> {
    let (old, now) = (plain(base), plain(proposed));
    let all = Facts::of(&old);
    let mut problems = check_basics(&old, &now, &all);
    problems.extend(check_same("education", "schools", &old.education, &now.education, &[]));
    problems.extend(check_same(
        "certificates",
        "certificates",
        &old.certificates,
        &now.certificates,
        &[],
    ));
    problems.extend(check_same(
        "languages",
        "languages",
        &old.languages,
        &now.languages,
        &[],
    ));
    problems.extend(check_work(&old, &now, &all));
    problems.extend(check_projects(&old, &now, &all));
    problems.extend(check_skills(&old, &now, &all));
    problems
}

fn problem(path: impl Into<String>, message: impl Into<String>) -> Problem {
    Problem {
        at: Place::Path(path.into()),
        message: message.into(),
    }
}

/// Without the other ways that Unicode has to write a letter or a digit: "４０" is 40 and "½" is 1/2.
fn plain(document: &ResumeDocument) -> ResumeDocument {
    each_text(document, |text| clean_text(text).nfkc().collect())
}

// ---------------------------------------------------------------- what a resume says

struct Facts {
    text: String,
    /// All words in order with a space around each, to look for whole phrases.
    phrase: String,
    words: HashSet<String>,
    /// The words written with a capital where a plain word has none.
    names: HashSet<String>,
    amounts: Vec<Amount>,
    german: bool,
}

patterns! {
    /// What a resume says of how to reach someone is no fact about their work.
    CONTACT = r"^basics\.(email|phone|url|profiles)";
    DATE = r"(^|\.)(startDate|endDate|date)$";
    /// A sentence, whose first word has a capital whatever it means. A skill or an employer is none.
    SENTENCE = r"(^|\.)(summary|highlights\.\d+|description)$";
    GERMAN = r"(?i)\b(?:und|der|die|das|mit|für|von|bei|im|zur|zum|des)\b";
    ENGLISH = r"(?i)\b(?:and|the|with|for|of|to|at|by)\b";
}

impl Facts {
    fn of(part: &impl Serialize) -> Self {
        let mut lines = texts(part);
        lines.retain(|(path, _)| !CONTACT.is_match(path));
        for (path, text) in &mut lines {
            // Of a date only the year counts: the 08 of 2021-08 is not "8 years".
            if DATE.is_match(path) {
                *text = text.chars().take(4).collect();
            }
        }
        let mut facts = Self {
            text: lines
                .iter()
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            phrase: String::from(" "),
            words: HashSet::new(),
            names: HashSet::new(),
            amounts: lines.iter().flat_map(|(_, text)| amounts_of(text)).collect(),
            german: false,
        };
        // Nouns have a capital in German, so there a capital says nothing about a name.
        facts.german = GERMAN.find_iter(&facts.text).count() > ENGLISH.find_iter(&facts.text).count();
        for (path, text) in &lines {
            for word in words_of(text) {
                facts.phrase += &word.key;
                facts.phrase.push(' ');
                if has_capital(word.text) && !(word.first && SENTENCE.is_match(path)) {
                    facts.names.insert(word.key.clone());
                }
                facts.words.insert(word.key);
            }
            facts.phrase += "| ";
        }
        facts
    }

    /// A plain word is no proof of the tool with the same name: "go live" says nothing about Go.
    fn has_name(&self, key: &str) -> bool {
        !ALSO_WORDS.contains(key) || self.names.contains(key)
    }

    fn has_word(&self, key: &str) -> bool {
        let singular = key.strip_suffix('s').unwrap_or(key);
        self.words.contains(key) || self.words.contains(singular) || self.words.contains(&format!("{key}s"))
    }

    fn has_phrase(&self, phrase: &str) -> bool {
        self.phrase.contains(&format!(" {phrase} "))
    }

    fn has_amount(&self, amount: &Amount) -> bool {
        self.amounts.iter().any(|fact| {
            // "50+" may become "50", never the other way round.
            let less_said = fact.bound == Bound::AtLeast && amount.bound == Bound::Exactly;
            fact.value == amount.value && (fact.bound == amount.bound || less_said)
        })
    }
}

fn has_capital(word: &str) -> bool {
    word.strip_prefix('.').unwrap_or(word).starts_with(is_capital)
}

patterns! {
    /// "24h" and "10k" are numbers.
    NUMBER = r"^\d+(\.\d+)?(\p{Ll}*|[KMB])$";
    NAME = r"\p{L}[+#]|\p{L}.*\d|\d.*\p{L}|\p{Ll}\p{Lu}|\p{Lu}{2}|\p{L}{2}\.\p{L}|\p{L}\.\p{L}{2}|^\.\p{L}";
}

/// Written as only names are: "C++", "S3", "GitHub", "AWS", "Node.js". Digits of other scripts count too, because no
/// number is read from them.
fn is_technical(word: &str) -> bool {
    let foreign_digit = |one: char| one.is_numeric() && !one.is_ascii_digit();
    !NUMBER.is_match(word) && (NAME.is_match(word) || word.contains(foreign_digit))
}

// ---------------------------------------------------------------- the checks

/// The names, numbers and claims in a new text that the facts do not have. Names may come from the whole resume.
fn check_text(path: &str, text: &str, facts: &Facts, all: &Facts, wherein: &str) -> Vec<Problem> {
    let words = words_of(text);
    // Each thing once, in the words of the last who refused it.
    let mut missing: Vec<(String, String)> = Vec::new();
    let mut refuse = |what: &str, message: String| {
        let what = what.to_lowercase();
        match missing.iter_mut().find(|(other, _)| *other == what) {
            Some((_, said)) => *said = message,
            None => missing.push((what, message)),
        }
    };
    for word in &words {
        let name = has_capital(word.text) && word.key != "i";
        let inside = name && !word.first;
        if all.has_word(&word.key) && (!inside || all.has_name(&word.key)) {
            continue;
        }
        if is_technical(word.text) || (inside && (!all.german || ALSO_WORDS.contains(&word.key))) {
            refuse(word.text, format!("“{}” is not in your resume.", word.text));
        } else if name && word.first && !all.german && !opens(&word.key) {
            refuse(
                word.text,
                format!("“{}” is not in your resume. Begin with another word.", word.text),
            );
        }
    }
    for tool in TOOLS.iter().filter(|tool| !all.has_phrase(tool)) {
        let mut phrases = words.windows(tool.split(' ').count());
        if let Some(found) = phrases.find(|words| joined(words, |word| &word.key) == **tool) {
            let name = joined(found, |word| word.text);
            refuse(&name, format!("“{name}” is not in your resume."));
        }
    }
    for amount in amounts_of(text).iter().filter(|amount| !facts.has_amount(amount)) {
        let number = &amount.text;
        refuse(
            number,
            format!("“{number}” is not in {wherein}. Keep every number as you wrote it."),
        );
    }
    for claim in CLAIMS.iter().filter(|claim| !claim.is_match(&facts.text)) {
        if let Some(found) = claim.captures(text) {
            refuse(
                &found["claim"],
                format!("“{}” says more than {wherein} does.", &found["claim"]),
            );
        }
    }
    missing.into_iter().map(|(_, message)| problem(path, message)).collect()
}

fn joined<'a>(words: &'a [Word], part: impl Fn(&'a Word) -> &'a str) -> String {
    words.iter().map(part).collect::<Vec<_>>().join(" ")
}

/// Facts stay as they are, entry by entry.
fn check_same<T: Serialize>(path: &str, what: &str, before: &[T], after: &[T], open: &[&str]) -> Vec<Problem> {
    if before.len() != after.len() {
        let count = before.len();
        let message = format!("Keep all {what} of your resume, in the same order, and add none. It has {count}.");
        return vec![problem(path, message)];
    }
    let pairs = before.iter().zip(after).enumerate();
    pairs
        .flat_map(|(at, (before, after))| check_fields(&format!("{path}.{at}"), before, after, open))
        .collect()
}

/// Every field but the `open` ones. An empty text and none at all are the same.
fn check_fields<T: Serialize>(path: &str, before: &T, after: &T, open: &[&str]) -> Vec<Problem> {
    let (before, after) = (json(before), json(after));
    let mut problems = Vec::new();
    for (key, value) in before
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| !open.contains(&key.as_str()))
    {
        let value = value.as_str().unwrap_or_default();
        if value != after[key].as_str().unwrap_or_default() {
            let message = match value {
                "" => "Your resume says nothing here. Leave it empty.".into(),
                value => format!("This has to stay “{value}”."),
            };
            problems.push(problem(format!("{path}.{key}"), message));
        }
    }
    problems
}

fn check_basics(base: &ResumeDocument, proposed: &ResumeDocument, all: &Facts) -> Vec<Problem> {
    let (old, now) = (&base.basics, &proposed.basics);
    let mut problems = check_fields("basics", old, now, &["label", "summary", "location", "profiles"]);
    problems.extend(check_fields("basics.location", &old.location, &now.location, &[]));
    problems.extend(check_same(
        "basics.profiles",
        "links",
        &old.profiles,
        &now.profiles,
        &[],
    ));
    if let Some(label) = said(&now.label)
        && said(&old.label) != Some(label)
        && !base.work.iter().any(|job| job.position == label)
    {
        problems.push(problem(
            "basics.label",
            "Use the headline of your resume or one of your job titles.",
        ));
    }
    if let Some(summary) = said(&now.summary).filter(|summary| said(&old.summary) != Some(summary)) {
        let path = "basics.summary";
        if !comes_from(&stems_of(summary), &stems_of(&all.text)) {
            problems.push(problem(
                path,
                "Most of this summary is not in your resume. Use what the resume says.",
            ));
        }
        problems.extend(check_text(path, summary, all, all, "your resume"));
    }
    problems
}

fn said(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.is_empty())
}

fn check_work(base: &ResumeDocument, proposed: &ResumeDocument, all: &Facts) -> Vec<Problem> {
    let (old, now) = (&base.work, &proposed.work);
    let mut problems = check_same("work", "jobs", old, now, &["highlights"]);
    // With one more or less it is not known which job is which.
    if old.len() == now.len() {
        let jobs = old.iter().zip(now).enumerate();
        problems.extend(jobs.flat_map(|(at, (old, now))| check_highlights(at, old, now, all)));
    }
    problems
}

fn check_highlights(at: usize, old: &Work, now: &Work, all: &Facts) -> Vec<Problem> {
    let facts = Facts::of(old);
    let from = origins(&old.highlights, &now.highlights);
    let mut problems = Vec::new();
    for (line, (text, from)) in now.highlights.iter().zip(from).enumerate() {
        let path = format!("work.{at}.highlights.{line}");
        if from.is_some() && old.highlights.contains(text) {
            continue;
        }
        if from.is_none() {
            let message = "This does not come from a line of this job. Rephrase one of its lines, each at most once.";
            problems.push(problem(&path, message));
        }
        problems.extend(check_text(&path, text, &facts, all, "what you wrote about this job"));
    }
    problems
}

fn check_projects(base: &ResumeDocument, proposed: &ResumeDocument, all: &Facts) -> Vec<Problem> {
    let mut left: Vec<_> = base.projects.iter().collect();
    let mut problems = Vec::new();
    for (at, project) in proposed.projects.iter().enumerate() {
        let path = format!("projects.{at}");
        let Some(found) = left.iter().position(|source| source.name == project.name) else {
            problems.push(problem(
                path,
                format!("“{}” is not one of your projects.", project.name),
            ));
            continue;
        };
        let source = left.remove(found);
        problems.extend(check_fields(&path, source, project, &["description"]));
        let Some(text) = said(&project.description).filter(|text| said(&source.description) != Some(text)) else {
            continue;
        };
        let path = format!("{path}.description");
        if origins(&[&source.description], &[text]) == [None] {
            let message = "This does not come from what you wrote about this project. Rephrase that.";
            problems.push(problem(&path, message));
        }
        problems.extend(check_text(
            &path,
            text,
            &Facts::of(source),
            all,
            "what you wrote about it",
        ));
    }
    problems
}

fn check_skills(base: &ResumeDocument, proposed: &ResumeDocument, all: &Facts) -> Vec<Problem> {
    let groups: HashSet<_> = base.skills.iter().map(|group| key_of(&group.name)).collect();
    let listed: HashSet<_> = base
        .skills
        .iter()
        .flat_map(|group| &group.keywords)
        .map(|skill| key_of(skill))
        .collect();
    // Also one that the resume only mentions in a sentence. "Go" needs more than "go" there.
    let mentioned = |skill: &str| {
        let words = words_of(skill);
        !words.is_empty()
            && all.has_phrase(&joined(&words, |word| &word.key))
            && words.iter().all(|word| all.has_name(&word.key))
    };
    let mut problems = Vec::new();
    for (at, group) in proposed.skills.iter().enumerate() {
        let name = &group.name;
        if !groups.contains(&key_of(name)) {
            let message = format!("“{name}” is not one of the groups of skills in your resume.");
            problems.push(problem(format!("skills.{at}.name"), message));
        }
        for (place, skill) in group.keywords.iter().enumerate() {
            let key = key_of(skill);
            if !groups.contains(&key) && !listed.contains(&key) && !mentioned(skill) {
                let message = format!("“{skill}” is not in your resume.");
                problems.push(problem(format!("skills.{at}.keywords.{place}"), message));
            }
        }
    }
    problems
}
