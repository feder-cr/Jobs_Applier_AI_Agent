//! Where a person or a job is, in the words resumes use.

use super::said::is_role;
use crate::countries::TABLE;
use crate::pattern::patterns;
use contract::Location;
use std::collections::HashMap;
use std::sync::LazyLock;

const STATES: &str = "AL Alabama|AK Alaska|AZ Arizona|AR Arkansas|CA California|CO Colorado|CT Connecticut|DE Delaware|DC District of Columbia|FL Florida|GA Georgia|HI Hawaii|ID Idaho|IL Illinois|IN Indiana|IA Iowa|KS Kansas|KY Kentucky|LA Louisiana|ME Maine|MD Maryland|MA Massachusetts|MI Michigan|MN Minnesota|MS Mississippi|MO Missouri|MT Montana|NE Nebraska|NV Nevada|NH New Hampshire|NJ New Jersey|NM New Mexico|NY New York|NC North Carolina|ND North Dakota|OH Ohio|OK Oklahoma|OR Oregon|PA Pennsylvania|RI Rhode Island|SC South Carolina|SD South Dakota|TN Tennessee|TX Texas|UT Utah|VT Vermont|VA Virginia|WA Washington|WV West Virginia|WI Wisconsin|WY Wyoming";
const PROVINCES: [&str; 13] = [
    "AB", "BC", "MB", "NB", "NL", "NS", "NT", "NU", "ON", "PE", "QC", "SK", "YT",
];

/// What people write and the table does not have.
const OTHER_NAMES: &str = "US|usa|us|u.s|u.s.|u.s.a|u.s.a.|united states of america|america
GB|uk|u.k|u.k.|great britain|england|scotland|wales|northern ireland
NL|the netherlands|holland
CZ|czech republic
TR|turkey|türkiye
KR|korea|republic of korea
AE|uae|u.a.e.
RU|russia
CI|ivory coast";

/// The two letters of a country by its names in English and German, in lower case.
static COUNTRIES: LazyLock<HashMap<String, &str>> = LazyLock::new(|| {
    let rows = TABLE
        .lines()
        .chain(OTHER_NAMES.lines())
        .filter_map(|row| row.split_once('|'));
    rows.flat_map(|(code, names)| names.split('|').map(move |name| (name.to_lowercase(), code)))
        .collect()
});

patterns! {
    NOWHERE = r"(?i)^(?:remote|hybrid|worldwide)$";
    /// What stands around the name of a town: "83022 Rosenheim", "Curitiba/PR", "Lyon (69)".
    AROUND_A_TOWN = r"^\d{4,5} |/\p{Lu}{2}$| \(.*$";
    CITY = r"^\p{Lu}[\p{L}.'-]*( \p{Lu}[\p{L}.'-]*){0,2}$";
    /// "Co.", "LLP", "BV": the company's own, not a city. As the law writes them, so the towns As and Spa stay places.
    LEGAL = r"^(Inc|INC|Ltd|LTD|LLC|LLP|LP|PLC|Plc|Co|CO|Corp|CORP|GmbH|AG|SA|S\.A|SAS|SARL|SRL|SpA|S\.p\.A|BV|B\.V|NV|N\.V|AB|AS|A/S|Oy|Pty|PTY|Pvt|PVT|Pte|PTE|KK|Lda|LDA|Ltda|LTDA|SL|S\.L|S\.A\.S|S\.r\.l|PC|P\.C|PLLC|Limited|LIMITED|Incorporated)\.?$";
    ZIP = r" \d{5}(-\d{4})?$";
    DASHED = r"^(.+?)\s+[—–|-]\s+([^—–|]+)$";
}

fn state(name: &str) -> Option<&'static str> {
    let mut states = STATES.split('|').filter_map(|state| state.split_once(' '));
    states
        .find(|(_, state)| state.eq_ignore_ascii_case(name))
        .map(|(code, _)| code)
}

fn is_state_code(code: &str) -> bool {
    STATES.split('|').any(|state| &state[..2] == code)
}

fn country(name: &str) -> Option<&'static str> {
    COUNTRIES.get(&name.to_lowercase()).copied()
}

fn is_region(text: &str) -> bool {
    text.len() == 2 && text.bytes().all(|one| one.is_ascii_uppercase())
}

/// "Germany", "UK", "TX", "Remote": a place on its own, never half a name.
pub(super) fn is_place_word(word: &str) -> bool {
    country(word).is_some() || NOWHERE.is_match(word) || is_region(word)
}

/// "Inc.", "GmbH": what the law puts behind a company's name.
pub(super) fn is_legal(text: &str) -> bool {
    LEGAL.is_match(text)
}

/// "Hamburg", "New York", "Lyon (69)": it can be a town, as far as its letters say.
pub(super) fn is_town(text: &str) -> bool {
    let name = AROUND_A_TOWN.replace_all(text, "");
    CITY.is_match(&name) && !is_legal(&name)
}

