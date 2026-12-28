//! A resume read from its PDF by rules, with no model: text by where it stands on the page, sections by their headings,
//! jobs and schools by their dates. It guesses where a name, title or company ends, so those are the person's to check.
//!
//! Adapted from JSON Resume's resume-import (MIT, see LICENSE beside this file).

mod basics;
mod dates;
mod extras;
mod facts;
mod forms;
#[cfg(not(target_family = "wasm"))]
pub mod guard;
mod heads;
mod languages;
mod layout;
mod lines;
mod linkedin;
mod pdf;
mod places;
mod postcodes;
mod said;
mod schools;
mod sections;
mod work;

use crate::document::{
    Basics, Certificate, Project, ResumeDocument, School, Skill, Spoken, Work, clean_document, clean_text, each_text,
    length, texts,
};
use crate::pattern::patterns;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

pub use facts::facts_of;
pub use pdf::{PdfText, read_text};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadResume {
    pub document: ResumeDocument,
    /// Paths of the values a rule guessed.
    pub unsure: Vec<String>,
}

/// Far more than a resume has. A file made to be slow stops here.
const MOST_PIECES: usize = 20_000;
const MOST_CHARACTERS: usize = 100_000;
const LONGEST_LINE: usize = 1000;

patterns! {
    /// Pictures in front of a line, as Word templates put them. "▪" and "■" are bullets, "©" is text.
    ICONS = r"^(?:\p{Emoji_Presentation}|\p{Extended_Pictographic}\x{FE0F}|\p{Co}|\x{200D}|\x{FE0F}|\s)+(\S)";
    RULE = r"^[-–—_=~*]{3,}$";
    GUESSED = r"^(basics\.(name|label|location\.\w+)|work\.\d+\.(position|name|location)|education\.\d+\.(institution|area|studyType))$";
}

/// The marks of list items.
const MARKS: &str = "•▪◦·*-–■□●○◆◇►▸▶➢➤✓✔❖";

/// A list item's text without its mark. None when the line has none.
fn unmarked(line: &str) -> Option<&str> {
    line.strip_prefix(|one| MARKS.contains(one)).map(str::trim_start)
}

/// To compare with: "März" as "marz".
fn plain(text: &str) -> String {
    let bare = text
        .nfd()
        .filter(|one| one.general_category_group() != GeneralCategoryGroup::Mark);
    bare.collect::<String>().to_lowercase()
}

/// What JavaScript's slice leaves of a text, for limits that stay where they were.
fn cut(text: &str, most: usize) -> &str {
    let mut length = 0;
    let mut over = |one: char| {
        length += one.len_utf16();
        length > most
    };
    text.char_indices()
        .find(|(_, one)| over(*one))
        .map_or(text, |(at, _)| &text[..at])
}

/// What was read, before it is made to fit a document.
struct Parts {
    basics: basics::Basics,
    summary: Option<String>,
    work: Vec<Work>,
    education: Vec<School>,
    /// One without keywords is a skill, and not the name of a group.
    skills: Vec<Skill>,
    projects: Vec<Project>,
    languages: Vec<Spoken>,
    certificates: Vec<Certificate>,
}

impl Parts {
    fn of(lines: &[&str]) -> Self {
        if let Some(parts) = linkedin::from_linkedin(lines) {
            return parts;
        }
        let mut sections = sections::sections_of(lines);
        // A "Languages" list's Java and Python are skills.
        let entries = extras::entries(&sections.languages);
        let (languages, rest) = languages::languages_of(entries.iter().flat_map(|line| extras::items(line)));
        let rest = rest.join(", ");
        if !rest.is_empty() {
            sections.skills.push(&rest);
        }
        Self {
            basics: basics::basics_of(&sections.top, &lines.join("\n")),
            summary: Some(sections.summary.join(" ")).filter(|summary| !summary.is_empty()),
            work: work::work_of(&sections.work),
            education: schools::education_of(&sections.education),
            skills: schools::skills_of(&sections.skills),
            projects: extras::projects_of(&sections.projects),
            languages,
            certificates: extras::certificates_of(&sections.certificates),
        }
    }

