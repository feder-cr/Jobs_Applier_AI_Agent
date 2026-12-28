//! From a resume to what jobs are compared with: no more of it than that takes, and nothing that says who it is.

mod person;

use crate::leave::{is_leave, without_leave};
use crate::level::Step;
use crate::own::{Own, own_titles};
use crate::skills::{Shown, is_in_english};
use crate::studies::work_after;
use crate::title::{FOR_WHOM, Sure, Title, halves, plain_name, searched};
use crate::words::{Word, plain, root, words};
use crate::work::{Kind, LEXICON, closeness, is_small};
use contract::{Field, ResumeDocument, ResumeFacts, School, Skill, Work};
use person::Person;
use std::cmp::Reverse;
use std::collections::HashSet;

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
    let all = document;
    // The work before a parental leave is still what they do.
    let document = &ResumeDocument {
        work: without_leave(&all.work),
        ..all.clone()
    };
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
        // Many learned something in that time.
        text: text(all, &person),
        years: years(&document.work, this_year),
        place: Some(cut(&place.join(", "), most::LETTERS_OF_A_PLACE)).filter(|place| !place.is_empty()),
        country: country.filter(|code| code.len() == 2).map(str::to_uppercase),
    }
}

/// The titles worth looking for: at most three, the newest first, without the words for a level, which narrow a search and
/// say little, and without whom they work for. Work of long ago is looked for only when it is close to the newest, or was done
/// more than once.
pub fn titles_to_look_for(facts: &ResumeFacts) -> Vec<String> {
    const MOST: usize = 3;
    let is_in_english = is_in_english(&facts.text);
    let titles: Vec<(String, Own)> = own_titles(facts, &Shown::new(facts))
        .into_iter()
        .map(|own| (in_full(searched(&own.written), &own, is_in_english), own))
        .filter(|(title, _)| !title.is_empty())
        .collect();
    let Some(age) = titles
        .iter()
        .map(|(_, own)| own)
        .find(|own| own.title.sure != Sure::Unknown)
        .map(|own| own.age)
    else {
        return titles.into_iter().map(|(title, _)| title).take(1).collect();
    };
    let closeness_to_newest = |own: &Own| {
        let newest = titles.iter().filter(|(_, other)| other.age == age);
        newest
            .map(|(_, other)| own.title.closeness(&other.title))
            .fold(0.0, f32::max)
    };
    let mut chosen: Vec<&(String, Own)> = Vec::new();
    for one in &titles {
        let close = |other: &Own| one.1.title.closeness(&other.title);
        let times = titles
            .iter()
            .filter(|(_, other)| close(other) >= closeness::PART)
            .count();
        let is_worth_it = closeness_to_newest(&one.1) >= closeness::SIBLINGS || times > 1;
        // A search for "nurse" finds the registered ones as well.
        let is_new = !chosen.iter().any(|(_, other)| close(other) >= closeness::SAME);
        if is_worth_it && is_new && chosen.len() < MOST {
            chosen.push(one);
        }
    }
    let mut wanted: Vec<String> = chosen.into_iter().map(|one| plainest(one, &titles)).collect();
    for plain_name in wanted.clone().iter().filter_map(|title| plain_name(title)) {
        let is_new = !wanted.iter().any(|title| plain(title) == plain(&plain_name));
        if is_new && wanted.len() < MOST {
            wanted.push(plain_name);
        }
    }
    wanted
}

/// The title that a search is for, or another one for the same work that says it in fewer words: "Photographer" for
/// "Photographer & Retoucher".
fn plainest(one: &(String, Own), titles: &[(String, Own)]) -> String {
    let (title, own) = one;
    let is_plainer = |other: &&(String, Own)| {
        let more = plain(title).strip_prefix(&plain(&other.0)).map(str::to_owned);
        more.is_some_and(|more| more.starts_with(' ')) && own.title.closeness(&other.1.title) >= closeness::SAME
    };
    let plainer = titles.iter().filter(is_plainer).map(|(title, _)| title);
    let plainer = plainer.filter(|_| !own.title.is_of_any_subject());
    plainer.min_by_key(|title| title.len()).unwrap_or(title).clone()
}