/// "Austin, TX", "New York, NY 10001", "Berlin, Germany", "Remote": a place and nothing else.
pub(super) fn is_place(text: &str) -> bool {
    let text = ZIP.find(text).map_or(text, |zip| &text[..zip.start()]);
    if NOWHERE.is_match(text) || country(text).is_some() {
        return true;
    }
    match text.split(',').map(str::trim).collect::<Vec<_>>()[..] {
        [city, last] => CITY.is_match(city) && (is_region(last) || state(last).is_some() || country(last).is_some()),
        [city, _, last] => CITY.is_match(city) && country(last).is_some(),
        _ => false,
    }
}

/// "Manager, HR" and "Registered Nurse, OR" have the parts of a place, but not "Butler, PA".
fn is_title_with_a_branch(text: &str) -> bool {
    text.split_once(", ")
        .is_some_and(|(title, branch)| is_role(title) && (title.contains(' ') || !is_state_code(branch)))
}

/// A place, and surely no company before it: "Acme, Berlin, Germany" has the parts of a town, a region and a country too.
pub(super) fn is_only_place(text: &str) -> bool {
    let mut parts = text.split(',').map(str::trim);
    is_place(text)
        && !is_title_with_a_branch(text)
        && (parts.clone().count() < 3
            || parts
                .nth(1)
                .is_some_and(|region| is_region(region) || state(region).or(country(region)).is_some()))
}

pub(super) struct Placed {
    pub name: String,
    pub location: String,
}

/// The company and its place on one line: "Acme, Austin, TX, USA", "Acme — Austin, TX", "Acme | Remote".
pub(super) fn split_place(line: &str, is_company: impl Fn(&str) -> bool) -> Option<Placed> {
    let own = |part: &str| is_company(part) || LEGAL.is_match(part);
    if let Some(dashed) = DASHED.captures(line).filter(|dashed| is_place(dashed[2].trim())) {
        return Some(Placed {
            name: dashed[1].to_owned(),
            location: dashed[2].trim().to_owned(),
        });
    }
    let parts: Vec<_> = line.split(',').map(str::trim).collect();
    let last = parts.len() - 1;
    let end = parts[last];
    let mut from = last;
    if last >= 2 && is_region(end) && country(end).is_none() {
        // "Acme, Austin, TX", not "Acme, Inc., NY".
        if is_company(parts[last - 1]) {
            return None;
        }
        from = last - 1;
    } else if last >= 1 && (country(end).is_some() || NOWHERE.is_match(end)) {
        // Up to a state and a city before the country. Before the US, "CO" is Colorado, not a company's.
        let region = parts[from - 1];
        let in_us = country(end) == Some("US") && (is_region(region) || state(region).is_some());
        let elsewhere = country(end) != Some("US") && is_region(region) && !LEGAL.is_match(region);
        if from > 1 && (in_us || elsewhere) {
            from -= 1;
        }
        if from > 1 && CITY.is_match(parts[from - 1]) && !own(parts[from - 1]) {
            from -= 1;
        }
    } else {
        // A town alone could be the end of a name, but not after "GmbH".
        let legal = parts[0].split(' ').next_back().is_some_and(|word| LEGAL.is_match(word));
        if last != 1 || !legal || own(end) || !CITY.is_match(end) {
            return None;
        }
    }
    let name = parts[..from].join(", ");
    name.contains(crate::letters::is_letter).then(|| Placed {
        name,
        location: parts[from..].join(", "),
    })
}

/// "Austin, TX" as its parts. A country is named only when the words say which.
pub(super) fn location_of(text: &str) -> Location {
    let mut parts: Vec<_> = text.split(',').map(str::trim).collect();
    let city = parts[0];
    if city.is_empty() || NOWHERE.is_match(city) {
        return Location::default();
    }
    let within = |region: Option<&str>, code: Option<&str>| (region.map(str::to_owned), code.map(str::to_owned));
    let last = if parts.len() > 1 || country(city).is_some() {
        parts[parts.len() - 1]
    } else {
        ""
    };
    // "Berlin, DE" and "Paris, CA" could be either: a state is the usual meaning, and the person is asked to check.
    let (region, country_code) = if let Some(state) = state(last).or(Some(last).filter(|last| is_state_code(last))) {
        within(Some(state), Some("US"))
    } else if PROVINCES.contains(&last) {
        within(Some(last), Some("CA"))
    } else {
        let is_code = |code: &&str| TABLE.lines().any(|row| row.split('|').next() == Some(code));
        let code = country(last).or(Some(last).filter(is_code));
        if code.is_some() {
            parts.pop();
        }
        let region = if parts.len() > 1 {
            parts.last().map(|region| state(region).unwrap_or(region))
        } else {
            None
        };
        if parts.is_empty() {
            return Location {
                country_code: code.map(str::to_owned),
                ..Location::default()
            };
        }
        within(region, code)
    };
    Location {
        city: Some(city.to_owned()),
        region,
        country_code,
    }
}
