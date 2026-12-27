use std::ops::Deref;

use contract::{ReviewDraftInput, ReviewId};
use serde_json::json;

use super::*;
use crate::service::twin::invented_form;
use crate::service::{
    FailureReason, FieldLink, Question, Review, ReviewApplicationRequest, ReviewDecision, ReviewField, Service,
    SubmissionProof,
};

/// Someone with an application whose form waits for them.
struct Waiting {
    jane: SignedIn,
    one: OnItsWay,
    review_id: ReviewId,
}

impl Deref for Waiting {
    type Target = SignedIn;

    fn deref(&self) -> &SignedIn {
        &self.jane
    }
}

fn yes() -> Value {
    json!({ "fieldId": "weekends", "value": "1" })
}

impl Waiting {
    fn input(&self, edits: Value) -> ReviewDraftInput {
        given(json!({ "reviewId": self.review_id, "edits": edits }))
    }

    async fn approve(&self, edits: Value) -> Reply<Application> {
        self.api.approve(&self.one.id, self.input(edits)).await
    }

    async fn reject(&self) -> Reply<Application> {
        self.api.reject(&self.one.id, &self.review_id).await
    }

    async fn review(&self) -> contract::Review {
        self.api.review(&self.one.id).await.unwrap()
    }

    async fn is_like(&self, like: Value) {
        is_like(&self.api.application(&self.one.id).await.unwrap(), like);
    }

    /// The approvals and rejections that arrived.
    fn decisions(&self) -> Vec<ReviewApplicationRequest> {
        let of = |asked| match asked {
            Asked::Review(_, decision) => decision,
            other => panic!("{other:?}"),
        };
        self.service.made(Call::Review).into_iter().map(of).collect()
    }

    /// The employer asks again, with this form.
    fn ask_again(&self, fields: Vec<ReviewField>) -> Review {
        self.service.ask_review(&self.one.sent_id, fields)
    }
}

impl Site {
    async fn waiting(&self) -> Waiting {
        self.waiting_with(self.ready(JANE).await, invented_form()).await
    }

    async fn waiting_with(&self, jane: SignedIn, form: Vec<ReviewField>) -> Waiting {
        let one = self.applied(&jane, "job_austin").await;
        let form = jane.service.ask_review(&one.sent_id, form);
        let review_id = ReviewId::new(form.review_id);
        Waiting { jane, one, review_id }
    }

    /// What is written down of each yes and no: which it was, what came of it, and why.
    async fn outcomes(&self) -> Vec<(String, Option<String>, Option<String>)> {
        let sql = "SELECT decision, outcome, code FROM review_decisions ORDER BY created_at";
        sqlx::query_as(sql).fetch_all(&self.server.db).await.unwrap()
    }
}

fn outcome(decision: &str, outcome: &str, code: Option<&str>) -> (String, Option<String>, Option<String>) {
    (decision.into(), Some(outcome.into()), code.map(Into::into))
}

#[tokio::test]
async fn the_form_is_read_fresh_with_what_goes_along_beside_it() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let review = jane.review().await;
    let like = json!({
        "application": { "status": "needs_review", "questionCount": 1 },
        "reviewId": jane.review_id,
        "edits": [],
        "sentWithIt": {
            "name": "Jane Doe",
            "email": "jane@inbox.example.com",
            "phone": "+1 312 555 0123",
            "place": "60616, United States",
            "resumeFileName": "Jane-Doe.pdf",
            "tailored": false,
        },
    });
    is_like(&review, like);
    let ids: Vec<_> = review.fields.iter().map(|field| field.field_id.as_str()).collect();
    assert_eq!(ids, ["first_name", "email", "resume", "portfolio", "weekends"]);
    let last = json!({
        "fieldId": "weekends",
        "section": "Questions",
        "label": "Can you work on weekends?",
        "kind": "radio",
        "value": null,
        "shown": null,
        "options": [{ "label": "Yes", "value": "1" }, { "label": "No", "value": "0" }],
        "required": true,
        "editable": true,
        "needsAnswer": true,
        "fileName": null,
        "removable": false,
        "links": [],
        "draft": null,
    });
    assert_eq!(serde_json::to_value(&review.fields[4]).unwrap(), last);
}

