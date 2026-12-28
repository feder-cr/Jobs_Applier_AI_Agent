//! What a company asks of one that goes out without a review, when the resume and the details do not say it. All of it
//! goes at once, and the application with it.
use super::decide::{Foot, count};
use super::follow::{Mine, Told};
use super::foot::{FormFoot, use_guard};
use super::kept::use_kept;
use super::pen::{WALK, use_pen};
use super::sheet::{Reading, Sheet};
use crate::data::applications::answer;
use crate::data::to_its_end;
use contract::{ApiError, ApplicationDetail, Question, QuestionId, ReviewField};
use dioxus::prelude::*;
use rules::questions::{answers_for, asked_as};
use rules::review_form::Edits;
use ui::{Hint, News, say, tell_hawk, use_act, use_flight, use_keys};

const KEYS: &[Hint] = &[WALK[0], WALK[1], ("Ctrl Enter", "send")];

/// What a refusal is about: the question it names, or none.
fn problem(refusal: ApiError) -> Result<(QuestionId, String), String> {
    match refusal.extra.question_id {
        Some(id) => Ok((id, refusal.message)),
        None => Err(refusal.message),
    }
}

/// Which questions these are. Others are another form.
pub fn version(questions: &[Question]) -> String {
    let ids: Vec<_> = questions.iter().map(|one| one.question_id.as_str()).collect();
    ids.join(" ")
}

#[component]
pub fn Questions(
    detail: ApplicationDetail,
    /// The answers are on their way, or nobody waits for them any more.
    onsent: EventHandler<()>,
    /// What stands over the questions.
    head: Element,
    children: Element,
) -> Element {
    let mine = use_context::<Mine>();
    let ApplicationDetail {
        application: app,
        questions,
        ..
    } = detail;
    let reading = || {
        let said = questions
            .iter()
            .filter_map(|one| Some((one.question_id.as_str().into(), one.context.clone()?)));
        Reading {
            said: said.collect(),
            ..Reading::default()
        }
    };
    let reading = use_hook(reading);
    let fields = use_signal(|| questions.iter().map(asked_as).collect::<Vec<ReviewField>>());
    let mut pen = use_pen(fields.into(), Edits::new, reading);
    let (act, flight) = (use_act(), use_flight());

    let mut is_sent = use_signal(|| false);
    let own = version(&questions);
    use_kept(
        pen,
        &app.application_id,
        move || own.clone(),
        move || !is_sent() && !pen.edits.read().is_empty(),
    );
    let open = pen.waiting();
    let is_guarded = use_guard(open == 0 && !is_sent(), 0);
    let own = app.clone();
    use_effect(use_reactive!(|open| mine.tell(&own, Some(Told::ToGo(open)))));

    let own = app.clone();
    let send = move || {
        let (own, answers) = (own.clone(), answers_for(&questions, &pen.edits.peek()));
        async move {
            let answers = match answers {
                Ok(answers) => answers,
                Err(missing) => {
                    return pen.point(vec![(missing.as_str().into(), "This one needs an answer.".into())]);
                }
            };
            pen.trouble.set(None);
            let id = own.application_id.clone();
            let sending = to_its_end(async move {
                let answer = answer(id, answers).await.map_err(ApiError::from);
                mine.look_again();
                answer
            });
            match act.run(sending).await {
                Ok(_) => {
                    is_sent.set(true);
                    tell_hawk(News::Done);
                    let company = own.company.as_deref().unwrap_or("The company");
                    say(format!("{company} gets your answers with the application."));
                    flight.carry_off(64).await;
                }
                // Somebody answered on another device, or it is closed. What is known now says it.
                Err(refusal) if refusal.code == "not_waiting" => is_sent.set(true),
                Err(refusal) => {
                    match problem(refusal) {
                        Ok((id, words)) => pen.point(vec![(id.as_str().into(), words)]),
                        Err(words) => pen.trouble.set(Some(words)),
                    }
                    return;
                }
            }
            onsent.call(());
        }
    };
    let press = use_callback(move |()| {
        if open > 0 {
            pen.to_question(1);
        } else if !is_guarded() && !is_sent() && !act.is_busy() {
            spawn(send());
        }
    });
    use_keys(KEYS, move |key| {
        if key == "mod+Enter" {
            press.call(());
            return true;
        }
        pen.walk(key)
    });
    let button = if open > 0 { "Next question" } else { "Send the answers" };
    let trouble = pen.trouble.read().clone();
    let foot = Foot {
        count: count(open),
        is_wrong: trouble.is_some(),
        says: trouble.unwrap_or_else(|| "The application goes out with them.".into()),
    };
    rsx! {
        div { class: "pane-in",
            {head}
            Sheet { pen }
            {children}
        }
        FormFoot {
            foot,
            is_open: open > 0,
            button,
            busy: act.is_busy().then_some("Sending"),
            onpress: press,
            flight,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Extra;

    #[test]
    fn a_refused_answer_is_said_at_its_question() {
        let refusal = ApiError::new(422, "answer_refused", "A number only.");
        assert_eq!(problem(refusal.clone()), Err("A number only.".into()));
        let at_one = refusal.with(Extra {
            question_id: Some("q_1".into()),
            ..Extra::default()
        });
        assert_eq!(problem(at_one), Ok(("q_1".into(), "A number only.".into())));
    }
}
