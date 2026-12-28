//! Every country somebody can live in, by the name the site has always shown.

/// `code name`, in the order of the names. Written once from the names platforms know (Intl.DisplayNames), so that every
/// browser, phone and server says the same.
const TABLE: &str = include_str!("countries.txt");

/// These have no postal codes, so nobody there can be asked for one.
const NO_POSTAL_CODES: &str = "AE AG AO AW BF BI BJ BO BS BW BZ CD CF CG CI CK CM DJ DM ER FJ GA GD GM GQ GY HK KI KM KN \
     KP ML MO MR MW NR NU QA RW SB SC SL SR ST SY TD TG TK TL TO TV UG VU YE ZW";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Country {
    pub code: &'static str,
    pub name: &'static str,
}

/// All of them, by name.
pub fn countries() -> impl Iterator<Item = Country> {
    TABLE
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(code, name)| Country { code, name })
}

/// None for a code that is no country's.
pub fn country_name(code: &str) -> Option<&'static str> {
    countries()
        .find(|country| country.code == code)
        .map(|country| country.name)
}

pub fn has_postal_codes(code: &str) -> bool {
    !NO_POSTAL_CODES.split(' ').any(|without| without == code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_country_has_a_name_and_only_one() {
        let codes: HashSet<_> = countries().map(|country| country.code).collect();
        let names: HashSet<_> = countries().map(|country| country.name).collect();
        assert_eq!((countries().count(), codes.len(), names.len()), (243, 243, 243));
        assert!(codes.iter().all(|code| code.len() == 2));
        assert_eq!((country_name("GB"), country_name("XX")), (Some("United Kingdom"), None));
    }

    #[test]
    fn a_postal_code_is_asked_for_only_where_there_are_any() {
        assert!(NO_POSTAL_CODES.split(' ').all(|code| country_name(code).is_some()));
        assert!(!has_postal_codes("AE"));
        assert!(has_postal_codes("DE"));
    }
}