#[tokio::test]
async fn an_employers_words_cannot_move_a_terminal_and_only_https_links_are_links() {
    let test = Site::new().await;
    let link = |label: &str, url: &str| FieldLink {
        label: label.into(),
        url: url.into(),
    };
    let terms = ReviewField {
        field_id: "terms".into(),
        label: "I agree\u{1b}[2J\u{202e} to the terms".into(),
        kind: "checkbox".into(),
        display_value: Some(["One\0".to_owned(), "Two".to_owned()].to_vec().into()),
        required: true,
        editable: true,
        needs_answer: true,
        links: Some(vec![
            link("Terms", "https://example.com/terms"),
            link("Run", "javascript:alert(1)"),
            link("Plain", "http://example.com"),
        ]),
        ..Default::default()
    };
    let jane = test.waiting_with(test.ready(JANE).await, vec![terms]).await;
    let like = json!({ "fields": [{
        "label": "I agree[2J to the terms",
        "shown": "One, Two",
        "links": [{ "label": "Terms", "url": "https://example.com/terms" }],
    }] });
    is_like(&jane.review().await, like);
}

#[tokio::test]
async fn approving_sends_only_what_was_changed_once_and_pressing_again_does_nothing() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let leave_out = json!({ "fieldId": "portfolio", "value": null });
    let edits = json!([{ "fieldId": "first_name", "value": "Jane" }, yes(), leave_out]);
    let sent = jane.approve(edits.clone()).await.unwrap();
    is_like(&sent, json!({ "status": "sending", "questionCount": 0 }));
    let decided = json!([{ "reviewId": jane.review_id, "decision": "approve", "edits": [yes(), leave_out] }]);
    assert_eq!(serde_json::to_value(jane.decisions()).unwrap(), decided);
    assert_eq!(code(jane.approve(edits).await), (409, "not_waiting".into()));
    assert_eq!(jane.decisions().len(), 1);
    let kept: Value = test
        .one("SELECT to_jsonb(review_decisions) FROM review_decisions")
        .await;
    let like = json!({ "review_id": jane.review_id, "outcome": "made", "key_id": jane.person.key_id });
    is_like(&kept, like);
    let content: Vec<u8> = test.one("SELECT content FROM review_decisions").await;
    assert!(!content.windows(8).any(|part| part == b"weekends"));
    // What was approved can be read from the moment it is on its way.
    let answers = jane.api.application(&jane.one.id).await.unwrap().answers;
    let answers: Vec<_> = answers.iter().map(|answer| answer.value.as_str()).collect();
    assert_eq!(answers, ["Jane", "jane.doe@example.com", "Jane-Doe.pdf", "Yes"]);
}

/// All of them have read the form and are about to write their decision down.
#[tokio::test]
async fn two_devices_at_the_same_moment_one_decision() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let mut gate = test.server.db.begin().await.unwrap();
    let lock = sqlx::query("LOCK TABLE review_decisions IN EXCLUSIVE MODE");
    lock.execute(&mut gate).await.unwrap();
    let open = async {
        test.wait_until(3).await;
        gate.commit().await.unwrap();
    };
    let edits = json!([yes()]);
    let (one, other, no, ()) = tokio::join!(jane.approve(edits.clone()), jane.approve(edits), jane.reject(), open);
    let all = [one, other, no];
    assert_eq!(all.iter().filter(|answer| answer.is_ok()).count(), 1, "{all:?}");
    for refused in all.into_iter().filter(Result::is_err) {
        let (status, code) = code(refused);
        assert!(
            status == 409 && ["already_deciding", "not_waiting"].contains(&code.as_str()),
            "{code}"
        );
    }
    assert_eq!(jane.decisions().len(), 1);
}

