//! Whose resume it is, to leave them out of what is kept of it.

use crate::words::{plain, words};
use contract::ResumeDocument;
use std::collections::HashSet;

pub struct Person {
    /// The words of their name.
    names: HashSet<String>,
}

impl Person {
    pub fn of(document: &ResumeDocument) -> Self {
        let names = words(&document.basics.name)
            .into_iter()
            .map(|word| word.plain)
            .filter(|name| name.chars().count() > 1);
        Self { names: names.collect() }
    }

    /// A line without their name, addresses, links and phone numbers. Nothing when it names someone to ask about them, or
    /// when nothing is left.
    pub fn left_out_of(&self, line: &str) -> Option<String> {
        const REFEREES: [&str; 6] = [
            "reference",
            "referee",
            "referenz",
            "referencia",
            "referenze",
            "referentie",
        ];
        let starts = plain(line.trim_start_matches(|sign: char| !sign.is_alphanumeric()));
        if REFEREES.iter().any(|word| starts.starts_with(word)) {
            return None;
        }
        let kept = line
            .split_whitespace()
            .filter(|word| !self.is_name(word))
            .collect::<Vec<_>>()
            .join(" ");
        Some(without_contacts(&kept)).filter(|kept| kept.contains(char::is_alphanumeric))
    }

    /// A title without them. One word of their name says nothing here: Emma Cook can be a line cook.
    pub fn left_out_of_title(&self, title: &str) -> Option<String> {
        let said: HashSet<String> = words(title).into_iter().map(|word| word.plain).collect();
        if self.names.len() > 1 && self.names.is_subset(&said) {
            return self.left_out_of(title);
        }
        Some(without_contacts(title)).filter(|kept| kept.contains(char::is_alphanumeric))
    }

    /// Whether a word is one of their name. In small letters it is a word like any other: "will", "mark".
    fn is_name(&self, word: &str) -> bool {
        let letters = word.trim_matches(|sign: char| !sign.is_alphanumeric());
        let own = letters
            .strip_suffix("'s")
            .or(letters.strip_suffix("’s"))
            .unwrap_or(letters);
        !own.starts_with(char::is_lowercase) && self.names.contains(&plain(own))
    }
}

fn without_contacts(text: &str) -> String {
    let kept: Vec<&str> = text.split_whitespace().filter(|word| !is_link(word)).collect();
    without_phone_numbers(&kept.join(" "))
}

fn is_link(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    ["@", "://", "www.", ".com", ".io/", ".me/", ".org"]
        .iter()
        .any(|sign| word.contains(sign))
}

/// Leaves out what has the digits of a phone number, with the signs people put between them. "2019 - 2022" has too few.
fn without_phone_numbers(text: &str) -> String {
    const FEWEST_DIGITS: usize = 9;
    let is_of_number = |sign: char| sign.is_ascii_digit() || "+-./() ".contains(sign);
    let mut kept = String::with_capacity(text.len());
    let mut left = text;
    while let Some(first) = left.chars().next() {
        let run = left.find(|sign| !is_of_number(sign)).unwrap_or(left.len());
        if run == 0 {
            kept.push(first);
            left = &left[first.len_utf8()..];
            continue;
        }
        let digits = left[..run].bytes().filter(u8::is_ascii_digit).count();
        kept.push_str(if digits < FEWEST_DIGITS { &left[..run] } else { " " });
        left = &left[run..];
    }
    kept.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str) -> Person {
        let mut document = ResumeDocument::default();
        document.basics.name = name.into();
        Person::of(&document)
    }

    #[test]
    fn a_line_loses_who_it_is_about() {
        for (line, kept) in [
            ("Emma Cook, nurse in Ohio", Some("nurse in Ohio")),
            ("Emma's team won", Some("team won")),
            (
                "Write to emma.cook@example.com or call +1 (512) 555-0142",
                Some("Write to or call"),
            ),
            (
                "Code at https://example.org/emma and www.example.org",
                Some("Code at and"),
            ),
            (
                "Sold 12,500 tickets from 2019 - 2022",
                Some("Sold 12,500 tickets from 2019 - 2022"),
            ),
            ("References: Ann Miller, head nurse", None),
            ("emma.cook@example.com", None),
        ] {
            assert_eq!(person("Emma Cook").left_out_of(line).as_deref(), kept, "{line}");
        }
        assert_eq!(
            person("Will Mark").left_out_of("I will mark tests").as_deref(),
            Some("I will mark tests")
        );
    }

    #[test]
    fn a_title_is_no_name() {
        let emma = person("Emma Cook");
        assert_eq!(emma.left_out_of_title("Line Cook").as_deref(), Some("Line Cook"));
        assert_eq!(emma.left_out_of_title("Emma Cook, Nurse").as_deref(), Some("Nurse"));
        assert_eq!(emma.left_out_of_title("Emma Cook"), None);
        assert_eq!(
            person("محمد الأحمد").left_out_of_title("محمد الأحمد (مهندس)").as_deref(),
            Some("(مهندس)")
        );
    }
}
