//! The rules of the review screen, apart from how it looks. Shared by the page and the example on the front page.

use contract::{Choice, Edit, FieldId, FieldValue, ReviewField, WebLink, trimmed};
use std::collections::BTreeMap;
use url::Url;

/// What stands in a field. None is nothing.
pub type Value = Option<FieldValue>;
/// Answers the person gave or changed, by field. `None` in it empties the field.
pub type Edits = BTreeMap<FieldId, Value>;

/// What the person gets to answer with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    Line,
    Email,
    Phone,
    Link,
    Date,
    Text,
    YesNo,
    Tick,
    One,
    List,
    Many,
    File,
    Reading,
}

/// A kind this version does not know is answered in words, like text.
pub fn control_for(field: &ReviewField) -> Control {
    let choices = field.options.as_ref().map_or(0, Vec::len);
    match field.kind.as_str() {
        "display" => Control::Reading,
        "file" => Control::File,
        "cover_letter" if field.file_name.as_ref().is_some_and(|name| !name.is_empty()) => Control::File,
        "cover_letter" | "textarea" => Control::Text,
        "email" => Control::Email,
        "phone" => Control::Phone,
        "date" => Control::Date,
        "url" => Control::Link,
        "boolean" => Control::YesNo,
        "checkbox" if choices == 0 => Control::Tick,
        "checkbox" | "multi_select" if choices > 0 => Control::Many,
        "radio" | "single_select" | "typeahead" => match choices {
            0 => Control::Line,
            1..=6 => Control::One,
            _ => Control::List,
        },
        _ => Control::Line,
    }
}

/// 0 and "no" are answers. Nothing, blanks and empty lists are not.
pub fn is_answer(value: &Value) -> bool {
    match value {
        None => false,
        Some(FieldValue::Text(text)) => !trimmed(text).is_empty(),
        Some(FieldValue::List(list)) => list.iter().any(|one| !trimmed(one).is_empty()),
        Some(FieldValue::Number(_) | FieldValue::Flag(_)) => true,
    }
}

pub fn value_in<'a>(field: &'a ReviewField, edits: &'a Edits) -> &'a Value {
    edits.get(&field.field_id).unwrap_or(&field.value)
}

/// Whether the form cannot go yet because of this field: an open question, or a required answer that was emptied.
pub fn is_open(field: &ReviewField, edits: &Edits) -> bool {
    match edits.get(&field.field_id) {
        Some(value) => (field.required || field.needs_answer) && !is_answer(value),
        None => field.needs_answer,
    }
}

/// An upload has no value of its own, so nothing is what it is changed to when it is left out.
fn leaves_out(field: &ReviewField, value: &Value) -> bool {
    field.removable && value.is_none()
}

/// Writes one answer down. Going back to what was there is no change, except on a question that was left open.
pub fn edit(edits: &mut Edits, field: &ReviewField, value: Value) {
    if !field.needs_answer && !leaves_out(field, &value) && value == field.value {
        edits.remove(&field.field_id);
    } else {
        edits.insert(field.field_id.clone(), value);
    }
}

/// What is sent to the server: only fields that are in this form and may be changed or left out.
pub fn edit_list(fields: &[ReviewField], edits: &Edits) -> Vec<Edit> {
    let sent = |field: &ReviewField| {
        let value = edits.get(&field.field_id)?;
        let may = field.editable || leaves_out(field, value);
        may.then(|| Edit {
            field_id: field.field_id.clone(),
            value: value.clone(),
        })
    };
    fields.iter().filter_map(sent).collect()
}

pub fn edits_from(list: Vec<Edit>) -> Edits {
    list.into_iter().map(|edit| (edit.field_id, edit.value)).collect()
}

/// Whether an upload is the resume, which is the one file AIHawk can open. A form names its files in its own words.
pub fn is_resume(field: &ReviewField) -> bool {
    let label = field.label.to_lowercase();
    let mut words = label.split(|one: char| !(one.is_ascii_alphanumeric() || one == '_'));
    field.kind == "file" && (words.any(|word| matches!(word, "resume" | "cv")) || label.contains("résumé"))
}

/// An answer in the words of the form.
pub fn in_words(field: &ReviewField, value: &Value) -> String {
    if let Some(shown) = field
        .shown
        .as_ref()
        .filter(|shown| !shown.is_empty() && *value == field.value)
        && is_answer(value)
    {
        return shown.clone();
    }
    let label = |one: &str| {
        let found = field.options.iter().flatten().find(|option| option.value == one);
        found.map_or(one, |option| &option.label).to_owned()
    };
    match value {
        _ if !is_answer(value) => String::new(),
        None => String::new(),
        Some(FieldValue::Flag(yes)) => if *yes { "Yes" } else { "No" }.into(),
        Some(FieldValue::Text(text)) => label(text),
        Some(FieldValue::Number(number)) => label(&number.to_string()),
        Some(FieldValue::List(list)) => list.iter().map(|one| label(one)).collect::<Vec<_>>().join(", "),
    }
}