/// The first is with the service, and nobody has heard from it yet.
#[tokio::test]
async fn while_one_decision_is_on_its_way_there_is_no_second_one() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let (answer, mishap) = slow();
    jane.service.next(Call::Review, [mishap]);
    let others = async {
        while jane.decisions().is_empty() {
            tokio::task::yield_now().await;
        }
        assert_eq!(code(jane.approve(json!([yes()])).await).0, 409);
        assert_eq!(code(jane.reject().await).0, 409);
        answer.send(()).unwrap();
    };
    let (first, ()) = tokio::join!(jane.approve(json!([yes()])), others);
    is_like(&first.unwrap(), json!({ "status": "sending" }));
    assert_eq!(jane.decisions().len(), 1);
    assert_eq!(test.outcomes().await, [outcome("approve", "made", None)]);
}

/// The service shows the form as waiting until the first decision is there, so nothing but our own row stops a second.
#[tokio::test]
async fn a_decision_that_is_written_down_stops_the_next_one_while_the_form_still_shows() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let first = "INSERT INTO review_decisions (application_id, review_id, decision, content, key_id)
                 SELECT applications.id, $2, 'approve', '', device_keys.id
                 FROM applications JOIN device_keys USING (person_id) WHERE person_id = $1";
    let first = sqlx::query(first).bind(jane.person.id).bind(jane.review_id.as_str());
    first.execute(&test.server.db).await.unwrap();
    let edits = || json!([yes()]);
    assert_eq!(code(jane.approve(edits()).await), (409, "already_deciding".into()));
    assert_eq!(code(jane.reject().await), (409, "already_deciding".into()));
    test.run("UPDATE review_decisions SET outcome = 'made'").await;
    let decided = || (409, "not_waiting".to_owned());
    assert_eq!(code(jane.api.review(&jane.one.id).await), decided());
    assert_eq!(code(jane.approve(edits()).await), decided());
    assert_eq!((jane.decisions(), test.left(&jane).await), (vec![], 24));
    // Minutes later it still waits, so that decision never arrived.
    test.run("UPDATE review_decisions SET created_at = now() - interval '3 minutes'")
        .await;
    jane.review().await;
    jane.approve(edits()).await.unwrap();
    let outcomes = [
        outcome("approve", "refused", Some("not_arrived")),
        outcome("approve", "made", None),
    ];
    assert_eq!(test.outcomes().await, outcomes);
}

#[tokio::test]
async fn a_form_the_person_did_not_read_is_never_approved() {
    let test = Site::new().await;
    let mut jane = test.waiting().await;
    let read = std::mem::replace(&mut jane.review_id, ReviewId::new("another"));
    let changed = || (409, "form_changed".to_owned());
    assert_eq!(code(jane.approve(json!([yes()])).await), changed());
    jane.review_id = read;
    jane.ask_again(invented_form());
    assert_eq!(code(jane.approve(json!([yes()])).await), changed());
    assert_eq!(code(jane.reject().await), changed());
    assert_eq!((jane.decisions(), test.outcomes().await), (vec![], vec![]));
}

#[tokio::test]
async fn open_questions_keep_it_from_being_sent_and_the_answers_given_so_far_are_kept() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let edits = json!([{ "fieldId": "first_name", "value": "Janet" }]);
    let problems = json!([{ "fieldId": "weekends", "message": "This still needs an answer." }]);
    let like = json!({ "status": 422, "code": "fix_answers", "extra": { "problems": problems } });
    refused_with(jane.approve(edits.clone()).await, like);
    assert_eq!(jane.decisions(), []);
    is_like(&jane.review().await, json!({ "edits": edits }));
}

