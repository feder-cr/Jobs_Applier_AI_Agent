//! From the first code to a refund, on one database, with every step done by the other version of the site than the one
//! before, and what both do at the same moment. For as long as both versions run. This needs Bun, and the folder `web`
//! with its `node_modules`:
//!
//! ```sh
//! WEB=/path/to/web cargo test -p server --test whole_way -- --ignored
//! ```
#![cfg(feature = "testing")]

use std::collections::{BTreeMap, HashSet};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Json};
use base64::prelude::{BASE64_STANDARD, Engine};
use contract::{ApiKey, File, PublicApi, Reply, Visitor};
use futures_util::future::join_all;
use http::{HeaderMap, HeaderName, Method};
use resume::samples::engineer;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use server::service::twin::{Asked, Call, Mishap, TwinService, invented_form, refusal};
use server::service::{ApplicationStatus, FailureReason, ReviewDecision, Service, SubmissionProof};
use server::testing::{Company, Request, TestServer, invented_resume, over_http};
use server::{Server, every_minute, money};
use standardwebhooks::Webhook;
use store::PersonId;
use store::seal::Secret;
use store::settings::Hidden;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use uuid::Uuid;

const SECRET: &str = "a secret that both versions know";
const WEBHOOKS: &str = "whsec_c2VjcmV0";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Version {
    Here,
    There,
}
use Version::{Here, There};

impl Version {
    fn other(self) -> Self {
        if self == Here { There } else { Here }
    }
}

type Answer = Result<Value, Value>;

/// What the payment company knows: every checkout that was opened, paid from the start, and what went back of it.
#[derive(Default)]
struct Shop {
    orders: Vec<Value>,
    refunds: Vec<Value>,
    /// How often a payment was read.
    looks: usize,
}

impl Shop {
    fn answer(&mut self, path: &str, body: &Value) -> Option<Value> {
        let path: Vec<_> = path.split('/').skip(1).collect();
        let (at, order) = match path[..] {
            ["checkouts"] => {
                self.orders.push(body.clone());
                let session = format!("cks_{}", self.orders.len());
                let url = format!("https://checkout.example.com/{session}");
                return Some(json!({ "session_id": session, "checkout_url": url }));
            }
            ["checkouts" | "payments", id] => {
                let at: usize = id.split('_').next_back()?.parse().ok()?;
                (at, self.orders.get(at - 1)?)
            }
            _ => return None,
        };
        let payment = format!("pay_{at}");
        if path[0] == "checkouts" {
            return Some(json!({ "id": path[1], "payment_id": payment, "payment_status": "succeeded" }));
        }
        self.looks += 1;
        Some(json!({
            "payment_id": payment,
            "status": "succeeded",
            "checkout_session_id": format!("cks_{at}"),
            "metadata": order["metadata"],
            "product_cart": [{ "product_id": "pdt_packs", "quantity": 1 }],
            "currency": "USD",
            "total_amount": order["product_cart"][0]["amount"],
            "refunds": self.refunds,
            "disputes": [],
        }))
    }
}

/// One database, one service and one payment company, and both versions of the site on them.
struct Both {
    test: TestServer,
    /// Without the twin in its hands, so that the client of the service is the real one here too.
    server: Server,
    shop: Arc<Mutex<Shop>>,
    companies: [Company; 2],
    _there: Child,
    /// Where the other version listens.
    address: String,
}

fn visitor() -> Visitor {
    Visitor {
        ip: "203.0.113.7".into(),
    }
}

fn given<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn said<T: Serialize>(answer: Reply<T>) -> Answer {
    let json = |value| serde_json::to_value(value).unwrap();
    answer
        .map(json)
        .map_err(|refusal| serde_json::to_value(refusal).unwrap())
}

