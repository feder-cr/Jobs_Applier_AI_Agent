//! The three forms the invented companies have.

use contract::{AnswerDraft, Choice, FieldValue, JobDetail, Profile, ReviewField, TailoredState, WebLink};

/// Which form a company has, and how far it is.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Form {
    pub shape: Shape,
    /// The person's AI has proposed answers.
    pub drafts: bool,
    /// The company added a question while the person was reading.
    pub changed: bool,
    /// Every question has its answer.
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum Shape {
    /// With what the person did before, and a question that takes some thought.
    #[default]
    Long,
    Short,
    /// With a letter, a list to tick, and boxes for consent.
    Consent,
}

const YOU: &str = "Your details";
const FILES: &str = "Resume and letter";
const LINKS: &str = "Links";
const PAST: &str = "Experience";
const QUESTIONS: &str = "Questions from the company";
const LAST: &str = "Before you send";

fn field(id: &str, section: &str, label: &str, kind: &str) -> ReviewField {
    ReviewField {
        field_id: id.into(),
        section: Some(section.into()),
        label: label.into(),
        kind: kind.into(),
        value: None,
        shown: None,
        options: None,
        required: true,
        editable: true,
        needs_answer: false,
        file_name: None,
        removable: false,
        links: vec![],
        draft: None,
    }
}

fn text(words: impl Into<String>) -> Option<FieldValue> {
    Some(FieldValue::Text(words.into()))
}

fn options(labels: &[&str]) -> Option<Vec<Choice>> {
    let choice = |(label, number): (&&str, usize)| Choice {
        label: (*label).into(),
        value: number.to_string(),
    };
    Some(labels.iter().zip(1..).map(choice).collect())
}

fn draft(value: &str, basis: &str) -> AnswerDraft {
    AnswerDraft {
        value: FieldValue::Text(value.into()),
        basis: basis.into(),
    }
}

/// The name of the PDF that goes with an application for a job.
pub(crate) fn file_name_for(job: &JobDetail, profile: &Profile) -> String {
    if job.tailored_resume == Some(TailoredState::Approved) {
        return "Ada-Rossi-Halcyon-Labs.pdf".into();
    }
    let uploaded = profile.resume.as_ref().map(|resume| resume.file_name.clone());
    uploaded.unwrap_or_else(|| "resume.pdf".into())
}

pub(crate) fn invented_form(job: &JobDetail, profile: &Profile, form: Form) -> Vec<ReviewField> {
    let mut fields = you(profile);
    match form.shape {
        Shape::Long => long(&mut fields, job, profile, form),
        Shape::Short => short(&mut fields, job, profile, form),
        Shape::Consent => consent(&mut fields, job, profile, form),
    }
    fields
}

fn you(profile: &Profile) -> Vec<ReviewField> {
    let details = &profile.details;
    let email = profile.mail.address.as_ref().unwrap_or(&details.email);
    vec![
        ReviewField {
            value: text(&details.first_name),
            ..field("first_name", YOU, "First name", "text")
        },
        ReviewField {
            value: text(&details.last_name),
            ..field("last_name", YOU, "Last name", "text")
        },
        ReviewField {
            value: text(email),
            editable: false,
            ..field("email", YOU, "Email", "email")
        },
        ReviewField {
            value: text(&details.phone),
            ..field("phone", YOU, "Phone", "phone")
        },
    ]
}

fn long(fields: &mut Vec<ReviewField>, job: &JobDetail, profile: &Profile, form: Form) {
    let details = &profile.details;
    let past = |id, company, words| ReviewField {
        value: text(words),
        editable: false,
        ..field(id, PAST, company, "display")
    };
    fields.extend([
        ReviewField {
            value: text(details.city.as_deref().unwrap_or("Berlin")),
            required: false,
            ..field("city", YOU, "City", "typeahead")
        },
        resume(job, profile),
        linkedin(profile),
        ReviewField {
            value: details.github.clone().map(FieldValue::Text),
            required: false,
            ..field("github", LINKS, "GitHub", "url")
        },
        past(
            "work_1",
            "Marlin Freight",
            "Backend Engineer, March 2023 to today. Rates and booking services in Python and PostgreSQL.",
        ),
        past(
            "work_2",
            "Tidepool Software",
            "Software Engineer, June 2020 to February 2023. Scheduling for small ports, in Go.",
        ),
    ]);
    fields.extend(permits(form));
    let why = format!("Why do you want to work at {}?", job.job.company);
    let written = "I have spent six years on software for freight, and I want to stay close to things that move.";
    let proposed = draft(
        "Your team keeps a physical system running with software, which is what I did at Marlin Freight for three \
         years. I would like to do that again, on a problem where being an hour late costs someone money.",
        "Your work at Marlin Freight, and the first paragraph of the job",
    );
    fields.extend([
        ReviewField {
            draft: form.drafts.then_some(proposed),
            ..question("q_why", &why, "textarea", written, form)
        },
        notice(form),
        ReviewField {
            value: text("3"),
            shown: Some("A job board".into()),
            options: options(&[
                "A friend",
                "Someone at the company",
                "A job board",
                "Social media",
                "An event",
            ]),
            required: false,
            ..field(
                "q_heard",
                QUESTIONS,
                "How did you hear about this job?",
                "single_select",
            )
        },
    ]);
}

