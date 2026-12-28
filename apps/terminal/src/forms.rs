//! An employer's form, filled in and waiting for the person: what each field says in words, what still needs an answer,
//! and what an answer typed as text means.

use contract::{
    Answer, AnswersInput, ApplicationDetail, Choice, Edit, FieldValue, Question, QuestionId, QuestionKind, Review,
    ReviewDraftInput, ReviewField, ReviewId, SentWithIt, Time, Words,
};
use std::borrow::Cow;

/// What was typed does not fit the field, said in words.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct NotAnAnswer(String);

/// A form to read before it is sent, or the questions of one that is being filled in without a review.
#[derive(Debug, Clone)]
pub struct Sheet {
    pub company: String,
    pub fields: Vec<ReviewField>,
    /// In the order they were made.
    pub edits: Vec<Edit>,
}

/// What stands around the form of one that is reviewed.
#[derive(Debug, Clone)]
pub struct Reviewed {
    pub sheet: Sheet,
    pub title: String,
    /// Names exactly this version of the form, and goes with the yes to it.
    pub review_id: ReviewId,
    pub sent_with_it: SentWithIt,
    pub expires_at: Time,
}

impl From<Review> for Reviewed {
    fn from(review: Review) -> Self {
        Self {
            sheet: Sheet {
                company: review.application.company.unwrap_or_default(),
                fields: review.fields,
                edits: review.edits,
            },
            title: review.application.title.unwrap_or_default(),
            review_id: review.review_id,
            sent_with_it: review.sent_with_it,
            expires_at: review.expires_at,
        }
    }
}

impl Reviewed {
    pub fn as_draft(&self) -> ReviewDraftInput {
        ReviewDraftInput {
            review_id: self.review_id.clone(),
            edits: self.sheet.edits.clone(),
        }
    }
}

impl From<&ApplicationDetail> for Sheet {
    fn from(item: &ApplicationDetail) -> Self {
        Self {
            company: item.application.company.clone().unwrap_or_default(),
            fields: item.questions.iter().map(as_field).collect(),
            edits: Vec::new(),
        }
    }
}

impl Sheet {
    fn edit(&self, field: &ReviewField) -> Option<&Edit> {
        self.edits.iter().find(|edit| edit.field_id == field.field_id)
    }

    pub fn is_changed(&self, field: &ReviewField) -> bool {
        self.edit(field).is_some()
    }

    /// The field as it would be sent now.
    fn value<'a>(&'a self, field: &'a ReviewField) -> Option<&'a FieldValue> {
        self.edit(field)
            .map_or(field.value.as_ref(), |edit| edit.value.as_ref())
    }

    /// The person's answer to the field at `at`. One that is what the form already had is no change, unless the form waits
    /// to hear it.
    pub fn set(&mut self, at: usize, value: Option<FieldValue>) {
        let field = &self.fields[at];
        if value == field.value && !field.needs_answer {
            self.edits.retain(|edit| edit.field_id != field.field_id);
        } else {
            self.change(at, value);
        }
    }

    /// A file goes along or it does not: it has no other value.
    pub fn leave_out(&mut self, at: usize) {
        self.change(at, None);
    }

    fn change(&mut self, at: usize, value: Option<FieldValue>) {
        let field_id = &self.fields[at].field_id;
        match self.edits.iter_mut().find(|edit| edit.field_id == *field_id) {
            Some(edit) => edit.value = value,
            None => self.edits.push(Edit {
                field_id: field_id.clone(),
                value,
            }),
        }
    }

    /// The field as a person reads it, as it would be sent now.
    pub fn words<'a>(&'a self, field: &'a ReviewField) -> Cow<'a, str> {
        match &field.file_name {
            Some(_) if self.is_changed(field) => "left out".into(),
            Some(name) => name.into(),
            None => words(field, self.value(field)),
        }
    }

    /// Whether the field still needs the person: the form could not answer it, or it is required and they emptied it.
    pub fn is_open(&self, field: &ReviewField) -> bool {
        match self.edit(field) {
            None => field.needs_answer,
            Some(edit) => field.required && field.editable && is_empty(edit.value.as_ref()),
        }
    }

