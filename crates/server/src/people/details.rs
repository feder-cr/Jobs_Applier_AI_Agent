//! Checks what people type about themselves and about the jobs they want, and says in words what does not fit.

use std::collections::{BTreeMap, HashSet};
use std::ops::RangeInclusive;

use contract::{
    ApiError, Details, DetailsPatch, Extra, ProfilePatch, Search, SearchPatch, Typed, Workplace, is_blank, trimmed,
};
use rules::details::is_complete;
use store::text::clean_line;
use url::Url;

use crate::jobs::{ZIP_COUNTRIES, country_name};

/// What a person says of themselves and of the jobs they want.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub details: Details,
    pub search: Search,
    /// Nobody has said where they live. The country is the one they signed up from, or the one on their resume.
    pub country_is_a_guess: bool,
}

pub fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else {
        return false;
    };
    let named = |(site, ending): (&str, &str)| !site.is_empty() && !ending.is_empty();
    length(text) <= 254
        && !name.is_empty()
        && !text.contains(is_blank)
        && !host.contains('@')
        && host.rsplit_once('.').is_some_and(named)
}

/// As JavaScript counts it, which is how the site has always held these limits.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// What does not fit, by its field.
#[derive(Default)]
struct Problems(BTreeMap<String, String>);

impl Problems {
    fn add(&mut self, field: &str, words: impl Into<String>) {
        self.0.insert(field.into(), words.into());
    }
}

/// What is known with the patch of the person in it. What is empty is fine: it is missing, not wrong.
pub fn patched(now: Known, patch: ProfilePatch) -> Result<Known, ApiError> {
    let mut problems = Problems::default();
    // Only with the rest of it, or by name: a phone number on its own does not say where someone lives.
    let names_country = patch.details.as_ref().is_some_and(|details| details.country.is_some());
    let is_about_them = patch.details.is_some();
    let details = match patch.details {
        Some(patch) => patch_details(now.details, patch, &mut problems),
        None => now.details,
    };
    let is_said = names_country || is_about_them && is_complete(&details);
    let next = Known {
        country_is_a_guess: now.country_is_a_guess && !is_said,
        details,
        search: match patch.search {
            Some(patch) => patch_search(now.search, patch, &mut problems),
            None => now.search,
        },
    };
    if problems.0.is_empty() {
        return Ok(next);
    }
    let words = "Some of this does not fit. Check the marked fields.";
    Err(ApiError::new(422, "invalid_details", words).with(Extra {
        fields: problems.0,
        ..Extra::default()
    }))
}

