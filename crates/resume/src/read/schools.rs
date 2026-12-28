//! Schools and skills.

use super::dates::{Dates, dates, ended, year};
use super::places::{is_city, is_region_of_north_america, split_place};
use super::unmarked;
use crate::document::{School, Skill, length};
use crate::letters::is_letter;
use crate::pattern::patterns;
use std::borrow::Cow;

const GRADE: &str = r"(?:grade|(?:cumulative )?gpa|(?:abschluss)?note|average)\s*[:-]?\s*";

patterns! {
    SCHOOL = r"(?i)universi|college|school|institut|academy|polytechnic|école|hochschule";
    DEGREE = r"(?i)^(b\.?sc?|b\.?a|m\.?sc?|m\.?a|mba|ph\.?d|bachelor|master|associate|diploma?|diplom|certificate|bs|ms|ba|ma|beng|meng|high school)\b";
    /// What a school can give: not one itself, though "school" is in it.
    DIPLOMA = r"(?i)^high school (?:diploma|degree|certificate|graduate)\b";
    /// The same with no school behind it.
    ONLY_A_DIPLOMA = r"(?i)^high school (?:diploma|degree|certificate|graduate)[^,•|;·]*$";
    SEPARATOR = r"\s*[,•|;·]\s*";
    /// "Example University — BA History".
    DASHED = r"^(.+?)\s+[—–-]\s+(.+)$";
    HONOURS = r"(?i)^\(?(hons?\.?|honou?rs|first|2[:.][12]|(first|second|third)[ -]class( honou?rs)?|upper second|lower second|distinction|merit|(summa |magna )?cum laude)\)?$";
    /// "Grade: 3.7 / 4.0" on a line of its own, "GPA 3.9" anywhere in one.
    SCORE = format!(r"(?i)^{GRADE}(?<alone>\S.*)$|[,|(•]\s*{GRADE}(?<beside>\d[\d.,]*(?:\s*(?:/|of|von)\s*\d[\d.,]*)?%?)\)?");
    DEGREE_PARTS = r"\s*[·,|]\s*|\s+[—–]\s+";
    IN = r"(?i)\s+in\s+";
    COMMAS = r"\s*[·,|]\s*";
    SHORT = r"(?i)^((?:b\.?sc?\.?|m\.?sc?\.?|b\.?a\.?|m\.?a\.?|mba|ph\.?d\.?|beng|meng|bs|ms|diplom)(?:\s+\(?hons?\b\.?\)?)?)\s+(?:of\s+)?(.+)$";
    TAUGHT_AT = r"^(.+?)\s+at\s+(.+)$";
    TWO_LETTERS = r"^[A-Z]{2}$";
    ONE_SMALL_WORD = r"^\p{Ll}\S*$";
    END_OF_A_GROUP = r"^\p{Ll}[^:]*:$";
    GROUP = r"^([^:]{2,40}):\s*(.+)$";
}

pub(super) fn is_school(text: &str) -> bool {
    SCHOOL.is_match(&DIPLOMA.replace(text, ""))
}

fn some(text: &str) -> Option<String> {
    Some(text.trim()).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// "Bachelor of Science in Nursing", "BSc · Computer Science", "MBA": what was earned, and in which field.
pub(super) fn degree_of(raw: &str) -> (Option<String>, Option<String>) {
    let parts: Vec<_> = DEGREE_PARTS
        .split(raw)
        .filter(|part| !part.is_empty() && !HONOURS.is_match(part))
        .collect();
    if let [first, more @ ..] = &parts[..]
        && !more.is_empty()
        && !IN.is_match(first)
    {
        return (some(first), some(&more.join(", ")));
    }
    // "BSc - Biology", but not "Bachelor of Science - BS".
    if let [one] = parts[..]
        && let Some(two) = DASHED.captures(one)
        && DEGREE.is_match(&two[1])
        && !DEGREE.is_match(&two[2])
    {
        return (some(&two[1]), some(&two[2]));
    }
    let text = COMMAS.split(raw).filter(|part| !HONOURS.is_match(part));
    let text = text.collect::<Vec<_>>().join(" ");
    let text = text.trim();
    let mut halves = IN.split(text);
    if let (Some(kind), Some(field)) = (halves.next(), halves.next().filter(|field| !field.is_empty())) {
        return (some(kind), some(field));
    }
    if let Some(short) = SHORT.captures(text).filter(|short| !HONOURS.is_match(&short[2])) {
        return (some(&short[1]), some(&short[2]));
    }
    if DEGREE.is_match(text) {
        (some(text), None)
    } else {
        (None, some(text))
    }
}

fn is_degree(line: &str) -> bool {
    DEGREE.is_match(line) && !is_school(line)
}

fn when(line: &str) -> Option<Dates<'_>> {
    dates(line).or_else(|| ended(line)).or_else(|| year(line))
}

