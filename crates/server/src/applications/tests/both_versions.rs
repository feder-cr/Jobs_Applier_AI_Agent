//! While both versions of the site run on one database, each has to go on where the other stopped, and say the same of
//! the same. This needs Bun, and the folder `web` with its `node_modules`:
//!
//! ```sh
//! WEB=/path/to/web cargo test -p server --lib applications::tests::both_versions -- --ignored
//! ```

use std::process::Stdio;
use std::sync::Arc;

use axum::response::{IntoResponse, Json, Response};
use contract::ReviewId;
use http::{Method, StatusCode};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

use super::super::words;
use super::*;
use crate::service::twin::{Twin, TwinService, invented_form};
use crate::service::{
    ApplicationIds, FailureReason, FieldLink, FieldOption, FieldValue, Question, ReviewField, Service, SubmissionProof,
};
use crate::testing::{Company, Request};
use store::PersonId;
use store::seal::Secret;

const SECRET: &str = "a secret that both versions know";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Version {
    Here,
    There,
}
use Version::{Here, There};

impl Version {
    /// A call that is lost on its way, for a client that tries what is safe to repeat once more before it gives up.
    fn loses(self) -> Vec<Mishap> {
        let tries = if self == There { 2 } else { 1 };
        (0..tries).map(|_| Mishap::LostBefore).collect()
    }
}

type Answer = Result<Value, Value>;

/// One database and one service, and both versions of the site on them.
struct Both {
    test: Site,
    _service: Company,
    _there: Child,
    /// Where the other version listens.
    address: String,
}

impl Both {
    async fn new() -> Self {
        let test = Site(TestServer::with(|settings| settings.secret = Secret::new(SECRET)).await);
        let twin = test.twin.clone();
        let service = Company::new(move |request| over_http(twin.clone(), request)).await;
        let web = std::env::var("WEB").expect("WEB is the folder of the other version");
        let settings = &test.server.settings;
        let mut there = Command::new("bun")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/src/applications/tests/both_versions.ts"
            ))
            .current_dir(&web)
            .env("WEB", &web)
            .env("DATABASE_URL", test.database.address())
            .env("AIHAWK_SECRET", SECRET)
            .env("TSENTA_API_KEY", settings.service.key.reveal())
            .env("TSENTA_API_URL", service.url.join("/v1").unwrap().as_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("Bun is there");
        let mut port = String::new();
        let mut said = BufReader::new(there.stdout.take().unwrap());
        said.read_line(&mut port).await.unwrap();
        Self {
            test,
            _service: service,
            _there: there,
            address: format!("http://127.0.0.1:{}", port.trim()),
        }
    }

    async fn ask(&self, version: Version, jane: &SignedIn, call: &str, input: Value) -> Answer {
        let answer = match version {
            Here => self.here(jane, call, input).await,
            There => self.there(jane, call, input).await,
        };
        if let Err(refusal) = &answer {
            assert!(refusal["status"].is_u64(), "{version:?} broke at {call}: {refusal:#}");
        }
        answer
    }

    async fn there(&self, jane: &SignedIn, call: &str, input: Value) -> Answer {
        let asked = json!({ "apiKey": jane.api_key, "call": call, "input": input });
        let sent = self.test.server.outside.post(&self.address).json(&asked).send();
        let mut said: Value = sent.await.unwrap().json().await.unwrap();
        match said.get_mut("value") {
            Some(value) => Ok(value.take()),
            None => Err(said["refused"].take()),
        }
    }

    async fn here(&self, jane: &SignedIn, call: &str, mut input: Value) -> Answer {
        fn said<T: Serialize>(answer: Reply<T>) -> Answer {
            let json = |value| serde_json::to_value(value).unwrap();
            answer
                .map(json)
                .map_err(|refusal| serde_json::to_value(refusal).unwrap())
        }
        let mut input = input.as_array_mut().unwrap().drain(..);
        let first = input.next().unwrap_or_default();
        let second = input.next().unwrap_or_default();
        let api = &jane.api;
        let id = || given::<ApplicationId>(first.clone());
        let answer = match call {
            "refresh" => Ok(json!(self.test.refresh().await)),
            "account" => said(api.account().await),
            "apply" => said(api.apply(given(first)).await),
            "applications" => said(api.applications(given(first)).await),
            "application" => said(api.application(&id()).await),
            "answer" => said(api.answer(&id(), given(second)).await),
            "review" => said(api.review(&id()).await),
            "saveReviewDraft" => said(api.save_review_draft(&id(), given(second)).await),
            "approve" => said(api.approve(&id(), given(second)).await),
            "reject" => said(api.reject(&id(), &given::<ReviewId>(second)).await),
            _ => panic!("{call}"),
        };
        self.test.later.idle().await;
        answer
    }

    /// Asks both, which have to say the same. For what changes nothing.
    async fn same(&self, jane: &SignedIn, call: &str, input: Value) -> Answer {
        let here = self.ask(Here, jane, call, input.clone()).await;
        let there = self.ask(There, jane, call, input.clone()).await;
        assert!(here == there, "{call} {input:#}\nhere: {here:#?}\nthere: {there:#?}");
        here
    }

    /// Everything a person sees of their applications. Returns the status of each, the oldest first.
    async fn see_the_same(&self, jane: &SignedIn) -> Vec<Value> {
        self.same(jane, "account", json!([])).await.unwrap();
        let mut statuses = Vec::new();
        for id in self.test.column(jane, "id").await {
            let mut one = self.same(jane, "application", json!([id])).await.unwrap();
            if one["status"] == "needs_review" {
                self.same(jane, "review", json!([id])).await.unwrap();
            }
            statuses.push(one["status"].take());
        }
        self.same(jane, "applications", json!([{}])).await.unwrap();
        statuses
    }

    async fn due(&self, version: Version, jane: &SignedIn) {
        self.test.all_due(jane).await;
        self.ask(version, jane, "refresh", json!([])).await.unwrap();
    }
}

