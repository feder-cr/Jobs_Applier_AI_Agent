//! The code of the post in an address, which stands before the town in some countries and behind it in others.

use super::places::{is_around, is_country, is_region_of_north_america};
use crate::pattern::patterns;
use std::ops::Range;

/// "75201-1234", "560001", "1250-096", "00-950", "111 22", "560 001".
const DIGITS: &str = r"(?:\d{5}-\d{3,4}|\d{4}-\d{3}|\d{2}-\d{3}|\d{3} \d{2,3}|\d{4,6})";
/// "3511 AB".
const DUTCH: &str = r"(?:\d{4} ?[A-Z]{2})";
/// "M5V 2T6" and "SW1A 1AA".
const LETTERS: &str = r"(?:[A-Z]\d[A-Z] ?\d[A-Z]\d|[A-Z]{1,2}\d[A-Z\d]? ?\d[A-Z]{2})";
/// What some people write before it.
const CALLED: &str = r"(?:(?i:zip|pin|cep|plz|postcode|c\.?p)\.?:? ?-? ?)?";

patterns! {
    ALONE = format!("^{CALLED}({DIGITS}|{DUTCH}|{LETTERS})$");
    /// "04107 Leipzig", "D-04107 Leipzig".
    BEFORE = format!(r"^(?:[A-Z]{{1,3}}-|{CALLED})({DUTCH}|{DIGITS}) (\p{{Lu}}.*)$");
    /// "London SW1A 1AA", "Texas 75201", "Bengaluru - 560001".
    BEHIND = format!(r"^(.*\p{{L}}[.)]?)(?: ?- ?| ){CALLED}({DIGITS}|{DUTCH}|{LETTERS})$");
    ONLY_DIGITS = format!("^{DIGITS}$");
    /// "Zürich ZH", "Milano (MI)", "Paris 11e", "Praha 1": where there is a code before the town, two letters are no state.
    BEHIND_THE_TOWN = r" (?:([A-Z]{2})|\([^)]*\)|Cedex(?: \d{1,2})?|\d{1,2}(?:e|er|ème)?)$";
    /// "1200 Main Street" is a house. `\b` knows no "ö", and would find a lane in "Köln".
    STREET = r"(?i)(^|\P{L})(street|str|avenue|ave|road|rd|drive|dr|lane|ln|boulevard|blvd|broadway|way|court|ct|place|pl|circle|cir|terrace|highway|hwy|parkway|pkwy|trail|loop|square|sq|suite|apt|unit)(\P{L}|$)|(^|\P{L})st\.?$";
    /// "Nursing License 123456", "P.O. Box 1234", "Apartment 1204".
    NUMBER_OF = r"(?i)(^|\P{L})(licen[cs]e|id|no|nr|number|reg|registration|member|ref|certificate|certification|permit|badge|passport|box|suite|ste|apt|apartment|unit|flat|floor|room|house|postfach)\.?$";
    /// "ISO 27001", "RN 123456".
    SHORT = r"^[A-Z.]{1,4}$";
    AUSTRALIA = r"(^| )(NSW|VIC|QLD|TAS|ACT|SA|WA|NT)$";
    /// Of so many digits that it looks like the number of a phone.
    LIKE_A_PHONE = r"^(\d{5}-\d{3,4}|\d{4}-\d{3})$";
    A_NAME = r"^ \p{Lu}\p{Ll}";
}

patterns! {
    /// The forms that only one country has, and in Australia that is so behind the letters of a state.
    IN_AUSTRALIA = r"^\d{4}$";
    IN_BRAZIL = r"^\d{5}-\d{3}$";
    IN_BRITAIN = r"^[A-Z]{1,2}\d[A-Z\d]? ?\d[A-Z]{2}$";
    IN_CANADA = r"^[A-Z]\d[A-Z] ?\d[A-Z]\d$";
    /// Not "1200 NE" of a street in the United States.
    IN_THE_NETHERLANDS = r"^\d{4} ?([A-MO-RT-Z][A-Z]|[NS][A-DF-VX-Z])$";
    IN_POLAND = r"^\d{2}-\d{3}$";
    IN_PORTUGAL = r"^\d{4}-\d{3}$";
}

