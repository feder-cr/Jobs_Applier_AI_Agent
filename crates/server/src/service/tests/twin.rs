//! The twin stands for the service in every other test, so its own rules are checked here against the documentation.

use store::PersonId;

use super::*;
use crate::service::twin::{Call, Mishap, Twin, TwinService, invented_form, refusal};

fn someone() -> Arc<TwinService> {
    Twin::default().member(PersonId(Uuid::new_v4()))
}

async fn apply(service: &TwinService, listing: &str) -> Answered<String> {
    let accepted = service.apply(&body(listing), ids()).await?;
    Ok(accepted.application_id)
}

fn code<T: std::fmt::Debug>(answer: Answered<T>) -> String {
    answer.unwrap_err().code().expect("it was refused").to_owned()
}

fn missing<T: std::fmt::Debug>(answer: Answered<T>) -> Vec<String> {
    match answer {
        Err(ServiceError::Refused(refusal)) => refusal.missing_fields,
        other => panic!("{other:?}"),
    }
}

const WEEKENDS: (&str, &str) = ("weekends", "1");

#[tokio::test]
async fn a_search_takes_words_of_a_title_places_and_pages() {
    let service = someone();
    let asked = |words: &str| CatalogJobsQuery {
        q: Some(words.into()),
        ..Default::default()
    };
    let found = async |query: CatalogJobsQuery| -> Vec<String> {
        let page = service.search_jobs(&query).await.unwrap();
        page.jobs.into_iter().map(|job| job.listing_id).collect()
    };
    let in_germany = CatalogJobsQuery {
        country: Some("DE".into()),
        ..asked("backend engineer")
    };
    assert_eq!(found(in_germany).await, ["job_berlin"]);
    let remote = CatalogJobsQuery {
        workplace_type: Some(WorkplaceType::Remote),
        ..asked("engineer")
    };
    assert_eq!(found(remote).await, ["job_remote"]);
    let open = CatalogJobsQuery {
        can_apply: Some(true),
        ..asked("engineer")
    };
    assert_eq!(found(open).await, ["job_austin", "job_berlin", "job_remote"]);
    let old = CatalogJobsQuery {
        posted_within_days: Some(30),
        ..asked("engineer")
    };
    assert!(found(old).await.contains(&"job_old".into()));
    let two = CatalogJobsQuery {
        limit: Some(2),
        ..asked("engineer")
    };
    let cursor = service.search_jobs(&two).await.unwrap().pagination.next_cursor;
    assert!(cursor.is_some());
    let next = CatalogJobsQuery {
        cursor: cursor.clone(),
        ..two
    };
    assert_eq!(found(next).await, ["job_remote", "job_closed_door"]);
    let another = CatalogJobsQuery {
        cursor,
        ..asked("nurse")
    };
    assert_eq!(code(service.search_jobs(&another).await), "invalid_cursor");
    let nothing = CatalogJobsQuery {
        country: Some("US".into()),
        ..Default::default()
    };
    assert_eq!(code(service.search_jobs(&nothing).await), "invalid_input");
}

#[tokio::test]
async fn a_repeated_call_is_the_same_application_and_another_for_the_job_is_refused_until_it_failed() {
    let service = someone();
    let ids = ids();
    let first = service.apply(&body("job_austin"), ids).await.unwrap();
    let again = service.apply(&body("job_austin"), ids).await.unwrap();
    assert_eq!(
        (&again.application_id, again.status),
        (&first.application_id, ApplicationStatus::Queued)
    );
    let mut other = body("job_austin");
    other.review_before_submit = false;
    assert_eq!(code(service.apply(&other, ids).await), "idempotency_conflict");
    assert_eq!(code(apply(&service, "job_austin").await), "already_applied");
    service.fail(&first.application_id, FailureReason::SiteUnavailable, true);
    let second = apply(&service, "job_austin").await.unwrap();
    service.fail(&second, FailureReason::OutcomeUnconfirmed, false);
    assert_eq!(code(apply(&service, "job_austin").await), "already_applied");
}

#[tokio::test]
async fn a_review_an_open_question_wrong_edits_approval_another_form_sent() {
    let service = someone();
    let id = apply(&service, "job_austin").await.unwrap();
    let approve = async |review: &str, edits: &[(&str, &str)]| {
        service
            .review(&id, &decision(review, ReviewDecision::Approve, edits))
            .await
    };
    let first = service.ask_review(&id, invented_form()).review_id;
    let open = approve(&first, &[]).await;
    assert_eq!(
        (code(open.clone()), missing(open)),
        ("missing_fields".into(), vec!["weekends".into()])
    );
    assert_eq!(code(approve(&first, &[("weekends", "maybe")]).await), "invalid_edit");
    assert_eq!(missing(approve(&first, &[WEEKENDS, ("email", "x")]).await), ["email"]);
    let changed = service.ask_review(&id, invented_form()).review_id;
    assert_eq!(code(approve(&first, &[WEEKENDS]).await), "review_outdated");
    let approved = approve(&changed, &[WEEKENDS]).await.unwrap();
    let ReviewApplicationResult::ApplicationAccepted(approved) = approved else {
        panic!("{approved:?}")
    };
    assert_eq!(approved.status, ApplicationStatus::Submitting);
    assert_eq!(code(approve(&changed, &[WEEKENDS]).await), "not_awaiting_review");
    service.submit(&id, SubmissionProof::ConfirmationPage);
    let event = service.application(&id).await.unwrap();
    assert_eq!(event.status, ApplicationStatus::Submitted);
    assert_eq!(event.submission.unwrap().proof, SubmissionProof::ConfirmationPage);
}