/// The service behind both, for the one that asks over HTTP.
async fn over_http(twin: Arc<Twin>, request: Request) -> Response {
    fn said<T: Serialize>(answer: Result<T, ServiceError>) -> Response {
        match answer {
            Ok(value) => Json(value).into_response(),
            Err(ServiceError::Refused(refusal)) => {
                let body = json!({ "code": refusal.code, "missingFields": refusal.missing_fields, "message": "No." });
                (StatusCode::from_u16(refusal.status).unwrap(), Json(body)).into_response()
            }
            // No answer: as when something on the way gave up on it.
            Err(_) => StatusCode::BAD_GATEWAY.into_response(),
        }
    }
    let Request {
        method,
        uri,
        headers,
        mut body,
    } = request;
    let person = headers.iter().find_map(|(name, value)| {
        let value = value.to_str().ok()?;
        let member = value.strip_suffix(".me");
        member.or_else(|| name.as_str().ends_with("-customer").then_some(value))
    });
    let service: Arc<TwinService> = twin.member(PersonId(person.unwrap().parse().unwrap()));
    let path: Vec<_> = uri.path().split('/').skip(2).collect();
    match (method, &path[..]) {
        (Method::GET, ["catalog", "jobs", listing]) => said(service.job(&(*listing).into()).await),
        (Method::POST, ["applications"]) => {
            for only_there in ["externalUserId", "mailSource"] {
                body.as_object_mut().unwrap().remove(only_there).unwrap();
            }
            let id = |name: &str| headers[name].to_str().unwrap().parse().unwrap();
            let ids = ApplicationIds {
                idempotency_key: id("idempotency-key"),
                request_id: id("x-request-id"),
            };
            said(service.apply(&given(body), ids).await)
        }
        (Method::GET, ["applications", id]) => said(service.application(id).await),
        (Method::POST, ["applications", id, "answers"]) => {
            said(service.answer(id, given(body["answers"].take())).await)
        }
        (Method::POST, ["applications", id, "review"]) => said(service.review(id, &given(body)).await),
        (Method::POST, ["users", _, "inbox"]) => {
            let name = |of: &str| body[of].as_str().unwrap().to_owned();
            let address = service.create_inbox(&name("firstName"), &name("lastName")).await;
            said(address.map(|address| json!({ "address": address })))
        }
        other => panic!("nobody answers {other:?}"),
    }
}