#[tokio::test]
async fn an_approval_with_mistakes_names_every_one_and_the_service_is_not_asked() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let edits = json!([
        { "fieldId": "first_name", "value": " " },
        { "fieldId": "email", "value": "other@example.com" },
        { "fieldId": "resume", "value": null },
        { "fieldId": "weekends", "value": "maybe" },
        { "fieldId": "gone", "value": "x" },
    ]);
    let mut refusal = jane.approve(edits).await.unwrap_err();
    assert_eq!((refusal.status, refusal.code.as_str()), (422, "fix_answers"));
    refusal
        .extra
        .problems
        .sort_by_key(|problem| serde_json::to_string(problem).unwrap());
    let problems = json!([
        { "fieldId": "email", "message": "This cannot be changed here." },
        { "fieldId": "first_name", "message": "This still needs an answer." },
        { "fieldId": "gone", "message": "This question is not on the form any more." },
        { "fieldId": "weekends", "message": "Choose one of the answers listed." },
    ]);
    assert_eq!(serde_json::to_value(refusal.extra.problems).unwrap(), problems);
    assert_eq!(jane.decisions(), []);
}

#[tokio::test]
async fn answers_the_employer_refuses_can_be_fixed_and_sent() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service
        .next(Call::Review, [refused_over(422, "invalid_edit", "weekends")]);
    let problems = json!([{ "fieldId": "weekends", "message": "The company's form does not take this answer." }]);
    let like = json!({ "status": 422, "code": "fix_answers", "extra": { "problems": problems } });
    refused_with(jane.approve(json!([yes()])).await, like);
    is_like(
        &jane.approve(json!([yes()])).await.unwrap(),
        json!({ "status": "sending" }),
    );
    let outcomes = [
        outcome("approve", "refused", Some("invalid_edit")),
        outcome("approve", "made", None),
    ];
    assert_eq!(test.outcomes().await, outcomes);
}

#[tokio::test]
async fn each_refusal_of_a_decision_has_its_words() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let still = json!([{ "fieldId": "weekends", "message": "This still needs an answer." }]);
    for (mishap, status, code, problems) in [
        (
            refused_over(422, "missing_fields", "weekends"),
            422,
            "fix_answers",
            still,
        ),
        (refused(422, "invalid_edit"), 422, "fix_answers", Value::Null),
        (refused(409, "review_outdated"), 409, "form_changed", Value::Null),
        (refused(409, "review_in_progress"), 409, "already_deciding", Value::Null),
        (refused(409, "not_awaiting_review"), 409, "not_waiting", Value::Null),
        (refused(410, "review_expired"), 409, "not_waiting", Value::Null),
    ] {
        jane.service.next(Call::Review, [mishap]);
        let refusal = jane.approve(json!([yes()])).await.unwrap_err();
        let refusal = serde_json::to_value(refusal).unwrap();
        assert_eq!((&refusal["status"], &refusal["code"]), (&json!(status), &json!(code)));
        assert_eq!(refusal["extra"]["problems"], problems);
    }
    assert_eq!(test.left(&jane).await, 24);
}

#[tokio::test]
async fn a_busy_service_took_nothing_so_the_person_can_press_again() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    for (mishap, words) in [
        (
            refused(503, "cannot_resume_application"),
            "AIHawk is busy, and nothing was sent. Try again in a minute.",
        ),
        (
            refused(402, "credit_required"),
            "AIHawk cannot do this right now. Try again later.",
        ),
    ] {
        jane.service.next(Call::Review, [mishap]);
        let like = json!({ "status": 503, "code": "unavailable", "message": words });
        refused_with(jane.approve(json!([yes()])).await, like);
    }
    is_like(
        &jane.approve(json!([yes()])).await.unwrap(),
        json!({ "status": "sending" }),
    );
}

#[tokio::test]
async fn an_approval_whose_answer_was_lost_is_looked_up_not_sent_again() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.next(Call::Review, [Mishap::LostAfter]);
    is_like(
        &jane.approve(json!([yes()])).await.unwrap(),
        json!({ "status": "sending" }),
    );
    assert_eq!(jane.decisions().len(), 1);
    assert_eq!(test.outcomes().await, [outcome("approve", "made", None)]);
}

