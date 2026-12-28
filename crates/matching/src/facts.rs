//! From a resume to what jobs are compared with: no more of it than that takes, and nothing that says who it is.

mod person;

use crate::title::{Sure, Title, searched};
use crate::words::{Phrases, Word, entries, lines, plain, root, words};
use crate::work::{LEXICON, closeness, is_small};
use contract::{ResumeDocument, ResumeFacts, School, Skill, Work};
use person::Person;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::LazyLock;

/// The most a [`ResumeFacts`] holds, in things and in letters.
mod most {
    pub const TITLES: usize = 12;
    pub const LETTERS_OF_A_TITLE: usize = 120;
    pub const SKILLS: usize = 100;
    pub const LETTERS_OF_A_SKILL: usize = 80;
    pub const LETTERS_OF_TEXT: usize = 20_000;
    pub const LETTERS_OF_A_PLACE: usize = 120;
    pub const YEARS: i64 = 60;
}

/// What a resume says that jobs can be compared with. `this_year` is where a job goes that has no end.
pub fn facts_from(document: &ResumeDocument, this_year: i32) -> ResumeFacts {
    let person = Person::of(document);
    let location = &document.basics.location;
    let place = [&location.city, &location.region]
        .into_iter()
        .flatten()
        .map(|part| part.trim());
    let place: Vec<&str> = place.filter(|part| !part.is_empty()).collect();
    let country = location.country_code.as_deref().map(str::trim);
    ResumeFacts {
        titles: titles(document, &person, this_year),
        skills: skills(document, &person),
        text: text(document, &person),
        years: years(&document.work, this_year),
        place: Some(cut(&place.join(", "), most::LETTERS_OF_A_PLACE)).filter(|place| !place.is_empty()),
        country: country.filter(|code| code.len() == 2).map(str::to_uppercase),
    }
}

/// The titles worth looking for: at most three, the newest first, without the words for a level, which narrow a search and
/// say little. Work of long ago is looked for only when it is close to the newest, or was done more than once.
pub fn titles_to_look_for(facts: &ResumeFacts) -> Vec<String> {
    const MOST: usize = 3;
    let titles: Vec<(String, Title)> = facts
        .titles
        .iter()
        .map(|title| (searched(title), Title::read(title)))
        .collect();
    let Some((_, newest)) = titles.iter().find(|(_, title)| title.sure != Sure::Unknown) else {
        return titles
            .into_iter()
            .map(|(title, _)| title)
            .filter(|title| !title.is_empty())
            .take(1)
            .collect();
    };
    let mut chosen: Vec<&(String, Title)> = Vec::new();
    for one in titles.iter().filter(|(title, _)| !title.is_empty()) {
        let times = titles
            .iter()
            .filter(|(_, other)| one.1.closeness(other) >= closeness::PART)
            .count();
        let is_worth_it = one.1.closeness(newest) >= closeness::SIBLINGS || times > 1;
        // A search for "nurse" finds the registered ones as well.
        let is_new = !chosen
            .iter()
            .any(|(_, other)| one.1.closeness(other) >= closeness::SAME);
        if is_worth_it && is_new && chosen.len() < MOST {
            chosen.push(one);
        }
    }
    chosen.into_iter().map(|(title, _)| title.clone()).collect()
}

fn cut(text: &str, most: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(most) {
        Some((end, _)) => text[..end].trim_end().to_owned(),
        None => text.to_owned(),
    }
}

/// What they work as, the newest first: what they call themselves, their jobs, and what their studies are for when they
/// have no job in it yet.
fn titles(document: &ResumeDocument, person: &Person, this_year: i32) -> Vec<String> {
    let mut jobs: Vec<&Work> = document.work.iter().collect();
    let dated = jobs.iter().all(|work| work.start_date.is_some());
    if dated {
        // A job without an end goes on. No year has a sign after its digits, so that one stands last.
        jobs.sort_by_key(|work| {
            Reverse((
                work.end_date.clone().unwrap_or_else(|| "~".into()),
                work.start_date.clone(),
            ))
        });
    }
    let is_known = |title: &str| Title::read(title).sure == Sure::Named;
    // What stands under a name is a title, or a sentence about them.
    let is_short = |text: &str| text.split_whitespace().count() <= 8 && !text.ends_with('.');
    let label = document
        .basics
        .label
        .iter()
        .filter(|label| is_known(label) && is_short(label))
        .cloned();
    let of_jobs = jobs.into_iter().map(|work| title_of(work).to_owned());
    let mut titles: Vec<String> = label.chain(of_jobs).collect();
    if let Some(start) = start_after_studies(document, &titles, this_year) {
        titles.insert(0, start);
    }
    let mut seen = HashSet::new();
    let titles = titles.iter().filter_map(|title| person.left_out_of_title(title));
    let titles = titles
        .map(|title| cut(&without_shouting(&title), most::LETTERS_OF_A_TITLE))
        .filter(|title| seen.insert(plain(title)));
    titles.take(most::TITLES).collect()
}

/// A title in small letters when all of it is in capitals: "SENIOR ACCOUNTANT". "RN" and "HR" stay as they are.
fn without_shouting(title: &str) -> String {
    const LETTERS_OF_INITIALS: usize = 3;
    let is_word = |word: &str| word.chars().count() > LETTERS_OF_INITIALS;
    let is_loud = !title.contains(char::is_lowercase) && title.split(|sign: char| !sign.is_alphanumeric()).any(is_word);
    if !is_loud {
        return title.to_owned();
    }
    let mut quiet = String::with_capacity(title.len());
    let mut read = 0;
    for word in words(title) {
        let small = word.text.to_lowercase();
        quiet.push_str(word.gap);
        match small.chars().next() {
            _ if is_small(&word.plain) => quiet.push_str(&small),
            Some(first) if is_word(word.text) => quiet.extend(first.to_uppercase().chain(small.chars().skip(1))),
            _ => quiet.push_str(word.text),
        }
        read += word.gap.len() + word.text.len();
    }
    quiet + &title[read..]
}

