//! A version of the resume for one job. The AI names lines by their number and gives their new words, and this puts them
//! into the person's own resume. So it cannot reach an employer, a title or a date, and what it says too much about a
//! line costs that line's new words and not the whole version.

use std::collections::HashSet;

use contract::{
    ApiError, ListingId, NamedSchool, NumberedJob, NumberedLine, NumberedProject, NumberedResume, NumberedSkills,
    Place, ResumeDocument, ResumeToFit, Skill, TailoredState,
};
use resume::{changes_between, check_tailored, clean_text};
use rules::ai_tasks::{Fitted, FittedSkills};

use super::length;
use super::score::as_data;
use crate::people::Person;
use crate::{Result, Server, jobs, resumes};

pub async fn data(server: &Server, person: &Person, listing: &ListingId) -> Result<ResumeToFit> {
    let (resume, job) = tokio::try_join!(own_resume(server, person), jobs::read_job(server, person, listing))?;
    // Said before anything is spent on it. `propose` checks it again.
    if job.tailored_resume == Some(TailoredState::Approved) {
        let words = "You approved a resume for this job already. Delete that one first to make another.";
        return Err(ApiError::new(409, "already_approved", words).into());
    }
    Ok(ResumeToFit {
        resume: numbered(resume),
        job: as_data(job),
    })
}

pub async fn keep(server: &Server, person: &Person, listing: &ListingId, output: &Fitted) -> Result<()> {
    let resume = own_resume(server, person).await?;
    let tailored = fitted(&resume, output);
    if changes_between(&resume, &tailored).is_empty() {
        let words = "Your AI would send your resume to this job as it is.";
        return Err(ApiError::new(422, "nothing_to_change", words).into());
    }
    resumes::propose(server, person, listing, tailored).await.map(drop)
}

async fn own_resume(server: &Server, person: &Person) -> Result<ResumeDocument> {
    let resume = resumes::read_draft(server, person).await?.document;
    if resume.work.is_empty() && resume.education.is_empty() {
        let words = "There is no resume to start from yet. Add yours first.";
        return Err(ApiError::new(409, "no_resume", words).into());
    }
    Ok(resume)
}

/// Without the name and the ways to reach the person, which no AI needs for this.
fn numbered(resume: ResumeDocument) -> NumberedResume {
    let work = (1..).zip(resume.work).map(|(job, work)| NumberedJob {
        job,
        title: work.position,
        employer: work.name,
        from: work.start_date,
        to: work.end_date,
        lines: (1..)
            .zip(work.highlights)
            .map(|(line, text)| NumberedLine { line, text })
            .collect(),
    });
    let skills = (1..).zip(resume.skills).map(|(group, skill)| NumberedSkills {
        group,
        name: skill.name,
        keywords: skill.keywords,
    });
    let projects = (1..).zip(resume.projects).map(|(project, one)| NumberedProject {
        project,
        name: one.name,
        description: one.description,
    });
    let education = resume.education.into_iter().map(|school| NamedSchool {
        study_type: school.study_type,
        area: school.area,
        institution: school.institution,
    });
    NumberedResume {
        headline: resume.basics.label,
        summary: resume.basics.summary,
        work: work.collect(),
        skills: skills.collect(),
        projects: projects.collect(),
        education: education.collect(),
        certificates: resume.certificates.into_iter().map(|one| one.name).collect(),
        languages: resume.languages,
    }
}