#[tokio::test]
async fn a_rejection_whose_answer_was_lost_is_given_back_once() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.next(Call::Review, [Mishap::LostAfter]);
    let why = json!({ "reason": "review_rejected" });
    let ended = json!({ "status": "failed", "charged": false, "failure": why });
    is_like(&jane.reject().await.unwrap(), ended);
    assert_eq!((jane.decisions().len(), test.left(&jane).await), (1, 25));
}

#[tokio::test]
async fn an_approval_that_never_arrived_can_be_given_again() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.next(Call::Review, [Mishap::LostBefore]);
    assert_eq!(
        code(jane.approve(json!([yes()])).await),
        (503, "unknown_outcome".into())
    );
    assert_eq!(jane.decisions(), []);
    is_like(&jane.review().await, json!({ "edits": [yes()] }));
    is_like(
        &jane.approve(json!([yes()])).await.unwrap(),
        json!({ "status": "sending" }),
    );
}

/// The first read shows the form, and after that nobody answers.
fn no_word_after() -> [Mishap; 4] {
    let answered = slow().1; // nobody holds it up
    [answered, Mishap::LostBefore, Mishap::LostBefore, Mishap::LostBefore]
}

#[tokio::test]
async fn while_nobody_can_say_what_became_of_an_approval_no_second_one_goes_out_for_two_minutes() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.next(Call::Review, [Mishap::LostBefore]);
    jane.service.next(Call::Application, no_word_after());
    assert_eq!(
        code(jane.approve(json!([yes()])).await),
        (503, "unknown_outcome".into())
    );
    assert_eq!(test.outcomes().await, [outcome("approve", "unknown", None)]);
    assert_eq!(
        code(jane.approve(json!([yes()])).await),
        (409, "already_deciding".into())
    );
    assert_eq!(code(jane.reject().await), (409, "already_deciding".into()));
    assert_eq!(jane.decisions(), []);
    test.run("UPDATE review_decisions SET created_at = now() - interval '3 minutes'")
        .await;
    is_like(
        &jane.approve(json!([yes()])).await.unwrap(),
        json!({ "status": "sending" }),
    );
}

#[tokio::test]
async fn when_the_employer_asks_again_answers_to_the_same_questions_are_kept() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.review().await;
    let edits = json!([yes(), { "fieldId": "first_name", "value": "Janet" }]);
    let save = async |edits: &Value| {
        jane.api
            .save_review_draft(&jane.one.id, jane.input(edits.clone()))
            .await
    };
    save(&edits).await.unwrap();
    is_like(&jane.review().await, json!({ "edits": edits }));
    // The weekend question has another id, and the first name is asked in other words.
    let mut form = invented_form();
    form[0].label = "Legal first name".into();
    form[4].field_id = "weekends_2".into();
    let next = jane.ask_again(form);
    save(&json!([])).await.unwrap(); // we do not know yet
    save(&edits).await.unwrap();
    test.read_now(&jane.one).await;
    assert_eq!(code(save(&json!([])).await), (409, "form_changed".into()));
    let kept = json!([{ "fieldId": "weekends_2", "value": "1" }]);
    is_like(
        &jane.review().await,
        json!({ "reviewId": next.review_id, "edits": kept }),
    );
    assert_eq!(code(save(&edits).await), (409, "form_changed".into()));
}

#[tokio::test]
async fn a_lost_approval_after_which_the_employer_asks_something_else_shows_the_new_form() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.next(Call::Review, [Mishap::LostAfter]);
    let employer = async {
        while jane.decisions().is_empty() {
            tokio::task::yield_now().await;
        }
        jane.ask_again(invented_form());
    };
    let (approved, ()) = tokio::join!(jane.approve(json!([yes()])), employer);
    assert_eq!(code(approved), (409, "form_changed".into()));
    is_like(&jane.review().await, json!({ "edits": [yes()] }));
    assert_eq!(
        test.outcomes().await,
        [outcome("approve", "unknown", Some("another_form"))]
    );
    assert_eq!(jane.decisions().len(), 1);
}