/// The form in the order the company has it, cut where the section changes. Each part has the section of its first field.
pub fn sections_of(fields: &[ReviewField]) -> impl Iterator<Item = &[ReviewField]> {
    fields.chunk_by(|one, next| one.section == next.section)
}

/// The order a form is read in: what was left to the person or came back from the company first, then what is filled in.
/// A question keeps its place once it is answered, so that nothing moves under their hands.
pub fn in_order<'a>(
    fields: &'a [ReviewField],
    came_back: impl Fn(&FieldId) -> bool,
) -> (Vec<&'a ReviewField>, Vec<&'a ReviewField>) {
    let is_theirs = |field: &&ReviewField| field.needs_answer || came_back(&field.field_id);
    fields.iter().partition(is_theirs)
}

/// Whether an answer is a text, which stands under its question at full width and not beside it in one line.
pub fn is_long(words: &str) -> bool {
    words.contains('\n') || words.chars().count() > 120
}

/// Only addresses that a link may lead to. The company wrote them.
pub fn safe_links(links: &[WebLink]) -> impl Iterator<Item = &WebLink> {
    links
        .iter()
        .filter(|link| Url::parse(&link.url).is_ok_and(|url| url.scheme() == "https"))
}

/// What changed between two versions of a form, for the person who was reading the first.
#[derive(Debug, PartialEq, Eq)]
pub struct Changed<'a> {
    pub added: Vec<&'a ReviewField>,
    pub gone: Vec<&'a ReviewField>,
}

