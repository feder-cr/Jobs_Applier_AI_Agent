use std::collections::HashSet;
use std::sync::Arc;

use chrono::{SecondsFormat, TimeDelta, Utc};
use contract::{ApplicationList, ApplicationStatus, ReviewId};
use serde_json::json;

use super::super::refresh::{apply_event, read_event};
use super::*;
use crate::service::twin::{TwinService, invented_form, invented_job};
use crate::service::{ApplicationEvent, FailureReason, FieldOption, Question, ReviewField, Service, SubmissionProof};

const FIVE_JOBS: [&str; 5] = ["job_austin", "job_berlin", "job_remote", "job_data", "job_old"];

impl Site {
    /// How one of theirs is now.
    async fn is_like(&self, jane: &SignedIn, one: &OnItsWay, like: Value) {
        is_like(&jane.api.application(&one.id).await.unwrap(), like);
    }

    async fn hear(&self, jane: &SignedIn, one: &OnItsWay, event: ApplicationEvent) -> bool {
        apply_event(&self.server, jane.person.id, one.uuid(), event)
            .await
            .unwrap()
    }

    /// Three hear the same at the same moment, and all of them wait to write it down. Returns for how many it was news.
    async fn hear_together(&self, jane: &SignedIn, one: &OnItsWay, event: &ApplicationEvent) -> usize {
        let hear = || self.hear(jane, one, event.clone());
        let heard = self.meet(jane, vec![hear(), hear(), hear()]).await;
        heard.into_iter().filter(|news| *news).count()
    }

    /// Three find out at the same moment that the service does not know it any more.
    async fn miss_together(&self, jane: &SignedIn, one: &OnItsWay) {
        let miss = || read_event(&self.server, jane.person.id, one.uuid(), &one.sent_id, None);
        for event in self.meet(jane, vec![miss(), miss(), miss()]).await {
            assert_eq!(event.unwrap(), None);
        }
    }

    async fn reject(&self, jane: &SignedIn, one: &OnItsWay) {
        let form = jane.service.ask_review(&one.sent_id, invented_form());
        jane.api.reject(&one.id, &ReviewId::new(form.review_id)).await.unwrap();
    }
}

impl OnItsWay {
    fn uuid(&self) -> Uuid {
        self.id.as_str().parse().unwrap()
    }
}

/// What the service would say of it now, without being asked by anyone.
async fn now_at(service: &Arc<TwinService>, one: &OnItsWay) -> ApplicationEvent {
    service.application(&one.sent_id).await.unwrap()
}

#[tokio::test]
async fn from_sending_to_sent_with_what_was_sent_at_the_end() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    test.is_like(&jane, &one, json!({ "status": "sending" })).await;
    let form = jane.service.ask_review(&one.sent_id, invented_form());
    test.read_now(&one).await;
    let waits = json!({
        "status": "needs_review", "questionCount": 1, "reviewExpiresAt": form.expires_at, "answers": [],
    });
    test.is_like(&jane, &one, waits).await;
    assert!(test.wait_of(&one).await.unwrap() > 1700.0);

    let yes = json!({ "reviewId": form.review_id, "edits": [{ "fieldId": "weekends", "value": "1" }] });
    jane.api.approve(&one.id, given(yes)).await.unwrap();
    jane.service.submit(&one.sent_id, SubmissionProof::ConfirmationPage);
    test.read_now(&one).await;
    let sent = json!({
        "status": "sent", "confirmed": true, "charged": true, "failure": null, "questionCount": 0,
        "answers": [
            { "label": "First name", "value": "Jane" },
            { "label": "Email", "value": "jane.doe@example.com" },
            { "label": "Resume", "value": "Jane-Doe.pdf" },
            { "label": "Portfolio", "value": "portfolio.pdf" },
            { "label": "Can you work on weekends?", "value": "Yes" },
        ],
    });
    test.is_like(&jane, &one, sent).await;
    assert!(
        jane.api
            .application(&one.id)
            .await
            .unwrap()
            .application
            .sent_at
            .is_some()
    );
    assert_eq!(test.wait_of(&one).await, None); // nothing more to read
    let answers: Vec<u8> = test.one("SELECT answers FROM applications").await;
    assert!(!answers.windows(8).any(|part| part == b"weekends"));
    assert_eq!(test.one::<i64>("SELECT count(*) FROM review_drafts").await, 0);
}