#[tokio::test]
async fn rejecting_ends_it_uncharged_and_the_job_can_be_applied_to_again() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let why = json!({ "reason": "review_rejected", "message": "You decided not to send this one.", "canRetry": true });
    let rejected = json!({ "status": "failed", "charged": false, "failure": why });
    is_like(&jane.reject().await.unwrap(), rejected.clone());
    assert_eq!(jane.api.account().await.unwrap().applications_left.total, 25);
    assert_eq!(code(jane.api.review(&jane.one.id).await), (409, "not_waiting".into()));
    test.read_now(&jane.one).await;
    jane.is_like(rejected).await;
    test.waiting_with(jane.jane, invented_form()).await;
}

#[tokio::test]
async fn a_form_that_expired_is_not_there_to_approve() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.fail(&jane.one.sent_id, FailureReason::ReviewExpired, true);
    assert_eq!(code(jane.approve(json!([yes()])).await), (409, "not_waiting".into()));
    jane.is_like(json!({ "status": "failed", "failure": { "reason": "review_expired" } }))
        .await;
    assert_eq!(jane.decisions(), []);
}

#[tokio::test]
async fn proposals_of_the_persons_own_ai_are_shown_beside_the_question_and_never_sent_by_themselves() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let draft = json!({ "value": "1", "basis": "Your resume says you worked weekend shifts." });
    let proposed = json!([{ "fieldId": "weekends", "value": draft["value"], "basis": draft["basis"] }]);
    let saved = jane.api.ai().save_answer_drafts(&jane.one.id, given(proposed)).await;
    assert_eq!(saved.unwrap().saved, 1);
    let review = jane.review().await;
    assert_eq!(serde_json::to_value(&review.fields[4].draft).unwrap(), draft);
    assert_eq!(review.edits, []);
    assert_eq!(code(jane.approve(json!([])).await), (422, "fix_answers".into()));
    assert_eq!(jane.decisions(), []);
}

#[tokio::test]
async fn a_form_or_a_question_the_service_does_not_have_any_more_is_closed_when_someone_opens_it() {
    let test = Site::new().await;
    for rejects in [false, true] {
        let jane = test.waiting().await;
        jane.review().await;
        jane.service.delete_member().await.unwrap();
        let refused = match rejects {
            true => code(jane.reject().await),
            false => code(jane.api.review(&jane.one.id).await),
        };
        assert_eq!(refused, (409, "not_waiting".into()));
        jane.is_like(json!({ "status": "failed", "charged": false })).await;
    }
    let john = test.waiting().await;
    let notice = Question {
        question_id: "notice".into(),
        label: "Notice period".into(),
        ..Default::default()
    };
    john.service.ask_questions(&john.one.sent_id, vec![notice]);
    assert_eq!(code(john.api.review(&john.one.id).await), (409, "not_waiting".into()));
    john.service.delete_member().await.unwrap();
    let answers = given(json!({ "answers": [{ "questionId": "notice", "value": "Two weeks" }] }));
    assert_eq!(
        code(john.api.answer(&john.one.id, answers).await),
        (409, "not_waiting".into())
    );
    john.is_like(json!({ "status": "failed" })).await;
}

#[tokio::test]
async fn an_approval_nobody_can_say_anything_about_may_have_arrived_also_once_it_was_erased() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.next(Call::Review, [Mishap::LostAfter]);
    jane.service.next(Call::Application, no_word_after());
    assert_eq!(
        code(jane.approve(json!([yes()])).await),
        (503, "unknown_outcome".into())
    );
    jane.is_like(json!({ "status": "needs_review" })).await;
    jane.service.delete_member().await.unwrap();
    test.read_now(&jane.one).await;
    jane.is_like(json!({ "status": "not_confirmed", "charged": null }))
        .await;
    assert_eq!(test.left(&jane).await, 24);
}

