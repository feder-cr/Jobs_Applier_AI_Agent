//! The code of the post in an address, which stands before the town in some countries and behind it in others.

use crate::pattern::patterns;

/// "75201-1234", "560001", "1250-096", "00-950", "111 22", "560 001".
const DIGITS: &str = r"(?:\d{5}-\d{3,4}|\d{4}-\d{3}|\d{2}-\d{3}|\d{3} \d{2,3}|\d{4,6})";
/// "3511 AB".
const DUTCH: &str = r"(?:\d{4} ?[A-Z]{2})";
/// "M5V 2T6" and "SW1A 1AA".
const LETTERS: &str = r"(?:[A-Z]\d[A-Z] ?\d[A-Z]\d|[A-Z]{1,2}\d[A-Z\d]? ?\d[A-Z]{2})";
/// What some people write before it.
const CALLED: &str = r"(?:(?i:zip|pin|cep|plz|postcode|c\.?p)\.?:? ?-? ?)?";

patterns! {
    ALONE = format!("^{CALLED}(?:{DIGITS}|{DUTCH}|{LETTERS})$");
    /// "04107 Leipzig", "D-04107 Leipzig".
    BEFORE = format!(r"^(?:[A-Z]{{1,3}}-|{CALLED})({DUTCH}|{DIGITS}) (\p{{Lu}}.*)$");
    /// "London SW1A 1AA", "Texas 75201", "Bengaluru - 560001".
    BEHIND = format!(r"^(.*\p{{L}}[.)]?)(?: ?- ?| ){CALLED}({DIGITS}|{DUTCH}|{LETTERS})$");
    /// "1200 Main Street" is a house.
    STREET = r"(?i)\b(street|str|avenue|ave|road|rd|drive|dr|lane|ln|boulevard|blvd|way|court|ct|place|pl|circle|cir|terrace|highway|hwy|parkway|pkwy|trail|loop|square|sq|suite|apt|unit)\b|\bst\.?$";
    /// "Nursing License 123456".
    NUMBER_OF = r"(?i)\b(licen[cs]e|id|no|nr|number|reg|registration|member|ref|certificate|certification|permit|badge)\.?$";
    AUSTRALIA = r"(^| )(NSW|VIC|QLD|TAS|ACT|SA|WA|NT)$";
    /// Of so many digits that it looks like the number of a phone.
    LIKE_A_PHONE = r"^(\d{5}-\d{3,4}|\d{4}-\d{3})$";
}

pub(super) fn is_street(text: &str) -> bool {
    STREET.is_match(text)
}

pub(super) fn is_like_a_phone(number: &str) -> bool {
    LIKE_A_PHONE.is_match(number.trim())
}

/// "2021 Graduate". In Antwerp and Copenhagen some codes look like years too, and those are left where they are.
fn is_year(code: &str) -> bool {
    code.len() == 4 && matches!(code.parse(), Ok(1950..=1999 | 2001..=2049))
}

/// What is left of a part of an address, or None when it has no code.
fn without_code(part: &str) -> Option<&str> {
    if ALONE.is_match(part) && !is_year(part) {
        return Some("");
    }
    if let Some(found) = BEFORE.captures(part) {
        let town = found.get(2)?.as_str();
        return (!is_year(&found[1]) && !is_street(town)).then_some(town);
    }
    let found = BEHIND.captures(part)?;
    let town = found.get(1)?.as_str();
    let is_code = AUSTRALIA.is_match(town) || !(is_year(&found[2]) || NUMBER_OF.is_match(town));
    is_code.then_some(town)
}

/// "Lindenweg 4, 04107 Leipzig" as "Lindenweg 4, Leipzig", or None when there is no code in it.
pub(super) fn without_postcode(address: &str) -> Option<String> {
    let mut has_code = false;
    let parts = address.split(',').map(str::trim).map(|part| match without_code(part) {
        Some(rest) => {
            has_code = true;
            rest
        }
        None => part,
    });
    let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
    has_code.then(|| parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_taken_off_before_and_behind_a_town() {
        for (address, rest) in [
            ("04107 Leipzig", "Leipzig"),
            ("D-04107 Leipzig", "Leipzig"),
            ("75011 Paris, France", "Paris, France"),
            ("8001 Zürich", "Zürich"),
            ("9000 St. Gallen", "St. Gallen"),
            ("3511 AB Utrecht", "Utrecht"),
            ("1012AB Amsterdam", "Amsterdam"),
            ("111 22 Stockholm", "Stockholm"),
            ("00-950 Warszawa", "Warszawa"),
            ("1250-096 Lisboa", "Lisboa"),
            ("560001 Bengaluru", "Bengaluru"),
            ("Bengaluru - 560001", "Bengaluru"),
            ("Pune-411001, Maharashtra", "Pune, Maharashtra"),
            ("São Paulo, SP, CEP 01310-100", "São Paulo, SP"),
            ("London SW1A 1AA", "London"),
            ("London, SW1A 1AA, UK", "London, UK"),
            ("Toronto, ON M5V 2T6", "Toronto, ON"),
            ("Toronto, ON, M5V2T6, Canada", "Toronto, ON, Canada"),
            ("Dallas, Texas 75201", "Dallas, Texas"),
            ("Austin, TX 78701-1234", "Austin, TX"),
            ("Austin TX 78701", "Austin TX"),
            ("Sydney NSW 2010, Australia", "Sydney NSW, Australia"),
            ("Lindenweg 4, 04107 Leipzig", "Lindenweg 4, Leipzig"),
            ("1200 Main Street, Dallas, TX 75201", "1200 Main Street, Dallas, TX"),
        ] {
            assert_eq!(without_postcode(address).as_deref(), Some(rest), "{address}");
        }
    }

    #[test]
    fn other_numbers_are_no_code() {
        for text in [
            "Austin, TX",
            "1200 Main Street",
            "12345 Elm Drive",
            "2021 Graduate",
            "Class of 2019",
            "Nursing License 123456",
            "Lindenweg 4",
            "German B2",
            "Level 3",
        ] {
            assert_eq!(without_postcode(text), None, "{text}");
        }
    }
}