/// Every step is done by one of the two, and after each of them both say the same of all of it.
async fn one_begins_and_the_other_goes_on(one: Version, other: Version) {
    let both = Both::new().await;
    let test = &both.test;
    let jane = test.ready(JANE).await;
    let ask = async |version, call: &str, input: Value| both.ask(version, &jane, call, input).await;
    let apply = |listings: &[&str]| {
        let jobs: Vec<_> = listings.iter().map(|id| json!({ "listingId": id })).collect();
        json!([{ "requestId": Uuid::new_v4(), "jobs": jobs }])
    };

    // It is lost on its way, and the other one sends it again.
    jane.service.next(Call::Apply, one.loses());
    let austin = apply(&["job_austin"]);
    let begun = ask(one, "apply", austin.clone()).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await, ["sending"]);
    assert_eq!(test.column(&jane, "state").await, ["accepting"]);
    let sent = ask(other, "apply", austin.clone()).await.unwrap();
    let id = |of: &Value| of["results"][0]["application"]["applicationId"].clone();
    assert_eq!(
        (id(&begun), test.column(&jane, "state").await),
        (id(&sent), vec![json!("accepted")])
    );
    both.same(&jane, "apply", austin).await.unwrap();
    assert_eq!(sent_by(&jane).len(), 1);
    // One after the other, so that they have an order.
    for listing in ["job_berlin", "job_remote", "job_data", "job_old"] {
        ask(one, "apply", apply(&[listing])).await.unwrap();
    }
    let nowhere = both.same(&jane, "apply", apply(&["job_nowhere"])).await.unwrap();
    assert_eq!(nowhere["results"][0]["code"], "job_closed");
    assert_eq!(both.see_the_same(&jane).await, ["sending"; 5]);
    both.same(&jane, "apply", apply(&["job_austin", "job_old"]))
        .await
        .unwrap();
    let mut ids = test.column(&jane, "id").await;
    let sent_ids = test.column(&jane, "sent_id").await;
    let sent_ids: Vec<_> = sent_ids.iter().map(|id| id.as_str().unwrap()).collect();

    // The form of the first, drafts of the person, and another form instead of it.
    let austin = ids[0].take();
    let form = jane.service.ask_review(sent_ids[0], invented_form());
    both.due(other, &jane).await;
    assert_eq!(both.see_the_same(&jane).await[0], "needs_review");
    let janet = json!({ "fieldId": "first_name", "value": "Janet" });
    let edits = json!([janet, { "fieldId": "weekends", "value": "0" }]);
    let draft = json!([austin, { "reviewId": form.review_id, "edits": edits }]);
    ask(one, "saveReviewDraft", draft.clone()).await.unwrap();
    assert_eq!(
        both.same(&jane, "review", json!([austin])).await.unwrap()["edits"],
        edits
    );
    let mut next = invented_form();
    next[4].field_id = "weekends_2".into();
    let form = jane.service.ask_review(sent_ids[0], next);
    let carried = json!([janet, { "fieldId": "weekends_2", "value": "0" }]);
    assert_eq!(ask(other, "review", json!([austin])).await.unwrap()["edits"], carried);
    both.see_the_same(&jane).await;
    assert_eq!(
        both.same(&jane, "saveReviewDraft", draft).await.unwrap_err()["code"],
        "form_changed"
    );

    // A yes with mistakes, a yes nobody hears of again, and the yes that counts.
    let mistakes = json!([
        { "fieldId": "first_name", "value": " " },
        { "fieldId": "email", "value": "other@example.com" },
        { "fieldId": "gone", "value": "x" },
        { "fieldId": "weekends_2", "value": "maybe" },
    ]);
    let approve = |edits: &Value| json!([austin, { "reviewId": form.review_id, "edits": edits }]);
    let refusal = both.same(&jane, "approve", approve(&mistakes)).await.unwrap_err();
    assert_eq!(refusal["extra"]["problems"].as_array().unwrap().len(), 4);
    jane.service.next(Call::Review, [Mishap::LostBefore]);
    let mishaps = (0..3).flat_map(|_| one.loses());
    jane.service
        .next(Call::Application, [slow().1].into_iter().chain(mishaps));
    let lost = ask(one, "approve", approve(&carried)).await.unwrap_err();
    assert_eq!(lost["code"], "unknown_outcome");
    both.see_the_same(&jane).await;
    let busy = both.same(&jane, "approve", approve(&carried)).await.unwrap_err();
    assert_eq!(busy["code"], "already_deciding");
    test.run("UPDATE review_decisions SET created_at = now() - interval '3 minutes'")
        .await;
    ask(other, "approve", approve(&carried)).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await[0], "sending");
    assert_eq!(
        both.same(&jane, "approve", approve(&carried)).await.unwrap_err()["code"],
        "not_waiting"
    );
    assert_eq!(jane.service.made(Call::Review).len(), 1);
    jane.service.submit(sent_ids[0], SubmissionProof::EmployerApplicationId);
    both.due(one, &jane).await;
    assert_eq!(both.see_the_same(&jane).await[0], "sent");

    // Questions, their answers, and a failure.
    let notice = Question {
        question_id: "notice".into(),
        label: "Notice period".into(),
        ..Default::default()
    };
    jane.service.ask_questions(sent_ids[1], vec![notice]);
    both.due(other, &jane).await;
    assert_eq!(both.see_the_same(&jane).await[1], "needs_answers");
    let answers = |value: &str| json!([ids[1], { "answers": [{ "questionId": "notice", "value": value }] }]);
    assert_eq!(
        both.same(&jane, "answer", answers("")).await.unwrap_err()["code"],
        "invalid_answer"
    );
    jane.service.next(Call::Answer, [Mishap::LostAfter]);
    ask(one, "answer", answers("Two weeks")).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await[1], "sending");
    assert_eq!(
        both.same(&jane, "answer", answers("Two weeks")).await.unwrap_err()["code"],
        "not_waiting"
    );
    jane.service.fail(sent_ids[1], FailureReason::OutcomeUnconfirmed, false);
    both.due(other, &jane).await;
    assert_eq!(both.see_the_same(&jane).await[1], "not_confirmed");

    // A no, after which the job is free again.
    let form = jane.service.ask_review(sent_ids[2], invented_form());
    ask(other, "reject", json!([ids[2], form.review_id])).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await[2], "failed");
    let left = both.same(&jane, "account", json!([])).await.unwrap();
    assert_eq!(left["applicationsLeft"]["total"], 22);
    let anew = ask(one, "apply", apply(&["job_remote"])).await.unwrap();
    assert_eq!(anew["results"][0]["ok"], true);

    // One waits and two are under way when the service forgets all of them.
    jane.service.ask_review(sent_ids[3], invented_form());
    both.due(one, &jane).await;
    jane.service.delete_member().await.unwrap();
    both.due(other, &jane).await;
    let unknown = "not_confirmed";
    let all = ["sent", unknown, "failed", "failed", unknown, unknown];
    assert_eq!(both.see_the_same(&jane).await, all);
    let left = both.same(&jane, "account", json!([])).await.unwrap();
    assert_eq!(left["applicationsLeft"]["total"], 22);
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn what_the_other_version_began_goes_on_here() {
    one_begins_and_the_other_goes_on(There, Here).await;
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn what_was_begun_here_goes_on_in_the_other_version() {
    one_begins_and_the_other_goes_on(Here, There).await;
}

/// The same numbers each time, so that what fails once fails again.
struct Dice(u64);

impl Dice {
    fn below(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % sides
    }

    /// Once in so many times.
    fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    fn of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }

    fn some<T>(&mut self, make: impl FnOnce(&mut Self) -> T) -> Option<T> {
        self.one_in(2).then(|| make(self))
    }

    fn list<T>(&mut self, most: usize, mut make: impl FnMut(&mut Self) -> T) -> Vec<T> {
        (0..self.below(most + 1)).map(|_| make(self)).collect()
    }

    /// Words as employers and people write them, and as nobody should.
    fn words(&mut self) -> String {
        const WORDS: [&str; 22] = [
            "Yes",
            "no",
            "YES",
            "true",
            "false",
            "1",
            "0",
            "7",
            "2.5",
            "",
            " ",
            "  two  words ",
            "Büro 🦅",
            "a\nb\r\n c",
            "\u{1b}[2J\u{202e}x",
            "One\0",
            "\u{a0}\u{feff}",
            "Can you work on weekends?",
            "İstanbul",
            "e\u{301}",
            "<b>&amp;</b>",
            "\u{2028}\"\\",
        ];
        self.of(&WORDS).to_owned()
    }

    fn value(&mut self) -> FieldValue {
        match self.below(6) {
            0 => FieldValue::Number(self.of(&[0.0, 1.0, 7.0, 2.5, -3.0, 0.1, 120_000.0])),
            1 => FieldValue::Bool(self.one_in(2)),
            2 | 3 => FieldValue::List(self.list(3, Self::words)),
            _ => FieldValue::String(self.words()),
        }
    }

    fn choices(&mut self) -> Vec<FieldOption> {
        let choice = |dice: &mut Self| FieldOption {
            label: dice.words(),
            value: dice.words(),
        };
        self.list(4, choice)
    }

    fn field(&mut self) -> ReviewField {
        const KINDS: [&str; 16] = [
            "text",
            "textarea",
            "single_select",
            "radio",
            "multi_select",
            "multi_select",
            "checkbox",
            "checkbox",
            "boolean",
            "date",
            "url",
            "file",
            "cover_letter",
            "display",
            "hidden",
            "hologram",
        ];
        const URLS: [&str; 6] = [
            "https://example.com/terms",
            "http://example.com",
            "javascript:alert(1)",
            "HTTPS://Example.com/ä b",
            "",
            "https://",
        ];
        let link = |dice: &mut Self| FieldLink {
            label: dice.words(),
            url: dice.of(&URLS).into(),
        };
        ReviewField {
            field_id: format!("field_{}", self.below(8)),
            label: self.words(),
            section: self.some(Self::words),
            kind: self.of(&KINDS).into(),
            value: self.some(Self::value),
            display_value: self.some(|dice| match dice.one_in(2) {
                true => dice.words().into(),
                false => dice.list(3, Self::words).into(),
            }),
            options: self.some(Self::choices),
            required: self.one_in(3),
            editable: !self.one_in(4),
            needs_answer: self.one_in(4),
            file_name: self.some(Self::words),
            removable: self.some(|dice| dice.one_in(2)),
            links: self.some(|dice| dice.list(2, link)),
        }
    }

    /// Changes to some fields of the form, some of which it takes.
    fn edits(&mut self, form: &[ReviewField]) -> Value {
        let mut edits = Vec::new();
        for field in form {
            let answer = match (&field.options, self.below(8)) {
                (_, 0) => continue,
                (_, 1) => json!(self.value()),
                (_, 2) => Value::Null,
                (Some(options), _) if !options.is_empty() => match self.of(options).value {
                    one if self.one_in(3) => json!([one]),
                    one => json!(one),
                },
                _ => json!(self.words()),
            };
            edits.push(json!({ "fieldId": field.field_id, "value": answer }));
        }
        if self.one_in(6) {
            edits.push(json!({ "fieldId": "gone", "value": self.words() }));
        }
        json!(edits)
    }

    fn question(&mut self) -> Question {
        let kinds = [
            "text",
            "date",
            "radio",
            "checkbox",
            "multi_select",
            "boolean",
            "hologram",
        ];
        let choices = self.some(Self::choices);
        // The service has both or none, with the same values. One of them alone is for what it does not promise.
        let values = choices.iter().flatten().map(|choice| choice.value.clone()).collect();
        let options = match self.one_in(4) {
            true => self.some(|dice| dice.list(3, Self::words)),
            false => choices.is_some().then_some(values),
        };
        Question {
            question_id: format!("question_{}", self.below(50)),
            label: self.words(),
            options,
            choices,
            kind: self.some(|dice| dice.of(&kinds).into()),
            section: self.some(Self::words),
            ..Default::default()
        }
    }

    fn answers(&mut self, questions: &[Question]) -> Value {
        let mut answers = Vec::new();
        for question in questions {
            if self.one_in(20) {
                continue;
            }
            let offered: Vec<_> = question.choices.iter().flatten().map(|choice| &choice.value).collect();
            let one = match offered.is_empty() || self.one_in(12) {
                true => self.words(),
                false => self.of(&offered).clone(),
            };
            let value = if self.one_in(3) { json!([one]) } else { json!(one) };
            answers.push(json!({ "questionId": question.question_id, "value": value }));
        }
        json!(answers)
    }
}