/// A title that can mean several works finds jobs in all of them. When the resume says which one is meant, the full name of
/// that one is better: "Urban Planner" for the "Planner" of a city. The lists have those names in English only.
fn in_full(title: String, own: &Own, is_in_english: bool) -> String {
    const LETTERS_OF_INITIALS: usize = 2;
    let [kind] = own.title.kinds[..] else { return title };
    let name = LEXICON.name(kind);
    let ends_with_it = name
        .strip_suffix(&title.to_lowercase())
        .is_some_and(|rest| rest.ends_with(' '));
    if !own.was_open || !is_in_english || !ends_with_it {
        return title;
    }
    let capital = |word: &str| match word.len() {
        ..=LETTERS_OF_INITIALS => word.to_uppercase(),
        _ => word[..1].to_uppercase() + &word[1..],
    };
    name.split(' ').map(capital).collect::<Vec<_>>().join(" ")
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
    let of_jobs = jobs
        .into_iter()
        .map(|work| title_of_owner(work, document).unwrap_or_else(|| title_of(work).to_owned()));
    let mut titles: Vec<String> = label.chain(of_jobs).collect();
    if let Some(start) = start_after_studies(document, &titles, this_year) {
        // An electrician who studies to be an electrical engineer is both now: see `halves`.
        let newest = titles.first();
        let both = newest.filter(|newest| is_same_field(&Title::read(newest), &Title::read(&start)));
        let both = both.map(|newest| format!("{start} / {newest}"));
        match both.filter(|both| halves(both).len() > 1) {
            Some(both) => titles[0] = both,
            None => titles.insert(0, start),
        }
    }
    let mut seen = HashSet::new();
    let titles = titles.iter().filter_map(|title| person.left_out_of_title(title));
    let titles = titles
        .map(|title| without_employer(title, document))
        .map(|title| cut(&without_shouting(&title), most::LETTERS_OF_A_TITLE))
        .filter(|title| seen.insert(plain(title)));
    titles.take(most::TITLES).collect()
}

/// A title without the company it was at, or the town: "Consultant for Northwind", "Registered Nurse, Dayton". Only when
/// that takes nothing from the work: a company called "Home Care" can have a "Manager, Home Care".
fn without_employer(title: String, document: &ResumeDocument) -> String {
    let companies = document.work.iter().map(|work| work.name.as_str());
    let places = document.work.iter().filter_map(|work| work.location.as_deref());
    let places = places.chain(document.basics.location.city.as_deref());
    let names = companies.chain(places.filter_map(|place| place.split(',').next()));
    let work = Title::read(&title);
    let is_same_work = |shorter: &String| {
        let shorter = Title::read(shorter);
        shorter.kinds == work.kinds && shorter.sure == work.sure
    };
    let shorter = names.filter_map(|name| without_name(&title, name)).filter(is_same_work);
    shorter.min_by_key(String::len).unwrap_or(title)
}

