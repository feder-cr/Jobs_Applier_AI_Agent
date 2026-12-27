//! The API for programs over HTTP: what every route shares, and the few that are here.
use super::asked::{Raw, read_bytes};
use super::refused::unexpected;
use super::*;
use crate::server::{Background, Site, router as site_router};
use ::server::service::ServiceError;
use ::server::service::twin::{Call, Mishap, refusal};
use ::server::testing::TestServer;
use axum::body::{Body, Bytes};
use axum::http::Request;
use futures_util::stream;
use http_body_util::BodyExt;
use std::convert::Infallible;
use store::testing::heard;
use tower::ServiceExt;

struct Said {
    status: u16,
    headers: axum::http::HeaderMap,
    body: Value,
}

impl Said {
    fn header(&self, name: header::HeaderName) -> &str {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }

    fn refusal(&self) -> (u16, &str) {
        (self.status, self.body["code"].as_str().unwrap_or_default())
    }
}

async fn send(to: &Router, request: Request<Body>) -> Said {
    let answer = to.clone().oneshot(request).await.expect("it always answers");
    let (parts, body) = answer.into_parts();
    let body = body.collect().await.expect("a whole body").to_bytes();
    Said {
        status: parts.status.as_u16(),
        headers: parts.headers,
        body: if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).expect("JSON")
        },
    }
}

fn asks(method: &str, path: &str, key: Option<&str>, body: impl Into<Body>) -> Request<Body> {
    let request = Request::builder().method(method).uri(format!("/api/v1{path}"));
    let request = match key {
        Some(key) => request.header(header::AUTHORIZATION, format!("Bearer {key}")),
        None => request,
    };
    request.body(body.into()).expect("a request")
}

fn on(test: &TestServer) -> Router {
    site_router(Site::with(test.server.clone(), Background::here()))
}

fn invented() -> Router {
    site_router(Site::invented(Background::here()))
}

#[tokio::test]
async fn the_keys_of_a_person_list_and_revoke() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let laptop = test.on_another_device(jane.person.id).await;
    let (site, key) = (on(&test), laptop.api_key.secret());
    let listed = send(&site, asks("GET", "/keys", Some(key), "")).await;
    assert_eq!(listed.status, 200);
    assert_eq!(listed.header(header::CACHE_CONTROL), "no-store");
    let current: Vec<_> = listed.body["keys"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|key| &key["current"])
        .collect();
    assert_eq!(current, [&json!(true), &json!(false)]);
    let path = format!("/keys/{}", laptop.person.key_id);
    let revoked = send(&site, asks("DELETE", &path, Some(jane.api_key.secret()), "")).await;
    assert_eq!((revoked.status, revoked.body), (204, Value::Null));
    assert_eq!(send(&site, asks("GET", "/keys", Some(key), "")).await.status, 401);
}

#[tokio::test]
async fn without_a_key_that_opens_an_account_the_answer_is_signed_out() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let (site, key) = (on(&test), jane.api_key.secret());
    let mut without_bearer = asks("GET", "/account", None, "");
    without_bearer
        .headers_mut()
        .insert(header::AUTHORIZATION, key.parse().expect("letters"));
    for request in [
        asks("GET", "/account", None, ""),
        asks("GET", "/account", Some("ahk_nope"), ""),
        asks("GET", "/account", Some("x y"), ""),
        asks("GET", &format!("/account?key={key}"), None, ""),
        without_bearer,
    ] {
        let said = send(&site, request).await;
        assert_eq!(said.status, 401);
        assert_eq!(said.header(header::WWW_AUTHENTICATE), "Bearer");
        let words = "You are signed out. Sign in to go on.";
        assert_eq!(said.body, json!({ "code": "signed_out", "message": words }));
    }
}

#[tokio::test]
async fn a_refusal_carries_its_code_its_words_its_facts_and_when_to_come_back() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    test.run("INSERT INTO rate_limits SELECT 'person:' || id, 300, now() + interval '20 seconds' FROM people")
        .await;
    let said = send(&on(&test), asks("GET", "/keys", Some(jane.api_key.secret()), "")).await;
    assert_eq!((said.status, said.header(header::RETRY_AFTER)), (429, "20"));
    assert_eq!(said.header(header::CACHE_CONTROL), "no-store");
    let words = "Too many requests. Try again in 20 seconds.";
    assert_eq!(
        said.body,
        json!({ "code": "rate_limited", "message": words, "retryAfterSeconds": 20 })
    );
}

