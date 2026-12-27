//! What one answers a question of a company's form with.
use contract::{Choice as Offered, FieldValue, ReviewField};
use dioxus::prelude::*;
use rules::review_form::{Control, Value, control_for};
use ui::{Choice, Lines, Opt, Select};

/// The contract's, for one answer.
const LONGEST: &str = "10000";
/// A longer list of boxes is looked through by typing.
const FEW: usize = 10;

/// Whether it is several buttons, which share one name over them, or one control with a label.
pub fn is_group(field: &ReviewField) -> bool {
    matches!(
        control_for(field),
        Control::YesNo | Control::One | Control::Many | Control::Tick
    )
}

/// Emptying a field leaves the question empty, which the form knows as nothing.
fn typed(text: String) -> Value {
    (!text.is_empty()).then_some(FieldValue::Text(text))
}

/// A value as it stands in a field to type in.
fn text_of(value: &Value) -> String {
    match value {
        None => String::new(),
        Some(FieldValue::Text(text)) => text.clone(),
        Some(FieldValue::Number(number)) => number.to_string(),
        Some(FieldValue::Flag(yes)) => yes.to_string(),
        Some(FieldValue::List(texts)) => texts.first().cloned().unwrap_or_default(),
    }
}

/// "2026-12-24". A date that a company wrote its own way is no such day, and stays a text.
fn is_day(text: &str) -> bool {
    let shaped = |(at, one): (usize, u8)| {
        if at == 4 || at == 7 {
            one == b'-'
        } else {
            one.is_ascii_digit()
        }
    };
    text.len() == 10 && text.bytes().enumerate().all(shaped)
}

/// The chosen ones after a box was pressed, in the order of the form and not in the one they were pressed in.
fn chosen_after(options: &[Offered], chosen: &[String], pressed: &str, is_on: bool) -> Value {
    let stays = |one: &&Offered| {
        if one.value == pressed {
            is_on
        } else {
            chosen.contains(&one.value)
        }
    };
    let list = options.iter().filter(stays).map(|one| one.value.clone());
    Some(FieldValue::List(list.collect()))
}

/// The boxes of a long list that are shown: those that are ticked, and the first that fit what was typed.
fn listed<'a>(options: &'a [Offered], chosen: &[String], filter: &str) -> (Vec<&'a Offered>, usize) {
    let filter = filter.trim().to_lowercase();
    let mut room = if options.len() > FEW { FEW } else { options.len() };
    let mut left_out = 0;
    let shown = options.iter().filter(|one| {
        if chosen.contains(&one.value) {
            return true;
        }
        if !one.label.to_lowercase().contains(&filter) {
            return false;
        }
        let fits = room > 0;
        if fits {
            room -= 1;
        } else {
            left_out += 1;
        }
        fits
    });
    (shown.collect(), left_out)
}

