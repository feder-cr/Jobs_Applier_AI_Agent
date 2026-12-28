//! Answers to an employer's open questions, taken from the resume and the details and from nowhere else. What an AI may
//! not answer for a person is decided here, by what the question says, and not left to the AI.

use std::sync::LazyLock;

use contract::{
    ApiError, Application, ApplicationId, AskedQuestion, Details, FieldValue, NamedJob, ProposedAnswer,
    QuestionsToAnswer, ReviewField, Words, WorkAuthorization,
};
use regex::Regex;
use rules::ai_tasks::{DraftedAnswer, Drafts, Source};
use store::text::clean_line;
use unicode_normalization::UnicodeNormalization;

use super::drafts::{check_drafts, keep_drafts, takes_draft};
use super::length;
use super::score::resume_of;
use crate::jobs::{countries_in, country_name};
use crate::people::{Person, read_profile};
use crate::{Result, Server, applications};

const MOST_OPTIONS: usize = 300;
const LONGEST_QUOTE: usize = 300;

/// Who someone is, and what they want to be paid. A form's own words for these come in a few languages.
const NEVER: &str = concat!(
    r"gender|\bsex\b|sexual|pronoun|transgender|lgbt|geschlecht|g[eé]nero|\bgenre\b|orientation|\b(fe)?male\b",
    r"|\brace\b|racial|ethnic|hispanic|latin[oax]|indigenous|aboriginal|na[ct]ionali[td]|staatsangeh|\bcaste\b|tribal",
    r"|religio|konfession|veteran|military|armed forces|disabilit|disabled|behinderung|handicap|discapacidad",
    r"|medical (condition|history)|\bhealth\b|pregnan|vaccin|\bdrugs?\b|allerg|illness|disease|smok(e|ing)|tobacco",
    r"|\bage\b|âge\b|\bedad\b|\balter\b|how old|date of birth|birth ?da|geburt|naissance|nacimiento",
    r"|marital|married|familienstand|children|are you a parent|carer|caregiver|trade union|labou?r union",
    r"|which generation|native language|mother tongue|criminal|convict|felon|misdemeanou?r|arrested|background check",
    r"|salary|compensation|\bpay\b|\bwage|hourly rate|day rate|remuneration|gehalt|salaire|salario|\bctc\b",
    r"|financial expectation|annual (figure|amount)|expected (income|earnings)",
    r"|self[- ]identif|equal (employment )?opportunity|\beeo\b|demographic|diversity",
);
/// Only the person's own word counts, which is in their details for each country they gave it for.
const RIGHT_TO_WORK: &str = concat!(
    r"authori[sz]|visa|sponsor|work permit|right to (live|work)",
    r"|(eligible|allowed|permitted|entitled) to (live|work)|legally",
    r"|citizen|immigration|green card|arbeitserlaubnis|aufenthalt|permis de travail|permiso de trabajo",
);
/// A short list of choices can say what the question itself does not: "Please select", with "Male" and "Female".
const SHORT_LIST: usize = 12;

/// Whether one of these words is there. Where a word ends is a question of the plain letters alone: "Âge" ends in one and
/// begins with none.
fn speaks_of(words: &'static str) -> Regex {
    let words = words.replace(r"\b", r"(?-u:\b)");
    Regex::new(&format!("(?i){words}")).expect("this is a pattern")
}

/// The open questions of an application that an AI may answer for this person, and what the person said that can.
struct Open {
    application: Application,
    questions: Vec<ReviewField>,
    resume: String,
    details: Details,
}

impl Open {
    async fn read(server: &Server, person: &Person, application: &ApplicationId) -> Result<Self> {
        let (review, resume, profile) = tokio::try_join!(
            applications::read_review(server, person, application),
            resume_of(server, person),
            read_profile(server, person),
        )?;
        let (mut questions, details) = (review.fields, profile.details);
        questions.retain(|field| is_askable(field, &details.work_authorizations));
        Ok(Self {
            application: review.application,
            questions,
            resume,
            details,
        })
    }

    /// The answer with what it is based on, when the words it quotes are there and may answer this question.
    fn based(&self, answer: DraftedAnswer) -> Option<ProposedAnswer> {
        let mut questions = self.questions.iter();
        let question = questions.find(|question| question.field_id == answer.field_id)?;
        let words = clean_line(&answer.quote);
        let (whose, lines) = match answer.from {
            Source::Resume => ("resume says", vec![self.resume.clone()]),
            Source::Details => ("details say", in_lines(&self.details)),
        };
        let source = lines.into_iter().find(|line| contains(line, &words))?;
        if asks_right_to_work(question) {
            let mut rights = self.details.work_authorizations.iter();
            let right = rights.find(|right| in_words(right) == source)?;
            countries_in(&question.label).get(right.country.as_str())?;
        }
        Some(ProposedAnswer {
            field_id: answer.field_id,
            value: Words::Several(answer.value),
            basis: format!("Your {whose}: “{words}”"),
        })
    }
}