#[tokio::test]
async fn when_the_service_is_busy_or_away_the_answer_says_so() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let mut busy = refusal(429, "rate_limited");
    if let ServiceError::Refused(refused) = &mut busy {
        refused.retry_after = Some(std::time::Duration::from_secs(12));
    }
    let mishaps = [busy, refusal(500, "internal_error")].map(Mishap::Refused);
    jane.service.next(Call::Job, mishaps);
    let site = on(&test);
    let job = || send(&site, asks("GET", "/jobs/job_austin", Some(jane.api_key.secret()), ""));
    let busy = job().await;
    assert_eq!(busy.refusal(), (429, "rate_limited"));
    assert_eq!(busy.header(header::RETRY_AFTER), "12");
    assert_eq!(job().await.refusal(), (503, "unavailable"));
}

#[tokio::test]
async fn anything_unexpected_is_a_503_with_an_id_and_its_detail_stays_out_of_the_answer() {
    async fn breaks() {
        panic!("resume of jane.doe@example.com");
    }
    let broken = Router::new()
        .route("/api/v1/test", get(breaks))
        .layer(from_fn_with_state(Site::invented(Background::here()), unexpected));
    heard();
    let said = send(&broken, asks("GET", "/test?title=nurse", None, "")).await;
    assert_eq!(said.refusal(), (503, "unavailable"));
    assert_eq!(
        said.body["message"],
        "AIHawk cannot do this right now. Try again in a minute."
    );
    let lines = heard();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], said.body["errorId"]);
    assert_eq!(
        (&lines[0]["path"], &lines[0]["method"]),
        (&json!("/api/v1/test"), &json!("GET"))
    );
    let line = lines[0].to_string();
    assert!(!line.contains("jane.doe") && !line.contains("nurse"), "{line}");
}

