use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use axum::response::{IntoResponse, Json, Response};
use http::StatusCode;
use serde_json::{Value, json};
use store::settings;
use store::testing::heard;

use super::*;
use crate::outside;
use crate::testing::{Company, Request};

const JANE: &str = "5b0f2f3e-0c1d-4f6b-9a53-0d6f5d1f6a11";

struct There {
    company: Company,
    live: Live,
}

impl There {
    async fn new<Answer: Future<Output = Response> + Send + 'static>(
        answer: impl Fn(Request) -> Answer + Clone + Send + Sync + 'static,
    ) -> Self {
        let company = Company::new(answer).await;
        let settings = settings::Service {
            key: settings::Hidden::new("sk_test_aihawk"),
            url: company.url.join("/v1").unwrap(),
        };
        let live = Live::new(&settings, outside::client().unwrap()).unwrap();
        Self { company, live }
    }

    async fn answering(body: Value) -> Self {
        Self::new(move |_| std::future::ready(Json(body.clone()).into_response())).await
    }

    async fn refusing(status: u16, body: Value, headers: [(&'static str, &'static str); 1]) -> Self {
        let status = StatusCode::from_u16(status).unwrap();
        Self::new(move |_| std::future::ready((status, headers, Json(body.clone())).into_response())).await
    }

    fn jane(&self, within: Option<Duration>) -> Arc<dyn Service> {
        self.live.service(PersonId(JANE.parse().unwrap()), within)
    }
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request.headers.get(name).map(|value| value.to_str().unwrap())
}

#[tokio::test]
async fn every_call_is_made_with_our_one_key_and_is_about_this_person_alone() {
    let member = format!("{JANE}.me");
    let there = There::answering(
        json!({ "applicationId": "app_1", "address": "jane@inbox.example.com", "externalUserId": member }),
    )
    .await;
    let jane = there.jane(None);
    jane.application("app_1").await.unwrap();
    jane.answer("app_1", vec![]).await.unwrap();
    jane.review("app_1", &decision("r", ReviewDecision::Reject, &[]))
        .await
        .unwrap();
    assert_eq!(
        jane.create_inbox("Jane", "Doe").await.unwrap(),
        "jane@inbox.example.com"
    );
    jane.message(&"msg_1".into()).await.unwrap();
    jane.delete_member().await.unwrap();
    jane.search_jobs(&CatalogJobsQuery::default()).await.unwrap();
    jane.job(&"job_austin".into()).await.unwrap();
    let asked = there.company.heard();
    assert_eq!(asked.len(), 8);
    for (at, request) in asked.iter().enumerate() {
        assert_eq!(header(request, "authorization"), Some("Bearer sk_test_aihawk"));
        assert_eq!(header(request, "x-tsenta-customer"), Some(JANE));
        // Jobs are the same for everyone.
        assert_eq!(header(request, "x-tsenta-member"), (at < 6).then_some(member.as_str()));
    }
    assert!(asked[3].uri.path().contains(&format!("/{member}/")), "{}", asked[3].uri);
}

#[tokio::test]
async fn a_letter_to_someone_else_is_not_passed_on() {
    for (whose, is_janes) in [(JANE, true), ("0b9d1c5e-6f43-4a0e-9b5e-2f6a1c7d8e90", false)] {
        let letter = json!({ "messageId": "msg_1", "externalUserId": format!("{whose}.me"), "text": "Hello" });
        let there = There::answering(letter).await;
        let read = there.jane(None).message(&"msg_1".into()).await;
        assert_eq!(
            read.map(|letter| letter.text),
            if is_janes {
                Ok(Some("Hello".into()))
            } else {
                Err(ServiceError::Unreadable)
            }
        );
    }
}