pub async fn data(server: &Server, person: &Person, application: &ApplicationId) -> Result<QuestionsToAnswer> {
    let open = Open::read(server, person, application).await?;
    if open.questions.is_empty() {
        let words = "The questions still open here are for you to answer.";
        return Err(ApiError::new(422, "nothing_to_answer", words).into());
    }
    let questions = open.questions.into_iter().map(|field| AskedQuestion {
        field_id: field.field_id,
        section: field.section,
        question: field.label,
        kind: field.kind,
        options: field.options,
    });
    Ok(QuestionsToAnswer {
        resume: open.resume,
        details: in_lines(&open.details),
        job: NamedJob {
            title: open.application.title,
            company: open.application.company,
        },
        questions: questions.collect(),
    })
}

pub async fn keep(server: &Server, person: &Person, application: &ApplicationId, drafts: Drafts) -> Result<()> {
    let open = Open::read(server, person, application).await?;
    let proposed = drafts.answers.into_iter().filter_map(|answer| open.based(answer));
    let (good, _) = check_drafts(&open.questions, proposed.collect());
    if good.is_empty() {
        let words = "Your resume and your details do not answer the questions still open here.";
        return Err(ApiError::new(422, "nothing_to_answer", words).into());
    }
    let application = &open.application.application_id;
    keep_drafts(server, person, application, good).await.map(drop)
}

/// Whether it is open, and an AI may answer it for this person.
pub fn is_askable(field: &ReviewField, work_authorizations: &[WorkAuthorization]) -> bool {
    static NOBODY_ELSES: LazyLock<Regex> = LazyLock::new(|| speaks_of(NEVER));
    let empty = match &field.value {
        None => true,
        Some(FieldValue::Text(text)) => text.is_empty(),
        Some(FieldValue::List(texts)) => texts.is_empty(),
        Some(FieldValue::Number(_) | FieldValue::Flag(_)) => false,
    };
    if !(field.needs_answer || empty)
        || !takes_draft(field)
        || field
            .options
            .as_ref()
            .is_some_and(|options| options.len() > MOST_OPTIONS)
        || NOBODY_ELSES.is_match(&all_words(field))
    {
        return false;
    }
    if !asks_right_to_work(field) {
        return true;
    }
    let named = countries_in(&field.label);
    let mut said_for = work_authorizations.iter().map(|right| right.country.as_str());
    said_for.any(|country| named.contains(country))
}

fn asks_right_to_work(field: &ReviewField) -> bool {
    static ABOUT_IT: LazyLock<Regex> = LazyLock::new(|| speaks_of(RIGHT_TO_WORK));
    ABOUT_IT.is_match(&all_words(field))
}

fn all_words(field: &ReviewField) -> String {
    let short = field.options.as_deref().filter(|options| options.len() <= SHORT_LIST);
    let choices = short.unwrap_or_default().iter().map(|choice| choice.label.as_str());
    let asked = [field.section.as_deref().unwrap_or_default(), &field.label];
    asked.into_iter().chain(choices).collect::<Vec<_>>().join("\n")
}

fn in_lines(details: &Details) -> Vec<String> {
    let name = format!("{} {}", details.first_name, details.last_name);
    let said = [
        ("Name", Some(name.trim())),
        ("Email", Some(details.email.as_str())),
        ("Phone", Some(details.phone.as_str())),
        ("Street", details.street.as_deref()),
        ("City", details.city.as_deref()),
        ("State or region", details.state.as_deref()),
        ("Postal code", Some(details.postal_code.as_str())),
        ("Country", country_name(&details.country)),
        ("LinkedIn", details.linkedin.as_deref()),
        ("GitHub", details.github.as_deref()),
        ("Website", details.website.as_deref()),
    ];
    let said = said.into_iter().filter_map(|(name, value)| {
        let value = value.filter(|value| !value.is_empty())?;
        Some(format!("{name}: {value}"))
    });
    said.chain(details.work_authorizations.iter().map(in_words)).collect()
}

fn in_words(right: &WorkAuthorization) -> String {
    let country = country_name(&right.country).unwrap_or(&right.country);
    let allowed = if right.authorized { "yes" } else { "no" };
    let sponsorship = if right.needs_sponsorship {
        "needs sponsorship there"
    } else {
        "needs no sponsorship there"
    };
    format!("Allowed to work in {country}: {allowed}, {sponsorship}")
}

/// Whether these words are there, however the lines were broken and the quotes were drawn.
fn contains(text: &str, words: &str) -> bool {
    let plain = |text: &str| {
        let text = clean_line(&text.nfkc().collect::<String>());
        text.replace(['‘', '’'], "'").replace(['“', '”'], "\"").to_lowercase()
    };
    (2..=LONGEST_QUOTE).contains(&length(words)) && plain(text).contains(&plain(words))
}