/// A grade, and after how many lines it stood.
struct Score {
    after: usize,
    text: String,
}

/// The lines without the grades in them, and the grades.
fn without_scores(listed: &[&str]) -> (Vec<String>, Vec<Score>) {
    let (mut lines, mut scores) = (Vec::new(), Vec::<Score>::new());
    for entry in listed {
        // A list's mark is not the degree's.
        let line = unmarked(entry).unwrap_or(entry);
        let mut rest = line.to_owned();
        if let Some(found) = SCORE.captures(line) {
            // Dates beside it are the school's.
            let alone = found.name("alone").filter(|score| dates(score.as_str()).is_none());
            if let Some(score) = alone.or(found.name("beside")) {
                let after = lines.len() + usize::from(alone.is_none());
                let text = score.as_str().trim().to_owned();
                match scores.iter_mut().find(|other| other.after == after) {
                    Some(other) => other.text = text,
                    None => scores.push(Score { after, text }),
                }
                rest = line.replacen(&found[0], " ", 1).trim().to_owned();
            }
        }
        // Dates in a margin come after what they date.
        let after = dates(&rest)
            .filter(|found| found.before.is_empty())
            .map_or("", |found| found.after);
        if let Some(margin) = rest.strip_suffix(after).filter(|_| !after.is_empty()) {
            let margin = margin.trim_end_matches(|one: char| one.is_whitespace() || one == '|');
            lines.push(format!("{after} {margin}"));
        } else if !rest.is_empty() {
            lines.push(rest);
        }
    }
    (lines, scores)
}

/// The lines with the dates behind the line under them, when they stand over each school.
fn dates_behind<'a>(listed: &[&'a str]) -> Vec<Cow<'a, str>> {
    let is_alone = |line: &str| when(line).is_some_and(|dated| dated.alone());
    if !listed.first().is_some_and(|line| is_alone(line)) {
        return listed.iter().map(|line| Cow::from(*line)).collect();
    }
    let mut out = Vec::new();
    let mut over = None;
    for line in listed {
        if is_alone(line) {
            out.extend(over.replace(*line).map(Cow::from));
        } else {
            out.push(
                over.take()
                    .map_or_else(|| Cow::from(*line), |dates| format!("{line} {dates}").into()),
            );
        }
    }
    out.extend(over.map(Cow::from));
    out
}

/// Each line that names a school, with its dates and its degree beside it, under it, or over it.
pub(super) fn education_of(listed: &[&str]) -> Vec<School> {
    let listed = dates_behind(listed);
    let (lines, scores) = without_scores(&listed.iter().map(Cow::as_ref).collect::<Vec<_>>());
    let names_a_school = |at: &usize| {
        let line = &lines[*at];
        // A school without "University" in its name: a line with dates and more, over a degree.
        let unnamed = || {
            when(line).is_some_and(|dated| !dated.alone())
                && !is_degree(line)
                && lines.get(at + 1).is_some_and(|next| DEGREE.is_match(next))
        };
        // "High School Diploma", unless the line over or under it says at which school, and nothing else that was earned.
        let diploma = || {
            let dated = when(line);
            let gives_it = |other: &String| {
                let says_when = when(other).is_some_and(|other| !other.alone());
                is_school(other)
                    && !(says_when && dated.is_some())
                    && !SEPARATOR.split(other).any(|part| DEGREE.is_match(part))
            };
            let near = [at.checked_sub(1), Some(at + 1)];
            let mut near = near.into_iter().flatten().filter_map(|at| lines.get(at));
            let text = dated.as_ref().map_or(&line[..], |dated| dated.before);
            DIPLOMA.is_match(line) && !(ONLY_A_DIPLOMA.is_match(text) && near.any(gives_it))
        };
        is_school(line) || unnamed() || diploma()
    };
    let at: Vec<_> = (0..lines.len()).filter(names_a_school).collect();
    let degree_first = lines.first().is_some_and(|line| is_degree(line)) && at.first() != Some(&0);
    let until = at.iter().skip(1).copied().chain([lines.len()]);
    at.iter()
        .zip(until)
        .map(|(at, until)| school_at(&lines, *at, until, degree_first, &scores))
        .collect()
}

