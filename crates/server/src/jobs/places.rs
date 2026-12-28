//! Turns a place in someone's own words into what the job search filters by: a city, a state and a country.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use contract::{ResumeFacts, Visitor, is_blank};
use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// ISO 3166-1: `DE|DEU|Germany|deutschland`, the last being what people write besides, as [`plain`] has it.
const COUNTRIES: &str = include_str!("countries.txt");
/// `US|AL Alabama, AK Alaska`
const STATES: &str = include_str!("states.txt");
/// The cities people search for most, with the country, so that Paris is not the one in Texas: `US|New York=nyc`. In
/// brackets stands what people write behind one that would be a state or a country elsewhere: `IT|Milan (MI)=milano`.
const CITIES: &str = include_str!("cities.txt");

/// Countries as wide as a continent: a job at the other end of one is far from anyone.
const WIDE: [&str; 2] = ["US", "CA"];

/// Regions that people in these countries write behind a town as Americans write a state, with the same letters as a state
/// or a province of Canada: "Modena, MO", "Coimbatore, TN".
const REGIONS: [(&str, &str); 7] = [
    ("AU", "NT WA"),
    ("BR", "AL MA MS MT PA PE SC"),
    ("CH", "AR NE"),
    // The reader of resumes takes "Kutaisi, Georgia" for the state, and has only its letters.
    ("GE", "GA"),
    ("IN", "AR CT GA MN NL OR SK TN UT"),
    ("IT", "AL AR CA CO CT MB ME MI MN MO MS MT NU OR PA PE RI TN VA VT"),
    ("MX", "BC NL"),
];

