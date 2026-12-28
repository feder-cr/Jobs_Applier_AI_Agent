//! What the commands print for a person to read. A program reads `--json`.

use crate::forms::{Reviewed, bare, words};
use crate::profile;
use crate::screen::Page;
use crate::store::SentBefore;
use crate::wording::{NO_ADDRESS, day, left_words, sent_word, story, when};
use contract::{
    Account, ApplicationDetail, ApplicationPage, Choice, Job, JobDetail, JobMatch, MessageDetail, MessagePage, Profile,
    Score,
};
use rules::words::number;

const DRAFTS: &str = "Some companies' sites save a draft while you review it. Nothing is submitted until you approve.";

pub fn account(page: Page, item: &Account) -> String {
    let left = &item.applications_left;
    let missing: Vec<&str> = item.ready.missing.iter().map(|part| part.as_str()).collect();
    page.pairs(&[
        ("Signed in as", item.email.clone()),
        (
            "Applications",
            format!(
                "{}: {} free, {} from packs",
                left_words(left.total),
                number(left.free),
                number(left.paid)
            ),
        ),
        (
            "Ready to apply",
            if missing.is_empty() {
                "yes".into()
            } else {
                format!("not yet, still needed: {}", missing.join(", "))
            },
        ),
    ])
}

/// Each line with the name `--set` takes.
pub fn profile(page: Page, item: &Profile) -> String {
    let resume = item.resume.as_ref().map_or("none yet", |resume| &resume.file_name);
    let mail = item.mail.address.as_deref().unwrap_or(NO_ADDRESS);
    format!(
        "{}\n\n{}",
        page.pairs(&profile::lines(item)),
        page.pairs(&[("resume", resume.into()), ("mail", mail.into())])
    )
}

pub fn jobs(page: Page, jobs: &[Job], sent_before: &SentBefore) -> Vec<String> {
    let rows = jobs.iter().map(|job| {
        let status = match &job.application {
            Some(application) => application.status.as_str(),
            None if sent_before.has(&job.url) => "submitted",
            None => "",
        };
        [
            job.listing_id.to_string(),
            job.title.clone(),
            job.company.clone(),
            job.locations.join(", "),
            job.posted_at.as_ref().map(day).unwrap_or_default(),
            sent_word(status).into(),
            fit_of(job).map(|value| format!("{value}/5")).unwrap_or_default(),
        ]
    });
    let heads = ["ID", "Title", "Company", "Where", "Posted", "Application", "Fit"];
    page.table(heads, rows.collect())
}

/// Their own AI has read the job and knows better than the rules.
fn fit_of(job: &Job) -> Option<u8> {
    let score = job.score.as_ref().map(|score| score.value);
    score.or_else(|| job.fit.as_ref().map(|fit| fit.value))
}

/// How well it fits, who says so, and what speaks for it.
fn why_it_fits(job: &Job) -> Vec<String> {
    if let Some(Score { value, reason }) = &job.score {
        return vec![format!("Fits {value} of 5, says your AI: {reason}")];
    }
    let Some(JobMatch {
        value,
        reason,
        has,
        lacks,
    }) = &job.fit
    else {
        return Vec::new();
    };
    let mut lines = vec![format!("Fits {value} of 5, by plain rules: {reason}")];
    for (words, skills) in [("In your resume", has), ("Not in your resume", lacks)] {
        if !skills.is_empty() {
            lines.push(format!("{words}: {}", skills.join(", ")));
        }
    }
    lines
}

pub fn job(page: Page, JobDetail { job, description, .. }: &JobDetail) -> String {
    let places = job.locations.join(", ");
    let posted = job.posted_at.as_ref().map(|at| format!("posted {}", day(at)));
    let facts = [
        Some(job.company.as_str()),
        Some(&places),
        job.workplace.map(|workplace| workplace.as_str()),
        job.employment.as_deref(),
        job.salary.as_deref(),
        posted.as_deref(),
    ];
    let mut lines = vec![page.bold(&job.title), with_dots(facts), job.url.clone()];
    if let Some(application) = &job.application {
        let how = sent_word(application.status.as_str());
        lines.push(format!("Application {}: {how}", application.application_id));
    }
    lines.extend(why_it_fits(job));
    let description = description.as_deref().filter(|text| !text.is_empty());
    lines.push(format!(
        "\n{}",
        description.unwrap_or("This posting has no description.")
    ));
    lines.join("\n")
}

/// The facts there are, in one line.
fn with_dots<'a>(facts: impl IntoIterator<Item = Option<&'a str>>) -> String {
    let there: Vec<&str> = facts.into_iter().flatten().filter(|fact| !fact.is_empty()).collect();
    there.join(" · ")
}

