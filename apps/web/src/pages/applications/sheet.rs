//! A company's form as it would be sent: first what waits for the person, then what is filled in, a line for each. Every
//! answer that may be changed is changed where it stands.
use super::control::{Answer, is_group};
use super::pen::Pen;
use contract::{FieldId, ReviewField};
use dioxus::prelude::*;
use rules::review_form::{
    Control, Edits, Value, control_for, in_order, in_words, is_open, is_resume, safe_links, value_in,
};
use std::collections::{HashMap, HashSet};
use ui::{Button, Dot, Icon, Sign};

/// What a form is besides its fields and what was changed in them.
#[derive(Clone, PartialEq, Default)]
pub struct Reading {
    /// What the company did not take, by field.
    pub problems: HashMap<FieldId, String>,
    /// All that it did not take since the page was opened. It stays among the questions once it is put right.
    pub returned: HashSet<FieldId>,
    /// What the company says to a question, under it.
    pub said: HashMap<FieldId, String>,
    /// The form can no longer be sent. It is shown to be read, and nothing in it waits.
    pub is_closed: bool,
    /// Where the resume that goes along can be opened.
    pub resume: Option<&'static str>,
}

impl Reading {
    pub fn waits(&self, field: &ReviewField, edits: &Edits) -> bool {
        !self.is_closed && (is_open(field, edits) || self.problems.contains_key(&field.field_id))
    }
}

/// The lines in the order they are seen in, which the keys follow too: their places in the form.
pub fn seen(fields: &[ReviewField], returned: &HashSet<FieldId>) -> Vec<usize> {
    let (asks, rest) = in_order(fields, |id| returned.contains(id));
    let place = |one: &ReviewField| fields.iter().position(|field| field.field_id == one.field_id);
    asks.into_iter().chain(rest).filter_map(place).collect()
}

/// What of a line gets the focus: what one answers with, or else the line itself, which can only be read.
pub fn focus_on(at: usize, field: &ReviewField) -> String {
    let row = format!("#line-{at}");
    if control_for(field) == Control::Reading || !field.editable && !field.removable {
        return row;
    }
    ["input", "select", "textarea", "button"]
        .map(|control| format!("{row} {control}"))
        .join(", ")
}

#[component]
pub fn Sheet(
    pen: Pen,
    /// Help with one question, under it.
    #[props(default)]
    help: Option<(FieldId, Element)>,
) -> Element {
    let (fields, edits, reading) = (pen.fields.read(), pen.edits.read(), pen.reading.read());
    // The filled-in line that is being changed, and what stood in it before.
    let editing = use_signal(|| None::<(FieldId, Value)>);
    let (asks, rest) = in_order(&fields, |id| reading.returned.contains(id));
    let place = |one: &ReviewField| {
        let at = fields.iter().position(|field| field.field_id == one.field_id);
        at.unwrap_or_default()
    };
    let (title, says) = if reading.is_closed {
        ("What was filled in", None)
    } else {
        let says = "From your resume and profile. Press a line to change it.";
        ("Filled in for you", Some(says))
    };
    rsx! {
        if !asks.is_empty() {
            section { class: "asks", "aria-label": "Questions for you",
                for field in asks {
                    Ask {
                        key: "{field.field_id}",
                        at: place(field),
                        value: value_in(field, &edits).clone(),
                        is_changed: edits.contains_key(&field.field_id),
                        waits: reading.waits(field, &edits),
                        problem: reading.problems.get(&field.field_id).cloned(),
                        said: reading.said.get(&field.field_id).cloned(),
                        is_closed: reading.is_closed,
                        help: help.as_ref().filter(|(id, _)| *id == field.field_id).map(|(_, help)| help.clone()),
                        field: field.clone(),
                        pen,
                    }
                }
            }
        }
        if !rest.is_empty() {
            section { class: "filled", "aria-labelledby": "filled-title",
                h3 { class: "part-title", id: "filled-title", "{title}" }
                if let Some(says) = says {
                    p { class: "soft", "{says}" }
                }
                dl { class: "facts",
                    for field in rest {
                        Line {
                            key: "{field.field_id}",
                            at: place(field),
                            value: value_in(field, &edits).clone(),
                            is_changed: edits.contains_key(&field.field_id),
                            waits: reading.waits(field, &edits),
                            is_closed: reading.is_closed,
                            resume: reading.resume.filter(|_| is_resume(field)),
                            field: field.clone(),
                            editing,
                            pen,
                        }
                    }
                }
            }
        }
    }
}

/// Pages that the company wants to be read. They open outside, and only over a secure address.
#[component]
fn Links(field: ReviewField) -> Element {
    rsx! {
        for link in safe_links(&field.links) {
            p { key: "{link.url}", class: "hint",
                a { class: "link", href: "{link.url}", target: "_blank", rel: "noopener noreferrer nofollow",
                    if link.label.is_empty() { "{link.url}" } else { "{link.label}" }
                }
            }
        }
    }
}