fn patch_details(mut next: Details, patch: DetailsPatch, problems: &mut Problems) -> Details {
    for (field, typed) in [
        (&mut next.first_name, patch.first_name),
        (&mut next.last_name, patch.last_name),
        (&mut next.email, patch.email),
        (&mut next.phone, patch.phone),
        (&mut next.country, patch.country),
        (&mut next.postal_code, patch.postal_code),
    ] {
        if let Some(typed) = typed {
            *field = clean_line(&typed);
        }
    }
    for (field, typed) in [
        (&mut next.street, patch.street),
        (&mut next.city, patch.city),
        (&mut next.state, patch.state),
    ] {
        if let Some(typed) = typed {
            *field = typed.map(|typed| clean_line(&typed)).filter(|line| !line.is_empty());
        }
    }
    for (field, most, value) in [
        ("details.firstName", 100, Some(&next.first_name)),
        ("details.lastName", 100, Some(&next.last_name)),
        ("details.street", 200, next.street.as_ref()),
        ("details.city", 100, next.city.as_ref()),
        ("details.state", 100, next.state.as_ref()),
    ] {
        if value.is_some_and(|value| length(value) > most) {
            problems.add(field, "This is too long.");
        }
    }
    if !next.email.is_empty() && !is_email(&next.email) {
        problems.add("details.email", "This does not look like an email address.");
    }

    if !next.phone.is_empty() {
        let digits = next.phone.chars().filter(char::is_ascii_digit).count();
        let takes = |one: char| one.is_ascii_digit() || "+ ().-/".contains(one);
        if !next.phone.chars().all(takes) {
            problems.add("details.phone", "Use digits only, like +1 312 555 0123.");
        } else if !(7..=15).contains(&digits) {
            problems.add("details.phone", "This number is too short or too long.");
        }
    }

    next.country = next.country.to_uppercase();
    if !next.country.is_empty() && country_name(&next.country).is_none() {
        problems.add("details.country", "Choose a country.");
    }
    if !next.postal_code.is_empty() && ZIP_COUNTRIES.contains(&next.country.as_str()) && !is_zip(&next.postal_code) {
        problems.add("details.postalCode", "A ZIP code has 5 digits, like 60616.");
    } else if length(&next.postal_code) > 20 {
        problems.add("details.postalCode", "This is too long.");
    }

    for (name, field, typed, home) in [
        ("linkedin", &mut next.linkedin, patch.linkedin, Some("linkedin.com")),
        ("github", &mut next.github, patch.github, Some("github.com")),
        ("website", &mut next.website, patch.website, None),
    ] {
        let Some(typed) = typed else { continue };
        let typed = typed.filter(|typed| !trimmed(typed).is_empty());
        *field = typed.as_deref().and_then(|typed| web_address(typed, home));
        if typed.is_some() && field.is_none() {
            let words = match home {
                Some(home) => format!("Paste the address of your profile on {home}."),
                None => "This is not a web address.".into(),
            };
            problems.add(&format!("details.{name}"), words);
        }
    }

    if let Some(mut authorizations) = patch.work_authorizations {
        for one in &mut authorizations {
            one.country = one.country.to_uppercase();
        }
        let countries: HashSet<_> = authorizations.iter().map(|one| one.country.as_str()).collect();
        let wrong = if countries.iter().any(|code| country_name(code).is_none()) {
            Some("Choose a country for each line.")
        } else if countries.len() < authorizations.len() {
            Some("Name each country once.")
        } else if countries.len() > 25 {
            Some("25 countries at most.")
        } else {
            None
        };
        if let Some(words) = wrong {
            problems.add("details.workAuthorizations", words);
        }
        next.work_authorizations = authorizations;
    }
    next
}

/// "60616" or "60616-1234".
fn is_zip(text: &str) -> bool {
    let digits = |text: &str, count| text.len() == count && text.bytes().all(|one| one.is_ascii_digit());
    match text.split_once('-') {
        Some((zip, more)) => digits(zip, 5) && digits(more, 4),
        None => digits(text, 5),
    }
}

