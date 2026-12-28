//! The person's details and what they look for, as lines: what each holds now, and what the API is told when one changes.

use crate::countries;
use contract::{Details, DetailsPatch, Profile, ProfilePatch, Search, SearchPatch, WorkAuthorization};
use serde_json::{Map, Value};

/// The name of a line, as `aihawk profile` shows it and `--set` takes it, with what it holds or what is wrong with it.
pub type Line = (&'static str, String);

const AUTHORIZED: &str = "authorized";
const NEEDS_SPONSORSHIP: &str = "needsSponsorship";

pub fn lines(Profile { details, search, .. }: &Profile) -> Vec<Line> {
    let mut lines = details_lines(details);
    lines.extend(search_lines(search));
    lines
}

fn details_lines(details: &Details) -> Vec<Line> {
    let or_empty = |text: &Option<String>| text.clone().unwrap_or_default();
    let right = details
        .work_authorizations
        .iter()
        .find(|right| right.country == details.country);
    vec![
        ("firstName", details.first_name.clone()),
        ("lastName", details.last_name.clone()),
        ("email", details.email.clone()),
        ("phone", details.phone.clone()),
        ("country", countries::name_of(&details.country).into()),
        ("postalCode", details.postal_code.clone()),
        ("street", or_empty(&details.street)),
        ("city", or_empty(&details.city)),
        ("state", or_empty(&details.state)),
        // Never guessed from a country.
        (AUTHORIZED, right.map_or("", |right| yes_no(right.authorized)).into()),
        (
            NEEDS_SPONSORSHIP,
            right.map_or("", |right| yes_no(right.needs_sponsorship)).into(),
        ),
        ("linkedin", or_empty(&details.linkedin)),
        ("github", or_empty(&details.github)),
        ("website", or_empty(&details.website)),
    ]
}

/// A place has commas of its own, as in Austin, TX, so places have a semicolon between them.
fn search_lines(search: &Search) -> Vec<Line> {
    vec![
        ("titles", search.titles.join(", ")),
        ("places", search.places.join("; ")),
        ("remote", yes_no(search.remote).into()),
        ("exclude", search.exclude.join(", ")),
        ("postedWithinDays", search.posted_within_days.to_string()),
    ]
}

const fn yes_no(yes: bool) -> &'static str {
    if yes { "yes" } else { "no" }
}

/// What to tell the API of the lines that were given, and of no other, or what is wrong with them.
pub fn read(given: &[Line], details: &Details) -> Result<ProfilePatch, Vec<Line>> {
    let mut problems = Vec::new();
    let patch = ProfilePatch {
        details: Some(read_details(given, details, &mut problems)).filter(|patch| *patch != DetailsPatch::default()),
        search: Some(read_search(given, &mut problems)).filter(|patch| *patch != SearchPatch::default()),
    };
    if problems.is_empty() { Ok(patch) } else { Err(problems) }
}

fn read_details(given: &[Line], details: &Details, problems: &mut Vec<Line>) -> DetailsPatch {
    let text = |line| value_of(given, line).map(str::to_owned);
    let or_none = |line| text(line).map(|text| Some(text).filter(|text| !text.is_empty()));
    let address = |line| or_none(line).map(|address| address.map(with_scheme));
    let country = value_of(given, "country").and_then(|country| {
        let code = countries::code_of(country);
        if code.is_none() {
            problems.push(("country", "Type a country, like Germany, or its two letters.".into()));
        }
        code
    });
    let work_authorizations = read_rights(given, details, country.as_deref(), problems);
    DetailsPatch {
        first_name: text("firstName"),
        last_name: text("lastName"),
        email: text("email"),
        phone: text("phone"),
        country,
        postal_code: text("postalCode"),
        street: or_none("street"),
        city: or_none("city"),
        state: or_none("state"),
        linkedin: address("linkedin"),
        github: address("github"),
        website: address("website"),
        work_authorizations,
    }
}

