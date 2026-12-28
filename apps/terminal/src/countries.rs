//! The countries by the two letters the API knows them by, for a person who types a name.

use rules::countries::{countries, country_name};

/// What people call them who do not use the name in the list.
const OTHER_NAMES: [(&str, &str); 24] = [
    ("uk", "GB"),
    ("great britain", "GB"),
    ("england", "GB"),
    ("scotland", "GB"),
    ("wales", "GB"),
    ("usa", "US"),
    ("u.s.", "US"),
    ("u.s.a.", "US"),
    ("america", "US"),
    ("united states of america", "US"),
    ("czech republic", "CZ"),
    ("the netherlands", "NL"),
    ("holland", "NL"),
    ("korea", "KR"),
    ("uae", "AE"),
    ("deutschland", "DE"),
    ("italia", "IT"),
    ("españa", "ES"),
    ("österreich", "AT"),
    ("schweiz", "CH"),
    ("brasil", "BR"),
    ("türkiye", "TR"),
    ("turkey", "TR"),
    ("hong kong", "HK"),
];

/// The two letters of a country given by name or by them. Any two letters are taken: the API knows them all.
pub fn code_of(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let small = text.to_lowercase();
    let other = OTHER_NAMES.iter().find(|(name, _)| *name == small);
    let code = other
        .map(|(_, code)| *code)
        .or_else(|| Some(countries().find(|country| country.name.to_lowercase() == small)?.code));
    let is_a_code = text.len() == 2 && text.bytes().all(|one| one.is_ascii_alphabetic());
    code.map(str::to_owned)
        .or_else(|| is_a_code.then(|| text.to_uppercase()))
}

/// The name a person reads, or the letters when there is none.
pub fn name_of(code: &str) -> &str {
    match code {
        // Shorter here than in the list the pages have.
        "HK" => "Hong Kong",
        "TR" => "Turkey",
        code => country_name(code).unwrap_or(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_country_is_known_by_its_name_its_letters_and_the_names_people_use() {
        let codes = [
            "Germany",
            " germany ",
            "de",
            "DE",
            "USA",
            "UK",
            "Côte d’Ivoire",
            "South  Korea",
            "Atlantis",
            "",
        ];
        assert_eq!(
            codes.map(|text| code_of(text).unwrap_or_default()),
            ["DE", "DE", "DE", "DE", "US", "GB", "CI", "KR", "", ""]
        );
        assert_eq!((name_of("DE"), name_of("XX")), ("Germany", "XX"));
        for country in countries() {
            assert_eq!(
                code_of(name_of(country.code)).as_deref(),
                Some(country.code),
                "{}",
                country.name
            );
        }
    }
}