/// The title of a job. Resumes put the company first as often as the title, so when only the name of the company is one of a
/// kind of work, the two are taken for each other.
fn title_of(work: &Work) -> &str {
    let sure = |text: &str| Title::read(text).sure;
    if sure(&work.position) == Sure::Unknown && sure(&work.name) == Sure::Named {
        &work.name
    } else {
        &work.position
    }
}

/// Studies by their names, with what someone starts as after them.
static STUDIES: LazyLock<Phrases<&str>> = LazyLock::new(|| {
    let mut studies = Phrases::default();
    for line in lines(include_str!("words/studies.txt")) {
        let (names, title) = line.split_once(" = ").expect("studies, an equals sign and a title");
        entries(names).for_each(|name| studies.add(roots(&words(name)), title));
    }
    studies
});

fn roots(words: &[Word]) -> Vec<String> {
    words.iter().map(|word| root(&word.plain)).collect()
}

/// What someone starts as who still studies, or did until lately, and has no job in that field.
fn start_after_studies(document: &ResumeDocument, titles: &[String], this_year: i32) -> Option<String> {
    let year = |date: &Option<String>| date.as_deref().and_then(|date| date.get(..4)?.parse::<i32>().ok());
    let is_recent = |school: &&School| year(&school.end_date).is_none_or(|end| end >= this_year - 1);
    let mut schools: Vec<&School> = document.education.iter().collect();
    schools.sort_by_key(|school| Reverse(year(&school.end_date).unwrap_or(i32::MAX)));
    let started = schools
        .into_iter()
        .filter(|school| titles.is_empty() || is_recent(school))
        .find_map(|school| {
            let named = [&school.area, &school.study_type]
                .into_iter()
                .flatten()
                .map(|text| roots(&words(text)));
            named.into_iter().find_map(|roots| {
                (0..roots.len())
                    .find_map(|at| STUDIES.at_start_of(&roots[at..]))
                    .map(|(_, title)| *title)
            })
        })?;
    let start = Title::read(started);
    let is_in_it = |title: &String| {
        let fields = Title::read(title)
            .kinds
            .into_iter()
            .map(|kind| LEXICON.field(kind))
            .collect::<Vec<_>>();
        start.kinds.iter().any(|kind| fields.contains(&LEXICON.field(*kind)))
    };
    let is_new_to_it = !titles.iter().any(is_in_it);
    is_new_to_it.then(|| format!("Junior {started}"))
}

/// The years they have worked. Jobs at the same time count once, and gaps do not count.
fn years(work: &[Work], this_year: i32) -> Option<i64> {
    let month = |date: &str| -> Option<i64> {
        let year: i64 = date.get(..4)?.parse().ok()?;
        // A year alone means some time in it.
        let month = date.get(5..7).and_then(|month| month.parse().ok()).unwrap_or(7);
        Some(year * 12 + month)
    };
    let now = i64::from(this_year) * 12 + 7;
    let span = |work: &Work| {
        let start = month(work.start_date.as_deref()?)?;
        let end = work.end_date.as_deref().map_or(Some(now), month)?;
        (start <= end).then_some((start, end))
    };
    let mut spans: Vec<(i64, i64)> = work.iter().filter_map(span).collect();
    if spans.is_empty() {
        return None;
    }
    spans.sort_unstable();
    let (mut months, mut until) = (0, 0);
    for (start, end) in spans {
        months += (end - start.max(until)).max(0);
        until = until.max(end);
    }
    Some((months / 12).min(most::YEARS))
}

fn skills(document: &ResumeDocument, person: &Person) -> Vec<String> {
    let of_group = |group: &Skill| {
        if group.keywords.is_empty() {
            vec![group.name.clone()]
        } else {
            group.keywords.clone()
        }
    };
    let mut seen = HashSet::new();
    let skills = document
        .skills
        .iter()
        .flat_map(of_group)
        .filter_map(|skill| person.left_out_of(&skill));
    let short = skills.filter(|skill| skill.chars().count() <= most::LETTERS_OF_A_SKILL && seen.insert(plain(skill)));
    short.take(most::SKILLS).collect()
}

/// What it says of their work and what they learned, a sentence a line. The newest comes first, so that a long resume loses
/// its end and not its beginning.
fn text(document: &ResumeDocument, person: &Person) -> String {
    let mut said: Vec<String> = document.basics.summary.iter().cloned().collect();
    for work in &document.work {
        said.push(title_of(work).to_owned());
        said.extend(work.highlights.iter().cloned());
    }
    for group in &document.skills {
        said.push(group.name.clone());
        let long = group
            .keywords
            .iter()
            .filter(|skill| skill.chars().count() > most::LETTERS_OF_A_SKILL);
        said.extend(long.cloned());
    }
    for project in &document.projects {
        said.push(project.name.clone());
        said.extend(project.description.clone());
    }
    for school in &document.education {
        said.push(
            [&school.study_type, &school.area]
                .into_iter()
                .flatten()
                .cloned()
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    said.extend(document.certificates.iter().map(|certificate| certificate.name.clone()));
    said.extend(document.languages.iter().map(|spoken| spoken.language.clone()));
    let lines = said
        .iter()
        .flat_map(|said| said.lines())
        .filter_map(|line| person.left_out_of(line));
    cut(&lines.collect::<Vec<_>>().join("\n"), most::LETTERS_OF_TEXT)
}