/// The United States and the territories that share its ZIP codes.
pub const ZIP_COUNTRIES: [&str; 6] = ["US", "PR", "GU", "VI", "AS", "MP"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Where {
    pub country: Option<&'static str>,
    pub state: Option<&'static str>,
    pub city: Option<Cow<'static, str>>,
    pub remote: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub place: Where,
    /// False for a word nobody here knows. It is then tried as the name of a city.
    pub known: bool,
}

struct Atlas {
    /// By their two letters.
    countries: HashMap<&'static str, &'static str>,
    by_three_letters: HashMap<&'static str, &'static str>,
    by_name: HashMap<String, &'static str>,
    by_state_code: HashMap<&'static str, Where>,
    regions: HashMap<String, Where>,
    cities: HashMap<String, Where>,
}

static ATLAS: LazyLock<Atlas> = LazyLock::new(|| {
    let mut atlas = Atlas {
        countries: HashMap::new(),
        by_three_letters: HashMap::new(),
        by_name: HashMap::new(),
        by_state_code: HashMap::new(),
        regions: HashMap::new(),
        cities: HashMap::new(),
    };
    for line in COUNTRIES.lines() {
        let mut fields = line.split('|');
        if let (Some(code), Some(three), Some(name)) = (fields.next(), fields.next(), fields.next()) {
            atlas.countries.insert(code, name);
            atlas.by_three_letters.insert(three, code);
            atlas.by_name.insert(plain(name), code);
            for other in fields.flat_map(|others| others.split(", ")) {
                atlas.by_name.insert(other.into(), code);
            }
        }
    }
    for (country, state) in entries(STATES) {
        let (code, name) = state.split_at(2);
        let place = Where {
            country: Some(country),
            state: Some(code),
            ..Where::default()
        };
        // By NL people mean the Netherlands, not Newfoundland and Labrador.
        if code != "NL" {
            atlas.by_state_code.insert(code, place.clone());
        }
        atlas.regions.insert(plain(name), place);
    }
    let regions = [
        ("washington dc", "US", "DC"),
        ("washington d c", "US", "DC"),
        ("england", "GB", "England"),
        ("scotland", "GB", "Scotland"),
        ("wales", "GB", "Wales"),
        ("northern ireland", "GB", "Northern Ireland"),
    ];
    atlas.regions.extend(regions.map(|(name, country, state)| {
        let place = Where {
            country: Some(country),
            state: Some(state),
            ..Where::default()
        };
        (name.into(), place)
    }));
    for (country, names) in entries(CITIES) {
        let mut names = names.split('=');
        let city = names.next().unwrap_or_default();
        let (city, region) = city
            .strip_suffix(')')
            .and_then(|city| city.split_once(" ("))
            .unwrap_or((city, ""));
        let place = Where {
            country: Some(country),
            city: Some(city.into()),
            ..Where::default()
        };
        for name in names.chain([city]) {
            for behind in ["", region] {
                atlas.cities.insert(plain(&format!("{name} {behind}")), place.clone());
            }
        }
    }
    atlas
});

/// Each of a country's with the country's code.
fn entries(table: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    table
        .lines()
        .filter_map(|line| line.split_once('|'))
        .flat_map(|(country, all)| all.split(", ").map(move |one| (country, one)))
}

pub fn find_place(words: &str) -> Found {
    static REMOTE: LazyLock<Regex> = LazyLock::new(|| word("remote"));
    static ANYWHERE: LazyLock<Regex> = LazyLock::new(|| word("remote|anywhere|worldwide"));
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(",| - |/").expect("this is a pattern"));
    fn word(words: &str) -> Regex {
        Regex::new(&format!(r"(?i)(?-u:\b)(?:{words})(?-u:\b)")).expect("this is a pattern")
    }
    let rest = ANYWHERE.replace_all(words, " ").replace(['(', ')'], " ");
    let parts: Vec<String> = BETWEEN
        .split(&rest)
        .map(|part| part.trim_matches(|one| one == '-' || is_blank(one)))
        .map(|part| {
            part.split(is_blank)
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|part| !part.is_empty())
        .collect();
    let mut found = resolve(&parts);
    found.place.remote = REMOTE.is_match(words);
    found
}

fn resolve(parts: &[String]) -> Found {
    let known = |place: Where| Found { place, known: true };
    let unknown = |city: String| Found {
        place: Where {
            city: Some(city.into()),
            ..Where::default()
        },
        known: false,
    };
    let Some((first, others)) = parts.split_first() else {
        return known(Where::default());
    };
    if let Some(city) = ATLAS.cities.get(&plain(&parts.join(" "))) {
        return known(city.clone());
    }
    let city = ATLAS.cities.get(&plain(first));
    let Some(last) = others.last() else {
        let place = city.cloned().or_else(|| region(first)).or_else(|| {
            let country = country(first).map(|code| Where {
                country: Some(code),
                ..Where::default()
            });
            country.or_else(|| by_state_code(first))
        });
        return place.map_or_else(|| unknown(first.clone()), known);
    };
    // "Berlin, Munich" and "Germany, Austria" are two places, and nobody should get the jobs of one without a word.
    let its_country = country(last);
    let another_city = ATLAS.cities.get(&plain(last)).is_some_and(|other| {
        region(last).is_none() && its_country.is_none() && Some(&other.city) != city.map(|city| &city.city)
    });
    let another_country =
        city.is_none() && matches!((country(first), its_country), (Some(one), Some(other)) if one != other);
    if another_city || another_country {
        return unknown(parts.join(", "));
    }
    // "Berlin, DE" and "Dover, DE": a code can be a country or a state, and the city says which.
    if let Some(city) = city
        && (its_country == city.country || Some(last.to_uppercase().as_str()) == city.country)
    {
        return known(city.clone());
    }
    let around = others
        .iter()
        .find_map(|part| region(part).or_else(|| by_state_code(part)))
        .filter(|region| its_country.is_none_or(|country| region.country == Some(country)))
        .or_else(|| {
            its_country.map(|code| Where {
                country: Some(code),
                ..Where::default()
            })
        });
    match (around, city) {
        (Some(around), city) => known(Where {
            city: city.map_or_else(|| Some(first.clone().into()), |city| city.city.clone()),
            ..around
        }),
        (None, Some(city)) => known(city.clone()),
        (None, None) => unknown(first.clone()),
    }
}

fn region(words: &str) -> Option<Where> {
    ATLAS.regions.get(&plain(words)).cloned()
}

/// "TX", "D.C."
fn by_state_code(code: &str) -> Option<Where> {
    let code = code.to_uppercase().replace('.', "");
    ATLAS.by_state_code.get(code.as_str()).cloned()
}

fn country(words: &str) -> Option<&'static str> {
    let named = ATLAS.by_name.get(&plain(words)).copied();
    named.or_else(|| {
        let (code, _) = ATLAS.countries.get_key_value(words)?;
        (!is_state(code)).then_some(*code)
    })
}