/// It was approved, the service sent it, and only then did our own look find that out.
#[tokio::test]
async fn a_lost_approval_that_was_sent_meanwhile_is_sent_with_the_answers_they_approved() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    jane.service.next(Call::Review, [Mishap::LostAfter]);
    let service = async {
        while jane.decisions().is_empty() {
            tokio::task::yield_now().await;
        }
        jane.service.submit(&jane.one.sent_id, SubmissionProof::None);
    };
    let (sent, ()) = tokio::join!(jane.approve(json!([yes()])), service);
    is_like(&sent.unwrap(), json!({ "status": "sent", "confirmed": false }));
    let last = jane.api.application(&jane.one.id).await.unwrap().answers.pop().unwrap();
    assert_eq!(
        (last.label.as_str(), last.value.as_str()),
        ("Can you work on weekends?", "Yes")
    );
    assert_eq!(test.outcomes().await, [outcome("approve", "made", None)]);
}

/// A yes from before arrived after all, just as they say no, and nobody hears what became of the no.
#[tokio::test]
async fn a_no_that_came_too_late_gives_nothing_back_for_what_was_sent() {
    for (sent, status, left) in [(true, "sent", 24), (false, "not_confirmed", 25)] {
        let test = Site::new().await;
        let jane = test.waiting().await;
        let read = || jane.service.made(Call::Application).len();
        let ((shown, held), before) = (slow(), read());
        jane.service.next(Call::Application, [held]);
        jane.service.next(Call::Review, [Mishap::LostBefore]);
        let service = async {
            until(|| read() > before).await;
            let id = &jane.one.sent_id;
            match sent {
                true => jane.service.submit(id, SubmissionProof::ConfirmationPage),
                false => jane.service.fail(id, FailureReason::OutcomeUnconfirmed, false),
            }
            shown.send(()).unwrap();
        };
        let (rejected, ()) = tokio::join!(jane.reject(), service);
        assert_eq!(code(rejected), (409, "not_waiting".into()));
        jane.is_like(json!({ "status": status, "charged": sent })).await;
        assert_eq!(test.left(&jane).await, left);
        let outcomes = [outcome("reject", "refused", Some("not_awaiting_review"))];
        assert_eq!(test.outcomes().await, outcomes);
    }
}

/// The yes is under way, and by the time its answer is there the employer asks something else.
#[tokio::test]
async fn a_form_that_came_in_the_middle_of_a_yes_to_the_one_before_is_there_to_review() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let (answer, held) = slow();
    jane.service.next(Call::Review, [held]);
    let employer = async {
        until(|| !jane.decisions().is_empty()).await;
        let next = jane.ask_again(invented_form());
        test.make_due(&jane.one).await;
        test.refresh().await;
        answer.send(()).unwrap();
        next
    };
    let (approved, next) = tokio::join!(jane.approve(json!([yes()])), employer);
    is_like(&approved.unwrap(), json!({ "status": "needs_review" }));
    is_like(&jane.review().await, json!({ "reviewId": next.review_id }));
}

/// The page is closed as soon as the button is pressed.
#[tokio::test]
async fn a_yes_that_is_on_its_way_is_written_down_when_whoever_gave_it_has_gone() {
    let test = Site::new().await;
    let jane = test.waiting().await;
    let (answer, mishap) = slow();
    jane.service.next(Call::Review, [mishap]);
    tokio::select! {
        _ = jane.approve(json!([yes()])) => panic!("there is no answer yet"),
        () = async {
            while jane.decisions().is_empty() {
                tokio::task::yield_now().await;
            }
        } => {}
    }
    answer.send(()).unwrap();
    test.later.idle().await;
    assert_eq!(test.outcomes().await, [outcome("approve", "made", None)]);
    assert_eq!(jane.decisions()[0].decision, ReviewDecision::Approve);
}