impl Both {
    async fn new() -> Self {
        let shop: Arc<Mutex<Shop>> = Arc::default();
        let books = shop.clone();
        let payments = Company::new(move |request| {
            let answer = books.lock().unwrap().answer(request.uri.path(), &request.body);
            std::future::ready(answer.map_or(StatusCode::NOT_FOUND.into_response(), |it| Json(it).into_response()))
        });
        let payments = payments.await;
        let test = TestServer::with(|settings| {
            settings.secret = Secret::new(SECRET);
            settings.payments.url = payments.url.clone();
            settings.payments.key = Some(Hidden::new("dodo_test_key"));
            settings.payments.product = Some("pdt_packs".into());
            settings.payments.webhook_secret = Some(Hidden::new(WEBHOOKS));
        });
        let test = test.await;
        let service = over_http(test.twin.clone()).await;
        let mut settings = (*test.server.settings).clone();
        settings.service.url = service.url.join("/v1").unwrap();
        let web = std::env::var("WEB").expect("WEB is the folder of the other version");
        let mut there = Command::new("bun")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/whole_way.ts"))
            .current_dir(&web)
            .env("WEB", &web)
            .env("DATABASE_URL", test.database.address())
            .env("AIHAWK_SECRET", SECRET)
            .env("CRON_SECRET", settings.cron_secret.as_ref().unwrap().reveal())
            .env("TSENTA_API_KEY", settings.service.key.reveal())
            .env("TSENTA_API_URL", settings.service.url.as_str())
            .env("SITE_URL", settings.site_url.as_str())
            .env("EMAIL_API_URL", settings.email.url.as_str())
            .env("EMAIL_API_KEY", "re_test")
            .env("EMAIL_FROM", "AIHawk <code@aihawk.example.com>")
            .env("PAYMENTS_API_URL", payments.url.as_str())
            .env("PAYMENTS_API_KEY", "dodo_test_key")
            .env("PAYMENTS_PRODUCT_ID", "pdt_packs")
            .env("PAYMENTS_WEBHOOK_SECRET", WEBHOOKS)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("Bun is there");
        let mut port = String::new();
        let mut line = BufReader::new(there.stdout.take().unwrap());
        line.read_line(&mut port).await.unwrap();
        Self {
            server: Server::new(settings, Arc::new(test.later.clone())).unwrap(),
            test,
            shop,
            companies: [payments, service],
            _there: there,
            address: format!("http://127.0.0.1:{}", port.trim()),
        }
    }

    async fn ask(&self, version: Version, key: &ApiKey, call: &str, input: Value) -> Answer {
        let answer = match version {
            Here => self.here(key, call, input).await,
            There => self.there(key, call, input).await,
        };
        if let Err(refusal) = &answer {
            assert!(refusal["status"].is_u64(), "{version:?} broke at {call}: {refusal:#}");
        }
        answer
    }

    async fn there(&self, key: &ApiKey, call: &str, input: Value) -> Answer {
        let asked = json!({ "apiKey": key, "call": call, "input": input });
        let sent = reqwest::Client::new().post(&self.address).json(&asked).send();
        let mut said: Value = sent.await.unwrap().json().await.unwrap();
        match said.get_mut("value") {
            Some(value) => Ok(value.take()),
            None => Err(said["refused"].take()),
        }
    }

    async fn here(&self, key: &ApiKey, call: &str, mut input: Value) -> Answer {
        let mut input = input.as_array_mut().unwrap().drain(..);
        let first = input.next().unwrap_or_default();
        let second = input.next().unwrap_or_default();
        let answer = match call {
            "startSignIn" => said(self.server.start_sign_in(first.as_str().unwrap(), &visitor()).await),
            "verifySignIn" => said(self.server.verify_sign_in(given(first), &visitor()).await),
            "minute" => Ok(json!({ "read": every_minute(&self.server).await.unwrap() })),
            "hear" => {
                let headers: HeaderMap = given::<std::collections::HashMap<String, String>>(first)
                    .iter()
                    .map(|(name, value)| (name.parse::<http::HeaderName>().unwrap(), value.parse().unwrap()))
                    .collect();
                let heard = money::hear(&self.server, &headers, second.as_str().unwrap().as_bytes()).await;
                heard.unwrap();
                Ok(json!({ "received": true }))
            }
            _ => self.for_someone(key, call, first, second).await,
        };
        self.test.later.idle().await;
        answer
    }

    async fn for_someone(&self, key: &ApiKey, call: &str, first: Value, second: Value) -> Answer {
        let me = self.server.signed_in(key).await.unwrap().unwrap();
        let id = || given::<contract::ApplicationId>(first.clone());
        match call {
            "account" => said(me.account().await),
            "keys" => said(me.keys().await),
            "profile" => said(me.profile().await),
            "updateProfile" => said(me.update_profile(given(first)).await),
            "putResume" => {
                let file = File {
                    bytes: BASE64_STANDARD.decode(first["bytes"].as_str().unwrap()).unwrap(),
                    file_name: given(first["fileName"].clone()),
                };
                said(me.put_resume(file).await)
            }
            "startPurchase" => said(me.start_purchase(given(first)).await),
            "purchases" => said(me.purchases().await),
            "apply" => said(me.apply(given(first)).await),
            "applications" => said(me.applications(given(first)).await),
            "application" => said(me.application(&id()).await),
            "review" => said(me.review(&id()).await),
            "saveReviewDraft" => said(me.save_review_draft(&id(), given(second)).await),
            "approve" => said(me.approve(&id(), given(second)).await),
            "reject" => said(me.reject(&id(), &given(second)).await),
            "inbox" => said(me.inbox(given(first)).await),
            "deleteData" => said(me.delete_data().await),
            _ => panic!("{call}"),
        }
    }

