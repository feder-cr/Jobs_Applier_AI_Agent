//! Sixty jobs that do not exist, at companies that do not exist.

use chrono::{DateTime, TimeDelta, Utc};
use contract::{Job, JobDetail, Score, TailoredState, Time, Workplace};
use rules::links::encoded;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Data {
    companies: HashMap<String, Company>,
    work: HashMap<String, Work>,
    jobs: Vec<Row>,
}

#[derive(Deserialize)]
struct Company {
    about: String,
    /// A drawing of nothing real. The companies without one show with their letters, as many do.
    logo: Option<String>,
}

#[derive(Deserialize)]
struct Work {
    about: String,
    does: Vec<String>,
    asks: Vec<String>,
}

/// Title, company, place, workplace, salary, how many hours ago, and what Ada's AI thinks of it.
#[derive(Deserialize)]
struct Row(String, String, String, Workplace, Option<String>, i64, Option<Score>);

pub(crate) fn kind_of(title: &str) -> &'static str {
    let title = title.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| title.contains(word));
    if says(&["data", "analytics", "machine"]) {
        "data"
    } else if says(&["product manager"]) {
        "product"
    } else if says(&["designer"]) {
        "design"
    } else if says(&["engineer", "writer"]) && !says(&["support"]) {
        "engineer"
    } else {
        "operations"
    }
}

fn describe(company: &Company, work: &Work) -> String {
    let list = |lines: &[String]| {
        let lines: Vec<_> = lines.iter().map(|line| format!("- {line}")).collect();
        lines.join("\n")
    };
    [
        &company.about,
        &work.about,
        "What you will do",
        &list(&work.does),
        "What we look for",
        &list(&work.asks),
        "What you get",
        "- 30 days of vacation, and people who take them\n- A budget for the desk and chair you want at home",
        "The process is one call, one piece of paid work and one day with the team. You hear from us within a week each \
         time.",
    ]
    .join("\n\n")
}

fn slug(company: &str) -> String {
    let words = company.split(|one: char| !one.is_ascii_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join("-").to_lowercase()
}

pub(crate) fn invented_jobs(now: DateTime<Utc>) -> Vec<JobDetail> {
    let data: Data = serde_json::from_str(include_str!("jobs.json")).expect("the invented jobs are written as Data is");
    let jobs = data.jobs.into_iter().enumerate();
    let jobs = jobs.map(
        |(at, Row(title, company, place, workplace, salary, hours_ago, score))| {
            let known = &data.companies[&company];
            let logo = known.logo.as_ref().map(|drawn| {
                let whole = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">{drawn}</svg>"#);
                format!("data:image/svg+xml,{}", encoded(&whole))
            });
            let mut locations = vec![place];
            if at == 3 {
                locations.extend(["Berlin, Germany".into(), "Amsterdam, Netherlands".into()]);
            }
            JobDetail {
                description: (at != 15).then(|| describe(known, &data.work[kind_of(&title)])),
                tailored_resume: match at {
                    1 => Some(TailoredState::Approved),
                    4 => Some(TailoredState::Proposed),
                    _ => None,
                },
                job: Job {
                    listing_id: format!("lst_{:03}", at + 1).into(),
                    url: format!("https://careers.{}.example/jobs/{}", slug(&company), 1000 + at),
                    title,
                    company,
                    logo,
                    locations,
                    workplace: Some(workplace),
                    employment: Some(if at % 17 == 13 { "Contract" } else { "Full-time" }.into()),
                    salary,
                    posted_at: Some(Time::from(now - TimeDelta::hours(hours_ago))),
                    application: None,
                    score,
                    fit: None,
                },
            }
        },
    );
    jobs.collect()
}

/// What Ada's AI thinks of a job for her, who builds backends.
pub(crate) fn invented_score(title: &str) -> Score {
    let title = title.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| title.contains(word));
    let (value, reason) = if says(&["backend", "platform", "python", "go "]) || title.ends_with("go") {
        (
            4,
            "Your services in Python and Go are what this team runs. It also asks for Kubernetes.",
        )
    } else if says(&["engineer", "developer"]) {
        (
            3,
            "You know the engineering side. The field this job is about is not in your resume.",
        )
    } else {
        (1, "This is another profession than the one your resume shows.")
    };
    Score {
        value,
        reason: reason.into(),
    }
}
