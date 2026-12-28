//! How the jobs fit Ada's resume, by the same rules as on the site.

use crate::jobs::kind_of;
use crate::people::adas_resume;
use crate::search::level_of;
use contract::{Field, Job, ResumeFacts};
use matching::{Matcher, Opening, facts_from};

pub(crate) fn adas_facts() -> ResumeFacts {
    facts_from(&adas_resume(), 2026)
}

fn field_of(title: &str) -> Option<Field> {
    Some(match kind_of(title) {
        "data" => Field::Data,
        "product" => Field::Product,
        "design" => Field::Design,
        "engineer" => Field::Software,
        _ => return None,
    })
}

/// What an invented job names besides its title.
fn skills_of(title: &str) -> Vec<String> {
    let title = title.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| title.contains(word));
    let skills: &[&str] = if says(&["backend", "platform", "go"]) {
        &["Go", "PostgreSQL", "Kubernetes", "AWS"]
    } else if says(&["data", "analytics", "machine"]) {
        &["Python", "SQL", "Airflow"]
    } else if says(&["frontend", "web"]) {
        &["TypeScript", "React", "CSS"]
    } else {
        &[]
    };
    skills.iter().map(|&skill| skill.into()).collect()
}

pub(crate) fn compare<'a>(resume: &ResumeFacts, jobs: impl IntoIterator<Item = &'a mut Job>) {
    let matcher = Matcher::new(resume);
    for job in jobs {
        let skills = skills_of(&job.title);
        job.fit = Some(matcher.compare(&Opening {
            title: &job.title,
            level: Some(level_of(&job.title)),
            field: field_of(&job.title),
            workplace: job.workplace,
            places: &job.locations,
            skills: &skills,
            ..Opening::default()
        }));
    }
}
