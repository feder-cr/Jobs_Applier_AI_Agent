//! Applications without a review stop at a question nobody but the person can answer, and go on once the person did.

use contract::{
    AnswersInput, ApiError, Application, ApplicationId, Extra, Question, QuestionId, QuestionKind, Words, trimmed,
};

use super::form::question_of;
use super::read::{application_now, row_of};
use super::refresh::{apply_event, read_event};
use super::row::{Row, State};
use super::to_its_end;
use crate::people::Person;
use crate::service::{Answer, ApplicationStatus, Outcome, Refusal, ServiceError, StringOrList};
use crate::{Result, Server};

fn not_waiting() -> ApiError {
    let words = "This application has no open questions right now.";
    ApiError::new(409, "not_waiting", words)
}

fn invalid_answer(question: Option<QuestionId>, words: &str) -> ApiError {
    ApiError::new(422, "invalid_answer", words).with(Extra {
        question_id: question,
        ..Extra::default()
    })
}

pub async fn answer(server: &Server, person: &Person, id: &ApplicationId, input: AnswersInput) -> Result<Application> {
    let (here, person, id) = (server.clone(), person.clone(), id.clone());
    to_its_end(server, async move {
        give(&here, &person, &id, input).await?;
        application_now(&here, &person, &id).await
    })
    .await
}

async fn give(server: &Server, person: &Person, id: &ApplicationId, input: AnswersInput) -> Result<()> {
    let Row {
        id,
        sent_id: Some(sent_id),
        state: State::Accepted,
        ..
    } = row_of(server, person, id).await?
    else {
        return Err(not_waiting().into());
    };
    let event = read_event(server, person.id, id, &sent_id, None).await?;
    let event = event.ok_or_else(not_waiting)?;
    apply_event(server, person.id, id, event.clone()).await?;
    if event.status != ApplicationStatus::NeedsAnswers {
        return Err(not_waiting().into());
    }
    let questions = event.questions.into_iter().flatten().map(question_of).collect();
    let answers = checked(questions, input)?;
    let service = server.service_for(person.id);
    if let Err(error) = service.answer(&sent_id, answers).await {
        match (error.outcome(), error) {
            (Outcome::Later, error) => return Err(error.into()),
            (Outcome::Refused, ServiceError::Refused(refusal)) => return Err(refusal_of(refusal).into()),
            _ => {
                // It is never sent a second time from here: we look what became of it.
                let after = service.application(&sent_id).await.ok();
                let news = after.filter(|after| after.event_id != event.event_id).ok_or_else(|| {
                    let words = "AIHawk could not tell whether your answers arrived. Open the application again in a \
                                 minute.";
                    ApiError::new(503, "unknown_outcome", words)
                })?;
                // Whatever it says now, new questions too, is what the person has to see.
                apply_event(server, person.id, id, news).await?;
                return Ok(());
            }
        }
    }
    // Only while these are still the questions that were answered: a look in the meantime may have brought new ones.
    sqlx::query(
        "UPDATE applications SET status = 'SUBMITTING', reads = 0, next_read_at = now() + interval '5 seconds',
           updated_at = now()
         WHERE id = $1 AND status = 'NEEDS_ANSWERS' AND last_event_id = $2",
    )
    .bind(id)
    .bind(event.event_id)
    .execute(&server.db)
    .await?;
    Ok(())
}

/// Every open question has to have an answer, and one its form takes.
fn checked(questions: Vec<Question>, AnswersInput { answers }: AnswersInput) -> Result<Vec<Answer>, ApiError> {
    let asked = |id: &QuestionId| questions.iter().any(|question| question.question_id == *id);
    if let Some(gone) = answers.iter().find(|answer| !asked(&answer.question_id)) {
        let words = "The questions changed. Read them again and answer those.";
        return Err(invalid_answer(Some(gone.question_id.clone()), words));
    }
    let check = |question: Question| {
        let given = answers
            .iter()
            .rfind(|answer| answer.question_id == question.question_id);
        let mut value: Vec<String> = match given.map(|answer| &answer.value) {
            None => Vec::new(),
            Some(Words::One(text)) => vec![trimmed(text).to_owned()],
            Some(Words::Several(texts)) => texts.iter().map(|text| trimmed(text).to_owned()).collect(),
        };
        let offered = |one: &String| {
            let mut choices = question.choices.iter().flatten();
            choices.any(|choice| choice.value == *one)
        };
        let several = question.kind == QuestionKind::Choices;
        let wrong = if value.iter().all(String::is_empty) {
            "Every question needs an answer."
        } else if !several && value.len() > 1 {
            "This question takes one answer."
        } else if question.choices.is_some() && !value.iter().all(offered) {
            "Choose one of the answers listed."
        } else {
            return Ok(Answer {
                question_id: question.question_id.into_string(),
                value: match several {
                    true => StringOrList::List(value),
                    false => StringOrList::String(value.swap_remove(0)),
                },
            });
        };
        Err(invalid_answer(Some(question.question_id), wrong))
    };
    questions.into_iter().map(check).collect()
}

fn refusal_of(refusal: Refusal) -> ApiError {
    if refusal.status != 422 {
        return not_waiting();
    }
    let words = match refusal.code.as_deref() {
        Some("missing_fields") => "Every question needs an answer.",
        _ => "The company's form does not take this answer.",
    };
    let first = refusal.missing_fields.into_iter().next();
    invalid_answer(first.map(Into::into), words)
}
