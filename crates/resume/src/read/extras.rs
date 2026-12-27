//! Projects and certificates.

use super::basics::{is_title, with_scheme};
use super::dates::{dates, last_month, year};
use super::unmarked;
use crate::document::{Certificate, Project, length};
use crate::pattern::patterns;
use crate::words::{is_capital, is_small};
use std::ops::Range;

patterns! {
    /// With its scheme or "www.", or a bare domain with a path. What stands before that is looked at and not taken.
    ADDRESS = r"(?<whole>\b(?:https?://|www\.)[^\s()<>]+)|(?:^|[^\w.])(?<bare>[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|org|net|io|dev|app|co|ai|me|sh|so|xyz|edu|gov|info|page|site|tech|uk|de|fr|ca|au|in|nl|es|it|eu|ch|se|br|jp)/[^\s()<>]*)";
    LEVEL = r"(?i)^(associate|professional|foundation(al)?( level)?|practitioner|specialty|expert|advanced|(level|part) [ivx\d]+|[ivx]+)$";
    LEGAL_END = r"(?i),\s*(Inc|Ltd|LLC|LLP|PLC|GmbH|Corp|Co)\.?$";
    DASH = r"\s+[–—|]\s+";
    COMMA = r",\s+";
    /// Still the name: "First Aid, CPR & AED Certified".
    CERTIFIED = r"(?i)certif|licen[cs]";
    NOTHING_IN_BRACKETS = r"\(\s*\)";
    NAME_AND_MORE = r"^(.+?)(?:\s+[|–—-]\s+|:\s+)(.+)$";
}

/// The items of a list on one line. A comma inside brackets is none of its separators.
pub(super) fn items(line: &str) -> impl Iterator<Item = &str> {
    let separates = |at: usize, one: char| {
        let rest = &line[at + one.len_utf8()..];
        let in_brackets = rest.find(['(', ')']).is_some_and(|next| rest[next..].starts_with(')'));
        matches!(one, ',' | ';' | '•' | '|' | '·') && !in_brackets
    };
    let ends = line
        .char_indices()
        .filter(move |(at, one)| separates(*at, *one))
        .map(|(at, one)| (at, at + one.len_utf8()));
    let mut from = 0;
    ends.chain([(line.len(), line.len())])
        .map(move |(end, next)| line[std::mem::replace(&mut from, next)..end].trim())
}

/// Lines without their marks; one that starts in lower case goes on from the line before.
pub(super) fn entries(lines: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        let marked = unmarked(line);
        let text = marked.unwrap_or(line).trim();
        match out
            .last_mut()
            .filter(|_| marked.is_none() && text.starts_with(is_small))
        {
            Some(last) => *last = format!("{last} {text}"),
            None if text.is_empty() => {}
            None => out.push(text.to_owned()),
        }
    }
    out
}

fn joined(parts: [&str; 2], between: &str) -> String {
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(between)
}

/// "AWS Certified Developer, May 2022": the text and its date.
fn dated(text: &str) -> (String, Option<String>) {
    if let Some(range) = dates(text) {
        return (joined([range.before, range.after], " "), range.start);
    }
    if let Some((before, date)) = last_month(text) {
        return (before.to_owned(), Some(date));
    }
    match year(text).filter(|year| year.after.is_empty()) {
        Some(year) => (year.before.to_owned(), year.end),
        None => (text.to_owned(), None),
    }
}

/// "CompTIA A+, CompTIA", "Safe Pass – SOLAS": the name and who issued it.
fn issued(text: &str) -> (&str, Option<&str>) {
    let can_issue = |issuer: &&str| {
        issuer.starts_with(is_capital)
            && issuer.split(' ').count() <= 8
            && !LEVEL.is_match(issuer)
            && !CERTIFIED.is_match(issuer)
            && !is_title(issuer)
    };
    let after_dash = DASH.split(text).skip(1).last().map(str::trim).filter(can_issue);
    // "PMP, CSM, ITIL v4" is a list.
    let after_comma = || match COMMA.split(text).collect::<Vec<_>>()[..] {
        [_, issuer] if !LEGAL_END.is_match(text) => Some(issuer.trim()).filter(can_issue),
        _ => None,
    };
    let Some(issuer) = after_dash.or_else(after_comma) else {
        return (text, None);
    };
    let name = &text[..text.rfind(issuer).unwrap_or(text.len())];
    (
        name.trim_end_matches(|one: char| one.is_whitespace() || ",–—|".contains(one)),
        Some(issuer),
    )
}

