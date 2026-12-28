//! The employer's form in the shapes a person reads. Every word of it is the employer's, so it is cleaned first.

use contract::{AnswerDraft, Choice, FieldValue, GivenAnswer, Question, QuestionKind, ReviewField, WebLink};
use store::text::{clean, clean_line, https_link};

use crate::service::{self, FieldOption, ReviewEdit, StringOrList, SubmittedField};

pub(super) fn field_of(field: service::ReviewField, draft: Option<AnswerDraft>) -> ReviewField {
    ReviewField {
        section: line(field.section.as_deref()),
        label: clean(&field.label),
        value: field.value.and_then(value_of),
        shown: field.display_value.as_ref().map(in_words),
        options: field.options.map(choices_of),
        required: field.required,
        editable: field.editable,
        needs_answer: field.needs_answer,
        file_name: field
            .file_name
            .filter(|name| !name.is_empty())
            .map(|name| clean_line(&name)),
        removable: field.removable.unwrap_or(false),
        links: field.links.into_iter().flatten().filter_map(link_of).collect(),
        draft,
        field_id: field.field_id.into(),
        kind: field.kind,
    }
}

/// One line, or None when nothing is left of it.
fn line(words: Option<&str>) -> Option<String> {
    words.map(clean_line).filter(|line| !line.is_empty())
}

fn link_of(link: service::FieldLink) -> Option<WebLink> {
    let url = https_link(&link.url)?;
    let label = line(Some(&link.label)).unwrap_or_else(|| url.clone());
    Some(WebLink { label, url })
}

fn choices_of(options: Vec<FieldOption>) -> Vec<Choice> {
    let choice = |FieldOption { label, value, .. }: FieldOption| Choice {
        label: line(Some(&label)).unwrap_or_else(|| value.clone()),
        value,
    };
    options.into_iter().map(choice).collect()
}

/// None for what is neither a text, a number, a yes or no, nor a list of texts: the service says that there is no other.
fn value_of(value: service::FieldValue) -> Option<FieldValue> {
    serde_json::to_value(value).and_then(serde_json::from_value).ok()
}

/// What the person typed, as the service takes it.
pub(super) fn edit_for_the_service(edit: contract::Edit) -> ReviewEdit {
    let value = match edit.value {
        None => None,
        Some(FieldValue::Text(text)) => Some(service::FieldValue::String(text)),
        Some(FieldValue::Number(number)) => number.as_f64().map(service::FieldValue::Number),
        Some(FieldValue::Flag(flag)) => Some(service::FieldValue::Bool(flag)),
        Some(FieldValue::List(texts)) => Some(service::FieldValue::List(texts)),
    };
    ReviewEdit {
        field_id: edit.field_id.into_string(),
        value,
    }
}

pub(super) fn edit_of(edit: ReviewEdit) -> contract::Edit {
    contract::Edit {
        field_id: edit.field_id.into(),
        value: edit.value.and_then(value_of),
    }
}

fn in_words(words: &StringOrList) -> String {
    match words {
        StringOrList::String(text) => clean(text),
        StringOrList::List(texts) => clean(&texts.join(", ")),
        _ => String::new(),
    }
}

/// The kinds of a form's field in the few ways a question can be asked.
pub(super) fn question_of(question: service::Question) -> Question {
    let given = question.choices.or_else(|| {
        let as_one = |option: String| FieldOption {
            label: option.clone(),
            value: option,
        };
        Some(question.options?.into_iter().map(as_one).collect())
    });
    let all = given.map(choices_of);
    let (kind, choices) = match (question.kind.as_deref().unwrap_or_default(), all) {
        ("multi_select" | "checkbox", Some(all)) => (QuestionKind::Choices, Some(all)),
        (_, Some(all)) if is_yes_no(&all) => (QuestionKind::YesNo, Some(all)),
        (_, Some(all)) => (QuestionKind::Choice, Some(all)),
        ("boolean" | "checkbox", None) => {
            let choice = |label: &str, value: &str| Choice {
                label: label.into(),
                value: value.into(),
            };
            let both = vec![choice("Yes", "true"), choice("No", "false")];
            (QuestionKind::YesNo, Some(both))
        }
        ("date", None) => (QuestionKind::Date, None),
        (_, None) => (QuestionKind::Text, None),
    };
    Question {
        question_id: question.question_id.into(),
        label: clean(&question.label),
        kind,
        choices,
        context: line(question.section.as_deref()),
    }
}

fn is_yes_no(choices: &[Choice]) -> bool {
    let says = |word: &str| choices.iter().any(|choice| choice.label.to_lowercase() == word);
    choices.len() == 2 && says("yes") && says("no")
}

/// The form as it was approved, with the person's changes in it, or as it was sent.
pub(super) fn lines_of(fields: &[service::ReviewField], edits: &[ReviewEdit]) -> Vec<GivenAnswer> {
    let line = |field: &service::ReviewField| {
        if matches!(field.kind.as_str(), "display" | "hidden") {
            return None;
        }
        let value = match edits.iter().find(|edit| edit.field_id == field.field_id) {
            Some(edit) => value_in_words(field, edit.value.as_ref()),
            None => as_filled(field),
        };
        (!value.is_empty()).then(|| GivenAnswer {
            label: clean(&field.label),
            value,
        })
    };
    fields.iter().filter_map(line).collect()
}

/// A line of the form that was sent has fewer facts than one that waits for a yes, and no others.
pub(super) fn as_asked(field: SubmittedField) -> service::ReviewField {
    service::ReviewField {
        field_id: field.field_id,
        label: field.label,
        section: field.section,
        kind: field.kind,
        value: field.value,
        display_value: field.display_value,
        file_name: field.file_name,
        ..Default::default()
    }
}

fn as_filled(field: &service::ReviewField) -> String {
    let file = matches!(field.kind.as_str(), "file" | "cover_letter").then_some(field.file_name.as_deref());
    let shown = || {
        field
            .display_value
            .as_ref()
            .map(in_words)
            .filter(|words| !words.is_empty())
    };
    line(file.flatten())
        .or_else(shown)
        .unwrap_or_else(|| value_in_words(field, field.value.as_ref()))
}

fn value_in_words(field: &service::ReviewField, value: Option<&service::FieldValue>) -> String {
    let word = |one: &str| {
        let option = field.options.iter().flatten().find(|option| option.value == one);
        clean(option.map_or(one, |option| &option.label))
    };
    match value {
        Some(service::FieldValue::Bool(true)) => "Yes".into(),
        Some(service::FieldValue::Bool(false)) => "No".into(),
        Some(service::FieldValue::String(text)) => word(text),
        Some(service::FieldValue::Number(number)) => word(&number.to_string()),
        Some(service::FieldValue::List(texts)) => texts.iter().map(|text| word(text)).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

/// What was approved and what was recorded as it was sent, in one list. The record can miss answers given in the review,
/// so those stay, and where both have a question the record is right.
pub(super) fn together(approved: Vec<GivenAnswer>, mut recorded: Vec<GivenAnswer>) -> Vec<GivenAnswer> {
    let right = |line: GivenAnswer| match recorded.iter().position(|sent| sent.label == line.label) {
        Some(at) => recorded.remove(at),
        None => line,
    };
    let mut all: Vec<_> = approved.into_iter().map(right).collect();
    all.append(&mut recorded);
    all
}
