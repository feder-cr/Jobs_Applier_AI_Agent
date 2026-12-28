//! The countries by the names people write, in English and German.

use crate::Language;

/// `code|English|German`, and other names people write, long ones and their own: `US|US|USA|United States|Vereinigte Staaten`.
pub(crate) const TABLE: &str = include_str!("countries.txt");

/// The short name, "UK" and not "United Kingdom". None for a code that is no country's.
pub fn country_name(code: &str, language: Language) -> Option<&'static str> {
    let mut fields = TABLE
        .lines()
        .map(|line| line.split('|'))
        .find(|line| line.clone().next() == Some(code))?;
    fields.nth(match language {
        Language::En => 1,
        Language::De => 2,
    })
}
