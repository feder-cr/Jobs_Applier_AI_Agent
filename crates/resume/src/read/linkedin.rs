//! LinkedIn's "Save to PDF". Its text comes sidebar first (Contact, Top Skills, Languages, Certifications), then the main
//! column: name, headline, place, Summary, Experience, Education. Every role has its title over its dates, and a company
//! with several roles heads them with its total time.

use super::basics::{Basics, basics_of, looks_like_name};
use super::dates::{Dates, SPAN, dates, year};
use super::schools::{degree_of, is_school};
use super::{Parts, plain, unmarked};
use crate::document::{Certificate, School, Skill, Spoken, Work, length};
use crate::pattern::patterns;
use std::collections::HashMap;

/// The headings beside the main column, and the same in the languages that LinkedIn prints for its members. Some of them it
/// leaves in English.
const SIDEBAR: [(&str, &str); 7] = [
    (
        "Contact",
        "Contact|Kontakt|Coordonnées|Contactar|Contacto|Contato|Contatti|Contactgegevens",
    ),
    (
        "Top Skills",
        "Top Skills|Top-Kenntnisse|Principales compétences|Aptitudes principales|Principais competências|Competenze principali|Belangrijkste vaardigheden",
    ),
    ("Languages", "Languages|Sprachen|Langues|Idiomas|Lingue|Talen"),
    (
        "Certifications",
        "Certifications|Zertifikate|Certificaciones|Certificações|Certificazioni|Certificaten",
    ),
    ("Honors-Awards", "Honors-Awards"),
    ("Publications", "Publications"),
    ("Patents", "Patents"),
];
const MAIN: [(&str, &str); 3] = [
    (
        "Summary",
        "Summary|Zusammenfassung|Résumé|Extracto|Resumo|Riepilogo|Sommario|Samenvatting",
    ),
    (
        "Experience",
        "Experience|Berufserfahrung|Expérience|Experiencia|Experiência|Esperienza|Ervaring",
    ),
    (
        "Education",
        "Education|Ausbildung|Formation|Educación|Formação acadêmica|Formação académica|Formazione|Opleiding",
    ),
];