/// The right to work is that of the country the person lives in, and the other countries stay as they are.
fn read_rights(
    given: &[Line],
    details: &Details,
    country: Option<&str>,
    problems: &mut Vec<Line>,
) -> Option<Vec<WorkAuthorization>> {
    let mut answer = |line| {
        let said = value_of(given, line).filter(|said| !said.is_empty())?.to_lowercase();
        if !matches!(said.as_str(), "yes" | "no") {
            problems.push((line, "Answer yes or no.".into()));
        }
        Some(said == "yes")
    };
    let (authorized, needs_sponsorship) = (answer(AUTHORIZED), answer(NEEDS_SPONSORSHIP));
    if (authorized.is_none() && needs_sponsorship.is_none()) || !problems.is_empty() {
        return None;
    }
    let country = country.unwrap_or(&details.country);
    let (here, others): (Vec<_>, Vec<_>) = details
        .work_authorizations
        .iter()
        .cloned()
        .partition(|right| right.country == country);
    let before = here.first();
    let mut either = |line, now: Option<bool>, before: Option<bool>| {
        let known = now.or(before);
        if known.is_none() {
            problems.push((line, "Companies ask for both answers.".into()));
        }
        known
    };
    let authorized = either(AUTHORIZED, authorized, before.map(|right| right.authorized));
    let needs_sponsorship = either(
        NEEDS_SPONSORSHIP,
        needs_sponsorship,
        before.map(|right| right.needs_sponsorship),
    );
    let mut rights = vec![WorkAuthorization {
        country: country.into(),
        authorized: authorized?,
        needs_sponsorship: needs_sponsorship?,
    }];
    rights.extend(others);
    Some(rights)
}

fn read_search(given: &[Line], problems: &mut Vec<Line>) -> SearchPatch {
    let mut several = |line, between: char, most: usize| {
        let mut words: Vec<String> = Vec::new();
        for word in value_of(given, line)?.split(between).map(str::trim) {
            if !word.is_empty() && !words.iter().any(|known| known == word) {
                words.push(word.into());
            }
        }
        if line == "titles" && words.is_empty() {
            problems.push((line, "Type at least one job title.".into()));
        } else if words.len() > most {
            problems.push((line, format!("Up to {most}.")));
        }
        Some(words)
    };
    let (titles, places, exclude) = (
        several("titles", ',', 8),
        several("places", ';', 8),
        several("exclude", ',', 20),
    );
    let posted_within_days = value_of(given, "postedWithinDays").and_then(|days| {
        let days = days.parse().ok().filter(|days| (1..=30).contains(days));
        if days.is_none() {
            let words = "Type a whole number of days, from 1 to 30.";
            problems.push(("postedWithinDays", words.into()));
        }
        days
    });
    SearchPatch {
        titles,
        places,
        exclude,
        remote: value_of(given, "remote").map(|said| !said.eq_ignore_ascii_case("no")),
        posted_within_days,
        ..SearchPatch::default()
    }
}

/// What was given for a line. Given twice, the last one counts.
fn value_of<'a>(given: &'a [Line], line: &str) -> Option<&'a str> {
    let last = given.iter().rfind(|(name, _)| *name == line);
    last.map(|(_, value)| value.trim())
}

fn with_scheme(address: String) -> String {
    if address.contains("://") {
        address
    } else {
        format!("https://{address}")
    }
}

/// The problems the API found, by line. It names each by a path, such as `details.postalCode` or
/// `details.workAuthorizations.0.country`.
pub fn by_line<'a>(fields: &'a Map<String, Value>, lines: &[Line]) -> Vec<(&'static str, &'a str)> {
    let line_of = |path: &str| {
        let mut parts = path.split('.');
        parts.find_map(|part| lines.iter().find(|(name, _)| *name == part))
    };
    let said = fields
        .iter()
        .filter_map(|(path, words)| Some((line_of(path)?.0, words.as_str()?)));
    said.collect()
}

#[cfg(test)]
mod tests;