#[tokio::test]
async fn sent_without_a_confirmation_is_sent_and_says_that_nobody_confirmed_it() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    for (proof, confirmed) in [
        (SubmissionProof::None, false),
        (SubmissionProof::NotRecorded, false),
        (SubmissionProof::Email, true),
    ] {
        let listing = format!("job_{}", proof.as_str());
        jane.service.change_jobs(|jobs| jobs.push(invented_job(&listing)));
        let one = test.applied_with(&jane, &listing, Some(false)).await;
        jane.service.submit(&one.sent_id, proof);
        test.read_now(&one).await;
        test.is_like(&jane, &one, json!({ "status": "sent", "confirmed": confirmed }))
            .await;
    }
}

#[tokio::test]
async fn one_that_failed_frees_the_job_and_one_that_may_have_arrived_never_does() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let failed = test.applied(&jane, "job_austin").await;
    let unsure = test.applied(&jane, "job_berlin").await;
    jane.service.fail(&failed.sent_id, FailureReason::SiteUnavailable, true);
    jane.service
        .fail(&unsure.sent_id, FailureReason::OutcomeUnconfirmed, false);
    test.read_now(&failed).await;
    test.read_now(&unsure).await;
    let why = json!({ "reason": "site_unavailable", "canRetry": true });
    test.is_like(
        &jane,
        &failed,
        json!({ "status": "failed", "charged": false, "failure": why }),
    )
    .await;
    let why = json!({ "reason": "outcome_unconfirmed", "canRetry": false });
    test.is_like(&jane, &unsure, json!({ "status": "not_confirmed", "failure": why }))
        .await;
    let again = jane
        .api
        .apply(yes_to(listings(&["job_austin", "job_berlin"])))
        .await
        .unwrap();
    assert_eq!(became(&again), ["ok", "already_applied"]);
}

#[tokio::test]
async fn what_failed_is_given_back_once_however_often_and_by_however_many_it_is_heard() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let failed = test.applied(&jane, "job_austin").await;
    assert_eq!(test.left(&jane).await, 24);
    jane.service
        .fail(&failed.sent_id, FailureReason::SiteUnavailable, false);
    let event = now_at(&jane.service, &failed).await;
    assert_eq!(test.hear_together(&jane, &failed, &event).await, 1);
    // Told anew by the service, as another event about the same end.
    let anew = ApplicationEvent {
        event_id: "again".into(),
        occurred_at: (Utc::now() + TimeDelta::minutes(1)).to_rfc3339_opts(SecondsFormat::Millis, true),
        ..event
    };
    assert_eq!(test.hear_together(&jane, &failed, &anew).await, 1);
    assert_eq!(test.left(&jane).await, 25);

    let sent = test.applied(&jane, "job_remote").await;
    jane.service.submit(&sent.sent_id, SubmissionProof::ConfirmationPage);
    test.read_now(&sent).await;
    assert_eq!(test.left(&jane).await, 24);

    let rejected = test.applied(&jane, "job_data").await;
    test.reject(&jane, &rejected).await;
    assert_eq!(test.left(&jane).await, 24);
    for _ in 0..2 {
        test.read_now(&rejected).await;
        assert_eq!(test.left(&jane).await, 24);
    }

    let gone = test.applied(&jane, "job_austin").await;
    let under_way = test.applied(&jane, "job_old").await;
    jane.service.ask_review(&gone.sent_id, invented_form());
    test.read_now(&gone).await;
    assert_eq!(test.left(&jane).await, 22);
    jane.service.delete_member().await.unwrap();
    for one in [&gone, &under_way, &rejected] {
        test.miss_together(&jane, one).await;
    }
    assert_eq!(test.left(&jane).await, 23); // the one under way may have arrived
}

#[tokio::test]
async fn a_late_word_from_before_never_replaces_a_newer_one() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    let before = now_at(&jane.service, &one).await;
    jane.service.ask_review(&one.sent_id, invented_form());
    let after = now_at(&jane.service, &one).await;
    assert!(test.hear(&jane, &one, after.clone()).await);
    assert!(!test.hear(&jane, &one, before).await);
    assert!(!test.hear(&jane, &one, after).await);
    test.is_like(&jane, &one, json!({ "status": "needs_review" })).await;
}