/// Two people who are asked the same, each of whom goes through one of the versions.
struct Pair {
    both: Both,
    people: [(Version, SignedIn, OnItsWay); 2],
}

impl Pair {
    async fn new(review: bool) -> Self {
        let both = Both::new().await;
        let (jane, john) = (both.test.ready(JANE).await, both.test.ready(JANE).await);
        let hers = both.test.applied_with(&jane, "job_austin", Some(review)).await;
        let his = both.test.applied_with(&john, "job_austin", Some(review)).await;
        Self {
            both,
            people: [(Here, jane, hers), (There, john, his)],
        }
    }

    /// Asks each version about its own person, and expects the same answer, but for what is another one's name.
    async fn same(&self, call: &str, input: [Value; 2]) -> Answer {
        let mut answers = Vec::new();
        for ((version, person, one), input) in self.people.iter().zip(input) {
            let mut answer = self.both.ask(*version, person, call, json!([one.id, input])).await;
            if let Ok(Value::Object(said)) = &mut answer {
                for theirs in [
                    "sentAt",
                    "applicationId",
                    "createdAt",
                    "updatedAt",
                    "application",
                    "reviewId",
                    "expiresAt",
                    "reviewExpiresAt",
                ] {
                    said.remove(theirs);
                }
            }
            answers.push(answer);
        }
        let there = answers.pop().unwrap();
        let here = answers.pop().unwrap();
        assert!(here == there, "{call}\nhere: {here:#?}\nthere: {there:#?}");
        here
    }

