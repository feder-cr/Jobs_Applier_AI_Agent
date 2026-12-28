//! Every country somebody can live in, by the name the site has always shown.

/// `code name`, in the order of the names. Written once from the names platforms know (Intl.DisplayNames), so that every
/// browser, phone and server says the same.
const TABLE: &str = include_str!("countries.txt");

/// These have no postal codes, so nobody there can be asked for one.
const NO_POSTAL_CODES: &str = "AE AG AO AW BF BI BJ BO BS BW BZ CD CF CG CI CK CM DJ DM ER FJ GA GD GM GQ GY HK KI KM KN \
     KP ML MO MR MW NR NU QA RW SB SC SL SR ST SY TD TG TK TL TO TV UG VU YE ZW";

/// These are said with their article: "the United States".
const WITH_ARTICLE: &str = "AE AX BQ BS CC CF CK DO FK FO GB GM IM IO KM KY MH MP MV NL PH PN PS SB SC TC US VG VI";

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

/// The name as it stands inside of a sentence: "in the United States", "in Germany".
pub fn country_in_words(code: &str) -> Option<String> {
    let article = if is_in(WITH_ARTICLE, code) { "the " } else { "" };
    country_name(code).map(|name| format!("{article}{name}"))
}

pub fn has_postal_codes(code: &str) -> bool {
    !is_in(NO_POSTAL_CODES, code)
}

fn is_in(codes: &str, code: &str) -> bool {
    codes.split(' ').any(|one| one == code)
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
    fn a_country_has_its_article_inside_of_a_sentence() {
        for (code, words) in [
            ("US", "the United States"),
            ("GB", "the United Kingdom"),
            ("NL", "the Netherlands"),
            ("PH", "the Philippines"),
            ("AE", "the United Arab Emirates"),
            ("DE", "Germany"),
            ("CI", "Côte d’Ivoire"),
        ] {
            assert_eq!(country_in_words(code).as_deref(), Some(words));
        }
        assert_eq!(country_in_words("XX"), None);
        assert!(WITH_ARTICLE.split(' ').all(|code| country_name(code).is_some()));
    }

    #[test]
    fn a_postal_code_is_asked_for_only_where_there_are_any() {
        assert!(NO_POSTAL_CODES.split(' ').all(|code| country_name(code).is_some()));
        assert!(!has_postal_codes("AE"));
        assert!(has_postal_codes("DE"));
    }
}