    pub fn open_fields(&self) -> impl Iterator<Item = &ReviewField> {
        self.fields.iter().filter(|field| self.is_open(field))
    }

    /// The field a person names, by its id or by its label.
    pub fn find(&self, name: &str) -> Result<usize, NotAnAnswer> {
        if let Some(at) = self.fields.iter().position(|field| field.field_id.as_str() == name) {
            return Ok(at);
        }
        let same = |field: &ReviewField| bare(&field.label).to_lowercase() == bare(name).to_lowercase();
        let mut alike = self.fields.iter().enumerate().filter(|(_, field)| same(field));
        let how_many = match (alike.next(), alike.next()) {
            (Some((at, _)), None) => return Ok(at),
            (None, _) => "No field is",
            _ => "Several fields are",
        };
        Err(NotAnAnswer(format!(
            "{how_many} called {}. Use the field's id.",
            quoted(name)
        )))
    }

    /// The answers to the questions of a form that is not reviewed.
    pub fn as_answers(&self) -> AnswersInput {
        let answers = self.edits.iter().filter_map(|edit| {
            let value = match edit.value.clone()? {
                FieldValue::List(texts) => Words::Several(texts),
                FieldValue::Text(text) => Words::One(text),
                // A question is typed or picked, so it has no other answer: see `as_field`.
                FieldValue::Number(_) | FieldValue::Flag(_) => return None,
            };
            Some(Answer {
                question_id: QuestionId::new(edit.field_id.as_str()),
                value,
            })
        });
        AnswersInput {
            answers: answers.collect(),
        }
    }
}

/// A question of a form that is not reviewed, as a field of one that is.
fn as_field(question: &Question) -> ReviewField {
    let kind = match question.kind {
        QuestionKind::Choice | QuestionKind::YesNo => "single_select",
        QuestionKind::Choices => "multi_select",
        QuestionKind::Text => "text",
        QuestionKind::Date => "date",
    };
    let choices = question.choices.clone().filter(|choices| !choices.is_empty());
    ReviewField {
        field_id: question.question_id.as_str().into(),
        section: question.context.clone(),
        label: question.label.clone(),
        kind: kind.into(),
        value: None,
        shown: None,
        options: choices.or_else(|| (question.kind == QuestionKind::YesNo).then(yes_and_no)),
        required: true,
        editable: true,
        needs_answer: true,
        file_name: None,
        removable: false,
        links: Vec::new(),
        draft: None,
    }
}

fn yes_and_no() -> Vec<Choice> {
    let choice = |label: &str, value: &str| Choice {
        label: label.into(),
        value: value.into(),
    };
    vec![choice("Yes", "yes"), choice("No", "no")]
}

fn is_empty(value: Option<&FieldValue>) -> bool {
    match value {
        None => true,
        Some(FieldValue::List(texts)) => texts.is_empty(),
        Some(FieldValue::Text(text)) => text.trim().is_empty(),
        Some(FieldValue::Number(_) | FieldValue::Flag(_)) => false,
    }
}

/// What the field can be, when it is picked and not typed. A yes or no that comes with no list has its own.
pub fn options(field: &ReviewField) -> Cow<'_, [Choice]> {
    match &field.options {
        Some(options) if !options.is_empty() => options.into(),
        _ if matches!(field.kind.as_str(), "boolean" | "checkbox") => yes_and_no().into(),
        _ => [].as_slice().into(),
    }
}