    fn document(self) -> ResumeDocument {
        // Skills with no group of their own share one without a name.
        let (mut skills, loose): (Vec<_>, Vec<_>) =
            self.skills.into_iter().partition(|skill| !skill.keywords.is_empty());
        if !loose.is_empty() {
            let keywords = loose.into_iter().map(|skill| skill.name).collect();
            skills.push(Skill {
                name: String::new(),
                keywords,
            });
        }
        let basics::Basics {
            name,
            label,
            email,
            phone,
            url,
            place,
            profiles,
        } = self.basics;
        ResumeDocument {
            basics: Basics {
                name: name.unwrap_or_default(),
                label,
                email,
                phone,
                url,
                summary: self.summary,
                location: places::location_of(place.as_deref().unwrap_or_default()),
                profiles,
            },
            work: self.work,
            education: self.education,
            skills,
            projects: self.projects,
            certificates: self.certificates,
            languages: self.languages,
        }
    }
}

/// What the contract allows and no more: a resume can hold anything, and a field too long would be refused later.
fn fitted(document: &ResumeDocument) -> ResumeDocument {
    let mut fitted = each_text(document, |text| cut(text, 400).trim().to_owned());
    // Prose may be longer than a line.
    let prose = |text: &Option<String>, most| text.as_ref().map(|text| cut(text, most).to_owned());
    fitted.basics.summary = prose(&document.basics.summary, 2000);
    for (fitted, project) in fitted.projects.iter_mut().zip(&document.projects) {
        fitted.description = prose(&project.description, 1000);
    }
    for (fitted, job) in fitted.work.iter_mut().zip(&document.work) {
        fitted.highlights = job
            .highlights
            .iter()
            .take(20)
            .map(|point| cut(point, 1000).to_owned())
            .collect();
    }
    for group in &mut fitted.skills {
        group.keywords.truncate(60);
    }
    fitted.work.truncate(30);
    fitted.education.truncate(15);
    fitted.skills.truncate(20);
    fitted.projects.truncate(20);
    fitted.certificates.truncate(20);
    fitted.languages.truncate(20);
    fitted
}

/// The resume in lines of text, top to bottom.
pub fn read_lines(raw: impl IntoIterator<Item = String>) -> ReadResume {
    let mut characters = 0;
    let within = |line: &String| {
        characters += length(line);
        characters <= MOST_CHARACTERS
    };
    let cleaned = |line: String| dates::unspaced(cut(&clean_text(&ICONS.replace(&line, "$1")), LONGEST_LINE));
    let clean = raw
        .into_iter()
        .take_while(within)
        .map(cleaned)
        .filter(|line| !line.is_empty() && !RULE.is_match(line));
    let lines = dates::unwrapped(lines::whole_links(clean));
    let lines: Vec<_> = lines.iter().map(String::as_str).collect();
    let document = fitted(&clean_document(&Parts::of(&lines).document()));
    let paths = texts(&document).into_iter().map(|(path, _)| path);
    ReadResume {
        unsure: paths.filter(|path| GUESSED.is_match(path)).collect(),
        document,
    }
}

/// The resume in a PDF, or None when it has no text that reads as one: a scan, a strange file, somebody's invoice.
pub fn read_resume(pdf: Vec<u8>) -> Option<ReadResume> {
    let mut pieces = 0;
    let mut lines = Vec::new();
    for (at, mut page) in pdf::pages(pdf)?.into_iter().enumerate() {
        if pieces >= MOST_PIECES {
            break;
        }
        pieces += page.len();
        page.truncate(MOST_PIECES);
        lines.extend(layout::page_lines(&page, at == 0));
    }
    let read = read_lines(lines);
    let ResumeDocument {
        basics,
        work,
        education,
        ..
    } = &read.document;
    let is_one = !basics.name.is_empty() || basics.email.is_some() || !work.is_empty() || !education.is_empty();
    is_one.then_some(read)
}