#[tokio::test]
async fn an_application_names_the_member_and_their_inbox_and_no_customer() {
    let there = There::answering(json!({ "applicationId": "app_1", "status": "QUEUED" })).await;
    let ids = ids();
    there.jane(None).apply(&body("job_austin"), ids).await.unwrap();
    let request = &there.company.heard()[0];
    assert_eq!(
        (request.method.as_str(), request.uri.path()),
        ("POST", "/v1/applications")
    );
    assert_eq!(
        request.body,
        json!({
            "externalUserId": format!("{JANE}.me"),
            "listingId": "job_austin",
            "candidate": {
                "firstName": "Jane",
                "lastName": "Doe",
                "email": "jane@inbox.example.com",
                "phone": "+1 312 555 0123",
            },
            "reviewBeforeSubmit": true,
            "mailSource": "tsenta_inbox",
        })
    );
    assert_eq!(
        header(request, "idempotency-key"),
        Some(&*ids.idempotency_key.to_string())
    );
    assert_eq!(header(request, "x-request-id"), Some(&*ids.request_id.to_string()));
    assert_eq!(header(request, "x-tsenta-customer"), None);
}

/// The service refuses a repeated call that is not the same as the first, and what is refused is given back.
#[tokio::test]
async fn an_application_that_the_other_version_stored_is_repeated_as_it_was_first_sent() {
    let there = There::answering(json!({ "applicationId": "app_1", "status": "QUEUED" })).await;
    let person = json!({
        "firstName": "Zoë",
        "lastName": "Doe",
        "email": "zoe@inbox.example.com",
        "phone": "+49 30 5550123",
        "country": "DE",
        "postalCode": "10115",
        "city": "Berlin",
        "links": { "github": "https://github.com/zoe" },
        "workAuthorizations": [{ "country": "DE", "authorized": true, "needsSponsorship": false }],
        // Someone who still works there, and a job without an end. The two are not the same.
        "workHistory": [
            { "employer": "Kiefernwerk", "title": "Baker", "start": "2024-02", "end": null, "description": "- Bread" },
            { "employer": "Tidewater", "title": "Baker" },
        ],
        "education": [{ "school": "TU Berlin", "degree": "BSc", "field": "Physics", "current": true }],
        "skills": [],
    });
    let jobs = [
        json!({ "listingId": "job_austin" }),
        json!({ "jobUrl": "https://jobs.example.com/1?a=b&c" }),
    ];
    for (at, mut stored) in jobs.into_iter().enumerate() {
        stored["reviewBeforeSubmit"] = json!(at == 0);
        stored["candidate"] = person.clone();
        let read: ApplicationBody = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), stored);
        there.jane(None).apply(&read, ids()).await.unwrap();
        stored["externalUserId"] = json!(format!("{JANE}.me"));
        stored["mailSource"] = json!("tsenta_inbox");
        assert_eq!(there.company.heard()[at].body, stored);
    }
}

#[tokio::test]
async fn the_mail_of_everyone_comes_with_whose_it_is() {
    let members = [
        format!("{JANE}.me"),
        "me".into(),
        format!("{JANE}.you"),
        format!("{}.me", "-".repeat(36)),
        format!("{}.me", JANE.replace('-', "")),
    ];
    let messages = members.map(|member| json!({ "messageId": "msg_1", "externalUserId": member }));
    let there = There::answering(json!({ "messages": messages, "nextCursor": "2", "hasMore": false })).await;
    let page = there.live.mail(Some("1")).await.unwrap();
    let whose: Vec<_> = page
        .messages
        .iter()
        .map(|(person, _)| person.map(|person| person.to_string()))
        .collect();
    assert_eq!(whose, [Some(JANE.into()), None, None, None, None]);
    assert_eq!((page.next_cursor.as_deref(), page.has_more), (Some("2"), false));
    let request = &there.company.heard()[0];
    let mut query: Vec<_> = request.uri.query().unwrap().split('&').collect();
    query.sort_unstable();
    assert_eq!(query, ["cursor=1", "limit=100"]);
    assert_eq!(header(request, "x-tsenta-member"), None);
}

#[tokio::test]
async fn a_refusal_of_our_own_account_is_in_the_log_and_quotes_no_key() {
    for (status, code) in [
        (401, "invalid_api_key"),
        (402, "credit_required"),
        (403, "forbidden"),
        (429, "jobs_quota_exceeded"),
    ] {
        let body = json!({ "code": code, "message": "The key sk_test_aihawk is no good." });
        let there = There::refusing(status, body, [("x-request-id", "req_1")]).await;
        let error = there.jane(Some(BRIEFLY)).job(&"job_austin".into()).await.unwrap_err();
        assert_eq!((error.status(), error.code()), (Some(status), Some(code)));
        assert_eq!((error.outcome(), error.words().status), (Outcome::Later, 503));
        let log = heard();
        let [line] = &log[..] else { panic!("{log:?}") };
        assert_eq!(
            (&line["event"], &line["code"]),
            (&json!("OUR_ACCOUNT_WAS_REFUSED"), &json!(code))
        );
        assert_eq!((&line["call"], &line["requestId"]), (&json!("job"), &json!("req_1")));
        assert!(!line.to_string().contains("sk_test"));
    }
}