#[tokio::test]
async fn input_is_checked_against_the_contract_and_the_answer_says_what_is_wrong() {
    let site = invented();
    let start = |body: &'static str| send(&site, asks("POST", "/sign-in/start", None, body));
    for body in ["", "{}", r#"{"email":"jane"}"#, r#"{"email":3}"#] {
        assert_eq!(start(body).await.refusal(), (400, "invalid_email"), "{body}");
    }
    let broken = start("{").await;
    assert_eq!(broken.refusal(), (400, "invalid_request"));
    assert_eq!(broken.body["message"], "This request is not JSON.");
    // What is wrong is named by its field.
    let id = start(r#"{"email":"jane.doe@example.com"}"#).await;
    assert_eq!(id.status, 202);
    let verify = |body: Value| send(&site, asks("POST", "/sign-in/verify", None, body.to_string()));
    let wrong =
        verify(json!({ "signInId": id.body["signInId"], "code": "", "acceptTerms": true, "device": "x" })).await;
    assert_eq!(wrong.refusal(), (400, "invalid_request"));
    assert!(wrong.body["fields"]["code"].is_string(), "{}", wrong.body);
    let proof =
        |yes: Value| json!({ "signInId": id.body["signInId"], "code": "12345678", "acceptTerms": yes, "device": "x" });
    assert_eq!(verify(proof(json!(false))).await.refusal(), (400, "terms_not_accepted"));
    let signed_in = verify(proof(json!(true))).await;
    assert_eq!(signed_in.status, 200);
    let key = signed_in.body["apiKey"].as_str().expect("a key");
    assert_eq!(
        send(&site, asks("GET", "/account", Some(key), "")).await.body["email"],
        "jane.doe@example.com"
    );
}

/// The server that says what it read.
fn echo() -> Router {
    async fn echo(Raw(input): Raw) -> Json<Value> {
        Json(input)
    }
    Router::new()
        .route("/api/v1/test", post(echo))
        .with_state(Site::invented(Background::here()))
}

#[tokio::test]
async fn a_query_is_read_by_its_shape() {
    async fn search(Asked(search): Asked<JobSearch>) -> Json<JobSearch> {
        Json(search)
    }
    let site = Router::new()
        .route("/api/v1/test", get(search))
        .with_state(Site::invented(Background::here()));
    let read = |query: &str| send(&site, asks("GET", &format!("/test{query}"), None, ""));
    let wants = "?title=Nurse&title=Night+nurse&place=&remote=true&postedWithinDays=3&other=1";
    let all = read(wants).await.body;
    assert_eq!(all["title"], json!(["Nurse", "Night nurse"]));
    assert_eq!((&all["remote"], &all["postedWithinDays"]), (&json!(true), &json!(3)));
    assert_eq!(all.get("place").filter(|place| !place.is_null()), None);
    assert_eq!(read("?remote=false").await.body["remote"], false);
    for wrong in ["?remote=yes", "?limit=many", "?limit=0", "?sort=oldest", "?title=x"] {
        assert_eq!(read(wrong).await.refusal(), (400, "invalid_request"), "{wrong}");
    }
}

#[tokio::test]
async fn a_nul_in_a_text_is_left_out() {
    let sent = r#"{"reviewId":"a\u0000b","all":["\u0000"]}"#;
    let said = send(&echo(), asks("POST", "/test", None, sent)).await;
    assert_eq!(said.body, json!({ "reviewId": "ab", "all": [""] }));
}

/// A program that cuts a text after so many letters can cut one in half.
#[tokio::test]
async fn half_a_letter_is_read_as_one_that_is_unknown() {
    let whole = "[\"\u{1f98a} \\ud83e\\uDD8A \\\\ud83e \\\"\\u00e9\\\\\"]";
    for (sent, read) in [
        (whole.as_bytes(), "\u{1f98a} \u{1f98a} \\ud83e \"é\\"),
        (br#"["Nurse \ud83e"]"#, "Nurse \u{fffd}"),
        (br#"["\ud83e\ud83e\udd8a\udd8a"]"#, "\u{fffd}\u{1f98a}\u{fffd}"),
        (br#"["\udd8a\n\u0041"]"#, "\u{fffd}\nA"),
        (b"[\"Nurse \xf0\x9f\"]", "Nurse \u{fffd}"),
    ] {
        let said = send(&echo(), asks("POST", "/test", None, sent)).await;
        assert_eq!(said.body, json!([read]), "{}", String::from_utf8_lossy(sent));
    }
    for broken in [r#"["\ud83"]"#, r#"["\ud83é"]"#, r#"["\"#, r#"["\u"#] {
        let said = send(&echo(), asks("POST", "/test", None, broken)).await;
        assert_eq!(said.refusal(), (400, "invalid_request"), "{broken}");
    }
}

#[tokio::test]
async fn a_body_stops_at_its_limit_also_when_it_does_not_say_how_long_it_is() {
    let pieces = |count: usize| {
        let piece = Ok::<_, Infallible>(Bytes::from_static(&[b'a'; 1000]));
        Body::from_stream(stream::iter(std::iter::repeat_n(piece, count)))
    };
    let read = read_bytes(pieces(4), 4000).await;
    assert_eq!(read.expect("it fits").len(), 4000);
    for body in [pieces(5), pieces(usize::MAX), Body::from(vec![b'a'; 4001])] {
        let refused = read_bytes(body, 4000).await.expect_err("it is too much");
        assert_eq!((refused.status, refused.code.as_str()), (413, "too_large"));
    }
}

/// Every route there is, so that a new one cannot forget to ask who is there.
#[tokio::test]
async fn without_a_key_only_the_offer_signing_in_and_linking_a_computer_are_open() {
    let source = include_str!("mod.rs");
    let v1 = source
        .split("let v1 = Router::new()")
        .nth(1)
        .expect("they stand there")
        .split(';')
        .next();
    let routes = regex::Regex::new(r#"\.route\(\s*"([^"]+)","#).expect("a pattern");
    let method = regex::Regex::new(r"\b(get|post|put|patch|delete)\(").expect("a pattern");
    let v1 = v1.expect("they end");
    let test = TestServer::new().await;
    let (site, mut open, mut all) = (on(&test), Vec::new(), 0);
    let starts: Vec<_> = routes.captures_iter(v1).collect();
    for (at, route) in starts.iter().enumerate() {
        let whole = route.get(0).expect("all of it");
        let end = starts
            .get(at + 1)
            .and_then(|next| next.get(0))
            .map_or(v1.len(), |next| next.start());
        let path = route[1]
            .replace("{key}", "x")
            .replace("{id}", "x")
            .replace("{listing}", "x");
        for method in method.captures_iter(&v1[whole.end()..end]) {
            all += 1;
            let method = method[1].to_uppercase();
            let body = if method == "GET" { "" } else { "{}" };
            let said = send(&site, asks(&method, path.trim_end_matches('/'), None, body)).await;
            assert_eq!(said.header(header::CACHE_CONTROL), "no-store", "{path}");
            if said.status != 401 {
                open.push(format!("{method} {path}"));
            }
        }
    }
    assert!(all > 45, "it found only {all} routes");
    assert_eq!(
        open,
        [
            "GET /",
            "POST /sign-in/start",
            "POST /sign-in/verify",
            "POST /link/start",
            "POST /link/poll",
            // A form of our own page, with the browser's cookie.
            "POST /link/approve",
        ]
    );
    assert_eq!(
        send(&site, asks("GET", "/nothing", None, "")).await.refusal(),
        (404, "not_found")
    );
}

#[tokio::test]
async fn a_person_goes_from_a_job_to_a_deletion() {
    let test = TestServer::new().await;
    let jane = test.ready("jane.doe@example.com").await;
    let (site, key) = (on(&test), Some(jane.api_key.secret()));
    let ask = |method: &str, path: &str, body: Value| {
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        send(&site, asks(method, path, key, body))
    };
    let jobs = ask(
        "GET",
        "/jobs?title=backend%20engineer&place=Austin&place=Berlin&limit=5",
        Value::Null,
    );
    assert_eq!(jobs.await.body["jobs"].as_array().map(Vec::len), Some(2));
    let wants = json!({ "requestId": "0b0e3b57-5f3a-4d0e-9a53-0d6f5d1f6a11", "jobs": [{ "listingId": "job_austin" }] });
    let applied = ask("POST", "/applications", wants).await;
    assert_eq!((applied.status, &applied.body["results"][0]["ok"]), (200, &json!(true)));
    let id = applied.body["results"][0]["application"]["applicationId"]
        .as_str()
        .expect("an id");
    let listed = ask("GET", "/applications?status=sending&limit=1", Value::Null).await;
    assert_eq!(listed.body["applications"][0]["applicationId"], id);
    let review = ask("GET", &format!("/applications/{id}/review"), Value::Null).await;
    assert_eq!(review.refusal(), (409, "not_waiting"));
    let inbox = ask("GET", "/inbox", Value::Null).await;
    assert_eq!((inbox.status, &inbox.body["messages"]), (200, &json!([])));
    let account = ask("GET", "/account", Value::Null).await.body;
    assert_eq!(account["applicationsLeft"]["total"], 24);
    assert_eq!(account["packsOnSale"], false);
    let pack = ask("POST", "/purchases", json!({ "applications": 100 })).await;
    assert_eq!(pack.refusal(), (503, "packs_not_on_sale"));
    let odd = ask("POST", "/purchases", json!({ "applications": 7 })).await;
    assert_eq!(odd.status, 400);
    assert_eq!(ask("DELETE", "/data", Value::Null).await.status, 204);
    assert_eq!(test.one::<i64>("SELECT count(*) FROM applications").await, 0);
}

#[tokio::test]
async fn only_the_schedule_and_the_payment_company_are_heard_at_their_addresses() {
    let test = TestServer::new().await;
    let site = on(&test);
    let refresh = |secret: Option<&str>| {
        let request = Request::builder().uri("/api/cron/refresh");
        let request = match secret {
            Some(secret) => request.header(header::AUTHORIZATION, format!("Bearer {secret}")),
            None => request,
        };
        send(&site, request.body(Body::empty()).expect("a request"))
    };
    for wrong in [
        None,
        Some(""),
        Some("a-secret-for-the-test"),
        Some("a-secret-for-the-tests "),
    ] {
        assert_eq!(refresh(wrong).await.refusal(), (401, "unauthorized"), "{wrong:?}");
    }
    let event = Request::builder()
        .method("POST")
        .uri("/api/payments")
        .body(Body::from("{}"));
    let unsigned = send(&site, event.expect("a request")).await;
    assert!((400..=503).contains(&unsigned.status), "{}", unsigned.status);
    // Where everyone is invented there is neither.
    let request = Request::builder().uri("/api/cron/refresh").body(Body::empty());
    assert_eq!(
        send(&invented(), request.expect("a request")).await.refusal(),
        (404, "not_found")
    );
}
