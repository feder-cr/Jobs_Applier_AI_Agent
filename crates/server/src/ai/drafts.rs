//! Answers an AI proposes for the employer's form. They stand beside the question with what they are based on, and are
//! sent only when the person makes one of them their own answer.

use std::collections::{BTreeMap, HashMap, HashSet};

use contract::{
    AnswerDraft, ApiError, ApplicationId, Extra, FieldId, Place, Problem, ProposedAnswer, ReviewField, Saved, Words,
};
use store::seal::Purpose;
use store::text::clean;

use crate::people::Person;
use crate::{Result, Server, applications};

/// Whether a draft can stand beside this question at all.
pub fn takes_draft(field: &ReviewField) -> bool {
    field.editable && !matches!(field.kind.as_str(), "file" | "cover_letter" | "display")
}

pub async fn save_answer_drafts(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
    drafts: Vec<ProposedAnswer>,
) -> Result<Saved> {
    let review = applications::read_review(server, person, application).await?;
    let (good, problems) = check_drafts(&review.fields, drafts);
    if !problems.is_empty() {
        let words = "Some of these answers do not fit the form, so none was saved.";
        return Err(ApiError::new(422, "wrong_drafts", words)
            .with(Extra {
                problems,
                ..Extra::default()
            })
            .into());
    }
    keep_drafts(server, person, &review.application.application_id, good).await
}

/// The drafts as the form takes them, and what is wrong with the others.
pub fn check_drafts(fields: &[ReviewField], drafts: Vec<ProposedAnswer>) -> (Vec<ProposedAnswer>, Vec<Problem>) {
    let (mut good, mut problems) = (Vec::new(), Vec::new());
    for ProposedAnswer { field_id, value, basis } in drafts {
        let basis = clean(&basis);
        let field = fields.iter().find(|field| field.field_id == field_id);
        let checked = match field.filter(|field| takes_draft(field)) {
            None => Err("There is no question with this id that takes an answer."),
            Some(_) if basis.is_empty() => Err("Say what this answer is based on."),
            Some(field) => as_the_form_takes_it(field, value).ok_or(if field.options.is_some() {
                "Choose from the options of this question."
            } else {
                "This is no answer to this question."
            }),
        };
        match checked {
            Ok(value) => good.push(ProposedAnswer { field_id, value, basis }),
            Err(message) => problems.push(Problem {
                at: Place::FieldId(field_id),
                message: message.into(),
            }),
        }
    }
    (good, problems)
}

/// An AI often gives the words of a choice and not its value. None when it is neither.
fn as_the_form_takes_it(field: &ReviewField, value: Words) -> Option<Words> {
    let given = match value {
        Words::One(text) => vec![text],
        Words::Several(texts) => texts,
    };
    let mut given: Vec<_> = given.iter().map(|one| clean(one)).collect();
    given.retain(|one| !one.is_empty());
    let alike = |one: &str, other: &str| one.to_lowercase() == other.to_lowercase();
    if let Some(options) = &field.options {
        let chosen = |one: &String| {
            let by_value = options.iter().find(|option| option.value == *one);
            let option = by_value.or_else(|| options.iter().find(|option| alike(&option.label, one)))?;
            Some(option.value.clone())
        };
        let mut values = given.iter().map(chosen).collect::<Option<Vec<_>>>()?;
        if !matches!(field.kind.as_str(), "multi_select" | "checkbox") {
            return values.pop().filter(|_| values.is_empty()).map(Words::One);
        }
        let mut seen = HashSet::new();
        values.retain(|value| seen.insert(value.clone()));
        return (!values.is_empty()).then_some(Words::Several(values));
    }
    let only = given.pop().filter(|_| given.is_empty())?;
    if !matches!(field.kind.as_str(), "boolean" | "checkbox") {
        return Some(Words::One(only));
    }
    let said = |words: [&str; 2]| words.iter().any(|word| alike(word, &only));
    let yes = said(["yes", "true"]);
    (yes || said(["no", "false"])).then(|| Words::One(yes.to_string()))
}

pub async fn keep_drafts(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
    drafts: Vec<ProposedAnswer>,
) -> Result<Saved> {
    let secret = &server.settings.secret;
    // As with the scores: the last one counts, and in one order.
    let drafts = drafts.into_iter().map(|one| (one.field_id, (one.value, one.basis)));
    let latest: BTreeMap<_, _> = drafts.map(|(field, draft)| (field.into_string(), draft)).collect();
    let (fields, sealed): (Vec<_>, Vec<_>) = latest
        .into_iter()
        .map(|(field, (value, basis))| {
            let value = value.into();
            let draft = AnswerDraft { value, basis };
            (field, secret.seal_json(Purpose::AnswerDraft, person.id, &draft))
        })
        .unzip();
    sqlx::query(
        "INSERT INTO answer_drafts (application_id, field_id, content)
         SELECT $1::uuid, * FROM unnest($2::text[], $3::bytea[])
         ON CONFLICT (application_id, field_id) DO UPDATE SET content = excluded.content",
    )
    .bind(application.as_str())
    .bind(&fields)
    .bind(sealed)
    .execute(&server.db)
    .await?;
    Ok(Saved {
        saved: fields.len() as i64,
    })
}

/// The answers proposed for the form of this application.
pub async fn answer_drafts_for(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
) -> Result<HashMap<FieldId, AnswerDraft>> {
    let rows: Vec<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT field_id, content FROM answer_drafts JOIN applications ON applications.id = application_id
         WHERE application_id = $2::uuid AND person_id = $1",
    )
    .bind(person.id)
    .bind(application.as_str())
    .fetch_all(&server.db)
    .await?;
    let opened = |(field, content): (String, Vec<u8>)| {
        let secret = &server.settings.secret;
        Ok((
            field.into(),
            secret.open_json(Purpose::AnswerDraft, person.id, &content)?,
        ))
    };
    rows.into_iter().map(opened).collect()
}