#[tokio::test]
async fn a_word_about_an_application_is_only_taken_for_its_own_person() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let john = test.ready("john.roe@example.com").await;
    let one = test.applied(&jane, "job_austin").await;
    jane.service.fail(&one.sent_id, FailureReason::SiteUnavailable, true);
    let event = now_at(&jane.service, &one).await;
    assert!(!test.hear(&john, &one, event.clone()).await);
    assert_eq!((test.left(&jane).await, test.left(&john).await), (24, 25));
    assert!(test.hear(&jane, &one, event).await);
}

#[tokio::test]
async fn two_readers_at_the_same_time_never_read_the_same_application_twice() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    for listing in FIVE_JOBS {
        test.applied(&jane, listing).await;
    }
    test.all_due(&jane).await;
    let before = jane.service.made(Call::Application).len();
    let until = Instant::now() + Duration::from_secs(20);
    let of_jane = refresh_due(&test.server, Some(jane.person.id), until);
    let read = tokio::join!(test.refresh(), async { of_jane.await.unwrap() }, test.refresh());
    assert_eq!(read.0 + read.1 + read.2, 5);
    let made = jane.service.made(Call::Application);
    assert_eq!(made.len(), before + 5);
    let each: HashSet<_> = made[before..].iter().map(|asked| format!("{asked:?}")).collect();
    assert_eq!(each.len(), 5);
}

#[tokio::test]
async fn while_nothing_happens_it_is_read_less_and_less_often() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    let mut waits = Vec::new();
    for _ in 0..12 {
        test.read_now(&one).await;
        waits.push(test.wait_of(&one).await.unwrap().round());
    }
    assert_eq!((waits[0], waits[11]), (5.0, 30.0));
    assert!(waits.is_sorted(), "{waits:?}");
}

/// The schedule asks, and before its answer is there the person looks and is told the end.
#[tokio::test]
async fn what_came_to_its_end_while_someone_else_read_it_is_never_read_again() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    jane.service.submit(&one.sent_id, SubmissionProof::ConfirmationPage);
    test.later.idle().await;
    test.make_due(&one).await;
    let read = || jane.service.made(Call::Application).len();
    let ((answer, held), before) = (slow(), read());
    jane.service.next(Call::Application, [held]);
    let person = async {
        until(|| read() > before).await;
        assert_eq!(code(jane.api.review(&one.id).await), (409, "not_waiting".into()));
        answer.send(()).unwrap();
    };
    assert_eq!(tokio::join!(test.refresh(), person).0, 1);
    test.is_like(&jane, &one, json!({ "status": "sent" })).await;
    assert_eq!(test.wait_of(&one).await, None);
}

/// The version of the site before this one could leave some like that, to be read for ever.
#[tokio::test]
async fn one_that_ended_and_is_due_all_the_same_is_read_for_the_last_time() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    jane.service.submit(&one.sent_id, SubmissionProof::ConfirmationPage);
    test.read_now(&one).await;
    test.read_now(&one).await;
    assert_eq!(test.wait_of(&one).await, None);
    test.is_like(&jane, &one, json!({ "status": "sent" })).await;
}

#[tokio::test]
async fn a_read_that_fails_is_tried_again_in_a_minute_and_does_not_hold_up_the_others() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let john = test.ready("john.roe@example.com").await;
    let one = test.applied(&jane, "job_austin").await;
    let other = test.applied(&john, "job_austin").await;
    jane.service.next(Call::Application, [Mishap::LostBefore]);
    john.service.ask_review(&other.sent_id, invented_form());
    test.all_due(&jane).await;
    test.all_due(&john).await;
    assert_eq!(test.refresh().await, 2);
    assert!(test.wait_of(&one).await.unwrap() > 50.0);
    test.is_like(&john, &other, json!({ "status": "needs_review" })).await;
}

