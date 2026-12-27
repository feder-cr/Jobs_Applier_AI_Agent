//! What a person changed on the employer's form, before any of it is sent. The service has the last word on what the form
//! takes, so nothing here is stricter than its documentation.

use contract::{Place, Problem};

use crate::service::{FieldValue, Review, ReviewEdit, ReviewField, unanswered_fields};

pub(super) const NOT_ANSWERED: &str = "This still needs an answer.";
pub(super) const NOT_TAKEN: &str = "The company's form does not take this answer.";

/// Only what is different from the form as it stands, each field once, in the types the form uses.
pub(super) fn changes_of(fields: &[ReviewField], edits: Vec<ReviewEdit>) -> Vec<ReviewEdit> {
    let mut last: Vec<ReviewEdit> = Vec::with_capacity(edits.len());
    for edit in edits {
        match last.iter_mut().find(|known| known.field_id == edit.field_id) {
            Some(known) => *known = edit,
            None => last.push(edit),
        }
    }
    let changed = |mut edit: ReviewEdit| {
        let Some(field) = field_for(fields, &edit.field_id) else {
            return Some(edit);
        };
        edit.value = edit.value.map(|value| typed(field, value));
        // The value of an upload is null as it stands, and null is also how it is left out.
        (leaves_out(field, &edit) || field.value != edit.value).then_some(edit)
    };
    last.into_iter().filter_map(changed).collect()
}

fn field_for<'a>(fields: &'a [ReviewField], id: &str) -> Option<&'a ReviewField> {
    fields.iter().find(|field| field.field_id == id)
}

fn leaves_out(field: &ReviewField, edit: &ReviewEdit) -> bool {
    field.removable == Some(true) && edit.value.is_none()
}

fn takes_several(field: &ReviewField) -> bool {
    matches!(field.kind.as_str(), "multi_select" | "checkbox")
}

/// A terminal and an agent have only text to give.
fn typed(field: &ReviewField, value: FieldValue) -> FieldValue {
    if field.options.is_some() {
        return match value {
            FieldValue::List(_) => value,
            _ if takes_several(field) => FieldValue::List(texts_of(&value)),
            _ => value,
        };
    }
    match &value {
        FieldValue::String(text) if matches!(field.kind.as_str(), "boolean" | "checkbox") => match text.as_str() {
            "true" => FieldValue::Bool(true),
            "false" => FieldValue::Bool(false),
            _ => value,
        },
        _ => value,
    }
}

fn texts_of(value: &FieldValue) -> Vec<String> {
    match value {
        FieldValue::String(text) => vec![text.clone()],
        FieldValue::Number(number) => vec![number.to_string()],
        FieldValue::Bool(flag) => vec![flag.to_string()],
        FieldValue::List(texts) => texts.clone(),
        _ => Vec::new(),
    }
}

/// Everything that is wrong at once, so that nobody mends one and then hears of the next.
pub(super) fn problems_in(review: &Review, edits: &[ReviewEdit]) -> Vec<Problem> {
    let wrong = |edit| problem_with(&review.fields, edit).map(|words| problem(&edit.field_id, words));
    let mut problems: Vec<_> = edits.iter().filter_map(wrong).collect();
    for field in unanswered_fields(review, edits) {
        let open = problem(&field.field_id, NOT_ANSWERED);
        match problems.iter_mut().find(|known| known.at == open.at) {
            Some(known) => *known = open,
            None => problems.push(open),
        }
    }
    problems
}

pub(super) fn problem(field_id: &str, message: &str) -> Problem {
    Problem {
        at: Place::FieldId(field_id.into()),
        message: message.into(),
    }
}

fn problem_with(fields: &[ReviewField], edit: &ReviewEdit) -> Option<&'static str> {
    let Some(field) = field_for(fields, &edit.field_id) else {
        return Some("This question is not on the form any more.");
    };
    if leaves_out(field, edit) {
        return None;
    }
    if !field.editable {
        return Some("This cannot be changed here.");
    }
    let chosen = texts_of(edit.value.as_ref()?);
    let options = field.options.as_ref()?;
    if chosen.len() > 1 && !takes_several(field) {
        return Some("Choose only one.");
    }
    let offered = |one: &String| one.is_empty() || options.iter().any(|option| option.value == *one);
    (!chosen.iter().all(offered)).then_some("Choose one of the answers listed.")
}

/// The person's answers on a form that is another one now: those to a question that is still the same, word for word.
pub(super) fn carried_over(before: &[ReviewField], edits: Vec<ReviewEdit>, now: &[ReviewField]) -> Vec<ReviewEdit> {
    let carried = |edit: ReviewEdit| {
        let old = field_for(before, &edit.field_id)?;
        let alike = |field: &&ReviewField| {
            (field.editable || field.removable == Some(true))
                && (&field.label, &field.section, &field.kind, &field.options)
                    == (&old.label, &old.section, &old.kind, &old.options)
        };
        let alike: Vec<_> = now.iter().filter(alike).collect();
        let field = match alike[..] {
            [only] => only,
            _ => alike.into_iter().find(|field| field.field_id == edit.field_id)?,
        };
        Some(ReviewEdit {
            field_id: field.field_id.clone(),
            value: edit.value,
        })
    };
    changes_of(now, edits.into_iter().filter_map(carried).collect())
}