/// A question that waits for the person, or did.
#[component]
fn Ask(
    at: usize,
    field: ReviewField,
    value: Value,
    is_changed: bool,
    waits: bool,
    problem: Option<String>,
    said: Option<String>,
    is_closed: bool,
    help: Option<Element>,
    pen: Pen,
) -> Element {
    let mut here = pen.here;
    let id = format!("answer-{at}");
    let wrong = problem.as_ref().map(|_| format!("wrong-{at}"));
    let name = rsx! {
        if waits {
            Dot {}
            span { class: "sr", "Open: " }
        }
        span {
            "{field.label}"
            if !field.required && field.editable {
                span { class: "soft", " (optional)" }
            }
        }
    };
    let own = field.field_id.clone();
    let onanswer = move |value| pen.answer(&own, value);
    let answer = if is_closed || !field.editable {
        let words = in_words(&field, &value);
        rsx! { p { if words.is_empty() { span { class: "soft", "Left empty" } } else { "{words}" } } }
    } else {
        rsx! { Answer { id: "{id}", field: field.clone(), value: value.clone(), onanswer, wrong: wrong.clone() } }
    };
    let draft = field.draft.clone();
    let is_drafts = draft.as_ref().is_some_and(|draft| value.as_ref() == Some(&draft.value));
    let has_blank = waits && !is_changed && !in_words(&field, &field.value).is_empty() && problem.is_none();
    let proposal = draft.filter(|_| !is_changed && !is_closed).map(|draft| {
        let words = in_words(
            &ReviewField {
                shown: None,
                ..field.clone()
            },
            &Some(draft.value.clone()),
        );
        let own = field.field_id.clone();
        rsx! {
            div { class: "draft",
                p { class: "soft", "Your AI suggests" }
                p { "{words}" }
                p { class: "soft", "Based on: {draft.basis}" }
                Button {
                    onclick: move |_| {
                        pen.answer(&own, Some(draft.value.clone()));
                        pen.focus_line(at);
                    },
                    "Use this answer"
                }
            }
        }
    });
    let under = rsx! {
        if let (Some(id), Some(problem)) = (wrong.clone(), problem) {
            p { class: "wrong", id, "{problem}" }
        }
        if let Some(said) = said {
            p { class: "hint", "{said}" }
        }
        if has_blank {
            p { class: "hint", "There is a blank left to fill in." }
        }
        Links { field: field.clone() }
        {proposal}
        if is_drafts {
            p { class: "hint", "From your AI, kept by you" }
        }
        if let Some(help) = help {
            div { class: "ask-foot", {help} }
        }
    };
    let row = format!("line-{at}");
    let onfocusin = move |_| here.set(Some(at));
    if is_group(&field) {
        rsx! {
            fieldset { class: "ask", id: row, tabindex: "-1", "aria-describedby": wrong, onfocusin,
                legend { {name} }
                {answer}
                {under}
            }
        }
    } else {
        rsx! {
            div { class: "ask", id: row, tabindex: "-1", onfocusin,
                label { class: "q", r#for: id, {name} }
                {answer}
                {under}
            }
        }
    }
}

/// A line that is filled in. A press on it gets what it is answered with, and Enter puts that away again.
#[component]
fn Line(
    at: usize,
    field: ReviewField,
    value: Value,
    is_changed: bool,
    waits: bool,
    is_closed: bool,
    resume: Option<&'static str>,
    editing: Signal<Option<(FieldId, Value)>>,
    pen: Pen,
) -> Element {
    let mut here = pen.here;
    let own = field.field_id.clone();
    let before = editing.read().as_ref().filter(|(id, _)| *id == own).cloned();
    let control = control_for(&field);
    let may = field.editable && !is_closed && !matches!(control, Control::File | Control::Reading);
    let is_out = may && (before.is_some() || waits);
    let words = in_words(&field, &value);
    let is_drafts = is_changed
        && field
            .draft
            .as_ref()
            .is_some_and(|draft| value.as_ref() == Some(&draft.value));
    let empty = rsx! { span { class: "soft", "Left empty" } };
    let answer = if is_out {
        let own = own.clone();
        rsx! {
            Answer {
                id: "answer-{at}",
                field: field.clone(),
                value,
                onanswer: move |value| pen.answer(&own, value),
            }
        }
    } else if control == Control::File {
        let file = field.file_name.clone().unwrap_or_else(|| "A file".into());
        let own = own.clone();
        rsx! {
            if is_changed { s { class: "soft", "{file}" } } else { "{file}" }
            if let Some(resume) = resume {
                " "
                a { class: "link", href: resume, target: "_blank", rel: "noopener", "Open" }
            }
            if field.removable && !is_closed {
                " "
                button {
                    class: "link",
                    r#type: "button",
                    onclick: move |_| if is_changed { pen.undo(&own) } else { pen.answer(&own, None) },
                    if is_changed { "Put it back" } else { "Leave it out" }
                }
            }
        }
    } else if may {
        let (own, had) = (own.clone(), value.clone());
        rsx! {
            button {
                class: "change",
                r#type: "button",
                onclick: move |_| {
                    editing.set(Some((own.clone(), had.clone())));
                    pen.focus_line(at);
                },
                if words.is_empty() { {empty} } else { "{words}" }
                Icon { sign: Sign::Pen }
                span { class: "sr", ". Change" }
            }
        }
    } else if words.is_empty() && control != Control::Reading {
        empty
    } else {
        rsx! { "{words}" }
    };
    let name = if is_out && !is_group(&field) {
        rsx! { label { r#for: "answer-{at}", "{field.label}" } }
    } else {
        rsx! { "{field.label}" }
    };
    let one_line = control != Control::Text;
    let typed = own.clone();
    let onkeydown = move |event: KeyboardEvent| {
        let Some((_, had)) = before.clone() else { return };
        // With Ctrl it is the key that sends, which is the page's.
        if !event.modifiers().is_empty() || event.is_composing() {
            return;
        }
        match event.key() {
            Key::Named(NamedKey::Escape) => pen.answer(&typed, had),
            Key::Named(NamedKey::Enter) if one_line => {}
            _ => return,
        }
        event.prevent_default();
        editing.set(None);
        pen.focus_line(at);
    };
    rsx! {
        div { id: "line-{at}", tabindex: "-1", onfocusin: move |_| here.set(Some(at)), onkeydown,
            dt { id: "name-{at}",
                if waits {
                    Dot {}
                    " "
                }
                {name}
            }
            dd {
                role: is_out.then_some("group"),
                "aria-labelledby": is_out.then(|| format!("name-{at}")),
                {answer}
                Links { field: field.clone() }
            }
            if is_changed && control != Control::File && !waits {
                dd { class: "from",
                    if is_drafts { "From your AI, kept by you " } else { "You answered " }
                    button {
                        class: "link",
                        r#type: "button",
                        onclick: move |_| {
                            pen.undo(&own);
                            editing.set(None);
                            pen.focus_line(at);
                        },
                        "Undo"
                    }
                }
            }
        }
    }
}

/// The answers of an application that was sent, or not. They can only be read.
#[component]
pub fn Given(title: &'static str, answers: Vec<contract::GivenAnswer>) -> Element {
    rsx! {
        section { class: "filled", "aria-labelledby": "given-title",
            h3 { class: "part-title", id: "given-title", "{title}" }
            dl { class: "facts",
                // A form can ask the same thing twice.
                for (at , answer) in answers.into_iter().enumerate() {
                    div { key: "{at}",
                        dt { "{answer.label}" }
                        dd {
                            if answer.value.is_empty() {
                                span { class: "soft", "Left empty" }
                            } else {
                                "{answer.value}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::decide::tests::{field, text};
    use super::*;

    #[test]
    fn what_came_back_from_the_company_joins_the_questions_on_top() {
        let filled = |id| ReviewField {
            needs_answer: false,
            value: text("Ada"),
            ..field(id, id)
        };
        let fields = [filled("name"), field("why", "Why us?"), filled("salary")];
        assert_eq!(seen(&fields, &HashSet::new()), [1, 0, 2]);
        assert_eq!(seen(&fields, &HashSet::from(["salary".into()])), [1, 2, 0]);
    }

    #[test]
    fn a_form_that_can_no_longer_be_sent_waits_for_nothing() {
        let open = field("why", "Why us?");
        let filled = ReviewField {
            needs_answer: false,
            ..field("salary", "Your salary?")
        };
        let mut reading = Reading::default();
        assert!(reading.waits(&open, &Edits::new()));
        assert!(!reading.waits(&filled, &Edits::new()));
        reading.problems.insert("salary".into(), "A number only.".into());
        assert!(reading.waits(&filled, &Edits::new()));
        reading.is_closed = true;
        assert!(!reading.waits(&open, &Edits::new()) && !reading.waits(&filled, &Edits::new()));
    }

    #[test]
    fn the_focus_goes_to_what_one_answers_with() {
        assert!(focus_on(3, &field("why", "Why us?")).starts_with("#line-3 input, "));
        let read = ReviewField {
            kind: "display".into(),
            ..field("past", "Marlin Freight")
        };
        assert_eq!(focus_on(0, &read), "#line-0");
        let fixed = ReviewField {
            editable: false,
            ..field("email", "Email")
        };
        assert_eq!(focus_on(1, &fixed), "#line-1");
    }
}