#[tokio::test]
async fn one_answer_that_does_not_come_holds_up_nobody_elses_application() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let john = test.ready("john.roe@example.com").await;
    let stuck = test.applied(&jane, "job_austin").await;
    let pack = "INSERT INTO purchases (person_id, applications, amount_cents, status) VALUES ($1, 100, 600, 'paid')";
    test.change(&john, pack).await;
    let ids: Vec<_> = (0..50).map(|at| format!("job_many_{at}")).collect();
    john.service
        .change_jobs(|jobs| jobs.extend(ids.iter().map(|id| invented_job(id))));
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    for some in ids.chunks(25) {
        john.api.apply(yes_to(listings(some))).await.unwrap();
    }
    test.all_due(&john).await;
    let first = "UPDATE applications SET next_read_at = now() - interval '1 hour' WHERE person_id = $1";
    test.change(&jane, first).await;
    let (answer, mishap) = slow();
    jane.service.next(Call::Application, [mishap]);
    let others = async {
        let read = || john.service.made(Call::Application).len();
        while read() < 50 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(test.wait_of(&stuck).await.map(|wait| wait > 0.0), Some(true));
        assert_eq!(jane.service.made(Call::Application).len(), 1);
        answer.send(()).unwrap();
    };
    let reading = tokio::time::timeout(Duration::from_secs(20), async { tokio::join!(test.refresh(), others) });
    assert_eq!(reading.await.unwrap().0, 51);
}

#[tokio::test]
async fn what_is_due_is_left_for_the_next_time_once_the_time_is_up() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let ids: Vec<_> = (0..10).map(|at| format!("job_many_{at}")).collect();
    jane.service
        .change_jobs(|jobs| jobs.extend(ids.iter().map(|id| invented_job(id))));
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    jane.api.apply(yes_to(listings(&ids))).await.unwrap();
    test.all_due(&jane).await;
    assert_eq!(refresh_due(&test.server, None, Instant::now()).await.unwrap(), 8);
    assert_eq!(test.refresh().await, 2);
}

#[tokio::test]
async fn an_answer_that_says_nothing_of_the_application_does_not_end_it() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    jane.service.next(Call::Application, [refused(404, "not_found")]);
    test.read_now(&one).await;
    test.is_like(&jane, &one, json!({ "status": "sending", "failure": null }))
        .await;
    assert!(test.wait_of(&one).await.unwrap() > 50.0);
    jane.service.submit(&one.sent_id, SubmissionProof::ConfirmationPage);
    test.read_now(&one).await;
    test.is_like(&jane, &one, json!({ "status": "sent", "charged": true }))
        .await;
}

#[tokio::test]
async fn of_those_the_service_does_not_know_any_more_only_one_that_waited_for_the_person_can_be_tried_again() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let waited = test.applied(&jane, "job_austin").await;
    let under_way = test.applied(&jane, "job_berlin").await;
    let rejected = test.applied(&jane, "job_remote").await;
    jane.service.ask_review(&waited.sent_id, invented_form());
    test.read_now(&waited).await;
    test.reject(&jane, &rejected).await;
    jane.service.delete_member().await.unwrap();
    for one in [&waited, &under_way, &rejected] {
        test.read_now(one).await;
        assert_eq!(test.wait_of(one).await, None);
    }
    let why = json!({ "reason": "application_deleted", "canRetry": true });
    test.is_like(
        &jane,
        &waited,
        json!({ "status": "failed", "charged": false, "failure": why }),
    )
    .await;
    let why = json!({ "reason": "outcome_unconfirmed", "canRetry": false });
    test.is_like(
        &jane,
        &under_way,
        json!({ "status": "not_confirmed", "charged": null, "failure": why }),
    )
    .await;
    let why = json!({ "reason": "review_rejected" });
    test.is_like(
        &jane,
        &rejected,
        json!({ "status": "failed", "charged": false, "failure": why }),
    )
    .await;
    let again = jane
        .api
        .apply(yes_to(listings(&["job_austin", "job_berlin"])))
        .await
        .unwrap();
    assert_eq!(became(&again), ["ok", "already_applied"]);
}

#[tokio::test]
async fn what_was_sent_stays_sent_when_the_service_forgets_it() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    jane.service.submit(&one.sent_id, SubmissionProof::ConfirmationPage);
    test.read_now(&one).await;
    jane.service.delete_member().await.unwrap();
    assert_eq!(code(jane.api.review(&one.id).await), (409, "not_waiting".into()));
    test.is_like(
        &jane,
        &one,
        json!({ "status": "sent", "confirmed": true, "charged": true }),
    )
    .await;
}