    /// Asks both, which have to say the same. For what changes nothing.
    async fn same(&self, key: &ApiKey, call: &str, input: Value) -> Value {
        let here = self.ask(Here, key, call, input.clone()).await;
        let there = self.ask(There, key, call, input.clone()).await;
        assert!(here == there, "{call} {input:#}\nhere: {here:#?}\nthere: {there:#?}");
        here.unwrap()
    }

    /// Everything a person sees of themselves. Returns what is left to them, and the status of each application, the
    /// newest first.
    async fn see_the_same(&self, key: &ApiKey) -> (i64, Vec<Value>) {
        // Nothing is due, or a look would bring the next one something newer.
        let later = "UPDATE applications SET next_read_at = now() + interval '1 hour' WHERE next_read_at IS NOT NULL";
        self.test.run(later).await;
        for (call, input) in [
            ("keys", json!([])),
            ("profile", json!([])),
            ("purchases", json!([])),
            ("inbox", json!([{}])),
        ] {
            self.same(key, call, input).await;
        }
        let account = self.same(key, "account", json!([])).await;
        let mut statuses = Vec::new();
        for one in self.same(key, "applications", json!([{}])).await["applications"]
            .as_array()
            .unwrap()
        {
            let id = &one["applicationId"];
            let one = self.same(key, "application", json!([id])).await;
            if one["status"] == "needs_review" {
                self.same(key, "review", json!([id])).await;
            }
            statuses.push(one["status"].clone());
        }
        (account["applicationsLeft"]["total"].as_i64().unwrap(), statuses)
    }

    /// The code in the last email.
    fn code(&self) -> String {
        self.test.outbox.sent().pop().unwrap().subject[..8].into()
    }

    /// Someone new who can apply, set up here.
    async fn ready(&self, email: &str) -> (ApiKey, Arc<TwinService>) {
        let someone = self.test.ready(email).await;
        (someone.api_key, someone.service)
    }

    async fn all_due(&self) {
        self.test
            .run("UPDATE applications SET next_read_at = now() WHERE next_read_at IS NOT NULL")
            .await;
    }

    /// Every application that arrived at the service, as it was written: who it is for, its key, and all it says.
    fn sent(&self) -> Vec<Value> {
        let [_, service] = &self.companies;
        let applies = |request: &Request| request.method == Method::POST && request.uri.path() == "/v1/applications";
        let sent = service.heard().into_iter().filter(applies);
        sent.map(|request| {
            let named = |name: &&HeaderName| {
                let name = name.as_str();
                name.contains("key") || name.ends_with("-id") || name.ends_with("customer") || name.ends_with("member")
            };
            let headers: BTreeMap<_, _> = request
                .headers
                .iter()
                .filter(|(name, _)| named(name))
                .map(|(name, value)| (name.to_string(), value.to_str().unwrap().to_owned()))
                .collect();
            json!({ "headers": headers, "body": request.body })
        })
        .collect()
    }

    async fn sent_id(&self, id: &Value) -> String {
        let sent_id = sqlx::query_scalar("SELECT sent_id FROM applications WHERE id::text = $1").bind(id.as_str());
        sent_id.fetch_one(&self.test.server.db).await.unwrap()
    }
}

/// As the payment company says that something happened: the headers and the body. Only what is about a payment names its
/// purchase.
fn event(kind: &str, payment: &str, metadata: &Value) -> Value {
    let body = json!({ "type": kind, "data": { "payment_id": payment, "metadata": metadata } }).to_string();
    let (id, at) = (format!("msg_{}", Uuid::new_v4()), chrono::Utc::now().timestamp());
    let signature = Webhook::new(WEBHOOKS).unwrap().sign(&id, at, body.as_bytes()).unwrap();
    let headers = json!({ "webhook-id": id, "webhook-timestamp": at.to_string(), "webhook-signature": signature });
    json!([headers, body])
}

/// The jobs as one call asks for them, the first one last in the list of applications.
fn apply_to(listings: &[&str]) -> Value {
    let jobs: Vec<_> = listings.iter().map(|id| json!({ "listingId": id })).collect();
    json!([{ "requestId": Uuid::new_v4(), "jobs": jobs }])
}

fn details() -> Value {
    json!([{ "details": {
        "firstName": "Jane",
        "lastName": "Doe",
        "phone": "+1 312 555 0123",
        "country": "US",
        "postalCode": "60616",
    } }])
}