/// A title without the name of a company, when that ends the title or a part of it.
fn without_name(title: &str, name: &str) -> Option<String> {
    const FEWEST_LETTERS: usize = 4;
    let name = Some(name.trim()).filter(|name| name.len() >= FEWEST_LETTERS)?;
    let (before, behind) = title.split_once(name)?;
    let goes_on = before.ends_with(char::is_alphanumeric) || behind.trim_start().starts_with(char::is_alphanumeric);
    // The "at" goes with it.
    let said = words(before);
    let is_told = |word: &Word| !is_small(&word.plain) && !FOR_WHOM.contains(&word.plain.as_str());
    let told = said.iter().rposition(is_told).filter(|_| !goes_on)?;
    let end = said.get(told + 1).map_or(before.len(), Word::end_of_the_one_before);
    let before = before[..end].trim_end_matches(|sign: char| !sign.is_alphanumeric() && !")+#".contains(sign));
    let has_more = behind.contains(char::is_alphanumeric);
    Some(before.to_owned() + if has_more { behind } else { "" })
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

/// What someone works as whose title says no more than that the business is their own. Its name says what they do: at "Lind's
/// Corner Bakery" they bake. A job for an "owner/operator" is one for a truck driver, and on a resume it is that only when
/// something else there says so.
fn title_of_owner(work: &Work, document: &ResumeDocument) -> Option<String> {
    const OWNERS: [&str; 11] = [
        "owner",
        "coowner",
        "proprietor",
        "self",
        "inhaber",
        "selbstandig",
        "proprietaire",
        "propietario",
        "dueno",
        "proprietario",
        "eigenaar",
    ];
    // What stands beside it and says no more of the work.
    const BESIDE: [&str; 9] = [
        "co",
        "operator",
        "employed",
        "business",
        "small",
        "sole",
        "franchise",
        "founder",
        "manager",
    ];
    let title = without_name(&work.position, &work.name).unwrap_or_else(|| work.position.clone());
    let mut words = roots(&words(&title));
    words.retain(|word| !is_small(word));
    let any = |of: &[&str]| words.iter().any(|word| of.contains(&word.as_str()));
    let says_no_more = |word: &String| OWNERS.contains(&word.as_str()) || BESIDE.contains(&word.as_str());
    if !any(&OWNERS) || !words.iter().all(says_no_more) {
        return None;
    }
    let title = match work_of_business(&work.name) {
        Some(kind) => LEXICON.name(who_runs(kind)),
        None if !any(&["operator"]) => return None,
        None if drives_a_truck(document) => "truck driver",
        None => "owner",
    };
    let (first, rest) = title.split_at(1);
    Some(first.to_uppercase() + rest)
}

/// What a business does, by its name. The first word can be the name of a person: the "Baker Law Group" bakes nothing. Nothing
/// when it says no more than the line: who has a dental practice is no dental assistant, and an electrical firm has no need of
/// an engineer.
fn work_of_business(name: &str) -> Option<Kind> {
    let (first, rest) = name.split_once(' ').unwrap_or((name, ""));
    let behind = Title::read(rest);
    // "Shop" says little, so a "Barber Shop" is one of a barber.
    let is_behind_a_name = Title::read(first).sure == Sure::Named && !behind.kinds.is_empty() && !behind.leads();
    let title = if is_behind_a_name { behind } else { Title::read(name) };
    let says_the_line_only = |kind: Kind| match LEXICON.field(kind) {
        Some(Field::Healthcare) => true,
        Some(Field::Engineering) => !LEXICON.any_years(kind) && !LEXICON.leads(kind),
        _ => false,
    };
    match title.kinds[..] {
        [kind] if !says_the_line_only(kind) => Some(kind),
        _ => None,
    }
}

/// Whether anything on a resume says that someone drives a truck.
fn drives_a_truck(document: &ResumeDocument) -> bool {
    const HAULS: [&str; 8] = [
        "cdl",
        "otr",
        "truck",
        "trucker",
        "trucking",
        "truckload",
        "freight",
        "flatbed",
    ];
    let of_jobs = document
        .work
        .iter()
        .flat_map(|work| work.highlights.iter().chain([&work.name]));
    let of_skills = document
        .skills
        .iter()
        .flat_map(|group| group.keywords.iter().chain([&group.name]));
    let certificates = document.certificates.iter().map(|certificate| &certificate.name);
    let mut said = document
        .basics
        .summary
        .iter()
        .chain(of_jobs)
        .chain(of_skills)
        .chain(certificates);
    said.any(|line| words(line).iter().any(|word| HAULS.contains(&word.plain.as_str())))
}

/// Who owns a restaurant or a gym runs it.
fn who_runs(kind: Kind) -> Kind {
    let runs_it = |other: &Kind| {
        LEXICON.leads(*other) && LEXICON.closeness(kind, *other) == closeness::NEAR && LEXICON.any_years(*other)
    };
    if LEXICON.leads(kind) {
        kind
    } else {
        LEXICON.all().find(runs_it).unwrap_or(kind)
    }
}

fn roots(words: &[Word]) -> Vec<String> {
    words.iter().map(|word| root(&word.plain)).collect()
}

/// What someone starts as who still studies, or did until lately, and works at something else until then. Many have a
/// profession that they never studied, or go on learning beside it, and look for work in that.
fn start_after_studies(document: &ResumeDocument, titles: &[String], this_year: i32) -> Option<String> {
    const YEARS_OF_SIDE_JOBS: i64 = 3;
    let titles: Vec<Title> = titles.iter().map(|title| Title::read(title)).collect();
    let is_side_job = titles.iter().all(needs_no_studies);
    let year = |date: &Option<String>| date.as_deref().and_then(|date| date.get(..4)?.parse::<i32>().ok());
    // Who teaches or assists beside their studies has done so for a few years at most, or is called a graduate.
    let is_of_a_profession = |work: &&Work| {
        let title = Title::read(title_of(work));
        !needs_no_studies(&title) && title.step.is_none_or(|step| step > Step::Starting)
    };
    let profession: Vec<Work> = document.work.iter().filter(is_of_a_profession).cloned().collect();
    let goes_on = document.work.iter().any(|work| work.end_date.is_none());
    let mut ends = document.education.iter().filter_map(|school| year(&school.end_date));
    let is_student = ends.any(|end| end >= this_year)
        && years(&profession, this_year).is_none_or(|years| years <= YEARS_OF_SIDE_JOBS);
    if goes_on && !is_side_job && !is_student {
        return None;
    }
    let is_new_to_work = years(&document.work, this_year).is_none_or(|years| years <= YEARS_OF_SIDE_JOBS);
    // Many leave the year out. Then it was lately when they did little else since.
    let is_recent =
        |school: &&School| year(&school.end_date).map_or(is_side_job && is_new_to_work, |end| end >= this_year - 1);
    let mut schools: Vec<&School> = document.education.iter().collect();
    schools.sort_by_key(|school| Reverse(year(&school.end_date).unwrap_or(i32::MAX)));
    let started = |school: &School| {
        let named = [&school.area, &school.study_type].into_iter().flatten();
        named.map(String::as_str).find_map(work_after)
    };
    let recent = schools
        .into_iter()
        .filter(|school| titles.is_empty() || is_recent(school));
    let starts: Vec<&str> = recent.filter_map(started).collect();
    let is_in_it = |start: &&str| {
        let start = Title::read(start);
        // Who still studies takes what they get beside it. Only when the newest of it is in the same line, that says it all: a
        // nursing assistant who learns to be a nurse is none before the end.
        if is_student {
            return titles
                .first()
                .is_some_and(|title| title.closeness(&start) >= closeness::SAME_GROUP);
        }
        titles.iter().any(|title| is_same_field(title, &start))
    };
    let has_work_in_one = starts.iter().any(is_in_it);
    starts
        .first()
        .filter(|_| !has_work_in_one)
        .map(|start| format!("Junior {start}"))
}

/// Whether students do this work beside their studies: in shops, restaurants and warehouses, and not to lead others there.
fn needs_no_studies(title: &Title) -> bool {
    let fields = [Field::Healthcare, Field::Education, Field::Engineering].map(Some);
    let is_a_profession = title.kinds.iter().any(|kind| fields.contains(&LEXICON.field(*kind)));
    title.any_years() && !title.leads() && !is_a_profession
}

fn is_same_field(one: &Title, other: &Title) -> bool {
    let field = |kind: &Kind| LEXICON.field(*kind);
    one.kinds
        .iter()
        .any(|one| other.kinds.iter().any(|other| field(one) == field(other)))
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
        if !is_leave(work) {
            said.push(title_of(work).to_owned());
        }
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