#[tokio::test]
async fn a_read_the_page_can_do_without_is_given_up_soon_and_not_tried_again() {
    let there = There::new(|_| std::future::pending()).await;
    let began = Instant::now();
    let jane = there.jane(Some(Duration::from_millis(50)));
    assert_eq!(jane.application("app_1").await.unwrap_err(), ServiceError::NoAnswer);
    assert_eq!(there.company.heard().len(), 1);
    assert!(began.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn being_told_to_wait_costs_a_person_a_second_or_two_and_then_they_hear_about_it() {
    let there = There::refusing(429, json!({ "code": "rate_limited" }), [("retry-after", "20")]).await;
    let began = Instant::now();
    let error = there.jane(None).job(&"job_austin".into()).await.unwrap_err();
    assert_eq!(there.company.heard().len(), 2);
    assert!(began.elapsed() < Duration::from_secs(3));
    assert_eq!(
        (error.words().status, error.words().extra.retry_after_seconds),
        (429, Some(20))
    );
}

/// How often each call is made when its first answer is a certain one.
#[tokio::test]
async fn only_a_call_that_is_safe_to_repeat_is_made_again_when_nobody_knows_what_became_of_it() {
    for (status, searched, read, applied, reviewed) in [(500, 1, 1, 2, 1), (503, 1, 2, 2, 2), (400, 1, 1, 1, 1)] {
        let there = There::refusing(status, json!({ "code": "oops" }), [("retry-after", "0")]).await;
        let (jane, ids) = (there.jane(None), ids());
        let mut made = 0;
        let mut since = || {
            let before = std::mem::replace(&mut made, there.company.heard().len());
            made - before
        };
        jane.search_jobs(&CatalogJobsQuery::default()).await.unwrap_err();
        assert_eq!(since(), searched, "a search after {status}");
        jane.job(&"job_austin".into()).await.unwrap_err();
        assert_eq!(since(), read, "a job after {status}");
        jane.apply(&body("job_austin"), ids).await.unwrap_err();
        assert_eq!(since(), applied, "an application after {status}");
        jane.review("app_1", &decision("r", ReviewDecision::Approve, &[]))
            .await
            .unwrap_err();
        assert_eq!(since(), reviewed, "an approval after {status}");
        // The same application both times.
        let keys = there.company.heard();
        let keys: Vec<_> = keys
            .iter()
            .filter_map(|request| header(request, "idempotency-key"))
            .collect();
        let ours = ids.idempotency_key.to_string();
        assert!(keys.iter().filter(|key| **key == ours).count() == applied, "{keys:?}");
    }
}

/// The first one may have been taken, and then nothing is given back.
#[tokio::test]
async fn trouble_with_our_account_the_second_time_does_not_say_that_the_first_was_not_taken() {
    let first = Arc::new(AtomicBool::new(true));
    let there = There::new(move |_| {
        let (status, code) = if first.swap(false, Ordering::SeqCst) {
            (StatusCode::BAD_GATEWAY, "bad_gateway")
        } else {
            (StatusCode::PAYMENT_REQUIRED, "credit_required")
        };
        std::future::ready((status, [("retry-after", "0")], Json(json!({ "code": code }))).into_response())
    })
    .await;
    let error = there.jane(None).apply(&body("job_austin"), ids()).await.unwrap_err();
    assert_eq!(there.company.heard().len(), 2);
    assert_eq!((error.outcome(), error.is_our_trouble()), (Outcome::Unknown, false));
    let log = heard();
    assert!(
        log.iter()
            .any(|line| line["event"] == "OUR_ACCOUNT_WAS_REFUSED" && line["code"] == "credit_required"),
        "{log:?}"
    );
}