/// The heading that a line is, by its English name.
fn heading(headings: &[(&'static str, &str)], line: &str) -> Option<&'static str> {
    let found = headings
        .iter()
        .find(|(_, names)| names.split('|').any(|name| name == line));
    found.map(|(english, _)| *english)
}

patterns! {
    /// What a contact is, after it: "jane.example.com (Personal)".
    LABEL = r"\s*\((LinkedIn|Personal|Company|Portfolio|Blog|Other|Mobile|Home|Work|RSS Feed)\)$";
    TOTAL = format!("(?i)^{SPAN}$");
    ROLE = format!(r"(?i)^(.+?)\s*\({SPAN}\)$");
    /// "Berlin, Germany", "Greater Boston Area", "Lyon et périphérie", "Remote".
    PLACE = r"^(\p{Lu}[\p{L} .'-]*(, \p{Lu}[\p{L} .'-]*){1,3}|\p{Lu}[\p{L} .'-]* (Area|und Umgebung|et périphérie|y alrededores|e Região|e dintorni|en omgeving)|(Großraum|Metropolregion) [\p{L} .'-]+|Remote|Hybrid)$";
    PROFILE = r"(?i)linkedin\.com/in/";
    PAGE = r"^(Page|Seite|Página|Pagina) \d+ (of|von|sur|de|di|van) \d+$";
    LEGAL_END = r"(?i)\b(Inc|Ltd|Co|Corp|Bros|S\.A|N\.V|L\.L\.C)\.$";
    SMALL_WORD = r"^\p{Ll}+(\s|$)";
    /// "Bachelor of Science - BS, Computer Science · (2013 - 2017)".
    DEGREE_LINE = r"(^|\s)·\s*\(([^()]*)\)$";
    SHORT_FORM = r"\s+-\s+[A-Z][\w.]*(,|$)";
    LEVEL = r"^(.+?)\s*\((.+)\)$";
}

/// The dates of "January 2021 - Present (4 years)".
fn role_dates(line: &str) -> Option<Dates<'_>> {
    dates(ROLE.captures(line)?.get(1)?.as_str()).filter(Dates::alone)
}

fn is_linkedin_pdf(lines: &[&str]) -> bool {
    lines
        .first()
        .is_some_and(|line| heading(&SIDEBAR, line) == Some("Contact"))
        && lines.iter().any(|line| PROFILE.is_match(line))
        && lines.iter().any(|line| heading(&MAIN, line).is_some())
        && lines.iter().any(|line| role_dates(line).is_some())
}

fn latin_words(text: &str) -> Vec<String> {
    let text = plain(text);
    text.split(|one: char| !one.is_ascii_lowercase())
        .map(str::to_owned)
        .collect()
}

/// The name, a few lines over the place: the line most like the profile's address, else the one two lines up.
fn name_index(lines: &[&str], place_at: usize) -> Option<usize> {
    let link = lines.iter().find(|line| PROFILE.is_match(line))?;
    let slug = latin_words(PROFILE.split(link).nth(1).unwrap_or_default());
    let likeness = |at: usize| {
        let words: Vec<_> = latin_words(lines[at])
            .into_iter()
            .filter(|word| word.len() >= 2)
            .collect();
        let whole = words.concat();
        if whole.len() >= 4 && slug.contains(&whole) {
            3
        } else {
            words.iter().filter(|word| slug.contains(word)).count()
        }
    };
    let names = place_at.saturating_sub(5).max(1)..place_at;
    let names: Vec<_> = names.filter(|at| looks_like_name(lines[*at], true)).collect();
    let best = names.iter().map(|at| likeness(*at)).max().filter(|best| *best > 0);
    let most_like = best.and_then(|best| names.iter().find(|at| likeness(**at) == best));
    let two_up = || names.iter().rfind(|at| *at + 2 <= place_at).or(names.last());
    most_like.or_else(two_up).copied()
}

fn sidebar_of(lines: &[&str]) -> HashMap<String, Vec<String>> {
    let mut sections = HashMap::from([("Contact".to_owned(), Vec::<String>::new())]);
    let mut within = "Contact";
    for line in lines {
        if let Some(name) = heading(&SIDEBAR, line) {
            within = name;
            sections.insert(name.to_owned(), Vec::new());
            continue;
        }
        let text = LABEL.replace(line, "");
        let contact = within == "Contact";
        let Some(list) = sections.get_mut(within) else { continue };
        // A long address wraps: "www.linkedin.com/in/jane-" then "example-1a2b".
        match list
            .last_mut()
            .filter(|last| contact && last.ends_with(['-', '/', '_']))
        {
            Some(last) => *last += &text,
            None if text.is_empty() && contact => {}
            None => list.push(text.into_owned()),
        }
    }
    sections
}

/// A role's text: its points, or its prose as one.
fn described(lines: &[&str]) -> Vec<String> {
    let mut points: Vec<String> = Vec::new();
    let marked = lines.iter().any(|line| unmarked(line).is_some());
    for line in lines {
        let point = unmarked(line);
        match points.last_mut().filter(|_| !marked || point.is_none()) {
            Some(last) => *last = format!("{last} {line}"),
            None => points.push(point.unwrap_or(line).to_owned()),
        }
    }
    points
}

/// In a group of roles, whether the line over a title is the last role's text or place, and not a new company.
fn goes_on(above: &str) -> bool {
    (above.ends_with(['.', ':', ';', '!']) && !LEGAL_END.is_match(above))
        || SMALL_WORD.is_match(above)
        || unmarked(above).is_some()
        || length(above) > 60
        || above.split(' ').count() >= 5
        || PLACE.is_match(above)
}

fn roles_of(lines: &[&str]) -> Vec<Work> {
    struct Head<'a> {
        dates: Dates<'a>,
        at: usize,
        /// The first line that is this role's: its company's, its total time or its title.
        from: usize,
        company: &'a str,
    }
    let mut heads: Vec<Head> = Vec::new();
    let (mut company, mut group) = ("", false);
    for at in 1..lines.len() {
        let Some(dates) = role_dates(lines[at]) else { continue };
        let above = at.checked_sub(2).map(|above| lines[above]);
        let mut from = at - 1;
        if at >= 3 && above.is_some_and(|above| TOTAL.is_match(above)) {
            (company, group, from) = (lines[at - 3], true, at - 3);
        } else if let Some(above) = above.filter(|above| role_dates(above).is_none() && !(group && goes_on(above))) {
            (company, group, from) = (above, false, at - 2);
        } else if !group {
            company = "";
        }
        heads.push(Head {
            dates,
            at,
            from,
            company,
        });
    }
    let ends = heads
        .iter()
        .skip(1)
        .map(|head| head.from)
        .chain([lines.len()])
        .collect::<Vec<_>>();
    let role = |(Head { dates, at, company, .. }, end): (Head, usize)| {
        let after = lines.get(at + 1..end).unwrap_or_default();
        let place = after.first().filter(|line| PLACE.is_match(line));
        Work {
            name: company.to_owned(),
            position: lines[at - 1].to_owned(),
            location: place.map(|place| (*place).to_owned()),
            start_date: dates.start,
            end_date: dates.end,
            highlights: described(&after[usize::from(place.is_some())..]),
        }
    };
    heads.into_iter().zip(ends).map(role).collect()
}

fn schools_of(lines: &[&str]) -> Vec<School> {
    let mut schools: Vec<School> = Vec::new();
    let mut open = false;
    for (at, line) in lines.iter().enumerate() {
        let dated = DEGREE_LINE.captures(line);
        let starts = || !open || lines.get(at + 1).is_some_and(|next| DEGREE_LINE.is_match(next)) || is_school(line);
        if dated.is_none() && starts() {
            schools.push(School {
                institution: (*line).to_owned(),
                ..School::default()
            });
            open = true;
            continue;
        }
        let Some(last) = schools.last_mut() else { continue };
        let (text, written) = dated.as_ref().map_or((*line, ""), |dated| {
            (
                line[..line.len() - dated[0].len()].trim(),
                dated.get(2).map_or("", |dates| dates.as_str()),
            )
        });
        let found = dates(written).or_else(|| year(written)).unwrap_or_default();
        // The short form goes: "Master of Business Administration - MBA, Finance".
        let (study_type, area) = match &*SHORT_FORM.replace(text, "$1") {
            "" => (None, None),
            degree => degree_of(degree),
        };
        last.study_type = study_type.or(last.study_type.take());
        last.area = area.or(last.area.take());
        (last.start_date, last.end_date) = (found.start, found.end);
        open = false;
    }
    schools
}

/// The resume in a LinkedIn PDF's lines, or None when it is not one.
pub(super) fn from_linkedin(all: &[&str]) -> Option<Parts> {
    if !is_linkedin_pdf(all) {
        return None;
    }
    let lines: Vec<_> = all.iter().filter(|line| !PAGE.is_match(line)).copied().collect();
    let main = lines
        .iter()
        .position(|line| heading(&MAIN, line).is_some())
        .filter(|main| *main >= 2)?;
    let place_at = if PLACE.is_match(lines[main - 1]) {
        main - 1
    } else {
        main
    };
    let name_at = name_index(&lines, place_at)?;
    let mut side = sidebar_of(&lines[1..name_at]);
    let mut sections: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut within = "";
    for line in &lines[main..] {
        if let Some(name) = heading(&MAIN, line) {
            within = name;
        } else {
            sections.entry(within).or_default().push(line);
        }
    }
    let mut side = |name: &str| side.remove(name).unwrap_or_default();
    let section = |name: &str| sections.get(name).map(Vec::as_slice).unwrap_or_default();
    let words = |lines: &[&str]| Some(lines.join(" ")).filter(|text| !text.is_empty());
    let contact = side("Contact");
    let contact: Vec<_> = contact.iter().map(String::as_str).collect();
    let language = |line: String| match LEVEL.captures(&line) {
        Some(found) => Spoken {
            language: found[1].to_owned(),
            fluency: Some(found[2].to_owned()),
        },
        None => Spoken {
            language: line,
            fluency: None,
        },
    };
    Some(Parts {
        basics: Basics {
            name: Some(lines[name_at].to_owned()),
            label: words(&lines[name_at + 1..place_at]),
            place: (place_at < main).then(|| lines[place_at].to_owned()),
            ..basics_of(&contact, &contact.join("\n"))
        },
        summary: words(section("Summary")),
        work: roles_of(section("Experience")),
        education: schools_of(section("Education")),
        skills: side("Top Skills")
            .into_iter()
            .map(|name| Skill {
                name,
                keywords: Vec::new(),
            })
            .collect(),
        languages: side("Languages").into_iter().map(language).collect(),
        certificates: side("Certifications")
            .into_iter()
            .map(|name| Certificate {
                name,
                ..Certificate::default()
            })
            .collect(),
        projects: Vec::new(),
    })
}