#[tokio::test]
async fn a_rejection_gives_the_application_back() {
    let service = someone();
    let id = apply(&service, "job_austin").await.unwrap();
    let review = service.ask_review(&id, invented_form()).review_id;
    service
        .review(&id, &decision(&review, ReviewDecision::Reject, &[]))
        .await
        .unwrap();
    let event = service.application(&id).await.unwrap();
    assert_eq!((event.status, event.refunded), (ApplicationStatus::Failed, true));
    assert_eq!(event.failure.unwrap().reason, FailureReason::ReviewRejected);
}

#[tokio::test]
async fn questions_take_all_their_answers_from_their_options() {
    let service = someone();
    let id = apply(&service, "job_austin").await.unwrap();
    let shift = Question {
        question_id: "q1".into(),
        label: "Shift?".into(),
        options: Some(vec!["day".into(), "night".into()]),
        kind: Some("radio".into()),
        ..Default::default()
    };
    let why = Question {
        question_id: "q2".into(),
        label: "Why us?".into(),
        ..Default::default()
    };
    service.ask_questions(&id, vec![shift, why]);
    let send = async |answers: &[(&str, &str)]| {
        let answer = |&(question, value): &(&str, &str)| Answer {
            question_id: question.into(),
            value: value.into(),
        };
        service.answer(&id, answers.iter().map(answer).collect()).await
    };
    let why = ("q2", "Good bread.");
    let open = send(&[why]).await;
    assert_eq!(
        (code(open.clone()), missing(open)),
        ("missing_fields".into(), vec!["q1".into()])
    );
    assert_eq!(code(send(&[why, ("q1", "dawn")]).await), "invalid_answer");
    assert_eq!(
        send(&[why, ("q1", "day")]).await.unwrap().status,
        ApplicationStatus::Submitting
    );
    assert_eq!(code(send(&[why]).await), "not_awaiting_answers");
}

#[tokio::test]
async fn jobs_that_cannot_be_applied_to_are_refused() {
    let service = someone();
    service.close("job_austin");
    service.cannot_be_reviewed("job_berlin");
    let closed = apply(&service, "job_austin").await;
    assert_eq!(
        (closed.clone().unwrap_err().status(), code(closed)),
        (Some(410), "job_closed".into())
    );
    let gone = service.job(&"job_austin".into()).await;
    assert_eq!(
        (gone.clone().unwrap_err().status(), code(gone)),
        (Some(404), "job_not_found".into())
    );
    assert_eq!(code(apply(&service, "job_closed_door").await), "unsupported_listing");
    assert_eq!(code(apply(&service, "job_berlin").await), "review_unsupported");
    let mut without = body("job_berlin");
    without.review_before_submit = false;
    service.apply(&without, ids()).await.unwrap();
}

#[tokio::test]
async fn mishaps_a_refusal_a_call_that_never_arrived_and_an_answer_that_was_lost() {
    let service = someone();
    let ids = ids();
    let refused = Mishap::Refused(refusal(429, "rate_limited"));
    service.next(Call::Apply, [refused, Mishap::LostBefore, Mishap::LostAfter]);
    let send = || async { service.apply(&body("job_austin"), ids).await };
    assert_eq!(code(send().await), "rate_limited");
    assert_eq!(send().await.unwrap_err(), ServiceError::NoAnswer);
    assert_eq!(service.made(Call::Apply).len(), 1);
    assert_eq!(send().await.unwrap_err(), ServiceError::NoAnswer);
    send().await.unwrap(); // the same one: another for this job is refused
    assert_eq!(service.made(Call::Apply).len(), 3);
}

#[tokio::test]
async fn the_mail_of_everyone_is_one_list_and_a_message_opens_for_its_person_alone() {
    let twin = Twin::default();
    let (jane, john) = (PersonId(Uuid::new_v4()), PersonId(Uuid::new_v4()));
    let (janes, johns) = (twin.member(jane), twin.member(john));
    assert_eq!(
        janes.create_inbox("Jane", "Doe").await.unwrap(),
        "jane@inbox.example.com"
    );
    janes.receive(|_| {});
    let second = johns.receive(|letter| letter.text = Some("Hello John".into()));
    let page = Connections::mail(&twin, None).await.unwrap();
    let whose: Vec<_> = page.messages.iter().map(|(person, _)| *person).collect();
    assert_eq!((whose, page.has_more), (vec![Some(jane), Some(john)], false));
    assert_eq!(page.messages[0].1.to, "jane@inbox.example.com");
    let after = Connections::mail(&twin, page.next_cursor.as_deref()).await.unwrap();
    assert_eq!(after.messages, []);
    let id = second.message.message_id.into();
    assert_eq!(johns.message(&id).await.unwrap().text.as_deref(), Some("Hello John"));
    assert_eq!(code(janes.message(&id).await), "message_not_found");
    janes.delete_member().await.unwrap();
    let left = Connections::mail(&twin, None).await.unwrap();
    assert_eq!(left.messages.len(), 1);
    assert_eq!(left.messages[0].0, Some(john));
}