fn is_state(code: &str) -> bool {
    ATLAS.by_state_code.contains_key(code)
}

/// "München" and "MUNCHEN" are the same word, and so are "St. Louis" and "st louis".
fn plain(words: &str) -> String {
    let letters: String = words.nfd().filter(|one| !is_combining_mark(*one)).collect();
    let letters = letters
        .to_lowercase()
        .replace('ß', "ss")
        .replace('ø', "o")
        .replace('ł', "l");
    let words = letters.split(|one: char| !one.is_alphanumeric());
    words.filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The name of a country by its code, or None when no country has it.
pub fn country_name(code: &str) -> Option<&'static str> {
    ATLAS.countries.get(code).copied()
}

/// What to look for to find all of a country: its name, or its code when a state has that name too, as Georgia does.
pub fn words_for(country: &'static str) -> Option<&'static str> {
    let all_of_it = Where {
        country: Some(country),
        ..Where::default()
    };
    let mut words = country_name(country).into_iter().chain([country]);
    words.find(|words| find_place(words).place == all_of_it)
}

/// The country of a place on a resume. The reader of resumes knows few cities, and takes "DE" for Delaware wherever it
/// stands: `read` is what it found. `around` is the country the person is in, which says what is meant by the two letters
/// behind a town that nobody here knows.
pub fn home_country(place: &str, read: Option<&str>, around: Option<&str>) -> Option<&'static str> {
    let read = read.and_then(country_of_code);
    let is_code = |last: &String| last.len() == 2 && last.bytes().all(|one| one.is_ascii_uppercase());
    let parts = place
        .rsplit_once(',')
        .map(|(town, last)| (town, last.trim().replace('.', "")));
    let Some((town, code)) = parts.filter(|(_, last)| is_code(last)) else {
        // A country was taken off already, and "Torino, TO" is not in Tonga.
        let own = |read: &str| ATLAS.cities.get(&plain(&format!("{place} {read}")));
        return match read {
            Some(read) => own(read).map_or(Some(read), |city| city.country),
            None => find_place(place).place.country,
        };
    };
    // The letters alone are a state or a province to the reader. Any other country stood behind them: "Recife, PE, Brazil".
    if read.is_some_and(|read| !WIDE.contains(&read)) {
        return read;
    }
    let found = find_place(place).place.country;
    let of_city = ATLAS.cities.get(&plain(town)).and_then(|city| city.country);
    if found.is_some() && found == of_city {
        return found;
    }
    let is_region = |around| {
        REGIONS
            .iter()
            .any(|(country, codes)| *country == around && codes.contains(&code))
    };
    let theirs = around
        .and_then(country_of_code)
        .filter(|around| *around == code || read == Some(around) || is_region(*around));
    theirs.or(found).or(read)
}

/// Where someone looks for work whose resume says these things, in words that people read and [`find_place`] knows: in
/// their country, or in their state when that is a wide one.
pub fn place_to_look_in(facts: &ResumeFacts, visitor: &Visitor) -> Option<&'static str> {
    let written = facts.place.as_deref().unwrap_or_default();
    let home = find_place(written).place;
    let countries = [facts.country.as_deref(), home.country, visitor.country.as_deref()];
    let country = countries.into_iter().flatten().find_map(country_of_code)?;
    // Behind a city, "LA" is Louisiana. What stands first is a city, and one can be called like a state.
    let behind = |part: &str| region(part).or_else(|| by_state_code(part.trim()));
    let states = [home].into_iter().chain(written.split(',').skip(1).filter_map(behind));
    let state = states
        .filter(|around| WIDE.contains(&country) && around.country == Some(country))
        .find_map(|around| around.state);
    let its_words = state.and_then(|state| words_for_state(country, state));
    its_words.or_else(|| words_for(country))
}