/// The resume with what the answer may change in it. Where the answer chose nothing, everything stays.
pub fn fitted(resume: &ResumeDocument, output: &Fitted) -> ResumeDocument {
    let mut version = resume.clone();
    let headlines = resume.work.iter().map(|job| &job.position).chain(&resume.basics.label);
    if headlines.into_iter().any(|own| *own == output.headline) {
        version.basics.label = Some(output.headline.clone());
    }
    if let Some(summary) = new_words(&output.summary, 2000) {
        version.basics.summary = Some(summary);
    }
    // The person's own line behind each line of the version.
    let mut own_lines: Vec<Vec<&String>> = Vec::with_capacity(resume.work.len());
    for (number, (own, job)) in (1..).zip(resume.work.iter().zip(&mut version.work)) {
        let given = output.work.iter().find(|given| given.job == number);
        let given = given.map(|given| given.lines.as_slice()).unwrap_or_default();
        let lines = chosen(&own.highlights, given, |line| line.line);
        if lines.is_empty() {
            own_lines.push(own.highlights.iter().collect());
            continue;
        }
        job.highlights = lines
            .iter()
            .map(|(own, given)| new_words(&given.text, 1000).unwrap_or_else(|| (*own).clone()))
            .collect();
        own_lines.push(lines.into_iter().map(|(own, _)| own).collect());
    }
    let skills: Vec<_> = chosen(&resume.skills, &output.skills, |skills| skills.group)
        .into_iter()
        .filter_map(|(own, given)| chosen_of(own, given))
        .collect();
    if !skills.is_empty() {
        version.skills = skills;
    }
    let projects = chosen(&resume.projects, &output.projects, |project| *project);
    if !projects.is_empty() {
        version.projects = projects.into_iter().map(|(own, _)| own.clone()).collect();
    }
    without_invention(resume, version, &own_lines)
}

/// The entries an answer names by their number from 1, in its order. A number that is not there, or comes twice, is
/// passed over.
fn chosen<'a, Own, Given>(
    own: &'a [Own],
    given: &'a [Given],
    number_of: impl Fn(&Given) -> i64,
) -> Vec<(&'a Own, &'a Given)> {
    let mut seen = HashSet::new();
    let named = given.iter().filter_map(|one| {
        let at = usize::try_from(number_of(one)).ok()?.checked_sub(1)?;
        let entry = own.get(at)?;
        seen.insert(at).then_some((entry, one))
    });
    named.collect()
}

/// A group of skills with those of its own that the answer names, in the order of the answer. None when it names none.
fn chosen_of(own: &Skill, given: &FittedSkills) -> Option<Skill> {
    let wanted: Vec<_> = given
        .keywords
        .iter()
        .map(|keyword| clean_text(keyword).to_lowercase())
        .collect();
    let place = |keyword: &String| wanted.iter().position(|one| *one == keyword.to_lowercase());
    let mut keywords: Vec<_> = own
        .keywords
        .iter()
        .filter_map(|keyword| Some((place(keyword)?, keyword)))
        .collect();
    keywords.sort_by_key(|(place, _)| *place);
    (!keywords.is_empty()).then(|| Skill {
        name: own.name.clone(),
        keywords: keywords.into_iter().map(|(_, keyword)| keyword.clone()).collect(),
    })
}

/// None when there are none, or more than a resume may have there.
fn new_words(text: &str, most: usize) -> Option<String> {
    let words = clean_text(text);
    (!words.is_empty() && length(&words) <= most).then_some(words)
}

/// The person's own words wherever the new ones say more than the resume does.
fn without_invention(
    resume: &ResumeDocument,
    mut version: ResumeDocument,
    own_lines: &[Vec<&String>],
) -> ResumeDocument {
    let wrong = places_wrong(resume, &version);
    if wrong.is_empty() {
        return version;
    }
    if wrong.contains("basics.summary") {
        version.basics.summary.clone_from(&resume.basics.summary);
    }
    for (at, (job, own)) in version.work.iter_mut().zip(own_lines).enumerate() {
        for (line, (text, own)) in job.highlights.iter_mut().zip(own).enumerate() {
            if wrong.contains(&format!("work.{at}.highlights.{line}")) {
                text.clone_from(own);
            }
        }
    }
    // An own line that came back can be the one another new line was taken for. Such a job stays as it was.
    let still = places_wrong(resume, &version);
    for (at, (job, own)) in version.work.iter_mut().zip(&resume.work).enumerate() {
        let here = format!("work.{at}.");
        if still.iter().any(|place| place.starts_with(&here)) {
            job.clone_from(own);
        }
    }
    version
}

fn places_wrong(resume: &ResumeDocument, version: &ResumeDocument) -> HashSet<String> {
    let problems = check_tailored(resume, version).into_iter();
    problems
        .filter_map(|problem| match problem.at {
            Place::Path(path) => Some(path),
            Place::FieldId(_) => None,
        })
        .collect()
}