/// A value of this field as a person reads it.
pub fn words<'a>(field: &'a ReviewField, value: Option<&'a FieldValue>) -> Cow<'a, str> {
    let Some(value) = value.filter(|value| !is_empty(Some(value))) else {
        return "".into();
    };
    if let Some(shown) = field.shown.as_deref().filter(|shown| !shown.is_empty())
        && field.value.as_ref() == Some(value)
    {
        return shown.into();
    }
    let known = |value: &str| {
        let option = field.options.iter().flatten().find(|option| option.value == value);
        option.map(|option| option.label.as_str())
    };
    let label = |value: &'a str| known(value).unwrap_or(value);
    match value {
        FieldValue::Flag(true) => "Yes".into(),
        FieldValue::Flag(false) => "No".into(),
        FieldValue::List(texts) => texts
            .iter()
            .map(|text| label(text))
            .collect::<Vec<_>>()
            .join(", ")
            .into(),
        FieldValue::Text(text) => label(text).into(),
        FieldValue::Number(number) => {
            let number = number.to_string();
            known(&number).map_or(number.into(), Into::into)
        }
    }
}

/// What a typed answer means for this field: `given` has one text, or several for a field that holds several. A choice is
/// named by its words or by its value.
pub fn parse(field: &ReviewField, given: &[impl AsRef<str>]) -> Result<Option<FieldValue>, NotAnAnswer> {
    let holds_several = field.kind == "multi_select" || matches!(field.value, Some(FieldValue::List(_)));
    if !holds_several && given.len() > 1 {
        return Err(NotAnAnswer(format!("{} Give one answer.", asked(field))));
    }
    let given: Vec<&str> = given
        .iter()
        .map(|text| text.as_ref().trim())
        .filter(|text| !text.is_empty())
        .collect();
    let Some(&first) = given.first() else {
        return Ok(holds_several.then(|| FieldValue::List(Vec::new())));
    };
    let choices = options(field);
    if !choices.is_empty() {
        let mut picked = given
            .iter()
            .map(|text| pick(field, &choices, text))
            .collect::<Result<Vec<String>, _>>()?;
        return Ok(Some(if field.options.as_ref().is_none_or(Vec::is_empty) {
            FieldValue::Flag(picked[0] == "yes")
        } else if holds_several {
            FieldValue::List(picked)
        } else {
            FieldValue::Text(picked.swap_remove(0))
        }));
    }
    Ok(Some(match field.value {
        Some(FieldValue::Number(_)) => FieldValue::Number(number(first).ok_or_else(|| {
            let asked = asked(field);
            NotAnAnswer(format!("{asked} Give a number."))
        })?),
        _ if holds_several => FieldValue::List(given.into_iter().map(str::to_owned).collect()),
        _ => FieldValue::Text(first.into()),
    }))
}

fn number(text: &str) -> Option<serde_json::Number> {
    if text.contains('.') {
        serde_json::Number::from_f64(text.parse().ok()?)
    } else {
        text.parse::<i64>().ok().map(Into::into)
    }
}

/// The field's words without the star of a required one.
pub fn bare(label: &str) -> &str {
    label.trim_matches([' ', '*'])
}

/// The field's words, as the start of a line about it.
fn asked(field: &ReviewField) -> Cow<'_, str> {
    let label = bare(&field.label);
    if label.ends_with(['?', '.', ':']) {
        label.into()
    } else {
        format!("{label}:").into()
    }
}

fn pick(field: &ReviewField, choices: &[Choice], text: &str) -> Result<String, NotAnAnswer> {
    let by_value = choices.iter().find(|choice| choice.value == text);
    let by_label = || {
        let small = text.to_lowercase();
        choices.iter().find(|choice| choice.label.to_lowercase() == small)
    };
    if let Some(found) = by_value.or_else(by_label) {
        return Ok(found.value.clone());
    }
    let named: Vec<&str> = choices.iter().take(12).map(|choice| choice.label.as_str()).collect();
    Err(NotAnAnswer(format!(
        "{} {} is not one of the choices. They are: {}{}",
        asked(field),
        quoted(text),
        named.join(", "),
        if choices.len() > named.len() { "…" } else { "" }
    )))
}

/// What the person typed, between the quotes it does not have itself.
fn quoted(text: &str) -> String {
    if text.contains('\'') && !text.contains('"') {
        format!("\"{text}\"")
    } else {
        format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

#[cfg(test)]
mod tests;