#[tokio::test]
async fn a_status_newer_than_this_version_is_under_way_until_a_known_one_follows() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    let paused = ApplicationEvent {
        event_id: "paused".into(),
        status: "PAUSED".into(),
        occurred_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        ..now_at(&jane.service, &one).await
    };
    assert!(test.hear(&jane, &one, paused).await);
    test.is_like(&jane, &one, json!({ "status": "sending" })).await;
    jane.service.ask_review(&one.sent_id, invented_form());
    test.read_now(&one).await;
    test.is_like(&jane, &one, json!({ "status": "needs_review" })).await;
}

#[tokio::test]
async fn looking_at_the_list_brings_it_up_to_date_for_the_next_look() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    jane.service.ask_review(&one.sent_id, invented_form());
    test.make_due(&one).await;
    for (status, sending, waiting) in [("sending", 1, 0), ("needs_review", 0, 1)] {
        let list = jane.api.applications(ApplicationList::default()).await.unwrap();
        let counts = json!({ "sending": sending, "waiting": waiting, "sent": 0, "failed": 0 });
        is_like(
            &list,
            json!({ "applications": [{ "status": status }], "counts": counts }),
        );
        test.later.idle().await;
    }
}

#[tokio::test]
async fn the_list_goes_newest_first_page_by_page_by_status_and_shows_nobody_elses() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let john = test.ready("john.roe@example.com").await;
    let mut ids = Vec::new();
    for listing in ["job_austin", "job_berlin", "job_remote"] {
        ids.insert(0, test.applied(&jane, listing).await.id);
    }
    let johns = test.applied(&john, "job_austin").await.id;
    let page = async |limit: i64, cursor: Option<&str>, status: Option<ApplicationStatus>| {
        let list = ApplicationList {
            limit: Some(limit),
            cursor: cursor.map(Into::into),
            status,
        };
        jane.api.applications(list).await.unwrap()
    };
    let first = page(2, None, None).await;
    let second = page(2, first.next_cursor.as_deref(), None).await;
    let shown = first.applications.iter().chain(&second.applications);
    assert_eq!(shown.map(|one| one.application_id.clone()).collect::<Vec<_>>(), ids);
    assert_eq!(second.next_cursor, None);
    assert_eq!(page(3, None, None).await.next_cursor, None);
    assert_eq!(page(50, Some(johns.as_str()), None).await.applications, []);
    assert_eq!(
        page(50, None, Some(ApplicationStatus::Sending))
            .await
            .applications
            .len(),
        3
    );
    assert_eq!(page(50, None, Some(ApplicationStatus::Sent)).await.applications, []);
    for id in [johns, "not-an-id".into()] {
        let not_there = (404, "application_not_found".to_owned());
        assert_eq!(code(jane.api.application(&id).await), not_there);
        assert_eq!(code(jane.api.review(&id).await), not_there);
        let yes = json!({ "reviewId": "x", "edits": [] });
        assert_eq!(code(jane.api.approve(&id, given(yes.clone())).await), not_there);
        assert_eq!(code(jane.api.save_review_draft(&id, given(yes)).await), not_there);
        assert_eq!(code(jane.api.reject(&id, &ReviewId::new("x")).await), not_there);
        assert_eq!(
            code(jane.api.answer(&id, given(json!({ "answers": [] }))).await),
            not_there
        );
    }
}

#[tokio::test]
async fn what_stands_for_a_job_is_not_what_failed_and_nobody_elses() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let john = test.ready("john.roe@example.com").await;
    let failed = test.applied(&jane, "job_austin").await;
    let sending = test.applied(&jane, "job_berlin").await;
    test.applied(&john, "job_remote").await;
    jane.service.fail(&failed.sent_id, FailureReason::SiteUnavailable, true);
    test.read_now(&failed).await;
    let listings = FIVE_JOBS.map(Into::into);
    let standing = applications_for(&test.server, &jane.person, &listings).await.unwrap();
    let standing: Vec<_> = standing.into_iter().collect();
    let [(listing, application)] = &standing[..] else {
        panic!("{standing:?}")
    };
    assert_eq!(
        (listing.as_str(), &application.application_id),
        ("job_berlin", &sending.id)
    );
    assert_eq!(application.status, ApplicationStatus::Sending);
}

fn question(id: &str, label: &str, kind: Option<&str>) -> Question {
    Question {
        question_id: id.into(),
        label: label.into(),
        kind: kind.map(Into::into),
        ..Default::default()
    }
}