fn country_of(code: &str, beside: &str) -> Option<&'static str> {
    if AUSTRALIA.is_match(beside) && IN_AUSTRALIA.is_match(code) {
        return Some("Australia");
    }
    let forms = [
        (&IN_BRAZIL, "Brazil"),
        (&IN_BRITAIN, "United Kingdom"),
        (&IN_CANADA, "Canada"),
        (&IN_THE_NETHERLANDS, "Netherlands"),
        (&IN_POLAND, "Poland"),
        (&IN_PORTUGAL, "Portugal"),
    ];
    forms
        .iter()
        .find(|(form, _)| form.is_match(code))
        .map(|(_, country)| *country)
}

pub(super) fn is_street(text: &str) -> bool {
    STREET.is_match(text)
}

/// Whether what looks like the number of a phone is the code of a town: "Austin, TX 78701-1234", "1250-096 Lisboa".
pub(super) fn is_postcode_in(line: &str, number: &Range<usize>) -> bool {
    let (code, before) = (&line[number.clone()], &line[..number.start]);
    let before = before.trim_end_matches([' ', ',', '-']);
    let last = before.rsplit([' ', ',']).next().unwrap_or_default();
    let is_two_letters = last.len() == 2 && last.bytes().all(|one| one.is_ascii_uppercase());
    let is_behind = is_two_letters || last.starts_with("CEP") || is_around(last);
    // "04101-1234" before a name is more often a phone.
    let is_before = country_of(code, "").is_some() && A_NAME.is_match(&line[number.end..]);
    LIKE_A_PHONE.is_match(code) && (is_behind || is_before)
}

/// "2021 Graduate". In Antwerp and Copenhagen some codes look like years too, and those are left where they are.
fn is_year(code: &str) -> bool {
    code.len() == 4 && matches!(code.parse(), Ok(1950..=1999 | 2001..=2049))
}

/// An address, by the part of it that has the code.
#[derive(Debug, PartialEq)]
pub(super) struct Coded<'a> {
    /// The street, and what else stands there.
    pub before: &'a [&'a str],
    /// What the code stands at: "Leipzig", "TX", "Leeds".
    pub beside: &'a str,
    /// "TX" and "Karnataka" stand between a town and its code, but only where that is all digits.
    pub can_be_a_region: bool,
    pub after: Vec<&'a str>,
}

/// None when there is no code in it.
pub(super) fn coded<'a>(parts: &'a [&'a str]) -> Option<Coded<'a>> {
    // The number of a house, a flat or a box can be as long, and stands before the code.
    (0..parts.len()).rev().find_map(|at| coded_at(parts, at))
}

fn coded_at<'a>(parts: &'a [&'a str], at: usize) -> Option<Coded<'a>> {
    let after = &parts[at + 1..];
    // "4500 Oak, Dallas, TX" is a house.
    if after.get(1).is_some_and(|region| is_region_of_north_america(region)) {
        return None;
    }
    if let Some(found) = BEFORE.captures(parts[at]) {
        return before_the_town(found.get(1)?.as_str(), found.get(2)?.as_str(), after);
    }
    let (before, beside, code) = if let Some(found) = ALONE.captures(parts[at]) {
        let (beside, before) = parts[..at].split_last()?;
        (before, *beside, found.get(1)?.as_str())
    } else {
        let found = BEHIND.captures(parts[at])?;
        (&parts[..at], found.get(1)?.as_str(), found.get(2)?.as_str())
    };
    let country = country_of(code, beside);
    // "ID 83701" is in Idaho.
    let is_of_another = !is_around(beside) && (NUMBER_OF.is_match(beside) || SHORT.is_match(beside));
    let is_other_number = is_year(code) || is_of_another;
    (country.is_some() || !is_other_number).then(|| Coded {
        before,
        beside,
        can_be_a_region: ONLY_DIGITS.is_match(code),
        after: with_country(after, country.filter(|_| !is_country(beside))),
    })
}

/// "8001 Zürich ZH", "04107 Leipzig, DE". Where the code comes first, two letters are no state.
fn before_the_town<'a>(code: &'a str, town: &'a str, after: &[&'a str]) -> Option<Coded<'a>> {
    if is_year(code) || is_street(town) {
        return None;
    }
    let behind = BEHIND_THE_TOWN.captures(town);
    let beside = behind
        .as_ref()
        .map_or(town, |behind| &town[..town.len() - behind[0].len()]);
    let letters = behind.and_then(|behind| Some(behind.get(1)?.as_str()));
    let next = after.first().copied().filter(|next| is_region_of_north_america(next));
    let in_germany = letters.or(next).filter(|letters| *letters == "DE").map(|_| "Germany");
    Some(Coded {
        before: &[],
        beside,
        can_be_a_region: false,
        after: with_country(
            &after[usize::from(next.is_some())..],
            in_germany.or(country_of(code, beside)),
        ),
    })
}