    async fn all_the_same(&self, call: &str, input: impl Fn(&(Version, SignedIn, OnItsWay)) -> Value) -> Answer {
        self.same(call, [input(&self.people[0]), input(&self.people[1])]).await
    }
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn each_form_is_shown_checked_and_sent_the_same() {
    let pair = Pair::new(true).await;
    let mut dice = Dice(0x5EED);
    let (mut sent, mut refused) = (0, 0);
    let mut form = Vec::new();
    for round in 0..400 {
        // Now and then most of the questions are the ones from before, so that answers are taken over.
        form = match dice.one_in(3) {
            true => dice.list(6, Dice::field),
            false => {
                let mut form: Vec<ReviewField> = form;
                for field in &mut form {
                    match dice.below(5) {
                        0 => *field = dice.field(),
                        1 => field.field_id = format!("field_{}", dice.below(8)),
                        2 => field.value = dice.some(Dice::value),
                        _ => {}
                    }
                }
                form
            }
        };
        let [hers, his] = &pair.people;
        let ids = [hers, his].map(|(_, person, one)| person.service.ask_review(&one.sent_id, form.clone()).review_id);
        let input = |edits: &Value| ids.clone().map(|id| json!({ "reviewId": id, "edits": edits }));
        pair.same("review", [Value::Null, Value::Null]).await.unwrap();
        let edits = dice.edits(&form);
        pair.same("saveReviewDraft", input(&edits)).await.unwrap();
        pair.same("review", [Value::Null, Value::Null]).await.unwrap();
        if dice.one_in(3) {
            continue; // the next form is asked while this one waits
        }
        match pair.same("approve", input(&dice.edits(&form))).await {
            Ok(_) => sent += 1,
            Err(_) => refused += 1,
        }
        let arrived = [hers, his].map(|(_, person, _)| {
            let decisions = person.service.made(Call::Review).into_iter();
            let edits = decisions.map(|asked| match asked {
                Asked::Review(_, decision) => serde_json::to_value(decision.edits).unwrap(),
                other => panic!("{other:?}"),
            });
            edits.collect::<Vec<_>>()
        });
        assert_eq!(arrived[0], arrived[1], "round {round}");
        pair.same("application", [Value::Null, Value::Null]).await.unwrap();
    }
    assert!(sent > 40 && refused > 40, "{sent} were sent and {refused} refused");
    // What was approved last, and another form in the record of what was sent.
    let form = dice.list(6, Dice::field);
    for (_, person, one) in &pair.people {
        person.service.ask_review(&one.sent_id, form.clone());
        person.service.submit(&one.sent_id, SubmissionProof::Email);
        pair.both
            .due(
                if person.person.id == pair.people[0].1.person.id {
                    Here
                } else {
                    There
                },
                person,
            )
            .await;
    }
    let end = pair.same("application", [Value::Null, Value::Null]).await.unwrap();
    assert_eq!(end["status"], "sent");
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn each_question_is_shown_checked_and_answered_the_same() {
    let pair = Pair::new(false).await;
    let mut dice = Dice(0xA5CED);
    let (mut sent, mut refused) = (0, 0);
    for round in 0..300 {
        let questions = [dice.question()].into_iter().chain(dice.list(3, Dice::question));
        let questions: Vec<_> = questions.collect();
        for (_, person, one) in &pair.people {
            person.service.ask_questions(&one.sent_id, questions.clone());
        }
        let answers = json!({ "answers": dice.answers(&questions) });
        match pair.all_the_same("answer", |_| answers.clone()).await {
            Ok(_) => sent += 1,
            Err(_) => refused += 1,
        }
        pair.same("application", [Value::Null, Value::Null]).await.unwrap();
        let arrived = |(_, person, _): &(Version, SignedIn, OnItsWay)| {
            let answers = person.service.made(Call::Answer).into_iter();
            answers
                .map(|asked| format!("{asked:?}").replace(&person.person.id.to_string(), ""))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            arrived(&pair.people[0]).len(),
            arrived(&pair.people[1]).len(),
            "round {round}"
        );
    }
    assert!(sent > 40 && refused > 40, "{sent} were sent and {refused} refused");
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn each_reason_has_the_same_words() {
    let both = Both::new().await;
    let jane = both.test.signed_in(JANE).await;
    let codes: Vec<_> = super::words::documented("JobUrlRefusal")
        .into_iter()
        .chain(super::words::REFUSALS.split_whitespace().map(Into::into))
        .chain(["something_new".into(), "outcome_unconfirmed".into()])
        .collect();
    let there = both.there(&jane, "refusals", json!([codes])).await.unwrap();
    for (code, there) in codes.iter().zip(there.as_array().unwrap()) {
        let here = words::refusal_of(Some(code));
        let every_job = there["everyJob"].as_bool().unwrap_or(false);
        assert_eq!(
            (here.code.as_str(), here.message, here.every_job),
            (
                there["code"].as_str().unwrap(),
                there["message"].as_str().unwrap(),
                every_job,
            )
        );
    }
    let fields = [
        json!(null),
        json!([]),
        json!(["Notice period", "Desired\u{1b}[31m salary", " "]),
    ];
    let mut failures = Vec::new();
    for reason in super::words::documented("FailureReason")
        .into_iter()
        .chain(["something_new".into()])
    {
        for fields in &fields {
            for retryable in [false, true] {
                let mut failure = json!({ "reason": reason, "message": "Theirs.", "retryable": retryable });
                if !fields.is_null() {
                    failure["fields"] = fields.clone();
                }
                failures.push(failure);
            }
        }
    }
    let there = both.there(&jane, "failureWords", json!([failures])).await.unwrap();
    for (failure, there) in failures.into_iter().zip(there.as_array().unwrap()) {
        let here = words::failure_words(&given(failure.clone()));
        assert_eq!(serde_json::to_value(here).unwrap(), *there, "{failure}");
    }
}
