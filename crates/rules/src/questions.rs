//! The questions of an application that goes out without a review, answered with the same controls as the review.

use crate::review_form::{Edits, is_answer};
use contract::{Answer, AnswersInput, FieldValue, Question, QuestionId, QuestionKind, ReviewField, Words, trimmed};

/// The question as a line of a form.
pub fn asked_as(question: &Question) -> ReviewField {
    // A yes or no with the company's own words for it is a choice between those words.
    let own_words = question.choices.as_ref().is_some_and(|choices| !choices.is_empty());
    let kind = match question.kind {
        QuestionKind::Text => "textarea",
        QuestionKind::YesNo if !own_words => "boolean",
        QuestionKind::Choice | QuestionKind::YesNo => "single_select",
        QuestionKind::Choices => "multi_select",
        QuestionKind::Date => "date",
    };
    ReviewField {
        field_id: question.question_id.as_str().into(),
        section: None,
        label: question.label.clone(),
        kind: kind.into(),
        value: None,
        shown: None,
        options: if kind == "boolean" {
            None
        } else {
            question.choices.clone()
        },
        required: true,
        editable: true,
        needs_answer: true,
        file_name: None,
        removable: false,
        links: vec![],
        draft: None,
    }
}

/// The answers as they are sent, or the first question that has none: the company takes all of them at once.
pub fn answers_for(questions: &[Question], given: &Edits) -> Result<AnswersInput, QuestionId> {
    let answer = |question: &Question| -> Result<Answer, QuestionId> {
        let id = &question.question_id;
        let value = given
            .get(id.as_str())
            .filter(|value| is_answer(value))
            .and_then(Option::as_ref);
        let value = match value.ok_or_else(|| id.clone())? {
            FieldValue::Flag(yes) => Words::One(if *yes { "Yes" } else { "No" }.into()),
            FieldValue::List(list) => Words::Several(list.clone()),
            FieldValue::Text(text) => Words::One(trimmed(text).into()),
            FieldValue::Number(number) => Words::One(number.to_string()),
        };
        Ok(Answer {
            question_id: id.clone(),
            value,
        })
    };
    Ok(AnswersInput {
        answers: questions.iter().map(answer).collect::<Result<_, _>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review_form::{Control, control_for};
    use contract::Choice;
    use serde_json::json;

    fn ask(kind: QuestionKind, choices: Option<Vec<Choice>>) -> Question {
        Question {
            question_id: kind.as_str().into(),
            label: "?".into(),
            kind,
            choices,
            context: None,
        }
    }

    #[test]
    fn a_question_outside_a_review_gets_the_control_its_kind_asks_for() {
        let two = Some(
            ["a", "b"]
                .map(|one| Choice {
                    label: one.to_uppercase(),
                    value: one.into(),
                })
                .to_vec(),
        );
        let control = |kind, choices: &Option<Vec<Choice>>| control_for(&asked_as(&ask(kind, choices.clone())));
        assert_eq!(control(QuestionKind::Text, &None), Control::Text);
        assert_eq!(control(QuestionKind::Choice, &two), Control::One);
        assert_eq!(control(QuestionKind::Choices, &two), Control::Many);
        assert_eq!(control(QuestionKind::YesNo, &None), Control::YesNo);
        assert_eq!(control(QuestionKind::YesNo, &two), Control::One);
        assert_eq!(control(QuestionKind::Date, &None), Control::Date);
    }

    #[test]
    fn the_answers_go_together_or_not_at_all() {
        let questions = [QuestionKind::YesNo, QuestionKind::Choices, QuestionKind::Text].map(|kind| ask(kind, None));
        let mut given = Edits::from([
            ("yes_no".into(), Some(FieldValue::Flag(false))),
            ("choices".into(), Some(FieldValue::List(vec!["a".into()]))),
        ]);
        assert_eq!(answers_for(&questions, &given), Err("text".into()));
        given.insert("text".into(), Some(FieldValue::Text(" Two years. ".into())));
        let sent = json!(answers_for(&questions, &given).unwrap());
        let expected = json!({ "answers": [
            { "questionId": "yes_no", "value": "No" },
            { "questionId": "choices", "value": ["a"] },
            { "questionId": "text", "value": "Two years." },
        ] });
        assert_eq!(sent, expected);
        assert!(contract::read::<AnswersInput>(sent).is_ok());
    }
}