fn with_country<'a>(after: &[&'a str], country: Option<&'a str>) -> Vec<&'a str> {
    let country = country.filter(|_| !after.iter().any(|part| is_country(part)));
    after.iter().copied().chain(country).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What stands beside the code, and what is around it.
    fn read(address: &str) -> Option<String> {
        let parts: Vec<_> = address.split(", ").collect();
        let found = coded(&parts)?;
        Some([&[found.beside], &*found.after].concat().join(", "))
    }

    #[test]
    fn a_code_is_known_before_and_behind_a_town() {
        for (address, beside) in [
            ("04107 Leipzig", "Leipzig"),
            ("D-04107 Leipzig", "Leipzig"),
            ("04107 Leipzig, DE", "Leipzig, Germany"),
            ("75011 Paris, France", "Paris, France"),
            ("75011 Paris 11e", "Paris"),
            ("75011 Paris Cedex 11", "Paris"),
            ("8001 Zürich ZH", "Zürich"),
            ("20121 Milano MI", "Milano"),
            ("20121 Milano, MI, Italia", "Milano, Italia"),
            ("9000 St. Gallen", "St. Gallen"),
            ("50667 Köln", "Köln"),
            ("24306 Plön", "Plön"),
            ("3511 AB Utrecht", "Utrecht, Netherlands"),
            ("1012AB Amsterdam NL", "Amsterdam, Netherlands"),
            ("111 22 Stockholm", "Stockholm"),
            ("00-950 Warszawa", "Warszawa, Poland"),
            ("1250-096 Lisboa", "Lisboa, Portugal"),
            ("560001 Bengaluru", "Bengaluru"),
            ("Bengaluru - 560001", "Bengaluru"),
            ("Pune-411001, Maharashtra", "Pune, Maharashtra"),
            ("São Paulo, SP, CEP 01310-100", "SP, Brazil"),
            ("London SW1A 1AA", "London, United Kingdom"),
            ("London, SW1A 1AA, England", "London, England"),
            ("Toronto, ON M5V 2T6", "ON, Canada"),
            ("Toronto, ON, M5V2T6, Canada", "ON, Canada"),
            ("Dallas, Texas 75201", "Texas"),
            ("Austin, TX 78701-1234", "TX"),
            ("Austin TX 78701", "Austin TX"),
            ("Sydney NSW 2010", "Sydney NSW, Australia"),
            ("Bunbury, WA 6230", "WA, Australia"),
            ("Lindenweg 4, 04107 Leipzig", "Leipzig"),
            ("1200 Main Street, Dallas, TX 75201", "TX"),
            ("P.O. Box 1234, Boise, ID 83701", "ID"),
        ] {
            assert_eq!(read(address).as_deref(), Some(beside), "{address}");
        }
    }

    #[test]
    fn other_numbers_are_no_code() {
        for text in [
            "Austin, TX",
            "1200 Main Street",
            "12345 Elm Drive",
            "4500 Oak, Dallas, TX",
            "P.O. Box 1234, Nairobi, Kenya",
            "Suite 1200, Boise, ID",
            "2021 Graduate",
            "Class of 2019",
            "Nursing License 123456",
            "Member ID 123456",
            "ISO 27001",
            "Lindenweg 4",
            "German B2",
            "Level 3",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn a_long_code_is_told_from_a_phone_by_what_stands_before_it() {
        for (line, is_code) in [
            ("Austin, TX 78701-1234", true),
            ("Dallas, Texas, 75201-1234", true),
            ("São Paulo, SP, CEP 01310-100", true),
            ("1250-096 Lisboa", true),
            ("04101-1234", false),
            ("Tel. 04101-1234", false),
            ("Hamburg | 04101-1234", false),
            ("Austin, TX (312) 555-0123", false),
        ] {
            let is_of_it = |one: char| one.is_ascii_digit() || one == '-';
            let digits = line.find(is_of_it).unwrap()..line.rfind(is_of_it).unwrap() + 1;
            assert_eq!(is_postcode_in(line, &digits), is_code, "{line}");
        }
    }
}
