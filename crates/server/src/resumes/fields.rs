//! What a resume says in fields. It goes with the application beside the PDF.

use std::collections::HashSet;

use contract::ResumeDocument;
use resume::link_to;
use sqlx::PgExecutor;
use url::Url;

use super::draft::{InUse, document_in_use};
use crate::people::Person;
use crate::service::{Candidate, CandidateLinks, EducationEntry, Nullable, WorkHistoryEntry};
use crate::{Result, Server};

/// The longest texts the service takes: about a job, about a school, and a description.
const LONGEST_OF_A_JOB: usize = 200;
const LONGEST_OF_A_SCHOOL: usize = 300;
const LONGEST_DESCRIPTION: usize = 3000;

/// Writes into the application what the resume in use says in fields: work, education, skills and links. Only what the
/// person wrote here or has checked. A link that is there already stays. Read in the transaction that takes the file, both
/// are of the same resume.
pub async fn structured_for(
    server: &Server,
    on: impl PgExecutor<'_>,
    person: &Person,
    candidate: &mut Candidate,
) -> Result<()> {
    if let Some(InUse::Written(document) | InUse::Checked(document)) = document_in_use(server, on, person).await? {
        fill_in(&document, candidate);
    }
    Ok(())
}

pub(super) fn fill_in(document: &ResumeDocument, candidate: &mut Candidate) {
    candidate.work_history = Some(work_of(document));
    candidate.education = Some(education_of(document));
    candidate.skills = Some(skills_of(document));
    let CandidateLinks {
        linkedin,
        github,
        website,
        ..
    } = candidate.links.get_or_insert_default();
    let on = |home| {
        let links = document
            .basics
            .profiles
            .iter()
            .filter_map(|profile| link_to(&profile.url));
        links.into_iter().find(|link| is_on(link, home)).map(Into::into)
    };
    *linkedin = linkedin.take().or_else(|| on("linkedin.com"));
    *github = github.take().or_else(|| on("github.com"));
    let own = || document.basics.url.as_deref().and_then(link_to).map(Into::into);
    *website = website.take().or_else(own);
}

fn is_on(link: &str, home: &str) -> bool {
    let url = Url::parse(link).ok();
    let before = url.as_ref().and_then(|url| url.host_str()?.strip_suffix(home));
    before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

/// The service takes a month and no year alone. A month nobody named is not made up: the date is left out.
fn month_of(date: &Option<String>) -> Option<String> {
    date.clone().filter(|date| date.len() == "2022-03".len())
}

/// As the templates print it: a start without an end is "Present".
fn goes_on(start: &Option<String>, end: &Option<String>) -> bool {
    start.is_some() && end.is_none()
}

fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The beginning of a text, as much as the service takes.
fn cut(text: &str, longest: usize) -> String {
    let mut left = longest;
    let fits = |one: &char| left.checked_sub(one.len_utf16()).inspect(|now| left = *now).is_some();
    text.chars().take_while(fits).collect()
}

fn work_of(document: &ResumeDocument) -> Vec<WorkHistoryEntry> {
    let told = document.work.iter();
    let told = told.filter(|job| !job.name.is_empty() && !job.position.is_empty());
    told.take(20)
        .map(|job| WorkHistoryEntry {
            employer: Some(cut(&job.name, LONGEST_OF_A_JOB)),
            title: Some(cut(&job.position, LONGEST_OF_A_JOB)),
            location: job
                .location
                .as_deref()
                .filter(|place| !place.is_empty())
                .map(|place| cut(place, LONGEST_OF_A_JOB)),
            start: month_of(&job.start_date),
            end: if goes_on(&job.start_date, &job.end_date) {
                Nullable::Null
            } else {
                month_of(&job.end_date).map_or(Nullable::Absent, Nullable::Value)
            },
            description: (!job.highlights.is_empty()).then(|| describe(&job.highlights)),
        })
        .collect()
}

/// Whole lines, as many as fit.
fn describe(highlights: &[String]) -> String {
    let mut text = String::new();
    for line in highlights {
        if length(&text) + length(line) + 1 > LONGEST_DESCRIPTION {
            break;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text += line;
    }
    text
}

fn education_of(document: &ResumeDocument) -> Vec<EducationEntry> {
    let said = |text: &Option<String>| {
        let said = text.as_deref().filter(|text| !text.is_empty())?;
        Some(cut(said, LONGEST_OF_A_SCHOOL))
    };
    let told = document
        .education
        .iter()
        .filter(|school| !school.institution.is_empty());
    told.filter_map(|school| {
        let (degree, field) = match (said(&school.study_type), said(&school.area)) {
            (Some(degree), field) => (degree, field),
            (None, field) => (field?, None),
        };
        Some(EducationEntry {
            school: cut(&school.institution, LONGEST_OF_A_SCHOOL),
            degree,
            field,
            start: month_of(&school.start_date),
            end: month_of(&school.end_date),
            current: goes_on(&school.start_date, &school.end_date).then_some(true),
        })
    })
    .take(10)
    .collect()
}

fn skills_of(document: &ResumeDocument) -> Vec<String> {
    let mut seen = HashSet::new();
    let all = document.skills.iter().flat_map(|group| &group.keywords);
    all.filter(|skill| (1..=100).contains(&length(skill)) && seen.insert(*skill))
        .take(100)
        .cloned()
        .collect()
}