async fn a_whole_way(first: Version) {
    let both = Both::new().await;
    let (test, nobody) = (&both.test, ApiKey::new(""));
    let mut turn = first.other();
    let mut next = || {
        turn = turn.other();
        turn
    };

    let started = both
        .ask(next(), &nobody, "startSignIn", json!(["jane.doe@example.com"]))
        .await;
    let verify = json!([{
        "signInId": started.unwrap()["signInId"],
        "code": both.code(),
        "acceptTerms": true,
        "device": "A test",
    }]);
    let jane = both.ask(next(), &nobody, "verifySignIn", verify).await.unwrap();
    let jane: ApiKey = given(jane["apiKey"].clone());
    both.ask(next(), &jane, "updateProfile", details()).await.unwrap();
    both.see_the_same(&jane).await;
    let File { bytes, file_name } = invented_resume();
    let file = json!([{ "bytes": BASE64_STANDARD.encode(bytes), "fileName": file_name }]);
    both.ask(next(), &jane, "putResume", file).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await, (25, vec![]));

    // A pack. The payment company says it twice, and once more much later.
    let pack = both
        .ask(next(), &jane, "startPurchase", json!([{ "applications": 100 }]))
        .await;
    assert_eq!(pack.unwrap()["status"], "pending");
    let purchase = both.shop.lock().unwrap().orders[0]["metadata"].clone();
    let paid = event("payment.succeeded", "pay_1", &purchase);
    let refunded = || event("refund.succeeded", "pay_1", &Value::Null);
    both.ask(next(), &nobody, "hear", paid.clone()).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await, (125, vec![]));
    both.ask(next(), &nobody, "hear", paid.clone()).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await, (125, vec![]));

    // Three jobs, read by one and gone on with by the other.
    let person: PersonId = test.one("SELECT id FROM people").await;
    let service = test.twin.member(person);
    let mut ids = Vec::new();
    for listing in ["job_austin", "job_berlin", "job_remote"] {
        let begun = both.ask(next(), &jane, "apply", apply_to(&[listing])).await.unwrap();
        ids.push(begun["results"][0]["application"]["applicationId"].clone());
    }
    assert_eq!(both.see_the_same(&jane).await, (122, vec![json!("sending"); 3]));
    let form = service.ask_review(&both.sent_id(&ids[0]).await, invented_form());
    let other_form = service.ask_review(&both.sent_id(&ids[1]).await, invented_form());
    both.all_due().await;
    both.ask(next(), &nobody, "minute", json!([])).await.unwrap();
    let wait = ["sending", "needs_review", "needs_review"].map(Value::from).to_vec();
    assert_eq!(both.see_the_same(&jane).await, (122, wait));

    let edits = json!([{ "fieldId": "weekends", "value": "1" }]);
    let answers = json!([ids[0], { "reviewId": form.review_id, "edits": edits }]);
    both.ask(next(), &jane, "saveReviewDraft", answers.clone())
        .await
        .unwrap();
    both.see_the_same(&jane).await;
    let approved = both.ask(next(), &jane, "approve", answers).await.unwrap();
    assert_eq!(approved["status"], "sending");
    both.see_the_same(&jane).await;
    service.submit(&both.sent_id(&ids[0]).await, SubmissionProof::EmployerApplicationId);
    both.all_due().await;
    both.ask(next(), &nobody, "minute", json!([])).await.unwrap();
    let sent = ["sending", "needs_review", "sent"].map(Value::from).to_vec();
    assert_eq!(both.see_the_same(&jane).await, (122, sent));

    // A no, and one that fails. Both are given back.
    let no = json!([ids[1], other_form.review_id]);
    both.ask(next(), &jane, "reject", no).await.unwrap();
    service.fail(&both.sent_id(&ids[2]).await, FailureReason::JobClosed, false);
    both.all_due().await;
    both.ask(next(), &nobody, "minute", json!([])).await.unwrap();
    let ended = ["failed", "failed", "sent"].map(Value::from).to_vec();
    assert_eq!(both.see_the_same(&jane).await, (124, ended.clone()));
    let [Asked::Review(_, yes), Asked::Review(_, no)] = &service.made(Call::Review)[..] else {
        panic!("one yes and one no")
    };
    assert_eq!(
        (&yes.decision, &no.decision),
        (&ReviewDecision::Approve, &ReviewDecision::Reject)
    );
    assert_eq!(service.made(Call::Apply).len(), 3);

    // A company writes, and she hears of it once.
    let emails = test.outbox.sent().len();
    service.receive(|_| {});
    both.ask(next(), &nobody, "minute", json!([])).await.unwrap();
    both.ask(next(), &nobody, "minute", json!([])).await.unwrap();
    both.see_the_same(&jane).await;
    assert_eq!(test.outbox.sent().len(), emails + 1);

    // Half of the money goes back, then the rest, and the first word about it comes late and again.
    let half = json!({ "refund_id": "ref_1", "status": "succeeded", "amount": 300 });
    both.shop.lock().unwrap().refunds.push(half.clone());
    both.ask(next(), &nobody, "hear", refunded()).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await, (74, ended.clone()));
    both.shop.lock().unwrap().refunds.push(half);
    both.ask(next(), &nobody, "hear", refunded()).await.unwrap();
    both.ask(next(), &nobody, "hear", paid).await.unwrap();
    assert_eq!(both.see_the_same(&jane).await, (24, ended));

    // Everything of hers goes. What was used stays used.
    let deleted = both.ask(next(), &jane, "deleteData", json!([])).await.unwrap();
    assert_eq!(deleted["done"], true);
    assert_eq!(both.see_the_same(&jane).await, (24, vec![]));
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn from_the_first_code_to_the_last_refund_begun_here() {
    a_whole_way(Here).await;
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn from_the_first_code_to_the_last_refund_begun_there() {
    a_whole_way(There).await;
}

impl Both {
    /// The same call in both versions, or one each, at the same moment: both have begun, and wait for the row of the
    /// person.
    async fn meet(&self, key: &ApiKey, call: &str, inputs: [Value; 2]) -> [Answer; 2] {
        let mut gate = self.test.server.db.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM people FOR NO KEY UPDATE")
            .execute(&mut gate)
            .await
            .unwrap();
        let open = async {
            let waiting =
                "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'";
            while self.test.one::<i64>(waiting).await < 2 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            gate.commit().await.unwrap();
        };
        let [here, there] = inputs;
        let answers = tokio::join!(self.ask(Here, key, call, here), self.ask(There, key, call, there), open);
        [answers.0, answers.1]
    }
}

fn code(answer: &Answer) -> &str {
    match answer {
        Ok(_) => "ok",
        Err(refusal) => refusal["code"].as_str().unwrap(),
    }
}

/// The service takes one that comes again only when it says the same to the letter. One of the two has sent it, its
/// answer was lost, and the other one sends it again.
#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn what_one_version_sent_the_other_sends_again_to_the_letter() {
    let both = Both::new().await;
    for (first, second) in [(Here, There), (There, Here)] {
        let (key, service) = both.ready(&format!("jane.{first:?}@example.com")).await;
        let me = both.server.signed_in(&key).await.unwrap().unwrap();
        let more = json!([{ "details": {
            "firstName": "Zoë \u{2028}\"</script>",
            "city": "Köln",
            "state": null,
            "github": "github.com/Zoë",
            "workAuthorizations": [
                { "country": "DE", "authorized": true, "needsSponsorship": false },
                { "country": "US", "authorized": false, "needsSponsorship": true },
            ],
        } }]);
        both.ask(first, &key, "updateProfile", more).await.unwrap();
        let on_their_own = json!([{ "jobUrl": "https://jobs.example.org/a?b=ü&c=1" }, { "listingId": "job_austin" }]);
        let built = json!([{ "listingId": "job_berlin" }]);
        for (jobs, review) in [(on_their_own, true), (built, false)] {
            if !review {
                // A resume that was written here says its fields too: work that goes on, and dates without a month.
                let look = json!({ "template": "modern", "paper": "a4", "language": "en" });
                let draft = given(json!({ "document": engineer(), "look": look }));
                me.resumes().save_draft(draft).await.unwrap();
                me.resumes().use_draft().await.unwrap();
            }
            let many = jobs.as_array().unwrap().len();
            service.next(Call::Apply, (0..2 * many).map(|_| Mishap::LostAfter));
            let call = json!([{ "requestId": Uuid::new_v4(), "jobs": jobs, "review": review }]);
            both.ask(first, &key, "apply", call).await.unwrap();
            let sent = both.sent();
            both.all_due().await;
            both.ask(second, &key, "minute", json!([])).await.unwrap();
            let again = both.sent().split_off(sent.len());
            assert_eq!(again.len(), many);
            for again in again {
                assert!(
                    sent.contains(&again),
                    "{second:?} sent {again:#}\nand {first:?} had sent {sent:#?}"
                );
            }
        }
        assert_eq!(both.see_the_same(&key).await, (22, vec![json!("sending"); 3]));
        let kept = "SELECT count(*) FROM applications WHERE state <> 'accepted'";
        assert_eq!(both.test.one::<i64>(kept).await, 0);
    }
}