fn short(fields: &mut Vec<ReviewField>, job: &JobDetail, profile: &Profile, form: Form) {
    fields.extend([resume(job, profile), linkedin(profile)]);
    fields.extend(permits(form));
    fields.push(notice(form));
}

fn consent(fields: &mut Vec<ReviewField>, job: &JobDetail, profile: &Profile, form: Form) {
    let used = ["1", "2", "5"].map(String::from);
    fields.extend([
        ReviewField {
            value: text("8"),
            shown: Some("Germany".into()),
            options: options(&[
                "Austria",
                "Belgium",
                "Czechia",
                "Denmark",
                "Estonia",
                "Finland",
                "France",
                "Germany",
                "Ireland",
                "Italy",
                "Netherlands",
                "Norway",
                "Poland",
                "Portugal",
                "Spain",
                "Sweden",
                "Switzerland",
                "United Kingdom",
            ]),
            ..field("country", YOU, "Country you live in", "single_select")
        },
        resume(job, profile),
        ReviewField {
            file_name: Some("Ada-Rossi-letter.pdf".into()),
            required: false,
            editable: false,
            removable: true,
            ..field("letter", FILES, "Cover letter", "cover_letter")
        },
        ReviewField {
            value: Some(FieldValue::List(used.into())),
            shown: Some("Python, Go, PostgreSQL".into()),
            options: options(&[
                "Python",
                "Go",
                "Rust",
                "Java",
                "PostgreSQL",
                "MySQL",
                "Kafka",
                "Kubernetes",
                "Terraform",
            ]),
            required: false,
            ..field(
                "q_langs",
                QUESTIONS,
                "Which of these have you used at work?",
                "multi_select",
            )
        },
    ]);
    fields.extend(permits(form));
    let databases = "Which databases have you run in production?";
    let proposed = draft(
        "PostgreSQL",
        "Your resume says: “Rates and booking services in Python and PostgreSQL”",
    );
    let salary = "What salary are you looking for, in euros a year?";
    fields.extend([
        ReviewField {
            draft: form.drafts.then_some(proposed),
            ..question("q_databases", databases, "text", "PostgreSQL", form)
        },
        question("q_start", "When could you start?", "date", "2027-02-01", form),
        question("q_salary", salary, "text", "88000", form),
        ReviewField {
            value: Some(FieldValue::Flag(true)),
            links: vec![WebLink {
                label: "Privacy notice for applicants".into(),
                url: "https://careers.example.com/privacy".into(),
            }],
            ..field(
                "privacy",
                LAST,
                "I have read the privacy notice for applicants.",
                "checkbox",
            )
        },
        ReviewField {
            value: Some(FieldValue::Flag(false)),
            required: false,
            ..field(
                "pool",
                LAST,
                "Keep my application for other jobs for 12 months.",
                "checkbox",
            )
        },
    ]);
}

fn resume(job: &JobDetail, profile: &Profile) -> ReviewField {
    ReviewField {
        file_name: Some(file_name_for(job, profile)),
        editable: false,
        ..field("resume", FILES, "Resume", "file")
    }
}

fn linkedin(profile: &Profile) -> ReviewField {
    ReviewField {
        value: profile.details.linkedin.clone().map(FieldValue::Text),
        required: false,
        ..field("linkedin", LINKS, "LinkedIn profile", "url")
    }
}

/// One that is open until the form is complete.
fn question(id: &str, label: &str, kind: &str, answer: &str, form: Form) -> ReviewField {
    ReviewField {
        needs_answer: !form.complete,
        value: form.complete.then(|| FieldValue::Text(answer.into())),
        ..field(id, QUESTIONS, label, kind)
    }
}

fn permits(form: Form) -> impl Iterator<Item = ReviewField> {
    let yes_no = || {
        let choice = |label: &str, value: &str| Choice {
            label: label.into(),
            value: value.into(),
        };
        Some(vec![choice("Yes", "1"), choice("No", "0")])
    };
    let answered = |id, label, value: &str, shown: &str| ReviewField {
        value: text(value),
        shown: Some(shown.into()),
        options: yes_no(),
        ..field(id, QUESTIONS, label, "radio")
    };
    let permit = "Are you legally authorized to work in Germany?";
    let sponsor = "Will you now or in the future need sponsorship for a work permit?";
    let on_call = ReviewField {
        needs_answer: true,
        ..field(
            "q_oncall",
            QUESTIONS,
            "This role is on call one week in six. Does that work for you?",
            "boolean",
        )
    };
    [
        answered("q_permit", permit, "1", "Yes"),
        answered("q_sponsor", sponsor, "0", "No"),
    ]
    .into_iter()
    .chain(form.changed.then_some(on_call))
}

fn notice(form: Form) -> ReviewField {
    ReviewField {
        shown: form.complete.then(|| "One month".into()),
        options: options(&[
            "I can start now",
            "One month",
            "Two months",
            "Three months",
            "More than three months",
        ]),
        ..question("q_notice", "What is your notice period?", "single_select", "2", form)
    }
}
