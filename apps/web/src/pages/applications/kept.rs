//! What was answered and is not on the server yet, kept in this tab: a reload, a way to sign in and back, or a bad
//! connection loses nothing of it.
use super::pen::Pen;
use contract::{ApplicationId, Edit, ReviewDraftInput, ReviewField};
use dioxus::prelude::*;
use rules::review_form::Edits;
use serde::{Deserialize, Serialize};
use ui::device::{Device, Keeping};
use ui::use_device;

#[derive(Serialize, Deserialize)]
struct Kept {
    /// Which version of the form it was written in.
    version: String,
    answers: Vec<Answer>,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    /// What was asked, because another version can use the same id for another question.
    asked: String,
    given: Edit,
}

/// Keeps in this tab what the server does not have yet, and brings it back when the form is opened again. `version` is
/// that of the form, and `is_unsaved` whether there is something that only this tab knows.
pub fn use_kept(
    mut pen: Pen,
    id: &ApplicationId,
    version: impl Fn() -> String + 'static,
    is_unsaved: impl Fn() -> bool + 'static,
) {
    let (device, place) = (use_device(), place(id));
    let mut is_back = use_signal(|| false);
    use_effect(move || {
        let (version, fields, is_unsaved) = (version(), pen.fields.read(), is_unsaved());
        if !*is_back.peek() {
            is_back.set(true);
            let kept = device.kept(&place, Keeping::Visit);
            let kept = read(kept.as_deref(), &version, &fields, &pen.edits.peek());
            if let Some(kept) = kept {
                drop(fields);
                pen.edits.set(kept);
                return;
            }
        }
        let written = write(&version, &fields, &pen.edits.read());
        device.keep(&place, is_unsaved.then_some(written.as_str()), Keeping::Visit);
    });
}

/// Lets go of what is kept once the server has it, also when the page is gone by then. Kept any longer, it would come back
/// over what was answered in another tab or on a phone since.
pub fn let_go_of(device: &dyn Device, id: &ApplicationId, saved: &ReviewDraftInput) {
    let place = place(id);
    if is_the_same(device.kept(&place, Keeping::Visit).as_deref(), saved) {
        device.keep(&place, None, Keeping::Visit);
    }
}

fn is_the_same(kept: Option<&str>, saved: &ReviewDraftInput) -> bool {
    let kept = kept.and_then(|kept| serde_json::from_str::<Kept>(kept).ok());
    kept.is_some_and(|kept| {
        let given = kept.answers.iter().map(|answer| &answer.given);
        kept.version == saved.review_id.as_str() && given.eq(&saved.edits)
    })
}

/// The name it is kept under.
fn place(id: &ApplicationId) -> String {
    format!("aihawk-form-{id}")
}

fn write(version: &str, fields: &[ReviewField], edits: &Edits) -> String {
    let answer = |field: &ReviewField| {
        let value = edits.get(&field.field_id)?.clone();
        Some(Answer {
            asked: field.label.clone(),
            given: Edit {
                field_id: field.field_id.clone(),
                value,
            },
        })
    };
    let kept = Kept {
        version: version.to_owned(),
        answers: fields.iter().filter_map(answer).collect(),
    };
    serde_json::to_string(&kept).expect("plain data is always JSON")
}

/// The answers with what was kept over them. None when that is nothing, or changes nothing.
fn read(kept: Option<&str>, version: &str, fields: &[ReviewField], edits: &Edits) -> Option<Edits> {
    let kept: Kept = serde_json::from_str(kept?).ok()?;
    // Of the same version it is all there was, also without what was taken back.
    let mut all = if kept.version == version {
        Edits::new()
    } else {
        edits.clone()
    };
    for Answer { asked, given } in kept.answers {
        let is_same = |field: &ReviewField| field.field_id == given.field_id && field.label == asked;
        if fields.iter().any(is_same) {
            all.insert(given.field_id, given.value);
        }
    }
    (all != *edits).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::super::decide::tests::{field, text};
    use super::*;

    fn edits(all: &[(&str, &str)]) -> Edits {
        all.iter().map(|(id, words)| ((*id).into(), text(words))).collect()
    }

    #[test]
    fn what_was_not_saved_comes_back_with_the_form() {
        let fields = [field("a", "Why us?"), field("b", "Your salary?")];
        let written = write("1", &fields, &edits(&[("a", "Bread"), ("elsewhere", "x")]));
        let saved = edits(&[("a", "Bre"), ("b", "1000")]);
        // The answer to the second was taken back here, and that was not saved either.
        assert_eq!(
            read(Some(&written), "1", &fields, &saved),
            Some(edits(&[("a", "Bread")]))
        );
        assert_eq!(read(Some(&written), "1", &fields, &edits(&[("a", "Bread")])), None);
        for nothing in [None, Some(""), Some("{}")] {
            assert_eq!(read(nothing, "1", &fields, &saved), None);
        }
    }

    #[test]
    fn only_what_the_server_has_is_let_go_of() {
        let fields = [field("a", "Why us?"), field("b", "Your salary?")];
        let kept = write("1", &fields, &edits(&[("a", "Bread")]));
        let saved = |version: &str, all: &[(&str, &str)]| ReviewDraftInput {
            review_id: version.into(),
            edits: rules::review_form::edit_list(&fields, &edits(all)),
        };
        assert!(is_the_same(Some(&kept), &saved("1", &[("a", "Bread")])));
        // Something was written since, or it was another form.
        assert!(!is_the_same(Some(&kept), &saved("1", &[("a", "Bre")])));
        assert!(!is_the_same(Some(&kept), &saved("1", &[])));
        assert!(!is_the_same(Some(&kept), &saved("2", &[("a", "Bread")])));
        assert!(!is_the_same(None, &saved("1", &[])));
    }

    #[test]
    fn on_another_version_only_answers_to_the_same_questions_come_back() {
        let before = [field("a", "Why us?"), field("b", "Your salary?")];
        let written = write("1", &before, &edits(&[("a", "Bread"), ("b", "1000")]));
        let now = [
            field("a", "Why us?"),
            field("b", "Your city?"),
            field("c", "Your notice period?"),
        ];
        let saved = edits(&[("c", "A month")]);
        assert_eq!(
            read(Some(&written), "2", &now, &saved),
            Some(edits(&[("a", "Bread"), ("c", "A month")]))
        );
    }
}