/// "Texas", or "TX" when its name means something else.
fn words_for_state(country: &'static str, code: &'static str) -> Option<&'static str> {
    let all_of_it = Where {
        country: Some(country),
        state: Some(code),
        ..Where::default()
    };
    let name = entries(STATES).find_map(|(of, state)| state.strip_prefix(code).filter(|_| of == country));
    let mut words = name.map(str::trim).into_iter().chain([code]);
    words.find(|words| find_place(words).place == all_of_it)
}

/// "TX" for the "Texas" of the United States, and for "TX". Other countries have no letters for theirs here.
pub fn state_code(country: &str, name: &str) -> Option<&'static str> {
    // Alone, "New York" is the city.
    let named = [name, &format!("{name} State")].into_iter().find_map(region);
    named
        .or_else(|| by_state_code(name))
        .filter(|state| state.country == Some(country))
        .and_then(|state| state.state)
}

/// The country of "GB" or "GBR". "CA" and "DE" are also states, and [`is_state_code`] says so.
pub fn country_of_code(code: &str) -> Option<&'static str> {
    let two = ATLAS.countries.get_key_value(code).map(|(code, _)| *code);
    two.or_else(|| ATLAS.by_three_letters.get(code).copied())
}

/// Whether it is a state of the United States.
pub fn is_state_code(code: &str) -> bool {
    let state = ATLAS.by_state_code.get(code);
    state.is_some_and(|state| state.country == Some("US"))
}