#[tokio::test]
async fn open_questions_are_answered_all_at_once_in_the_way_each_is_asked() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied_with(&jane, "job_austin", Some(false)).await;
    let answer = async |answers: Value| jane.api.answer(&one.id, given(json!({ "answers": answers }))).await;
    let two_weeks = json!({ "questionId": "notice", "value": "Two weeks" });
    assert_eq!(code(answer(json!([two_weeks])).await), (409, "not_waiting".into()));
    let option = |label: &str, value: &str| FieldOption {
        label: label.into(),
        value: value.into(),
    };
    let texts = |all: [&str; 2]| Some(all.map(str::to_owned).to_vec());
    let questions = vec![
        Question {
            section: Some("Availability".into()),
            ..question("notice", "Notice\u{7} period", Some("text"))
        },
        Question {
            options: texts(["7301", "7302"]),
            choices: Some(vec![option("Yes", "7301"), option("No", "7302")]),
            ..question("shift", "Can you work shifts?", Some("radio"))
        },
        Question {
            options: texts(["nyc", "austin"]),
            ..question("offices", "Which offices?", Some("checkbox"))
        },
    ];
    jane.service.ask_questions(&one.sent_id, questions);
    test.read_now(&one).await;
    let yes_no = json!([{ "label": "Yes", "value": "7301" }, { "label": "No", "value": "7302" }]);
    let places = json!([{ "label": "nyc", "value": "nyc" }, { "label": "austin", "value": "austin" }]);
    let shown = json!([
        { "questionId": "notice", "label": "Notice period", "kind": "text", "choices": null, "context": "Availability" },
        { "questionId": "shift", "label": "Can you work shifts?", "kind": "yes_no", "choices": yes_no, "context": null },
        { "questionId": "offices", "label": "Which offices?", "kind": "choices", "choices": places, "context": null },
    ]);
    test.is_like(
        &jane,
        &one,
        json!({ "status": "needs_answers", "questionCount": 3, "questions": shown }),
    )
    .await;
    let shift = json!({ "questionId": "shift", "value": "7301" });
    let offices = json!({ "questionId": "offices", "value": ["nyc", "austin"] });
    let with = |question: &str, value: Value| json!({ "questionId": question, "value": value });
    let all = "Every question needs an answer.";
    let listed = "Choose one of the answers listed.";
    for (answers, question, words) in [
        (json!([two_weeks, shift]), "offices", all),
        (
            json!([two_weeks, with("shift", json!("Yes")), offices]),
            "shift",
            listed,
        ),
        (
            json!([two_weeks, shift, with("offices", json!(["nyc", "rome"]))]),
            "offices",
            listed,
        ),
        (json!([with("notice", json!(" ")), shift, offices]), "notice", all),
        (
            json!([two_weeks, shift, offices, with("gone", json!("x"))]),
            "gone",
            "The questions changed. Read them again and answer those.",
        ),
        (
            json!([with("notice", json!(["a", "b"])), shift, offices]),
            "notice",
            "This question takes one answer.",
        ),
    ] {
        let refusal =
            json!({ "status": 422, "code": "invalid_answer", "message": words, "extra": { "questionId": question } });
        refused_with(answer(answers).await, refusal);
    }
    assert_eq!(jane.service.made(Call::Answer), []);
    let answers = json!([two_weeks, shift, offices]);
    is_like(
        &answer(answers.clone()).await.unwrap(),
        json!({ "status": "sending", "questionCount": 0 }),
    );
    let [Asked::Answer(id, sent)] = &jane.service.made(Call::Answer)[..] else {
        panic!("one")
    };
    assert_eq!((id, serde_json::to_value(sent).unwrap()), (&one.sent_id, answers));
}

#[tokio::test]
async fn answers_whose_fate_is_unknown_are_looked_up_and_never_sent_twice() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied_with(&jane, "job_austin", Some(false)).await;
    jane.service
        .ask_questions(&one.sent_id, vec![question("notice", "Notice period", None)]);
    let two_weeks = || given(json!({ "answers": [{ "questionId": "notice", "value": "Two weeks" }] }));
    jane.service.next(Call::Answer, [Mishap::LostBefore, Mishap::LostAfter]);
    let first = jane.api.answer(&one.id, two_weeks()).await;
    assert_eq!(code(first), (503, "unknown_outcome".into()));
    is_like(
        &jane.api.answer(&one.id, two_weeks()).await.unwrap(),
        json!({ "status": "sending" }),
    );
    assert_eq!(jane.service.made(Call::Answer).len(), 1);
}