/// For the hour in which the schedules of both run, and for one that is called twice.
#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn the_schedules_of_both_at_the_same_moment_do_everything_once() {
    let both = Both::new().await;
    let test = &both.test;
    let mut people = Vec::new();
    for round in 0..3 {
        let mut now = Vec::new();
        for name in ["jane", "mary", "john"] {
            let (key, service) = both.ready(&format!("{name}.{round}@example.com")).await;
            let mut sent = Vec::new();
            for listing in ["job_austin", "job_berlin", "job_remote"] {
                let begun = both.ask(Here, &key, "apply", apply_to(&[listing])).await.unwrap();
                sent.push(both.sent_id(&begun["results"][0]["application"]["applicationId"]).await);
            }
            // This one never arrived, neither time.
            service.next(Call::Apply, [Mishap::LostBefore, Mishap::LostBefore]);
            both.ask(Here, &key, "apply", apply_to(&["job_old"])).await.unwrap();
            service.submit(&sent[0], SubmissionProof::ConfirmationPage);
            service.fail(&sent[1], FailureReason::JobClosed, false);
            service.ask_review(&sent[2], invented_form());
            service.receive(|_| {});
            both.ask(Here, &key, "startPurchase", json!([{ "applications": 100 }]))
                .await
                .unwrap();
            now.push((key, service));
        }
        let (gone, erased) = both.ready(&format!("gone.{round}@example.com")).await;
        erased.next(Call::DeleteMember, [Mishap::LostBefore, Mishap::LostBefore]);
        let deleted = both.ask(Here, &gone, "deleteData", json!([])).await.unwrap();
        assert_eq!(deleted["done"], false);
        both.all_due().await;
        test.run("UPDATE purchases SET check_at = now(); UPDATE people SET delete_due_at = now() WHERE delete_due_at IS NOT NULL")
            .await;
        let (emails, looks) = (test.outbox.sent().len(), both.shop.lock().unwrap().looks);

        let minutes = [Here, There, There, Here];
        let minutes = minutes.map(|version| both.ask(version, &gone, "minute", json!([])));
        for minute in join_all(minutes).await {
            minute.unwrap();
        }
        // Whoever finds a row in the hands of another one leaves it for the next minute.
        both.ask(There, &gone, "minute", json!([])).await.unwrap();
        assert_eq!(erased.made(Call::DeleteMember).len(), 1);
        assert_eq!(
            test.one::<i64>("SELECT count(*) FROM people WHERE delete_due_at IS NOT NULL")
                .await,
            0
        );
        let mut told: Vec<_> = test.outbox.sent()[emails..]
            .iter()
            .map(|email| email.to.clone())
            .collect();
        told.sort_unstable();
        assert_eq!(
            told,
            ["jane", "john", "mary"].map(|name| format!("{name}.{round}@example.com"))
        );
        assert_eq!(both.shop.lock().unwrap().looks - looks, 3);
        for (_, service) in &now {
            assert_eq!(service.made(Call::Application).len(), 3);
            assert_eq!(service.made(Call::Apply).len(), 4);
        }
        people.extend(now);
    }
    let ended = ["sending", "needs_review", "failed", "sent"].map(Value::from).to_vec();
    for (key, _) in &people {
        assert_eq!(both.see_the_same(key).await, (122, ended.clone()));
    }
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn the_same_in_both_at_the_same_moment_counts_once() {
    let both = Both::new().await;
    let (key, service) = both.ready("jane.doe@example.com").await;
    let person = "UPDATE profiles SET inbox_address = 'jane@inbox.example.com'"; // so that both get as far as the row
    both.test.run(person).await;
    let same = |input: Value| [input.clone(), input];

    // The same yes to a job, and then two jobs with one application left.
    let [here, there] = both.meet(&key, "apply", same(apply_to(&["job_austin"]))).await;
    let id = |answer: &Answer| answer.as_ref().unwrap()["results"][0]["application"]["applicationId"].clone();
    assert_eq!(id(&here), id(&there));
    assert_eq!(both.see_the_same(&key).await, (24, vec![json!("sending")]));
    let sent: std::collections::HashSet<_> = service
        .made(Call::Apply)
        .into_iter()
        .map(|asked| match asked {
            Asked::Apply(_, ids) => ids.idempotency_key,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(sent.len(), 1);
    both.test.run("UPDATE people SET spent = 24").await;
    let two = [apply_to(&["job_berlin"]), apply_to(&["job_remote"])];
    let answers = both.meet(&key, "apply", two).await;
    let mut codes = answers.each_ref().map(code);
    codes.sort_unstable();
    assert_eq!(codes, ["no_applications_left", "ok"]);
    assert_eq!(both.see_the_same(&key).await.0, 0);

    // The same payment, and the same refund.
    both.ask(Here, &key, "startPurchase", json!([{ "applications": 100 }]))
        .await
        .unwrap();
    let purchase = both.shop.lock().unwrap().orders[0]["metadata"].clone();
    let paid = event("payment.succeeded", "pay_1", &purchase);
    for heard in both.meet(&key, "hear", same(paid)).await {
        heard.unwrap();
    }
    assert_eq!(both.see_the_same(&key).await.0, 100);
    let half = json!({ "refund_id": "ref_1", "status": "succeeded", "amount": 300 });
    both.shop.lock().unwrap().refunds.push(half);
    let refunded = event("refund.succeeded", "pay_1", &Value::Null);
    for heard in both.meet(&key, "hear", same(refunded)).await {
        heard.unwrap();
    }
    assert_eq!(both.see_the_same(&key).await.0, 50);

    // A yes and a no to the same form: one of them is made, and only a no gives something back.
    let austin = id(&here);
    let sent_id = both.sent_id(&austin).await;
    let (mut left, mut decisions) = (50, 0);
    for _ in 0..10 {
        let form = service.ask_review(&sent_id, invented_form());
        both.ask(There, &key, "review", json!([austin])).await.unwrap();
        let edits = json!([{ "fieldId": "weekends", "value": "1" }]);
        let yes = json!([austin, { "reviewId": form.review_id, "edits": edits }]);
        let answers = tokio::join!(
            both.ask(Here, &key, "approve", yes.clone()),
            both.ask(There, &key, "approve", yes),
        );
        let ok = [&answers.0, &answers.1]
            .into_iter()
            .filter(|answer| answer.is_ok())
            .count();
        decisions += 1;
        assert_eq!((ok, service.made(Call::Review).len()), (1, decisions), "{answers:#?}");
    }
    let form = service.ask_review(&sent_id, invented_form());
    both.ask(Here, &key, "review", json!([austin])).await.unwrap();
    let no = json!([austin, form.review_id]);
    let answers = tokio::join!(
        both.ask(Here, &key, "reject", no.clone()),
        both.ask(There, &key, "reject", no)
    );
    assert_eq!(
        [&answers.0, &answers.1]
            .into_iter()
            .filter(|answer| answer.is_ok())
            .count(),
        1
    );
    left += 1;
    assert_eq!(both.see_the_same(&key).await.0, left);
    assert_eq!(service.made(Call::Review).len(), decisions + 1);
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

    fn one_of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }
}

const LISTINGS: [&str; 5] = ["job_austin", "job_berlin", "job_remote", "job_data", "job_old"];

/// Anything a person, the schedule, an employer and a bad line can do, three things at a time, by either version. At the
/// end every application is accounted for.
#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn whatever_happens_every_application_is_accounted_for() {
    let both = Both::new().await;
    // Every other person has this version alone.
    for seed in 7..=8 {
        let mut dice = Dice(seed * 7919 + 1);
        let alone = seed % 2 == 0;
        let versions = if alone { [Here, Here] } else { [Here, There] };
        let mut decided = HashSet::new();
        let email = format!("jane.{seed}@example.com");
        let (key, service) = both.ready(&email).await;
        let person: PersonId = sqlx::query_scalar("SELECT id FROM people WHERE email = $1")
            .bind(&email)
            .fetch_one(&both.test.server.db)
            .await
            .unwrap();
        let mut calls: Vec<Value> = Vec::new();
        for _ in 0..14 {
            both.test.run("DELETE FROM rate_limits").await;
            service.forgive();
            if dice.below(8) == 0 {
                service.close(dice.one_of(&LISTINGS));
            }
            let ids: Vec<(String, String)> = sqlx::query_as(
                "SELECT id::text, sent_id FROM applications WHERE person_id = $1 AND sent_id IS NOT NULL",
            )
            .bind(person)
            .fetch_all(&both.test.server.db)
            .await
            .unwrap();
            let mut all: Vec<(Version, &str, Value)> = Vec::new();
            for _ in 0..3 {
                let version = dice.one_of(&versions);
                let one = (!ids.is_empty()).then(|| dice.one_of(&ids));
                match (dice.below(9), one) {
                    (0 | 1, _) => {
                        let many = 1 + dice.below(3);
                        let mut jobs: Vec<_> = (0..many).map(|_| dice.one_of(&LISTINGS)).collect();
                        jobs.dedup();
                        let mut call = apply_to(&jobs);
                        if dice.below(3) == 0 {
                            let url = format!("https://jobs.example.com/{}", dice.one_of(&LISTINGS));
                            call[0]["jobs"][0] = json!({ "jobUrl": url });
                        }
                        calls.push(call.clone());
                        all.push((version, "apply", call));
                    }
                    (2, _) if !calls.is_empty() => all.push((version, "apply", dice.one_of(&calls))),
                    (3, Some((id, sent_id))) => {
                        // The employer goes on with it in one way or another.
                        let Ok(now) = Service::application(&*service, &sent_id).await else {
                            continue;
                        };
                        match now.status {
                            ApplicationStatus::Submitting if dice.below(2) == 0 => {
                                service.submit(&sent_id, SubmissionProof::None);
                            }
                            ApplicationStatus::Submitting if dice.below(2) == 0 => {
                                service.fail(&sent_id, FailureReason::SubmissionFailed, true);
                            }
                            ApplicationStatus::Submitted | ApplicationStatus::Failed => {}
                            _ => drop(service.ask_review(&sent_id, invented_form())),
                        }
                        all.push((version, "application", json!([id])));
                    }
                    (4..=6, Some((id, _))) => {
                        let Ok(review) = both.ask(version, &key, "review", json!([id])).await else {
                            continue;
                        };
                        let edits = json!([{ "fieldId": "weekends", "value": "1" }]);
                        let yes = json!([id, { "reviewId": review["reviewId"], "edits": edits }]);
                        let no = json!([id, review["reviewId"]]);
                        let form = review["reviewId"].as_str().unwrap().to_owned();
                        decided.insert((form.clone(), "approve"));
                        all.push((version, "approve", yes));
                        if dice.below(2) == 0 {
                            decided.insert((form, "reject"));
                            all.push((dice.one_of(&versions), "reject", no));
                        }
                    }
                    _ => {
                        both.all_due().await;
                        all.push((version, "minute", json!([])));
                    }
                }
            }
            for call in [Call::Apply, Call::Application, Call::Review, Call::Answer, Call::Job] {
                for _ in 0..dice.below(3) {
                    let mishap = match dice.below(6) {
                        0 => Mishap::LostBefore,
                        1 | 2 => Mishap::LostAfter,
                        // The version before gives back what it sent when this comes right after an answer that was lost.
                        4 if call != Call::Job && (alone || call != Call::Apply) => {
                            Mishap::Refused(refusal(402, "credit_required"))
                        }
                        5 => Mishap::Refused(refusal(503, "service_unavailable")),
                        _ => continue,
                    };
                    service.next(call, [mishap]);
                }
            }
            let asked = all
                .into_iter()
                .map(|(version, call, input)| both.ask(version, &key, call, input));
            join_all(asked).await;
            if dice.below(3) == 0 {
                both.test
                    .run("UPDATE review_decisions SET created_at = now() - interval '3 minutes'")
                    .await;
            }
        }
        // Nothing goes wrong any more, and minutes pass.
        service.forgive();
        both.test
            .run("UPDATE review_decisions SET created_at = now() - interval '3 minutes'")
            .await;
        for version in [Here, versions[1], Here] {
            both.all_due().await;
            both.ask(version, &key, "minute", json!([])).await.unwrap();
        }
        let rows: Vec<(String, Option<String>, Option<String>, bool)> =
            sqlx::query_as("SELECT state, status, sent_id, counted FROM applications WHERE person_id = $1")
                .bind(person)
                .fetch_all(&both.test.server.db)
                .await
                .unwrap();
        let spent: i32 = sqlx::query_scalar("SELECT spent FROM people WHERE id = $1")
            .bind(person)
            .fetch_one(&both.test.server.db)
            .await
            .unwrap();
        let counted = rows.iter().filter(|row| row.3).count();
        assert_eq!(usize::try_from(spent).unwrap(), counted, "{rows:#?}");
        let standing = service.standing();
        let mut ours = Vec::new();
        for (state, status, sent_id, counted) in &rows {
            assert_ne!(state, "accepting", "{rows:#?}");
            let Some(sent_id) = sent_id else {
                assert!(!counted, "{rows:#?}");
                continue;
            };
            let there = Service::application(&*service, sent_id).await.unwrap();
            assert_eq!(status.as_deref(), Some(there.status.as_str()), "{rows:#?}");
            assert_eq!(*counted, there.status != ApplicationStatus::Failed, "{rows:#?}");
            if *counted {
                ours.push(sent_id.clone());
            }
        }
        ours.sort_unstable();
        assert_eq!(ours, standing, "{rows:#?}");
        // Nothing was decided that the person did not decide.
        for asked in service.made(Call::Review) {
            let Asked::Review(_, asked) = asked else {
                panic!("{asked:?}")
            };
            let approve = asked.decision == ReviewDecision::Approve;
            let decision = if approve { "approve" } else { "reject" };
            assert!(decided.contains(&(asked.review_id, decision)));
            assert_eq!(asked.edits.is_some(), approve);
        }
        both.see_the_same(&key).await;
    }
}
