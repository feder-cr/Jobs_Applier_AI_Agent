//! The document itself, and how its parts are written for people.

use crate::countries::country_name;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup as Group, UnicodeGeneralCategory};

macro_rules! parts {
    ($($(#[$about:meta])* $name:ident { $($field:ident : $type:ty),* $(,)? })*) => { $(
        $(#[$about])*
        #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $name { $(pub $field: $type),* }
    )* };
}

parts! {
    /// A part of JSON Resume (jsonresume.org), so it can be taken elsewhere.
    ResumeDocument {
        basics: Basics,
        work: Vec<Work>,
        education: Vec<School>,
        skills: Vec<Skill>,
        projects: Vec<Project>,
        certificates: Vec<Certificate>,
        languages: Vec<Spoken>,
    }
    Basics {
        name: String,
        label: Option<String>,
        email: Option<String>,
        phone: Option<String>,
        url: Option<String>,
        summary: Option<String>,
        location: Location,
        profiles: Vec<WebProfile>,
    }
    Location { city: Option<String>, region: Option<String>, country_code: Option<String> }
    WebProfile { network: String, url: String }
    /// Dates are "2022-03" or "2022".
    Work {
        name: String,
        position: String,
        location: Option<String>,
        start_date: Option<String>,
        end_date: Option<String>,
        highlights: Vec<String>,
    }
    School {
        institution: String,
        study_type: Option<String>,
        area: Option<String>,
        start_date: Option<String>,
        end_date: Option<String>,
        score: Option<String>,
    }
    /// A group of skills. Those without a group share one without a name.
    Skill { name: String, keywords: Vec<String> }
    Project { name: String, url: Option<String>, date: Option<String>, description: Option<String> }
    Certificate { name: String, issuer: Option<String>, date: Option<String> }
    Spoken { language: String, fluency: Option<String> }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Template {
    Classic,
    Modern,
    Compact,
    Timeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    Letter,
    A4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    De,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ResumeLook {
    pub template: Template,
    pub paper: Paper,
    pub language: Language,
}

/// How JavaScript counts, in UTF-16, so that every limit stays where it was.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// One line of plain text: what a PDF or a paste leaves behind (joined letters, icons, invisible marks) is gone.
pub fn clean_text(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut apart = false;
    for letter in text.nfc() {
        if letter.general_category() == GeneralCategory::Control || letter.general_category_group() == Group::Separator
        {
            apart = true;
            continue;
        }
        let picks_a_picture = matches!(letter, '\u{180b}'..='\u{180d}' | '\u{180f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}');
        if picks_a_picture || letter.general_category_group() == Group::Other {
            continue;
        }
        if std::mem::take(&mut apart) && !clean.is_empty() {
            clean.push(' ');
        }
        match letter {
            '\u{fb00}' => clean.push_str("ff"),
            '\u{fb01}' => clean.push_str("fi"),
            '\u{fb02}' => clean.push_str("fl"),
            '\u{fb03}' => clean.push_str("ffi"),
            '\u{fb04}' => clean.push_str("ffl"),
            '\u{fb05}' | '\u{fb06}' => clean.push_str("st"),
            '\u{2010}' | '\u{2011}' => clean.push('-'),
            _ => clean.push(letter),
        }
    }
    clean
}

pub(crate) fn json(part: &impl Serialize) -> Value {
    serde_json::to_value(part).expect("text and lists of it are always JSON")
}

/// The same document with something done to every text in it.
pub fn each_text(document: &ResumeDocument, change: impl Fn(&str) -> String) -> ResumeDocument {
    fn walk(value: &mut Value, change: &impl Fn(&str) -> String) {
        match value {
            Value::String(text) => *text = change(text),
            Value::Array(items) => items.iter_mut().for_each(|item| walk(item, change)),
            Value::Object(fields) => fields.values_mut().for_each(|field| walk(field, change)),
            _ => {}
        }
    }
    let mut value = json(document);
    walk(&mut value, &change);
    serde_json::from_value(value).expect("only its texts are others")
}

pub fn clean_document(document: &ResumeDocument) -> ResumeDocument {
    each_text(document, clean_text)
}

/// Every text in a document or a part of one with its path, in order: ("work.0.position", "Nurse").
pub fn texts(part: &impl Serialize) -> Vec<(String, String)> {
    fn walk(value: Value, path: String, found: &mut Vec<(String, String)>) {
        let under = |key: &str| {
            if path.is_empty() {
                key.to_owned()
            } else {
                format!("{path}.{key}")
            }
        };
        match value {
            Value::String(text) if !text.is_empty() => found.push((path, text)),
            Value::Array(items) => {
                items
                    .into_iter()
                    .enumerate()
                    .for_each(|(at, item)| walk(item, under(&at.to_string()), found));
            }
            Value::Object(fields) => fields
                .into_iter()
                .for_each(|(key, field)| walk(field, under(&key), found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(json(part), String::new(), &mut found);
    found
}

pub fn length_of(document: &ResumeDocument) -> usize {
    texts(document).iter().map(|(_, text)| length(text)).sum()
}

const MOST_CHARACTERS: usize = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("This resume is longer than ten pages. Shorten it and try again.")]
pub struct TooLong;

/// About ten pages. The contract's limits for each field allow far more together, which would take seconds to draw.
pub fn refuse_too_long(document: &ResumeDocument) -> Result<(), TooLong> {
    if length_of(document) > MOST_CHARACTERS {
        Err(TooLong)
    } else {
        Ok(())
    }
}

/// The words a template writes itself.
#[derive(Debug, PartialEq, Eq)]
pub struct Labels {
    pub summary: &'static str,
    pub work: &'static str,
    pub education: &'static str,
    pub projects: &'static str,
    pub skills: &'static str,
    pub certificates: &'static str,
    pub languages: &'static str,
    pub grade: &'static str,
    pub present: &'static str,
    pub title: &'static str,
}

pub const fn labels(language: Language) -> &'static Labels {
    match language {
        Language::En => &Labels {
            summary: "Summary",
            work: "Experience",
            education: "Education",
            projects: "Projects",
            skills: "Skills",
            certificates: "Certifications",
            languages: "Languages",
            grade: "Grade",
            present: "Present",
            title: "resume",
        },
        Language::De => &Labels {
            summary: "Profil",
            work: "Berufserfahrung",
            education: "Ausbildung",
            projects: "Projekte",
            skills: "Kenntnisse",
            certificates: "Zertifikate",
            languages: "Sprachen",
            grade: "Note",
            present: "heute",
            title: "Lebenslauf",
        },
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "2022-03" as people write it: "Mar 2022", "03/2022" in German.
pub fn month(date: Option<&str>, language: Language) -> String {
    let mut parts = date.unwrap_or_default().split('-');
    let year = parts.next().unwrap_or_default();
    match (parts.next().filter(|number| !number.is_empty()), language) {
        (None, _) => year.to_owned(),
        (Some(number), Language::De) => format!("{number}/{year}"),
        (Some(number), Language::En) => {
            let name = number
                .parse::<usize>()
                .ok()
                .and_then(|number| MONTHS.get(number.wrapping_sub(1)));
            name.map_or_else(|| year.to_owned(), |name| format!("{name} {year}"))
        }
    }
}

/// "Mar 2022 – Present". No end means it goes on.
pub fn period(start: Option<&str>, end: Option<&str>, language: Language) -> String {
    let written = |date| month(Some(date), language);
    match (
        start.filter(|date| !date.is_empty()),
        end.filter(|date| !date.is_empty()),
    ) {
        (None, end) => month(end, language),
        (Some(start), Some(end)) if start == end => written(start),
        (Some(start), Some(end)) => format!("{} – {}", written(start), written(end)),
        (Some(start), None) => format!("{} – {}", written(start), labels(language).present),
    }
}

/// Where they live: "London, UK", "Austin, TX". The country goes without saying after a US state.
pub fn place(location: &Location, language: Language) -> String {
    let said = |part: &'_ Option<String>| part.clone().filter(|text| !text.is_empty());
    let region = said(&location.region);
    let country = said(&location.country_code)
        .filter(|code| !(code == "US" && region.is_some()))
        .map(|code| country_name(&code, language).map_or(code, str::to_owned));
    [said(&location.city), region, country]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

/// What stands after "https://" or "http://".
fn without_scheme(url: &str) -> Option<&str> {
    ["https://", "http://"].iter().find_map(|scheme| {
        let start = url.get(..scheme.len())?;
        start.eq_ignore_ascii_case(scheme).then(|| &url[scheme.len()..])
    })
}

/// An address as it is printed: "github.com/jdoe".
pub fn short_url(url: &str) -> &str {
    let bare = without_scheme(url).map_or(url, |rest| match rest.get(..4) {
        Some(start) if start.eq_ignore_ascii_case("www.") => &rest[4..],
        _ => rest,
    });
    bare.strip_suffix('/').unwrap_or(bare)
}

/// Where a printed address leads, or None when it is no web address: "javascript:" gets no link.
pub fn link_to(url: &str) -> Option<Cow<'_, str>> {
    let (full, rest) = match without_scheme(url) {
        Some(rest) => (Cow::Borrowed(url), rest),
        None => (Cow::Owned(format!("https://{url}")), url),
    };
    let host = rest.split('/').next().unwrap_or(rest);
    let named = host
        .char_indices()
        .any(|(at, letter)| letter == '.' && at > 0 && at + 1 < rest.len());
    (named && !rest.contains(char::is_whitespace) && url::Url::parse(&full).is_ok()).then_some(full)
}

/// "Zofia-Wojcik.pdf": some sites refuse a file whose name has other letters.
pub fn file_name_for(document: &ResumeDocument) -> String {
    let mut name = String::new();
    for letter in document.basics.name.chars() {
        match letter {
            'ł' => name.push('l'),
            'Ł' => name.push('L'),
            'ø' => name.push('o'),
            'Ø' => name.push('O'),
            'đ' => name.push('d'),
            'Đ' => name.push('D'),
            'ı' => name.push('i'),
            'ß' => name.push_str("ss"),
            'æ' => name.push_str("ae"),
            'Æ' => name.push_str("Ae"),
            'œ' => name.push_str("oe"),
            'Œ' => name.push_str("Oe"),
            _ => name.extend(letter.nfd().filter(|part| !is_combining_mark(*part))),
        }
    }
    // A name in another script has none of these letters, and half of one is worse than none.
    let plain = name
        .chars()
        .all(|letter| letter.is_ascii_alphabetic() || " .,'’-".contains(letter));
    let words: Vec<_> = name
        .split(|letter: char| !letter.is_ascii_alphabetic())
        .filter(|word| !word.is_empty())
        .collect();
    if !plain || words.is_empty() {
        return "Resume.pdf".into();
    }
    let name = words.join("-");
    format!("{}.pdf", &name[..name.len().min(80)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples::{buyer, engineer, nurse, scripts};

    #[test]
    fn what_a_paste_leaves_behind_is_cleaned_and_the_words_stay() {
        let mut pasted = nurse();
        pasted.basics.name = "\u{200b}Dana\u{a0} Whit\u{ad}lock\u{feff}".into();
        pasted.basics.summary = Some("Certi\u{fb01}ed e\u{301}quipe,\n\ttwo\u{2011}way \u{e001}radio".into());
        let basics = clean_document(&pasted).basics;
        assert_eq!(basics.name, "Dana Whitlock");
        assert_eq!(basics.summary.as_deref(), Some("Certified équipe, two-way radio"));
        assert_eq!(clean_text("☎\u{fe0f} 1 \u{378}\u{200b} 2"), "☎ 1 2");
    }

    #[test]
    fn every_text_has_its_path() {
        let found = texts(&nurse());
        assert_eq!(found[0], ("basics.name".into(), "Dana Whitlock".into()));
        assert!(found.contains(&("work.1.highlights.1".into(), nurse().work[1].highlights[1].clone())));
        assert!(
            found
                .iter()
                .any(|(path, text)| path == "basics.location.countryCode" && text == "US")
        );
        assert!(texts(&ResumeDocument::default()).is_empty());
    }

    #[test]
    fn a_resume_of_more_than_ten_pages_is_refused() {
        let mut long = engineer();
        assert_eq!(refuse_too_long(&long), Ok(()));
        long.work = vec![
            Work {
                highlights: vec!["a".repeat(999); 20],
                ..Work::default()
            };
            30
        ];
        assert_eq!(refuse_too_long(&long), Err(TooLong));
    }

    #[test]
    fn dates_are_written_as_people_write_them() {
        let (en, de) = (Language::En, Language::De);
        assert_eq!(
            [month(Some("2022-03"), en), month(Some("2022-03"), de)],
            ["Mar 2022", "03/2022"]
        );
        assert_eq!([month(Some("2020"), en), month(None, en)], ["2020", ""]);
        assert_eq!(period(Some("2022-03"), None, en), "Mar 2022 – Present");
        assert_eq!(period(Some("2019-04"), None, de), "04/2019 – heute");
        assert_eq!(period(Some("2020"), Some("2020"), en), "2020");
        assert_eq!(period(None, Some("2018-05"), en), "May 2018");
    }

    #[test]
    fn a_place_names_its_country_unless_a_us_state_does() {
        let at = |document: ResumeDocument, language| place(&document.basics.location, language);
        assert_eq!(at(nurse(), Language::En), "Austin, TX");
        assert_eq!(
            [at(engineer(), Language::En), at(engineer(), Language::De)],
            ["London, UK", "London, UK"]
        );
        assert_eq!(
            [at(buyer(), Language::En), at(buyer(), Language::De)],
            ["Köln, Germany", "Köln, Deutschland"]
        );
        let unknown = Location {
            country_code: Some("QQ".into()),
            ..Location::default()
        };
        assert_eq!(place(&unknown, Language::En), "QQ");
    }

    #[test]
    fn a_link_leads_to_the_web_or_nowhere() {
        assert_eq!(
            link_to("example.com/ledgerfmt").as_deref(),
            Some("https://example.com/ledgerfmt")
        );
        assert_eq!(link_to("HTTP://example.com").as_deref(), Some("HTTP://example.com"));
        for nowhere in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "localhost",
            ".com",
            "a b.com",
            "https://",
            "",
        ] {
            assert_eq!(link_to(nowhere), None, "{nowhere}");
        }
        assert_eq!(
            short_url("https://www.linkedin.com/in/example-dana/"),
            "linkedin.com/in/example-dana"
        );
        assert_eq!(short_url("ﬁ"), "ﬁ");
    }

    #[test]
    fn a_file_is_named_after_the_person_in_plain_letters() {
        let named = |name: &str| {
            let mut document = nurse();
            document.basics.name = name.into();
            file_name_for(&document)
        };
        assert_eq!(file_name_for(&engineer()), "Zofia-Wojcik.pdf");
        assert_eq!(file_name_for(&buyer()), "Jorg-Sussmayr.pdf");
        assert_eq!(
            [named("Łukasz Ørsted"), named("Jean-Luc O’Neill")],
            ["Lukasz-Orsted.pdf", "Jean-Luc-O-Neill.pdf"]
        );
        for other in [&scripts()[0].basics.name, "Dana 李", "", "..."] {
            assert_eq!(named(other), "Resume.pdf");
        }
    }
}