fn school_at(lines: &[String], at: usize, until: usize, degree_first: bool, scores: &[Score]) -> School {
    let line = &lines[at];
    let range = dates(line);
    let single = if range.is_none() { when(line) } else { None };
    let written = match (&range, &single) {
        (Some(range), _) => [range.before, range.after]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        (None, Some(single)) => single.before.to_owned(),
        (None, None) => line.clone(),
    };
    // "BA Business Administration at University of St. Gallen".
    let parts = TAUGHT_AT
        .captures(&written)
        .and_then(|parts| Some((parts.get(1)?.as_str(), parts.get(2)?.as_str())));
    let beside = parts.filter(|(taught, there)| is_school(there) && !is_school(taught));
    let taught = beside
        .map(|(taught, _)| taught)
        .filter(|taught| DEGREE.is_match(taught));
    // Where it is, is not what they studied: "Example University | Austin, TX".
    let there = beside.map_or(&written[..], |(_, there)| there);
    let split = split_place(there, str::is_empty);
    let text = split.as_ref().map_or(there, |split| &split.name);
    // "TX" is a state; "BA" and "MS" are degrees.
    let is_part = |part: &&str| !part.is_empty() && (!TWO_LETTERS.is_match(part) || DEGREE.is_match(part));
    let halves = |part| match DASHED.captures(part).and_then(|two| Some((two.get(1)?, two.get(2)?))) {
        // Not "BSc – Biology", which is all of what was studied.
        Some((one, other))
            if [(one, other), (other, one)]
                .iter()
                .any(|(degree, school)| is_degree(degree.as_str()) && is_school(school.as_str())) =>
        {
            vec![one.as_str(), other.as_str()]
        }
        _ => vec![part],
    };
    let parts: Vec<_> = SEPARATOR.split(text).flat_map(halves).filter(is_part).collect();
    // "High School Diploma, Example High School".
    let mut schools = parts.iter().filter(|part| is_school(part));
    let first = schools.clone().next();
    // "High School Diploma, Lincoln High".
    let mut unnamed = parts.iter().filter(|part| !DEGREE.is_match(part) && !is_city(part));
    let institution = *schools
        .find(|part| !DEGREE.is_match(part))
        .or(first)
        .or_else(|| unnamed.next().filter(|_| DIPLOMA.is_match(text)))
        .unwrap_or(&text);

    // "University of California, Berkeley" is not the one in Davis.
    let has_several = institution
        .strip_prefix("University of ")
        .is_some_and(is_region_of_north_america);
    let campus = parts.iter().skip_while(|part| **part != institution).nth(1);
    let campus = campus.filter(|part| has_several && is_city(part));

    let near = |at: usize| lines.get(at).map(String::as_str);
    let above = at
        .checked_sub(1)
        .and_then(near)
        .filter(|line| degree_first && is_degree(line));
    let above_when = above.and_then(when);
    let (next, after) = (near(at + 1), near(at + 2));
    // The line under it, unless in a list with degrees first it heads the next school.
    let own = next.filter(|_| at + 1 < until && above.is_none() && !(degree_first && after.is_some_and(is_school)));
    let below = own.filter(|line| is_degree(line)).and_then(when);
    let plain = own.filter(|line| {
        !is_school(line)
            && dates(line).is_none()
            && when(line).is_none_or(|when| !when.before.is_empty())
            && length(line) <= 80
    });
    let mut others = parts.iter().filter(|part| **part != institution).copied();
    let degree = [
        taught,
        single.as_ref().map(|single| single.after),
        others.clone().find(|part| is_degree(part)),
        above_when.as_ref().map(|when| when.before),
        above,
        below.as_ref().map(|when| when.before),
        // "University of Leeds, Leeds" says where, and "Example University, Biology" what.
        others.find(|part| !is_city(part)),
        plain,
    ];
    let degree = degree.into_iter().flatten().find(|text| text.contains(is_letter));
    let (study_type, area) = degree.map_or((None, None), degree_of);
    // Or a line of dates alone, not past the next school.
    let alone = || {
        let near = [next, after].into_iter().flatten().filter(|line| !is_school(line));
        near.filter_map(when)
            .find(Dates::alone)
            .filter(|_| !next.is_some_and(is_school))
    };
    let found = range
        .or(single)
        .or(above_when)
        .or(below)
        .or_else(alone)
        .unwrap_or_default();
    let from = if above.is_some() { at - 1 } else { at };
    let score = scores.iter().find(|score| score.after > from && score.after <= until);
    School {
        institution: campus.map_or_else(|| institution.to_owned(), |campus| format!("{institution}, {campus}")),
        study_type,
        area,
        start_date: found.start,
        end_date: found.end,
        score: score.map(|score| score.text.clone()),
    }
}