/// The control for one line of the form. Its `id` is also the name its buttons share.
#[component]
pub fn Answer(
    id: String,
    field: ReviewField,
    value: Value,
    onanswer: EventHandler<Value>,
    /// The id of what is wrong with it, under it.
    wrong: Option<String>,
) -> Element {
    let mut filter = use_signal(String::new);
    let options = field.options.as_deref().unwrap_or_default();
    let text = text_of(&value);
    let invalid = wrong.as_ref().map(|_| "true");
    let kind = match control_for(&field) {
        Control::Text => {
            return rsx! {
                Lines {
                    id,
                    value: text,
                    oninput: move |text| onanswer.call(typed(text)),
                    rows: "4",
                    maxlength: LONGEST,
                    "aria-invalid": invalid,
                    "aria-describedby": wrong,
                }
            };
        }
        Control::YesNo => {
            return rsx! {
                div { class: "choices",
                    for (yes , words) in [(true, "Yes"), (false, "No")] {
                        Choice {
                            key: "{words}",
                            name: "{id}",
                            value: words,
                            checked: value == Some(FieldValue::Flag(yes)),
                            onchange: move |_| onanswer.call(Some(FieldValue::Flag(yes))),
                            "{words}"
                        }
                    }
                }
            };
        }
        Control::One => {
            return rsx! {
                div { class: "choices",
                    for Offered { label , value } in options.iter().cloned() {
                        Choice {
                            key: "{value}",
                            name: "{id}",
                            value: "{value}",
                            checked: text == value,
                            onchange: move |_| onanswer.call(Some(FieldValue::Text(value.clone()))),
                            "{label}"
                        }
                    }
                }
            };
        }
        Control::List => {
            let none = if field.required { "Choose one" } else { "No answer" };
            let all = options.iter().map(|one| (one.value.clone(), one.label.clone()));
            return rsx! {
                Select {
                    id,
                    label: field.label.clone(),
                    unnamed: true,
                    options: [(String::new(), none.to_owned())].into_iter().chain(all).collect::<Vec<_>>(),
                    value: text,
                    onchange: move |text| onanswer.call(typed(text)),
                    "aria-invalid": invalid,
                    "aria-describedby": wrong,
                }
            };
        }
        Control::Many => {
            let chosen = match &value {
                Some(FieldValue::List(chosen)) => chosen.clone(),
                _ => Vec::new(),
            };
            let (shown, left_out) = listed(options, &chosen, &filter.read());
            let shown: Vec<_> = shown.into_iter().cloned().collect();
            return rsx! {
                if options.len() > FEW {
                    input {
                        class: "field",
                        r#type: "search",
                        "aria-label": "Find a choice",
                        placeholder: "Find in {options.len()} choices",
                        value: "{filter}",
                        oninput: move |event| filter.set(event.value()),
                    }
                }
                div { class: "choices",
                    for Offered { label , value } in shown {
                        Choice {
                            key: "{value}",
                            name: "{id}",
                            value: "{value}",
                            many: true,
                            checked: chosen.contains(&value),
                            onchange: {
                                let (field, chosen) = (field.clone(), chosen.clone());
                                move |is_on| {
                                    let options = field.options.as_deref().unwrap_or_default();
                                    onanswer.call(chosen_after(options, &chosen, &value, is_on));
                                }
                            },
                            "{label}"
                        }
                    }
                }
                if left_out > 0 {
                    p { class: "hint", "{left_out} more. Type to find them." }
                }
            };
        }
        Control::Tick => {
            return rsx! {
                Opt {
                    name: id,
                    checked: value == Some(FieldValue::Flag(true)),
                    onchange: move |is_on| onanswer.call(Some(FieldValue::Flag(is_on))),
                    "{field.label}"
                }
            };
        }
        // These are only read.
        Control::File | Control::Reading => return rsx! {},
        Control::Date if text.is_empty() || is_day(&text) => "date",
        Control::Email => "email",
        Control::Phone => "tel",
        Control::Link => "url",
        Control::Line | Control::Date => "text",
    };
    rsx! {
        input {
            class: "field",
            id: "{id}",
            r#type: kind,
            value: "{text}",
            maxlength: LONGEST,
            "aria-invalid": invalid,
            "aria-describedby": wrong,
            oninput: move |event| onanswer.call(typed(event.value())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(labels: &[&str]) -> Vec<Offered> {
        let option = |label: &&str| Offered {
            label: (*label).into(),
            value: label.to_lowercase(),
        };
        labels.iter().map(option).collect()
    }

    fn list(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn an_emptied_field_is_nothing_and_not_an_empty_text() {
        assert_eq!(typed(String::new()), None);
        assert_eq!(typed(" ".into()), Some(FieldValue::Text(" ".into())));
        assert_eq!(text_of(&typed("88000".into())), "88000");
        assert_eq!(text_of(&Some(FieldValue::Number(6.into()))), "6");
    }

    #[test]
    fn a_date_the_company_wrote_its_own_way_stays_as_it_wrote_it() {
        assert!(is_day("2027-02-01"));
        for other in ["1 February 2027", "2027-2-1", "2027/02/01", ""] {
            assert!(!is_day(other), "{other}");
        }
    }

    #[test]
    fn several_answers_keep_the_order_of_the_form() {
        let all = options(&["Python", "Go", "Rust"]);
        let after = |chosen: &[&str], pressed, is_on| chosen_after(&all, &list(chosen), pressed, is_on);
        assert_eq!(
            after(&["rust"], "python", true),
            Some(FieldValue::List(list(&["python", "rust"])))
        );
        assert_eq!(
            after(&["python", "rust"], "python", false),
            Some(FieldValue::List(list(&["rust"])))
        );
        assert_eq!(after(&["rust"], "rust", false), Some(FieldValue::List(vec![])));
    }

    #[test]
    fn a_long_list_shows_what_is_ticked_and_what_fits_the_words() {
        let names: Vec<_> = (0..14).map(|at| format!("Skill {at}")).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let all = options(&names);
        let shown = |chosen: &[&str], filter| {
            let (shown, left_out) = listed(&all, &list(chosen), filter);
            (shown.iter().map(|one| one.label.clone()).collect::<Vec<_>>(), left_out)
        };
        assert_eq!((shown(&[], "").0.len(), shown(&[], "").1), (10, 4));
        let (labels, left_out) = shown(&["skill 13"], " SKILL 1");
        assert_eq!(labels, ["Skill 1", "Skill 10", "Skill 11", "Skill 12", "Skill 13"]);
        assert_eq!(left_out, 0);
        assert_eq!(shown(&["skill 13"], "nothing").0, ["Skill 13"]);
        let few = options(&["A", "B"]);
        assert_eq!(listed(&few, &[], "").0.len(), 2);
    }
}