/// "linkedin.com/in/jane" as a whole address, or None when it is none, or not on the site it should be on.
pub fn web_address(typed: &str, home: Option<&str>) -> Option<String> {
    let typed = trimmed(typed);
    let starts = |scheme: &str| {
        let start = typed.get(..scheme.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    let address = if starts("https://") || starts("http://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    if length(&address) > 300 || address.contains(is_blank) {
        return None;
    }
    let url = Url::parse(&address).ok()?;
    let host = url.host_str()?;
    let (site, ending) = host.rsplit_once('.')?;
    let ending_fits = ending.len() >= 2 && ending.bytes().all(|one| one.is_ascii_alphanumeric() || one == b'-');
    if !url.username().is_empty() || site.is_empty() || site.starts_with('.') || !ending_fits {
        return None;
    }
    let at_home = |home: &str| {
        let on_it = host.strip_suffix(home);
        on_it.is_some_and(|before| before.is_empty() || before.ends_with('.')) && url.path() != "/"
    };
    if home.is_some_and(|home| !at_home(home)) {
        return None;
    }
    let bare = url.path() == "/";
    let address = String::from(url);
    Some(match address.strip_suffix('/') {
        Some(short) if bare => short.into(),
        _ => address,
    })
}

fn patch_search(now: Search, patch: SearchPatch, problems: &mut Problems) -> Search {
    let posted_within_days = patch.posted_within_days.unwrap_or(now.posted_within_days);
    if !(1..=30).contains(&posted_within_days) {
        problems.add("search.postedWithinDays", "From 1 to 30 days.");
    }
    let (remote, workplace) = ways_of(&now, patch.remote, patch.workplace);
    Search {
        titles: lines(now.titles, patch.titles, "search.titles", 8, 2..=120, problems),
        places: lines(now.places, patch.places, "search.places", 8, 2..=120, problems),
        exclude: lines(now.exclude, patch.exclude, "search.exclude", 20, 1..=60, problems),
        posted_within_days,
        remote,
        workplace,
        level: once(patch.level.unwrap_or(now.level)),
        employment: once(patch.employment.unwrap_or(now.employment)),
        field: once(patch.field.unwrap_or(now.field)),
        pay_from: patch.pay_from.unwrap_or(now.pay_from),
        pay_currency: patch.pay_currency.unwrap_or(now.pay_currency),
        company: companies(now.company, patch.company, "search.company", 5, problems),
        exclude_company: companies(
            now.exclude_company,
            patch.exclude_company,
            "search.excludeCompany",
            20,
            problems,
        ),
        visa: patch.visa.unwrap_or(now.visa),
        no_clearance: patch.no_clearance.unwrap_or(now.no_clearance),
    }
}

/// Each of them once, whatever capitals it is written with.
fn lines(
    now: Vec<String>,
    typed: Option<Vec<impl AsRef<str>>>,
    field: &str,
    most: usize,
    long: RangeInclusive<usize>,
    problems: &mut Problems,
) -> Vec<String> {
    let Some(typed) = typed else { return now };
    let mut seen = HashSet::new();
    let lines: Vec<_> = typed
        .iter()
        .map(|line| clean_line(line.as_ref()))
        .filter(|line| !line.is_empty() && seen.insert(line.to_lowercase()))
        .collect();
    if lines.len() > most {
        problems.add(field, format!("{most} at most."));
    } else if lines.iter().any(|line| !long.contains(&length(line))) {
        problems.add(field, "One of these is too short or too long.");
    }
    lines
}

type Company = Typed<2, 80>;

fn companies(
    now: Vec<Company>,
    typed: Option<Vec<Company>>,
    field: &str,
    most: usize,
    problems: &mut Problems,
) -> Vec<Company> {
    let Some(typed) = typed else { return now };
    let typed = typed.into_iter().map(Company::into_string).collect();
    let lines = lines(Vec::new(), Some::<Vec<String>>(typed), field, most, 2..=80, problems);
    // One that is too short is in the problems by now, and nothing is saved.
    lines.iter().filter_map(|line| Company::new(line)).collect()
}

fn once<T: Copy + PartialEq>(mut chosen: Vec<T>) -> Vec<T> {
    let mut kept = Vec::with_capacity(chosen.len());
    chosen.retain(|one| {
        let first = !kept.contains(one);
        kept.push(*one);
        first
    });
    chosen
}

/// The terminal says only "remote jobs too", and the site names each way of working. What one of them says holds for
/// both.
fn ways_of(now: &Search, remote: Option<bool>, workplace: Option<Vec<Workplace>>) -> (bool, Vec<Workplace>) {
    if let Some(workplace) = workplace {
        let workplace = once(workplace);
        return (
            remote.unwrap_or_else(|| workplace.contains(&Workplace::Remote)),
            workplace,
        );
    }
    let mut ways = now.workplace.clone();
    let Some(remote) = remote else {
        return (now.remote, ways);
    };
    if ways.is_empty() || remote == ways.contains(&Workplace::Remote) {
        return (remote, ways);
    }
    if remote {
        ways.push(Workplace::Remote);
    } else if ways.len() < Workplace::ALL.len() {
        ways.retain(|way| *way != Workplace::Remote);
    } else {
        // With all of them ticked, the remote ones were beside those in the places. Without them, that is no filter.
        ways.clear();
    }
    (remote, ways)
}