pub fn what_changed<'a>(before: &'a [ReviewField], after: &'a [ReviewField]) -> Changed<'a> {
    fn asks(field: &ReviewField) -> (&str, Option<&str>, &str, Option<&[Choice]>) {
        (
            &field.label,
            field.section.as_deref(),
            &field.kind,
            field.options.as_deref(),
        )
    }
    let new_in = |fields: &'a [ReviewField], others: &[ReviewField]| {
        fields
            .iter()
            .filter(|field| !others.iter().any(|other| asks(other) == asks(field)))
            .collect()
    };
    Changed {
        added: new_in(after, before),
        gone: new_in(before, after),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn field(id: &str, kind: &str) -> ReviewField {
        ReviewField {
            field_id: id.into(),
            section: None,
            label: "A question".into(),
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

    fn choices(count: usize) -> Option<Vec<Choice>> {
        Some(
            (0..count)
                .map(|at| Choice {
                    label: format!("Choice {at}"),
                    value: format!("c{at}"),
                })
                .collect(),
        )
    }

    fn text(text: &str) -> Value {
        Some(FieldValue::Text(text.into()))
    }

    fn list(list: &[&str]) -> Value {
        Some(FieldValue::List(list.iter().map(|one| (*one).to_owned()).collect()))
    }

    fn with(field: &ReviewField, value: Value) -> Edits {
        let mut edits = Edits::new();
        edit(&mut edits, field, value);
        edits
    }

    #[test]
    fn every_kind_of_the_contract_gets_the_control_people_expect() {
        let kinds = [
            ("text", 0, Control::Line),
            ("textarea", 0, Control::Text),
            ("cover_letter", 0, Control::Text),
            ("single_select", 4, Control::One),
            ("single_select", 6, Control::One),
            ("single_select", 7, Control::List),
            ("radio", 3, Control::One),
            ("typeahead", 200, Control::List),
            ("multi_select", 5, Control::Many),
            ("checkbox", 0, Control::Tick),
            ("checkbox", 4, Control::Many),
            ("boolean", 0, Control::YesNo),
            ("date", 0, Control::Date),
            ("phone", 0, Control::Phone),
            ("email", 0, Control::Email),
            ("url", 0, Control::Link),
            ("file", 0, Control::File),
            ("display", 0, Control::Reading),
        ];
        for (kind, count, control) in kinds {
            let options = if count > 0 { choices(count) } else { None };
            assert_eq!(
                control_for(&ReviewField {
                    options,
                    ..field("one", kind)
                }),
                control,
                "{kind} with {count}"
            );
        }
    }

    #[test]
    fn a_letter_that_goes_along_as_a_file_is_shown_as_one() {
        let letter = ReviewField {
            file_name: Some("letter.pdf".into()),
            ..field("one", "cover_letter")
        };
        assert_eq!(control_for(&letter), Control::File);
    }

    #[test]
    fn an_upload_that_may_be_left_out_has_no_value_before_and_after_and_is_still_sent_as_left_out() {
        let file = |kind| ReviewField {
            file_name: Some("a.pdf".into()),
            editable: false,
            ..field("one", kind)
        };
        let letter = ReviewField {
            removable: true,
            required: false,
            ..file("cover_letter")
        };
        let mut without = with(&letter, None);
        assert!(!is_open(&letter, &without));
        let left_out = Edit {
            field_id: "one".into(),
            value: None,
        };
        assert_eq!(edit_list(std::slice::from_ref(&letter), &without), [left_out]);
        without.remove(&letter.field_id);
        assert_eq!(edit_list(&[letter], &without), []);
        let resume = file("file");
        let edits = with(&resume, None);
        assert_eq!(edit_list(&[resume], &edits), []);
    }

    #[test]
    fn the_resume_is_told_from_other_files() {
        let upload = |label: &str| {
            is_resume(&ReviewField {
                label: label.into(),
                ..field("one", "file")
            })
        };
        assert!(
            ["Resume", "Resume/CV", "Your CV", "Attach a résumé", "RÉSUMÉ"]
                .into_iter()
                .all(upload)
        );
        assert!(!["Portfolio", "Cover letter", "CVE report"].into_iter().any(upload));
        assert!(!is_resume(&ReviewField {
            label: "Resume".into(),
            ..field("one", "text")
        }));
    }

    #[test]
    fn a_list_that_came_without_its_choices_and_a_kind_nobody_knows_yet_are_answered_in_words() {
        for kind in ["single_select", "radio", "typeahead", "multi_select", "hologram"] {
            assert_eq!(control_for(&field("one", kind)), Control::Line, "{kind}");
            assert_eq!(
                control_for(&ReviewField {
                    options: Some(vec![]),
                    ..field("one", kind)
                }),
                Control::Line
            );
        }
    }

    #[test]
    fn no_and_zero_are_answers_and_blanks_are_not() {
        for value in [json!(false), json!(true), json!(0), json!("x"), json!(["a"])] {
            assert!(is_answer(&serde_json::from_value(value).unwrap()));
        }
        for value in [json!(null), json!(""), json!("  "), json!([]), json!([""])] {
            assert!(!is_answer(&serde_json::from_value(value).unwrap()));
        }
    }

    #[test]
    fn a_question_stays_open_until_it_has_an_answer() {
        let asks = ReviewField {
            needs_answer: true,
            ..field("one", "text")
        };
        assert!(is_open(&asks, &Edits::new()));
        assert!(is_open(&asks, &with(&asks, text(" "))));
        assert!(!is_open(&asks, &with(&asks, text("Yes"))));
        assert!(!is_open(&asks, &with(&asks, Some(FieldValue::Flag(false)))));
    }

    #[test]
    fn a_text_with_a_blank_left_in_it_stays_open_even_though_it_has_words() {
        let letter = ReviewField {
            value: text("Dear ____,"),
            needs_answer: true,
            ..field("one", "cover_letter")
        };
        assert!(is_open(&letter, &Edits::new()));
        // The person read it and says it is right as it is: that is an answer, and it has to be sent as one.
        let kept = with(&letter, text("Dear ____,"));
        assert!(!is_open(&letter, &kept));
        assert_eq!(
            edit_list(&[letter], &kept),
            [Edit {
                field_id: "one".into(),
                value: text("Dear ____,")
            }]
        );
    }

    #[test]
    fn emptying_a_required_answer_opens_it_again_and_emptying_an_optional_one_does_not() {
        let required = ReviewField {
            value: text("Ada"),
            ..field("one", "text")
        };
        let optional = ReviewField {
            required: false,
            ..required.clone()
        };
        assert!(is_open(&required, &with(&required, None)));
        let emptied = with(&optional, None);
        assert!(!is_open(&optional, &emptied));
        assert_eq!(value_in(&optional, &emptied), &None);
        assert_eq!(value_in(&optional, &Edits::new()), &text("Ada"));
    }

    #[test]
    fn typing_an_answer_back_to_what_it_was_is_no_change() {
        let name = ReviewField {
            value: list(&["a", "b"]),
            options: choices(2),
            ..field("one", "multi_select")
        };
        let mut edits = with(&name, list(&["a"]));
        assert_eq!(edits.len(), 1);
        edit(&mut edits, &name, list(&["a", "b"]));
        assert!(edits.is_empty());
    }

    #[test]
    fn only_answers_to_this_form_that_may_be_changed_are_sent() {
        let locked = ReviewField {
            editable: false,
            ..field("locked", "text")
        };
        let fields = [field("a", "text"), locked, field("b", "text")];
        let edit = |id: &str, value| Edit {
            field_id: id.into(),
            value,
        };
        let edits = edits_from(vec![
            edit("b", None),
            edit("locked", text("x")),
            edit("gone", text("x")),
        ]);
        assert_eq!(edit_list(&fields, &edits), [edit("b", None)]);
    }

    #[test]
    fn answers_read_in_the_words_of_the_form_and_never_as_codes() {
        let select = ReviewField {
            options: choices(3),
            value: text("c1"),
            shown: Some("The first".into()),
            ..field("one", "single_select")
        };
        assert_eq!(in_words(&select, &text("c1")), "The first");
        assert_eq!(in_words(&select, &text("c2")), "Choice 2");
        let many = ReviewField {
            options: choices(3),
            ..field("one", "multi_select")
        };
        assert_eq!(in_words(&many, &list(&["c0", "c2"])), "Choice 0, Choice 2");
        let country = ReviewField {
            value: text("DE"),
            shown: Some("Germany".into()),
            ..field("one", "text")
        };
        assert_eq!(in_words(&country, &text("DE")), "Germany");
        assert_eq!(in_words(&country, &text("Austria")), "Austria");
        let plain = [json!(true), json!(false), json!(null), json!(0), json!(" ")];
        let said = plain.map(|value| in_words(&field("one", "text"), &serde_json::from_value(value).unwrap()));
        assert_eq!(said, ["Yes", "No", "", "0", ""]);
    }

    #[test]
    fn the_form_keeps_the_companys_order_cut_where_the_section_changes() {
        let at = |id, section: Option<&str>| ReviewField {
            section: section.map(Into::into),
            ..field(id, "text")
        };
        let fields = [
            at("a", Some("You")),
            at("b", Some("You")),
            at("c", None),
            at("d", Some("You")),
        ];
        let cut: Vec<Vec<_>> = sections_of(&fields)
            .map(|part| part.iter().map(|field| field.field_id.as_str()).collect())
            .collect();
        assert_eq!(cut, [vec!["a", "b"], vec!["c"], vec!["d"]]);
    }

    #[test]
    fn a_companys_link_opens_only_when_it_is_a_plain_secure_address() {
        let urls = [
            "https://example.com/privacy",
            "javascript:alert(1)",
            "http://example.com",
            "data:text/html,x",
            "nope",
        ];
        let links = urls.map(|url| WebLink {
            label: "Read".into(),
            url: url.into(),
        });
        let safe: Vec<_> = safe_links(&links).map(|link| link.url.as_str()).collect();
        assert_eq!(safe, ["https://example.com/privacy"]);
    }

    #[test]
    fn after_the_form_changed_only_questions_that_are_really_new_are_called_new() {
        let asks = |id, label: &str, options| ReviewField {
            label: label.into(),
            options,
            ..field(id, "text")
        };
        let before = [asks("1", "Name", None), asks("2", "Notice", choices(2))];
        let name = ReviewField {
            value: text("Ada"),
            ..asks("9", "Name", None)
        };
        let after = [name, asks("2", "Notice", choices(3)), asks("3", "On call?", None)];
        let Changed { added, gone } = what_changed(&before, &after);
        let labels = |fields: Vec<&ReviewField>| fields.iter().map(|field| field.label.clone()).collect::<Vec<_>>();
        assert_eq!(
            (labels(added), labels(gone)),
            (vec!["Notice".into(), "On call?".into()], vec!["Notice".into()])
        );
    }
    #[test]
    fn what_is_left_to_the_person_or_came_back_is_read_first_and_every_line_once() {
        let form = ["a", "b", "c", "d"].map(|id| ReviewField {
            needs_answer: matches!(id, "b" | "d"),
            ..field(id, "text")
        });
        let read = |came_back: &[&str]| {
            let (asks, rest) = in_order(&form, |id| came_back.contains(&id.as_str()));
            [asks, rest].map(|fields| fields.iter().map(|field| field.field_id.as_str()).collect::<String>())
        };
        assert_eq!(read(&[]), ["bd", "ac"]);
        assert_eq!(read(&["a", "b", "gone"]), ["abd", "c"]);
    }

    #[test]
    fn only_a_text_stands_under_its_question() {
        assert!(!is_long("Ada") && !is_long(&"é".repeat(120)));
        assert!(is_long("Example Street 1\n10999 Berlin") && is_long(&"x".repeat(121)));
    }
}