fn labels(choices: &[Choice]) -> String {
    let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
    labels.join(", ")
}

pub fn applications(page: Page, list: &ApplicationPage) -> Vec<String> {
    let rows = list.applications.iter().map(|item| {
        [
            item.application_id.to_string(),
            sent_word(item.status.as_str()).into(),
            item.company.clone().unwrap_or_default(),
            item.title.clone().unwrap_or_default(),
            when(item.sent_at.as_ref().unwrap_or(&item.created_at)),
        ]
    });
    page.table(["ID", "Status", "Company", "Title", "When"], rows.collect())
}

pub fn application(page: Page, detail: &ApplicationDetail) -> String {
    let item = &detail.application;
    let filled = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
    let title = filled(&item.title).unwrap_or_else(|| "Application".into());
    let company = filled(&item.company).or_else(|| item.url.clone()).unwrap_or_default();
    let mut lines = vec![page.bold(&format!("{title} · {company}"))];
    lines.extend(story(detail));
    for question in &detail.questions {
        lines.push(format!(
            "\n{}  {}",
            question.label,
            page.dim(question.question_id.as_str())
        ));
        if let Some(choices) = question.choices.as_ref().filter(|choices| !choices.is_empty()) {
            lines.push(format!("  One of: {}", labels(choices)));
        }
    }
    for answer in &detail.answers {
        let value = if answer.value.is_empty() { "-" } else { &answer.value };
        lines.push(format!("\n{}\n{value}", page.dim(&answer.label)));
    }
    lines.join("\n")
}

/// The whole form, as it would be sent now: each field with the id `--set` takes.
pub fn form(page: Page, form: &Reviewed) -> String {
    let sheet = &form.sheet;
    let with_it = &form.sent_with_it;
    let fitted = if with_it.tailored { " (made for this job)" } else { "" };
    let resume = format!("{}{fitted}", with_it.resume_file_name);
    let along = [&with_it.name, &with_it.email, &with_it.phone, &with_it.place, &resume];
    let mut lines = vec![
        page.bold(&format!("{} · {}", form.title, sheet.company)),
        format!("Goes with it: {}", with_dots(along.map(|part| Some(part.as_str())))),
    ];
    let mut section = &None;
    for field in &sheet.fields {
        if field.section != *section {
            section = &field.section;
            lines.push(page.bold(&format!("\n{}", section.as_deref().unwrap_or("None"))));
        }
        let star = if field.required { "*" } else { " " };
        lines.push(format!(
            "{star} {}  {}",
            bare(&field.label),
            page.dim(field.field_id.as_str())
        ));
        let is_open = sheet.is_open(field);
        let value = match sheet.words(field) {
            said if !said.is_empty() => said.replace('\n', "\n    "),
            _ if is_open => "needs an answer".into(),
            _ => "empty".into(),
        };
        let is_changed = sheet.is_changed(field);
        lines.push(format!("    {value}{}", if is_changed { "  (changed)" } else { "" }));
        if let Some(options) = field.options.as_ref().filter(|options| is_open && !options.is_empty()) {
            lines.push(format!("    One of: {}", labels(options)));
        }
        if let Some(draft) = field.draft.as_ref().filter(|_| !is_changed) {
            let said = words(field, Some(&draft.value));
            lines.push(format!("    Your AI suggests: {said}  ({})", draft.basis));
        }
        lines.extend(
            field
                .links
                .iter()
                .map(|link| format!("    {}  {}", link.label, link.url)),
        );
    }
    lines.push(format!("\n{DRAFTS}"));
    lines.push(format!(
        "Form {}, waits until {}",
        form.review_id,
        day(&form.expires_at)
    ));
    lines.join("\n")
}

pub fn messages(page: Page, list: &MessagePage) -> Vec<String> {
    let rows = list.messages.iter().map(|item| {
        let first = |one: &Option<String>, other: &Option<String>| {
            let one = one.clone().filter(|text| !text.is_empty());
            one.or_else(|| other.clone()).unwrap_or_default()
        };
        [
            item.message_id.to_string(),
            when(&item.received_at),
            first(&item.from_name, &Some(item.from.clone())),
            first(&item.subject, &item.preview),
        ]
    });
    page.table(["ID", "When", "From", "Subject"], rows.collect())
}

pub fn message(MessageDetail { message, text, .. }: &MessageDetail) -> String {
    let subject = message.subject.as_deref().filter(|subject| !subject.is_empty());
    format!(
        "{}\n{} <{}>\n\n{text}",
        subject.unwrap_or("No subject"),
        message.from_name.as_deref().unwrap_or_default(),
        message.from
    )
}