/// A list that a narrow column wrapped, put back: "Quarterly business" / "reviews", "Account" / "management:".
fn rewrapped(lines: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        let listed = SEPARATOR.is_match(line);
        let goes_on = |last: &&mut String| {
            let last_item = SEPARATOR.split(last).last().unwrap_or_default().trim();
            last.ends_with([',', '•', '|', ';', '·'])
                || (last.ends_with(':') && listed)
                || (ONE_SMALL_WORD.is_match(line) && SEPARATOR.is_match(last) && last_item.contains(' '))
                || (END_OF_A_GROUP.is_match(line)
                    && length(line) <= 25
                    && length(last) <= 25
                    && !SEPARATOR.is_match(last)
                    && !last.contains(':'))
        };
        match out.last_mut().filter(goes_on) {
            Some(last) => *last = format!("{last} {line}"),
            None => out.push((*line).to_owned()),
        }
    }
    out
}

fn item(text: &str) -> &str {
    unmarked(text).unwrap_or(text).trim()
}

fn listed(line: &str) -> Vec<&str> {
    SEPARATOR
        .split(line)
        .map(item)
        .filter(|item| !item.is_empty() && length(item) <= 60)
        .collect()
}

/// "Group: a, b", "Group a · b · c", a group's name over its list, or a plain list, whose skills have no keywords.
pub(super) fn skills_of(written: &[&str]) -> Vec<Skill> {
    // No resume has more. A list that never ends would be joined to one line that grows with every step.
    let lines = rewrapped(&written[..written.len().min(200)]);
    // Some layouts put a group's name before every list and no colon after it.
    let mut lists = lines
        .iter()
        .filter(|line| SEPARATOR.is_match(line) && !line.contains(':'))
        .peekable();
    let headed =
        lists.clone().nth(1).is_some() && lists.all(|line| listed(line).first().is_some_and(|item| item.contains(' ')));
    let owned = |items: &[&str]| items.iter().map(|item| (*item).to_owned()).collect::<Vec<_>>();
    let skill = |name: &str, keywords: &[&str]| Skill {
        name: name.to_owned(),
        keywords: owned(keywords),
    };
    let mut out = Vec::new();
    let mut pending: Option<&str> = None;
    for (at, line) in lines.iter().enumerate() {
        let parts = listed(line);
        if let Some(group) = GROUP.captures(line) {
            out.push(skill(item(&group[1]), &listed(&group[2])));
        } else if !SEPARATOR.is_match(line) {
            if length(line) <= 40 && lines.get(at + 1).is_some_and(|next| SEPARATOR.is_match(next)) {
                pending = Some(item(line)).filter(|name| !name.is_empty());
            } else {
                out.push(pending.map_or_else(|| skill(item(line), &[]), |name| skill(name, &[item(line)])));
            }
        } else if let Some(name) = pending.take() {
            out.push(skill(name, &parts));
        } else if headed {
            let first = parts.first().copied().unwrap_or_default();
            let (name, keyword) = first.split_once(' ').unwrap_or((first, ""));
            let keywords: Vec<_> = [keyword].into_iter().chain(parts.iter().skip(1).copied()).collect();
            out.push(skill(name, &keywords));
        } else {
            out.extend(parts.iter().map(|name| skill(name, &[])));
        }
    }
    out
}