/// The employer asks something else while an answer is under way, whether it arrives or not.
#[tokio::test]
async fn new_questions_that_come_in_the_middle_of_an_answer_are_there_to_be_answered() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let asks = |one: &OnItsWay, id: &str| {
        let questions = vec![question(id, "Another question", None)];
        jane.service.ask_questions(&one.sent_id, questions);
    };
    let two_weeks = || given(json!({ "answers": [{ "questionId": "notice", "value": "Two weeks" }] }));
    let new = json!({ "status": "needs_answers", "questions": [{ "questionId": "start" }] });
    let waits = json!({ "status": "needs_answers", "questionCount": 1 });

    let one = test.applied_with(&jane, "job_austin", Some(false)).await;
    asks(&one, "notice");
    let read = || jane.service.made(Call::Application).len();
    let ((shown, held), before) = (slow(), read());
    jane.service.next(Call::Application, [held]);
    jane.service.next(Call::Answer, [Mishap::LostBefore]);
    let employer = async {
        until(|| read() > before).await;
        asks(&one, "start");
        shown.send(()).unwrap();
    };
    let (lost, ()) = tokio::join!(jane.api.answer(&one.id, two_weeks()), employer);
    is_like(&lost.unwrap(), waits.clone());
    test.is_like(&jane, &one, new.clone()).await;

    let two = test.applied_with(&jane, "job_berlin", Some(false)).await;
    asks(&two, "notice");
    let (arrived, held) = slow();
    jane.service.next(Call::Answer, [held]);
    let employer = async {
        until(|| !jane.service.made(Call::Answer).is_empty()).await;
        asks(&two, "start");
        test.make_due(&two).await;
        test.refresh().await;
        arrived.send(()).unwrap();
    };
    let (late, ()) = tokio::join!(jane.api.answer(&two.id, two_weeks()), employer);
    is_like(&late.unwrap(), waits);
    test.is_like(&jane, &two, new).await;
}

#[tokio::test]
async fn an_answer_the_service_refuses_is_told_and_can_be_given_again() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied_with(&jane, "job_austin", Some(false)).await;
    jane.service
        .ask_questions(&one.sent_id, vec![question("notice", "Notice period", None)]);
    let two_weeks = || given(json!({ "answers": [{ "questionId": "notice", "value": "Two weeks" }] }));
    let refused = [
        refused_over(422, "missing_fields", "notice"),
        refused_over(422, "invalid_answer", "notice"),
        refused(409, "not_awaiting_answers"),
        refused(503, "service_unavailable"),
        refused(402, "out_of_credits"),
    ];
    jane.service.next(Call::Answer, refused);
    for (status, code, message) in [
        (422, "invalid_answer", "Every question needs an answer."),
        (422, "invalid_answer", "The company's form does not take this answer."),
        (409, "not_waiting", "This application has no open questions right now."),
        (
            503,
            "unavailable",
            "AIHawk cannot do this right now. Try again in a minute.",
        ),
        (503, "unavailable", "AIHawk cannot do this right now. Try again later."),
    ] {
        let like = json!({ "status": status, "code": code, "message": message });
        refused_with(jane.api.answer(&one.id, two_weeks()).await, like);
        test.is_like(&jane, &one, json!({ "status": "needs_answers" })).await;
    }
    jane.api.answer(&one.id, two_weeks()).await.unwrap();
}

#[tokio::test]
async fn words_the_form_only_shows_and_what_was_left_empty_are_no_answers() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let one = test.applied(&jane, "job_austin").await;
    let mut form = invented_form();
    form.push(ReviewField {
        field_id: "x".into(),
        label: "Read\u{1b}[2J this".into(),
        kind: "display".into(),
        ..Default::default()
    });
    jane.service.ask_review(&one.sent_id, form);
    jane.service.submit(&one.sent_id, SubmissionProof::ConfirmationPage);
    test.read_now(&one).await;
    let answers = jane.api.application(&one.id).await.unwrap().answers;
    let labels: Vec<_> = answers.iter().map(|answer| answer.label.as_str()).collect();
    assert_eq!(labels, ["First name", "Email", "Resume", "Portfolio"]); // an empty answer is no answer
}