pub(super) fn certificates_of(lines: &[&str]) -> Vec<Certificate> {
    let found = entries(lines)
        .into_iter()
        .map(|line| dated(&line))
        .filter(|(text, _)| !text.is_empty());
    let certificate = |(text, date): (String, _)| {
        let (name, issuer) = issued(&text);
        Certificate {
            name: name.to_owned(),
            issuer: issuer.map(str::to_owned),
            date,
        }
    };
    found.map(certificate).collect()
}

fn address_in(text: &str) -> Option<Range<usize>> {
    let found = ADDRESS.captures(text)?;
    Some(found.name("whole").or(found.name("bare"))?.range())
}

fn web(text: &str) -> Option<String> {
    let url = text[address_in(text)?].trim_end_matches([')', '.', ',', ';']);
    (!url.is_empty()).then(|| with_scheme(url))
}

fn without_address(text: &str) -> String {
    let mut text = text.to_owned();
    if let Some(address) = address_in(&text) {
        text.replace_range(address, "");
    }
    text
}

/// "Gitlytics | Python, Flask | June 2020 – Present", "Weather Bot (2021): tells the weather".
fn project_of(line: &str) -> Project {
    let range = dates(line);
    let written = range.as_ref().map(|range| joined([range.before, range.after], " | "));
    let written = without_address(written.as_deref().unwrap_or(line));
    let written = NOTHING_IN_BRACKETS.replace_all(&written, "");
    let (text, date) = dated(written.trim_end_matches(|one: char| one.is_whitespace() || "|–—:(-".contains(one)));
    let parts = NAME_AND_MORE.captures(&text);
    let (name, named) = dated(parts.as_ref().map_or(&text, |parts| &parts[1]));
    let said = parts.as_ref().map_or("", |parts| parts[2].trim());
    Project {
        name,
        url: web(line),
        date: range.and_then(|range| range.start).or(date).or(named),
        description: (!said.is_empty()).then(|| said.to_owned()),
    }
}

/// More that a project says of itself, as a sentence of its own when it reads as one.
fn tell_more(project: &mut Project, words: &str) {
    match &mut project.description {
        Some(before) => {
            let apart = words.starts_with(is_capital) && !before.ends_with(['.', '!', '?', ':', ';', ',']);
            *before = format!("{before}{}{words}", if apart { ". " } else { " " });
        }
        none => *none = Some(words.to_owned()),
    }
}

pub(super) fn projects_of(lines: &[&str]) -> Vec<Project> {
    let mut projects: Vec<Project> = Vec::new();
    let mut bulleted = false;
    for line in lines {
        let marked = unmarked(line);
        let text = marked.unwrap_or(line).trim();
        if text.is_empty() {
            continue;
        }
        if let Some(last) = projects.last_mut() {
            if last.date.is_none()
                && let Some(date) = dates(text).filter(|dates| dates.alone()).and_then(|dates| dates.start)
            {
                last.date = Some(date);
                continue;
            }
            if last.url.is_none()
                && let Some(url) = web(text).filter(|_| without_address(text).trim().is_empty())
            {
                last.url = Some(url);
                continue;
            }
            // A sentence, or the rest of one, is what the last project says of itself.
            let sentence = || !bulleted && (length(text) > 60 || text.ends_with(['.', '!']));
            if marked.is_some() || text.starts_with(is_small) || sentence() {
                bulleted |= marked.is_some();
                tell_more(last, text);
                continue;
            }
        }
        projects.push(project_of(text));
        bulleted = false;
    }
    projects.retain(|project| !project.name.is_empty());
    projects
}