/// The countries a text names, by their codes. "US" is one, and the "us" of "join us" is none.
pub fn countries_in(text: &str) -> BTreeSet<&'static str> {
    let words = format!(" {} ", plain(text));
    let in_capitals = |name: &str| {
        let mut words = text.split(|one: char| !one.is_ascii_alphanumeric() && one != '_');
        words.any(|word| word == name.to_uppercase())
    };
    ATLAS
        .by_name
        .iter()
        .filter(|(name, _)| words.contains(&format!(" {name} ")) && (name.len() > 2 || in_capitals(name)))
        .map(|(_, code)| *code)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "city, state, country" of what is found, "remote" in front.
    fn at(words: &str) -> String {
        let Where {
            country,
            state,
            city,
            remote,
        } = find_place(words).place;
        [remote.then_some("remote"), city.as_deref(), state, country]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn all(cases: &[(&str, &str)]) {
        for (words, place) in cases {
            assert_eq!(at(words), *place, "{words}");
        }
    }

    #[test]
    fn cities_states_and_countries_in_the_words_people_use() {
        all(&[
            ("Berlin", "Berlin, DE"),
            ("MÜNCHEN", "Munich, DE"),
            ("NYC", "New York, US"),
            ("New York", "New York, US"),
            ("St Louis", "St. Louis, US"),
            ("Texas", "TX, US"),
            ("Georgia", "GA, US"),
            ("Washington, D.C.", "Washington, DC, US"),
            ("ontario", "ON, CA"),
            ("Scotland", "Scotland, GB"),
            ("USA", "US"),
            ("U.S.", "US"),
            ("United States", "US"),
            ("us", "US"),
            ("UK", "GB"),
            ("United Kingdom", "GB"),
            ("Britain", "GB"),
            ("Deutschland", "DE"),
            ("Türkiye", "TR"),
            ("Singapore", "SG"),
        ]);
    }

    #[test]
    fn a_city_with_where_it_is() {
        all(&[
            ("Austin, TX", "Austin, TX, US"),
            ("Paris, Texas", "Paris, TX, US"),
            ("Paris, France", "Paris, FR"),
            ("London, Ontario, Canada", "London, ON, CA"),
            ("Munich, Bavaria, Germany", "Munich, DE"),
            ("Regensburg, Germany", "Regensburg, DE"),
        ]);
        assert!(find_place("Regensburg, Germany").known);
    }

    #[test]
    fn two_places_in_one_are_not_known_so_that_nobody_gets_the_jobs_of_one_of_them_without_a_word() {
        for words in ["Berlin, Munich", "London, Paris", "Germany, Austria"] {
            assert!(!find_place(words).known, "{words}");
        }
        for words in [
            "New York, New York",
            "Paris, Texas",
            "Brooklyn, New York",
            "Singapore, Singapore",
            "Tbilisi, Georgia",
        ] {
            assert!(find_place(words).known, "{words}");
        }
    }

    #[test]
    fn a_code_is_a_country_or_a_state_and_the_city_says_which() {
        all(&[
            ("Berlin, DE", "Berlin, DE"),
            ("Dover, DE", "Dover, DE, US"),
            ("Bangalore, IN", "Bengaluru, IN"),
            ("Gary, IN", "Gary, IN, US"),
            ("Delft, NL", "Delft, NL"),
            // Or a province, which nobody has a list of for every country. Of these cities we know theirs.
            ("Milano, MI", "Milan, IT"),
            ("Torino, TO", "Turin, IT"),
            ("Chennai, TN", "Chennai, IN"),
            ("Bogotá, D.C.", "Bogotá, CO"),
            ("Monterrey, NL", "Monterrey, MX"),
            ("Hyderabad, TG", "Hyderabad, IN"),
            ("Vancouver, WA", "Vancouver, WA, US"),
        ]);
    }

    #[test]
    fn the_country_on_a_resume_is_the_one_of_its_city_and_else_the_one_they_are_in_if_it_can_be_meant() {
        for (place, read, around, country) in [
            ("Munich, DE", Some("US"), None, Some("DE")),
            ("Bengaluru, IN", Some("US"), Some("US"), Some("IN")),
            ("Milano, MI", Some("US"), Some("DE"), Some("IT")),
            ("Toronto, CA", Some("US"), None, Some("CA")),
            ("Tel Aviv, IL", Some("US"), None, Some("IL")),
            ("Munich", None, None, Some("DE")),
            // They stay where they are.
            ("Austin, TX", Some("US"), Some("DE"), Some("US")),
            ("Paris, TX", Some("US"), Some("FR"), Some("US")),
            ("Indianapolis, IN", Some("US"), Some("IN"), Some("US")),
            ("London, ON", Some("CA"), Some("GB"), Some("CA")),
            // Nobody here knows these towns.
            ("Unterdorf, DE", Some("US"), Some("DE"), Some("DE")),
            ("Unterdorf, DE", Some("US"), Some("FR"), Some("US")),
            ("Dover, DE", Some("US"), Some("US"), Some("US")),
            ("Unterdorf, ZZ", None, Some("DE"), None),
            ("Unterdorf", None, Some("DE"), None),
            ("Corner Brook, NL", Some("CA"), Some("CA"), Some("CA")),
            ("Delft, NL", Some("CA"), Some("DE"), Some("NL")),
            // They stand for a region where this person is.
            ("Coimbatore, TN", Some("US"), Some("IN"), Some("IN")),
            ("Modena, MO", Some("US"), Some("IT"), Some("IT")),
            ("Modena, MO", Some("US"), Some("DE"), Some("US")),
            ("Recife, PE", Some("CA"), Some("BR"), Some("BR")),
            ("Fremantle, WA", Some("US"), Some("AU"), Some("AU")),
            ("Tijuana, B.C.", None, Some("MX"), Some("MX")),
            // The reader has two letters for "Kutaisi, Georgia".
            ("Kutaisi, GA", Some("US"), Some("GE"), Some("GE")),
            ("Kutaisi, GA", Some("US"), Some("US"), Some("US")),
            ("Atlanta, GA", Some("US"), Some("GE"), Some("US")),
            ("Tbilisi, GA", Some("US"), Some("US"), Some("GE")),
            // The reader took the country off, which said it: "Recife, PE, Brazil".
            ("Recife, PE", Some("BR"), Some("US"), Some("BR")),
            ("Porto Alegre, RS", Some("BR"), None, Some("BR")),
            ("Coimbatore, TN", Some("IN"), None, Some("IN")),
            ("Fribourg, FR", Some("CH"), Some("FR"), Some("CH")),
            ("Fremantle, WA", Some("AU"), None, Some("AU")),
            ("Monterrey, NL", Some("MX"), None, Some("MX")),
            // Of "Torino, TO" it took the letters off for a country's, and there they are none.
            ("Torino", Some("TO"), None, Some("IT")),
            ("Porto Alegre", Some("RS"), Some("BR"), Some("BR")),
            ("Cambridge", Some("GB"), Some("US"), Some("GB")),
            ("Regensburg, Bavaria", Some("DE"), None, Some("DE")),
        ] {
            assert_eq!(home_country(place, read, around), country, "{place} in {around:?}");
        }
    }

    #[test]
    fn someone_looks_for_work_where_they_can_and_reads_there_what_it_is() {
        for (place, country, network, expected) in [
            // The whole country where it is small enough, and the state where it is not.
            (Some("Lyon"), Some("FR"), Some("US"), "France"),
            (Some("Munich, DE"), Some("DE"), Some("US"), "Germany"),
            (Some("Recife, PE"), Some("BR"), Some("BR"), "Brazil"),
            (Some("Austin, TX"), Some("US"), None, "Texas"),
            (Some("Austin, Texas, United States"), None, None, "Texas"),
            (Some("New Orleans, LA"), Some("US"), None, "Louisiana"),
            (Some("Brooklyn, NY"), Some("US"), None, "New York State"),
            (Some("Seattle, WA"), Some("US"), None, "Washington"),
            (Some("Washington, DC"), Some("US"), None, "District of Columbia"),
            (Some("Toronto, Ontario"), Some("CA"), None, "Ontario"),
            (Some("California"), None, None, "California"),
            (Some("Austin"), Some("US"), None, "United States"),
            // A place nobody knows, and none.
            (Some("Unterdorf"), Some("CH"), Some("DE"), "Switzerland"),
            (Some("Unterdorf"), None, Some("DE"), "Germany"),
            (None, None, Some("DE"), "Germany"),
        ] {
            let facts = ResumeFacts {
                place: place.map(str::to_owned),
                country: country.map(str::to_owned),
                ..ResumeFacts::default()
            };
            let visitor = Visitor {
                ip: "192.0.2.1".into(),
                country: network.map(str::to_owned),
            };
            assert_eq!(place_to_look_in(&facts, &visitor), Some(expected), "{place:?}");
        }
        let nobody_knows = Visitor {
            ip: "192.0.2.1".into(),
            country: None,
        };
        assert_eq!(place_to_look_in(&ResumeFacts::default(), &nobody_knows), None);
    }

    #[test]
    fn every_state_has_words_that_find_all_of_it() {
        for (country, state) in entries(STATES).filter(|(_, state)| !state.starts_with("NL")) {
            let words = words_for_state(country, &state[..2]).unwrap_or_default();
            assert!(state.ends_with(words) && words.len() > 2, "{state}: {words}");
        }
    }

    #[test]
    fn remote_alone_and_with_a_place() {
        all(&[
            ("remote", "remote"),
            ("Remote, Germany", "remote, DE"),
            ("Remote - US", "remote, US"),
            ("Germany (remote)", "remote, DE"),
            ("anywhere", ""),
        ]);
    }

    #[test]
    fn a_word_nobody_knows_is_tried_as_a_city_as_it_was_written() {
        for (words, city) in [
            ("Atlantis", "Atlantis"),
            ("Bad  Tölz", "Bad Tölz"),
            ("Bad\u{feff}Tölz", "Bad Tölz"),
        ] {
            assert_eq!(at(words), city);
            assert!(!find_place(words).known);
        }
    }

    #[test]
    fn country_names() {
        let names = ["DE", "US", "ZZ", "de"].map(country_name);
        assert_eq!(names, [Some("Germany"), Some("United States"), None, None]);
        assert_eq!(country_of_code("GBR"), Some("GB"));
        assert!(is_state_code("DE") && !is_state_code("ON"));
    }

    #[test]
    fn every_country_can_be_looked_for_and_finds_itself() {
        for country in ATLAS.countries.keys() {
            assert!(words_for(country).is_some(), "{country}");
        }
        assert_eq!(["DE", "GE"].map(words_for), [Some("Germany"), Some("GE")]);
    }

    #[test]
    fn the_countries_a_text_names() {
        let named = |text| countries_in(text).into_iter().collect::<Vec<_>>();
        assert_eq!(named("Are you allowed to work in the US or in Germany?"), ["DE", "US"]);
        assert_eq!(named("Why do you want to join us?"), [""; 0]);
    }
}
