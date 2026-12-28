use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::response::{IntoResponse, Json};
use base64::prelude::{BASE64_STANDARD, Engine};
use contract::{ApplicationsLeft, PackSize, Purchase, PurchaseId, PurchaseInput, PurchaseStatus, StartedPurchase};
use futures_util::future::join_all;
use http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use standardwebhooks::Webhook;
use store::settings::Hidden;
use store::testing::heard;
use tokio::sync::oneshot;
use uuid::Uuid;

use super::*;
use crate::people::{Person, read_offer};
use crate::testing::{Company, Request, TestServer};
use crate::{Error, Result};

const PRODUCT: &str = "pdt_packs";

/// What the payment company knows, in the shapes of its docs.
#[derive(Default)]
struct Books {
    /// By checkout.
    orders: Vec<(String, Value)>,
    payments: Vec<Value>,
    /// What happens to the next answers once their work is done.
    next: VecDeque<After>,
}

enum After {
    Lost,
    /// The answer comes once this does.
    Slow(oneshot::Receiver<()>),
}

impl Books {
    fn answer(&mut self, request: &Request) -> Option<Value> {
        let path: Vec<_> = request.uri.path().split('/').skip(1).collect();
        match (request.method.as_str(), &path[..]) {
            ("POST", ["checkouts"]) => {
                let session = format!("cks_{}", Uuid::new_v4());
                self.orders.push((session.clone(), request.body.clone()));
                let url = format!("https://checkout.example.com/session/{session}");
                Some(json!({ "session_id": session, "checkout_url": url }))
            }
            ("GET", ["checkouts", id]) => {
                self.orders.iter().find(|(session, _)| session == id)?;
                let paid = self.payments.iter().rfind(|paid| paid["checkout_session_id"] == *id);
                let paid = paid.unwrap_or(&Value::Null);
                Some(json!({ "id": id, "payment_id": paid["payment_id"], "payment_status": paid["status"] }))
            }
            ("GET", ["payments", id]) => self.payments.iter().find(|paid| paid["payment_id"] == *id).cloned(),
            _ => None,
        }
    }
}

struct Shop {
    test: TestServer,
    company: Company,
    books: Arc<Mutex<Books>>,
    secret: String,
}

/// How a webhook differs from the way the payment company sends it.
#[derive(Default)]
struct Forged<'a> {
    secret: Option<&'a str>,
    minutes: i64,
    added: &'a str,
    before: &'a str,
}

fn new_secret() -> String {
    format!("whsec_{}", BASE64_STANDARD.encode(rand::random::<[u8; 24]>()))
}

fn merge(value: &mut Value, changes: Value) {
    let Value::Object(changes) = changes else {
        panic!("changes are an object")
    };
    value.as_object_mut().unwrap().extend(changes);
}

impl Shop {
    async fn new() -> Self {
        let books: Arc<Mutex<Books>> = Arc::default();
        let theirs = books.clone();
        let company = Company::new(move |request| {
            let (answer, next) = {
                let mut books = theirs.lock().unwrap();
                (books.answer(&request), books.next.pop_front())
            };
            async move {
                match next {
                    _ if request.headers["authorization"] != "Bearer dodo_test_key" => {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    Some(After::Lost) => return StatusCode::BAD_GATEWAY.into_response(),
                    Some(After::Slow(until)) => until.await.unwrap(),
                    None => {}
                }
                match answer {
                    Some(answer) => Json(answer).into_response(),
                    None => (StatusCode::NOT_FOUND, Json(json!({ "code": "NOT_FOUND" }))).into_response(),
                }
            }
        });
        let (company, secret) = (company.await, new_secret());
        let test = TestServer::with(|settings| {
            let payments = &mut settings.payments;
            payments.url = company.url.clone();
            payments.key = Some(Hidden::new("dodo_test_key"));
            payments.product = Some(PRODUCT.into());
            payments.webhook_secret = Some(Hidden::new(&secret));
        });
        Self {
            test: test.await,
            company,
            books,
            secret,
        }
    }

    fn books(&self) -> MutexGuard<'_, Books> {
        self.books.lock().unwrap()
    }

    fn asked(&self) -> usize {
        self.company.heard().len()
    }

    /// Until the company was asked so often.
    async fn asked_until(&self, times: usize) {
        while self.asked() < times {
            tokio::task::yield_now().await;
        }
    }

    /// Lets the next answer wait until something is sent here.
    fn slow(&self) -> oneshot::Sender<()> {
        let (answer, until) = oneshot::channel();
        self.books().next.push_back(After::Slow(until));
        answer
    }

    async fn buyer(&self) -> Person {
        self.test
            .signed_in(&format!("{}@example.com", Uuid::new_v4()))
            .await
            .person
    }

    async fn start(&self, person: &Person, applications: PackSize) -> Result<StartedPurchase> {
        start_purchase(&self.test.server, person, PurchaseInput { applications }).await
    }

    async fn started(&self, person: &Person, applications: PackSize) -> PurchaseId {
        self.start(person, applications).await.unwrap().purchase.purchase_id
    }

    async fn read(&self, person: &Person, purchase: &PurchaseId) -> Purchase {
        read_purchase(&self.test.server, person, purchase).await.unwrap()
    }

    async fn list(&self, person: &Person) -> Vec<Purchase> {
        list_purchases(&self.test.server, person).await.unwrap()
    }

    async fn left(&self, person: &Person) -> ApplicationsLeft {
        read_left(&self.test.server.db, person.id).await.unwrap()
    }

    async fn bought(&self, person: &Person) -> i64 {
        self.left(person).await.paid
    }

    /// The buyer pays, and nobody tells us.
    fn pay(&self, purchase: &PurchaseId, changes: Value) -> String {
        let mut books = self.books();
        let ours = |(_, order): &&(String, Value)| order["metadata"]["purchase_id"] == purchase.as_str();
        let (session, order) = books.orders.iter().find(ours).expect("there is such a checkout");
        let id = format!("pay_{}", Uuid::new_v4());
        let mut paid = json!({
            "payment_id": id,
            "status": "succeeded",
            "checkout_session_id": session,
            "metadata": order["metadata"],
            "product_cart": [{ "product_id": PRODUCT, "quantity": 1 }],
            "currency": "USD",
            "total_amount": order["product_cart"][0]["amount"],
            "refund_status": null,
            "refunds": [],
            "disputes": [],
            "customer": { "email": "buyer@example.com", "name": "A Buyer" },
        });
        merge(&mut paid, changes);
        books.payments.push(paid);
        id
    }

    fn change(&self, payment: &str, changes: Value) {
        let mut books = self.books();
        let paid = books.payments.iter_mut().find(|paid| paid["payment_id"] == payment);
        merge(paid.unwrap(), changes);
    }

    fn payment(&self, id: &str) -> Value {
        let books = self.books();
        books
            .payments
            .iter()
            .find(|paid| paid["payment_id"] == id)
            .unwrap()
            .clone()
    }

    /// A webhook, signed as the payment company signs it, and the status our answer has.
    async fn tell_as(&self, kind: &str, data: Value, forged: Forged<'_>) -> u16 {
        let body = json!({ "business_id": "bus_1", "type": kind, "timestamp": "2026-12-24T09:30:00Z", "data": data });
        let body = body.to_string();
        let id = format!("msg_{}", Uuid::new_v4());
        let at = chrono::Utc::now().timestamp() + forged.minutes * 60;
        let webhook = Webhook::new(forged.secret.unwrap_or(&self.secret)).unwrap();
        let signature = webhook.sign(&id, at, body.as_bytes()).unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("webhook-id", id.parse().unwrap());
        headers.insert("webhook-timestamp", at.into());
        let signature = format!("{}{signature}", forged.before);
        headers.insert("webhook-signature", signature.parse().unwrap());
        self.hear(&headers, &(body + forged.added)).await
    }

    async fn hear(&self, headers: &HeaderMap, body: &str) -> u16 {
        match hear(&self.test.server, headers, body.as_bytes()).await {
            Ok(()) => 200,
            Err(Error::Refused(refusal)) => refusal.status,
            Err(_) => 503,
        }
    }

    async fn tell(&self, kind: &str, data: Value) -> u16 {
        self.tell_as(kind, data, Forged::default()).await
    }

    async fn tell_paid(&self, payment: &str) -> u16 {
        self.tell("payment.succeeded", self.payment(payment)).await
    }

    /// Something that names only the payment.
    async fn tell_of(&self, kind: &str, payment: &str) -> u16 {
        self.tell(kind, json!({ "payment_id": payment, "status": "succeeded" }))
            .await
    }

    /// Someone with a pack that is paid for, of which `used` are gone after the 25 free ones.
    async fn owner(&self, used: i32) -> (Person, PurchaseId, String) {
        let person = self.buyer().await;
        let purchase = self.started(&person, PackSize::Hundred).await;
        let payment = self.pay(&purchase, json!({}));
        assert_eq!(self.tell_paid(&payment).await, 200);
        self.used(&person, used).await;
        (person, purchase, payment)
    }

    async fn used(&self, person: &Person, used: i32) {
        let spent = if used > 0 { 25 + used } else { 0 };
        sqlx::query("UPDATE people SET spent = $2 WHERE id = $1")
            .bind(person.id)
            .bind(spent)
            .execute(&self.test.server.db)
            .await
            .unwrap();
    }

    /// So many applications of theirs that are on their way.
    async fn send(&self, person: &Person, count: usize) -> Vec<Uuid> {
        let mut tx = self.test.server.db.begin().await.unwrap();
        let sent = sqlx::query_scalar(
            "INSERT INTO applications (person_id, request_id, job_key, review, request)
             SELECT $1, gen_random_uuid(), gen_random_uuid(), true, '' FROM generate_series(1, $2) RETURNING id",
        );
        let sent = sent
            .bind(person.id)
            .bind(count as i32)
            .fetch_all(&mut tx)
            .await
            .unwrap();
        hold_left(&mut tx, person.id).await.unwrap();
        take(&mut tx, person.id, count).await.unwrap();
        tx.commit().await.unwrap();
        sent
    }

    /// They were not sent after all.
    async fn come_back(&self, person: &Person, applications: &[Uuid]) {
        for id in applications {
            let mut tx = self.test.server.db.begin().await.unwrap();
            hold_left(&mut tx, person.id).await.unwrap();
            give_back(&mut tx, *id).await.unwrap();
            tx.commit().await.unwrap();
        }
    }

    /// A few seconds later, when the payment company may be asked again.
    async fn later(&self) {
        self.test.run("DELETE FROM rate_limits").await;
    }
}

fn left(free: i64, paid: i64) -> ApplicationsLeft {
    let total = free + paid;
    ApplicationsLeft { free, paid, total }
}

fn refusal<T: std::fmt::Debug>(answer: Result<T>) -> contract::ApiError {
    match answer {
        Err(Error::Refused(refusal)) => refusal,
        other => panic!("{other:?} is no refusal"),
    }
}

#[tokio::test]
async fn a_pack_is_paid_for_at_the_checkout_at_the_price_of_our_page() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let StartedPurchase { purchase, checkout_url } = shop.start(&person, PackSize::TwoHundredFifty).await.unwrap();
    assert_eq!(
        (purchase.status, purchase.paid_at.clone()),
        (PurchaseStatus::Pending, None)
    );
    assert_eq!(
        (purchase.applications, purchase.amount_cents, purchase.taken_back),
        (250, 1500, 0)
    );
    let (session, order) = shop.books().orders[0].clone();
    assert_eq!(checkout_url, format!("https://checkout.example.com/session/{session}"));
    assert_eq!(
        order,
        json!({
            "product_cart": [{ "product_id": PRODUCT, "quantity": 1, "amount": 1500 }],
            "customer": { "email": person.email },
            "metadata": { "purchase_id": purchase.purchase_id },
            "return_url": format!("https://aihawk.example.com/packs/done?purchase={}", purchase.purchase_id),
            "cancel_url": "https://aihawk.example.com/packs",
            "session_expires_in_minutes": 60,
            "billing_currency": "USD",
            "feature_flags": {
                "allow_currency_selection": false,
                "allow_discount_code": false,
                "allow_phone_number_collection": false,
                "redirect_immediately": true,
            },
        })
    );
    assert_eq!(shop.bought(&person).await, 0);
    assert_eq!(shop.read(&person, &purchase.purchase_id).await, purchase);
}

#[tokio::test]
async fn a_paid_pack_counts_once_however_many_webhooks_and_pages_come_at_the_same_time() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let purchase = shop.started(&person, PackSize::TwoHundredFifty).await;
    let payment = shop.pay(&purchase, json!({}));
    let told = join_all((0..6).map(|_| shop.tell_paid(&payment)));
    let read = join_all((0..6).map(|_| shop.read(&person, &purchase)));
    let (told, _) = tokio::join!(told, read);
    assert_eq!(told, [200; 6]);
    let after = shop.read(&person, &purchase).await;
    assert_eq!(
        (after.status, after.taken_back, after.paid_at.is_some()),
        (PurchaseStatus::Paid, 0, true)
    );
    assert_eq!(shop.bought(&person).await, 250);
    assert_eq!(shop.tell_paid(&payment).await, 200);
    assert_eq!(shop.read(&person, &purchase).await, after);
    assert_eq!(shop.bought(&person).await, 250);
}

#[tokio::test]
async fn the_page_after_paying_needs_no_webhook_and_asks_the_payment_company_only_now_and_then() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let purchase = shop.started(&person, PackSize::Hundred).await;
    let reads = join_all((0..8).map(|_| shop.read(&person, &purchase))).await;
    assert!(reads.iter().all(|read| read.status == PurchaseStatus::Pending));
    assert_eq!(shop.asked(), 2, "once to open it and once by eight pages");
    shop.pay(&purchase, json!({}));
    shop.later().await;
    assert_eq!(shop.read(&person, &purchase).await.status, PurchaseStatus::Paid);
    let asked = shop.asked();
    assert_eq!(shop.read(&person, &purchase).await.status, PurchaseStatus::Paid);
    assert_eq!(shop.asked(), asked);
}

#[tokio::test]
async fn a_payment_company_that_is_out_of_reach_leaves_the_purchase_as_it_was() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let purchase = shop.started(&person, PackSize::Hundred).await;
    let payment = shop.pay(&purchase, json!({}));
    heard();
    shop.books().next.push_back(After::Lost);
    assert_eq!(shop.read(&person, &purchase).await.status, PurchaseStatus::Pending);
    let log = heard();
    assert_eq!(
        (&log[0]["event"], &log[0]["status"]),
        (&json!("payment_not_read"), &json!(502))
    );
    assert_eq!(log[0]["purchaseId"], purchase.as_str());
    shop.books().next.push_back(After::Lost);
    assert_eq!(shop.tell_paid(&payment).await, 503, "so that it is told again");
    assert_eq!(shop.tell_paid(&payment).await, 200);
    assert_eq!(shop.bought(&person).await, 100);
}

#[tokio::test]
async fn a_webhook_with_a_wrong_or_an_old_signature_is_refused() {
    let mut shop = Shop::new().await;
    let person = shop.buyer().await;
    let purchase = shop.started(&person, PackSize::Hundred).await;
    let payment = shop.pay(&purchase, json!({}));
    let data = shop.payment(&payment);
    let other = new_secret();
    for forged in [
        Forged {
            secret: Some(&other),
            ..Forged::default()
        },
        Forged {
            added: " ",
            ..Forged::default()
        },
        Forged {
            minutes: -6,
            ..Forged::default()
        },
        Forged {
            minutes: 6,
            ..Forged::default()
        },
    ] {
        assert_eq!(shop.tell_as("payment.succeeded", data.clone(), forged).await, 401);
    }
    assert_eq!(shop.hear(&HeaderMap::new(), &data.to_string()).await, 401);
    assert_eq!(shop.bought(&person).await, 0);
    // While the secret is being changed, the signature of the old one comes along.
    let both = Forged {
        minutes: -4,
        before: "v1,b2xkIG9uZQ== ",
        ..Forged::default()
    };
    assert_eq!(shop.tell_as("payment.succeeded", data.clone(), both).await, 200);
    assert_eq!(shop.bought(&person).await, 100);
    // Without a secret nothing is signed, and an empty one is none.
    for none in [None, Some(Hidden::new("")), Some(Hidden::new("whsec_"))] {
        assert!(none.as_ref().is_none_or(|none| Webhook::new(none.reveal()).is_err()));
        let mut settings = (*shop.test.server.settings).clone();
        settings.payments.webhook_secret = none;
        shop.test.server.settings = Arc::new(settings);
        assert_eq!(shop.tell("payment.succeeded", data.clone()).await, 401);
    }
}

#[tokio::test]
async fn a_payment_that_is_not_for_this_pack_changes_nothing() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let purchase = shop.started(&person, PackSize::TwoHundredFifty).await;
    let other = shop.started(&person, PackSize::Hundred).await;
    let product = |id: &str, quantity: u32| json!({ "product_id": id, "quantity": quantity });
    heard();
    for (why, changes) in [
        ("another purchase", json!({ "metadata": { "purchase_id": other } })),
        ("another checkout", json!({ "checkout_session_id": "cks_other" })),
        ("another product", json!({ "product_cart": [product("pdt_other", 1)] })),
        (
            "a second product",
            json!({ "product_cart": [product(PRODUCT, 1), product("pdt_other", 1)] }),
        ),
        ("no product", json!({ "product_cart": null })),
        ("a smaller amount", json!({ "total_amount": 1499 })),
        ("one price for two", json!({ "product_cart": [product(PRODUCT, 2)] })),
        (
            "another currency",
            json!({ "currency": "INR", "total_amount": 130_000 }),
        ),
        ("not paid yet", json!({ "status": "processing" })),
        ("not paid", json!({ "status": "failed" })),
    ] {
        let payment = shop.pay(&purchase, changes);
        assert_eq!(shop.tell_paid(&payment).await, 200, "{why}");
        // Whoever wakes us can name any purchase. What counts is the one the payment names.
        let mut named = shop.payment(&payment);
        merge(&mut named, json!({ "metadata": { "purchase_id": purchase } }));
        assert_eq!(shop.tell("payment.succeeded", named).await, 200, "{why}");
        assert_eq!(shop.bought(&person).await, 0, "{why}");
    }
    assert!(
        shop.list(&person)
            .await
            .iter()
            .all(|one| one.status == PurchaseStatus::Pending)
    );
    let log = heard();
    let about = |line: &Value| line["event"] == "payment_does_not_fit" && line["purchaseId"] == purchase.as_str();
    assert!(log.iter().any(about));
    let log = format!("{log:?}");
    assert!(
        !["buyer", "1499", "INR"].iter().any(|private| log.contains(private)),
        "{log}"
    );
    let with_tax = shop.pay(&purchase, json!({ "total_amount": 1785 }));
    shop.tell_paid(&with_tax).await;
    assert_eq!(shop.bought(&person).await, 250);
}

#[tokio::test]
async fn a_buyer_who_asks_for_a_pack_twice_at_the_checkout_gets_two() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let purchase = shop.started(&person, PackSize::Hundred).await;
    let twice = json!({ "product_cart": [{ "product_id": PRODUCT, "quantity": 2 }], "total_amount": 1200 });
    let payment = shop.pay(&purchase, twice);
    tokio::join!(shop.tell_paid(&payment), shop.tell_paid(&payment));
    shop.tell_paid(&payment).await;
    let read = shop.read(&person, &purchase).await;
    assert_eq!((read.applications, read.amount_cents), (200, 1200));
    assert_eq!(shop.bought(&person).await, 200);
}

#[tokio::test]
async fn what_the_same_account_sells_besides_packs_is_let_go_without_a_trace() {
    let shop = Shop::new().await;
    let (_, _, ours) = shop.owner(0).await;
    let rows = "SELECT string_agg(purchases::text, ' ' ORDER BY id) FROM purchases";
    let before: String = shop.test.one(rows).await;
    let mut theirs = shop.payment(&ours);
    merge(
        &mut theirs,
        json!({
            "payment_id": "pay_theirs",
            "checkout_session_id": "cks_theirs",
            "product_cart": [{ "product_id": "pdt_theirs", "quantity": 1 }],
            "metadata": {},
        }),
    );
    shop.books().payments.push(theirs.clone());
    heard();
    let asked = shop.asked();
    for metadata in [
        json!({}),
        json!({ "purchase_id": Uuid::new_v4() }),
        json!({ "purchase_id": "order 7" }),
        json!({ "purchase_id": 7 }),
        json!({ "plan": "gold" }),
        Value::Null,
    ] {
        merge(&mut theirs, json!({ "metadata": metadata }));
        assert_eq!(shop.tell("payment.succeeded", theirs.clone()).await, 200);
    }
    assert_eq!(shop.tell_of("refund.succeeded", "pay_theirs").await, 200);
    let customer = json!({ "email": "buyer@example.com" });
    let subscription = json!({ "subscription_id": "sub_1", "customer": customer });
    assert_eq!(shop.tell("subscription.active", subscription).await, 200);
    assert_eq!(shop.tell("customer.created", customer).await, 200);
    assert_eq!(shop.test.one::<String>(rows).await, before);
    assert_eq!((heard(), shop.asked()), (vec![], asked));
}

#[tokio::test]
async fn a_refund_takes_back_the_part_it_paid_for() {
    let shop = Shop::new().await;
    let (person, purchase, payment) = shop.owner(0).await;
    let half = json!({ "status": "succeeded", "amount": 360 });
    shop.change(
        &payment,
        json!({ "total_amount": 720, "refund_status": "partial", "refunds": [half] }),
    );
    shop.tell_of("refund.succeeded", &payment).await;
    let read = shop.read(&person, &purchase).await;
    assert_eq!((read.status, read.taken_back), (PurchaseStatus::Refunded, 50));
    let others = [
        json!({ "status": "failed", "amount": 360 }),
        json!({ "status": "pending", "amount": 100 }),
    ];
    shop.change(
        &payment,
        json!({ "refunds": [half, others[0], others[1], { "status": "succeeded" }] }),
    );
    shop.tell_of("refund.failed", &payment).await;
    shop.tell_paid(&payment).await;
    assert_eq!(shop.bought(&person).await, 50);
    // A part of an application is a whole one.
    shop.change(
        &payment,
        json!({ "refunds": [{ "status": "succeeded", "amount": 361 }] }),
    );
    shop.tell_of("refund.succeeded", &payment).await;
    assert_eq!(shop.bought(&person).await, 49);
    shop.change(&payment, json!({ "refund_status": "full" }));
    shop.tell_of("refund.succeeded", &payment).await;
    let read = shop.read(&person, &purchase).await;
    assert_eq!(
        (read.status, read.applications, read.taken_back),
        (PurchaseStatus::Refunded, 100, 100)
    );
    assert_eq!(shop.bought(&person).await, 0);
}

#[tokio::test]
async fn a_refund_takes_back_nothing_that_was_used() {
    let shop = Shop::new().await;
    let full = json!({ "refund_status": "full" });
    for (used, taken_back) in [(30, 70), (100, 0)] {
        let (person, purchase, payment) = shop.owner(used).await;
        shop.change(&payment, full.clone());
        shop.tell_of("refund.succeeded", &payment).await;
        shop.tell_of("refund.succeeded", &payment).await;
        let read = shop.read(&person, &purchase).await;
        assert_eq!((read.status, read.taken_back), (PurchaseStatus::Refunded, taken_back));
        assert_eq!(shop.bought(&person).await, 0);
    }
    // Of two packs with 150 used, 50 are left to take back.
    let (person, purchase, payment) = shop.owner(0).await;
    let second = shop.started(&person, PackSize::Hundred).await;
    shop.tell_paid(&shop.pay(&second, json!({}))).await;
    shop.used(&person, 150).await;
    shop.change(&payment, full);
    shop.tell_of("refund.succeeded", &payment).await;
    assert_eq!(shop.read(&person, &purchase).await.taken_back, 50);
    assert_eq!(shop.bought(&person).await, 0);
}

#[tokio::test]
async fn what_was_on_its_way_during_a_refund_or_a_dispute_is_not_theirs_to_spend_when_it_comes_back() {
    let shop = Shop::new().await;
    for (event, change) in [
        ("refund.succeeded", json!({ "refund_status": "full" })),
        (
            "dispute.opened",
            json!({ "disputes": [{ "dispute_status": "dispute_opened" }] }),
        ),
    ] {
        let (person, purchase, payment) = shop.owner(0).await;
        let sent = shop.send(&person, 35).await; // the 25 free ones and 10 of the pack
        shop.change(&payment, change);
        shop.tell_of(event, &payment).await;
        assert_eq!(shop.left(&person).await, left(0, 0));
        shop.come_back(&person, &sent[..23]).await;
        assert_eq!(shop.left(&person).await, left(13, 0));
        assert_eq!(shop.read(&person, &purchase).await.taken_back, 100);
        shop.come_back(&person, &sent).await;
        assert_eq!(shop.left(&person).await, left(25, 0));
    }
}

#[tokio::test]
async fn a_dispute_that_is_won_gives_back_all_it_took_also_what_came_back_in_the_meantime() {
    let shop = Shop::new().await;
    let (person, _, payment) = shop.owner(0).await;
    let sent = shop.send(&person, 35).await;
    shop.change(
        &payment,
        json!({ "disputes": [{ "dispute_status": "dispute_opened" }] }),
    );
    shop.tell_of("dispute.opened", &payment).await;
    shop.come_back(&person, &sent[..4]).await;
    shop.change(&payment, json!({ "disputes": [{ "dispute_status": "dispute_won" }] }));
    shop.tell_of("dispute.won", &payment).await;
    assert_eq!(shop.left(&person).await, left(0, 94));
}

#[tokio::test]
async fn a_pack_bought_after_a_refund_is_not_touched_by_it_whatever_is_told_again_or_comes_back() {
    let shop = Shop::new().await;
    let (person, purchase, payment) = shop.owner(0).await;
    let old = shop.send(&person, 125).await;
    shop.change(&payment, json!({ "refund_status": "full" }));
    shop.tell_of("refund.succeeded", &payment).await;
    assert_eq!(shop.read(&person, &purchase).await.taken_back, 0);
    let second = shop.started(&person, PackSize::Hundred).await;
    shop.tell_paid(&shop.pay(&second, json!({}))).await;
    assert_eq!(shop.bought(&person).await, 100);
    shop.tell_of("refund.succeeded", &payment).await;
    shop.tell_paid(&payment).await;
    assert_eq!(shop.bought(&person).await, 100);
    // One of the new pack that fails is theirs again. One from before the refund is not.
    let fresh = shop.send(&person, 1).await;
    shop.come_back(&person, &fresh).await;
    assert_eq!(shop.bought(&person).await, 100);
    shop.come_back(&person, &old[..1]).await;
    assert_eq!(shop.bought(&person).await, 100);
    assert_eq!(shop.read(&person, &purchase).await.taken_back, 1);
}

#[tokio::test]
async fn a_payment_company_that_hangs_holds_up_nobody_else() {
    let shop = Shop::new().await;
    let (person, _, payment) = shop.owner(0).await;
    let answers: Vec<_> = (0..8).map(|_| shop.slow()).collect();
    let asked = shop.asked() + 8;
    let told = join_all((0..8).map(|_| shop.tell_paid(&payment)));
    let meanwhile = async {
        shop.asked_until(asked).await;
        assert_eq!(shop.bought(&person).await, 100);
        answers.into_iter().for_each(|answer| answer.send(()).unwrap());
    };
    let both = async { tokio::join!(told, meanwhile) };
    let (told, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), both)
        .await
        .expect("nobody waits");
    assert_eq!(told, [200; 8]);
}

#[tokio::test]
async fn the_schedule_finds_a_payment_nobody_told_us_about_and_gives_up_on_a_checkout_nobody_paid() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let paid = shop.started(&person, PackSize::Hundred).await;
    shop.started(&person, PackSize::TwoHundredFifty).await;
    shop.pay(&paid, json!({}));
    let settled = async || settle_open(&shop.test.server).await.unwrap();
    let wait = "SELECT round(extract(epoch FROM check_at - now()) / 60)::int FROM purchases WHERE applications = 250";
    let asked = shop.asked();
    settled().await; // the checkouts have only just opened
    assert_eq!(shop.asked(), asked);
    let two_minutes = "UPDATE purchases SET created_at = now() - interval '2 minutes', check_at = now()";
    shop.test.run(two_minutes).await;
    settled().await;
    assert_eq!(shop.bought(&person).await, 100);
    let states: Vec<_> = shop
        .list(&person)
        .await
        .into_iter()
        .map(|one| (one.applications, one.status))
        .collect();
    assert!(states.contains(&(100, PurchaseStatus::Paid)) && states.contains(&(250, PurchaseStatus::Pending)));
    assert_eq!(shop.test.one::<Option<i32>>(wait).await, Some(8));
    let a_day = "UPDATE purchases SET created_at = now() - interval '25 hours', check_at = now()";
    shop.test.run(a_day).await;
    settled().await;
    assert_eq!(shop.test.one::<Option<i32>>(wait).await, None);
}

#[tokio::test]
async fn a_dispute_counts_as_a_refund_until_it_is_won_or_cancelled() {
    let shop = Shop::new().await;
    for (end, left) in [
        ("dispute_won", 70),
        ("dispute_cancelled", 70),
        ("dispute_lost", 0),
        ("dispute_expired", 0),
    ] {
        let (person, purchase, payment) = shop.owner(30).await;
        shop.change(
            &payment,
            json!({ "disputes": [{ "dispute_status": "dispute_opened" }] }),
        );
        shop.tell_of("dispute.opened", &payment).await;
        let read = shop.read(&person, &purchase).await;
        assert_eq!((read.status, read.taken_back), (PurchaseStatus::Refunded, 70));
        assert_eq!(shop.bought(&person).await, 0);
        shop.change(&payment, json!({ "disputes": [{ "dispute_status": end }] }));
        shop.tell_of(&end.replace('_', "."), &payment).await;
        assert_eq!(shop.bought(&person).await, left, "{end}");
        let status = if left > 0 {
            PurchaseStatus::Paid
        } else {
            PurchaseStatus::Refunded
        };
        assert_eq!(shop.read(&person, &purchase).await.status, status, "{end}");
    }
}

#[tokio::test]
async fn events_may_come_in_any_order() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let purchase = shop.started(&person, PackSize::Hundred).await;
    let refunded = json!({ "refund_status": "full", "refunds": [{ "status": "succeeded", "amount": 600 }] });
    let payment = shop.pay(&purchase, refunded);
    shop.tell_of("refund.succeeded", &payment).await;
    assert_eq!(shop.list(&person).await[0].status, PurchaseStatus::Pending);
    shop.tell_paid(&payment).await;
    let read = shop.read(&person, &purchase).await;
    assert_eq!((read.status, read.taken_back), (PurchaseStatus::Refunded, 100));
    let mut before = shop.payment(&payment);
    merge(&mut before, json!({ "status": "processing", "refund_status": null }));
    shop.tell("payment.processing", before).await;
    assert_eq!(shop.bought(&person).await, 0);
}

#[tokio::test]
async fn an_answer_from_before_a_refund_is_not_written_over_the_one_from_after_it() {
    let shop = Shop::new().await;
    let (person, _, payment) = shop.owner(0).await;
    let answer = shop.slow();
    let asked = shop.asked() + 1;
    let refund = async {
        shop.asked_until(asked).await;
        shop.change(&payment, json!({ "refund_status": "full" }));
        assert_eq!(shop.tell_of("refund.succeeded", &payment).await, 200);
        answer.send(()).unwrap();
    };
    let (early, ()) = tokio::join!(settle(&shop.test.server, &payment), refund);
    early.unwrap();
    assert_eq!(shop.bought(&person).await, 0);
}

#[tokio::test]
async fn a_checkout_whose_answer_was_lost_can_be_started_again_and_counts_if_it_is_paid_after_all() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    shop.books().next.push_back(After::Lost);
    let refused = refusal(shop.start(&person, PackSize::Hundred).await);
    let words = "The checkout does not open right now. Try again in a few minutes.";
    assert_eq!((refused.status, refused.message.as_str()), (503, words));
    let lost = shop.list(&person).await[0].purchase_id.clone();
    let asked = shop.asked();
    assert_eq!(shop.read(&person, &lost).await.status, PurchaseStatus::Pending);
    assert_eq!(shop.asked(), asked);
    let second = shop.started(&person, PackSize::TwoHundredFifty).await;
    shop.tell_paid(&shop.pay(&second, json!({}))).await;
    shop.tell_paid(&shop.pay(&lost, json!({}))).await;
    assert_eq!(shop.bought(&person).await, 350);
}

#[tokio::test]
async fn a_purchase_is_shown_to_the_one_who_made_it_and_nobody_else() {
    let shop = Shop::new().await;
    let (person, purchase, _) = shop.owner(0).await;
    let later = shop.started(&person, PackSize::Thousand).await;
    let ids: Vec<_> = shop
        .list(&person)
        .await
        .into_iter()
        .map(|one| one.purchase_id)
        .collect();
    assert_eq!(ids, [later, purchase.clone()]);
    let other = shop.buyer().await;
    assert_eq!(shop.list(&other).await, []);
    for id in [
        purchase,
        Uuid::new_v4().to_string().into(),
        "nope".into(),
        "' OR true".into(),
    ] {
        let refused = refusal(read_purchase(&shop.test.server, &other, &id).await);
        assert_eq!((refused.status, refused.code.as_str()), (404, "purchase_not_found"));
    }
}

#[tokio::test]
async fn a_site_without_a_payment_account_sells_nothing_and_says_so() {
    let mut shop = Shop::new().await;
    let person = shop.buyer().await;
    let all = shop.test.server.settings.clone();
    assert!(read_offer(&shop.test.server).packs_on_sale);
    for without in 0..3 {
        let mut settings = (*all).clone();
        match without {
            0 => settings.payments.key = None,
            1 => settings.payments.product = None,
            _ => settings.payments.webhook_secret = None,
        }
        shop.test.server.settings = Arc::new(settings);
        assert!(!read_offer(&shop.test.server).packs_on_sale);
        let refused = refusal(shop.start(&person, PackSize::Hundred).await);
        assert_eq!(
            (refused.status, refused.message.as_str()),
            (503, "Packs are not on sale yet.")
        );
    }
    assert_eq!((shop.list(&person).await, shop.asked()), (vec![], 0));
}

#[tokio::test]
async fn one_person_opens_so_many_checkouts_in_an_hour_and_no_more() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    for _ in 0..20 {
        shop.started(&person, PackSize::Hundred).await;
    }
    let refused = refusal(shop.start(&person, PackSize::Hundred).await);
    assert_eq!((refused.status, refused.code.as_str()), (429, "rate_limited"));
    assert_eq!(refused.extra.retry_after_seconds, Some(3600));
    shop.started(&shop.buyer().await, PackSize::Hundred).await;
}

#[tokio::test]
async fn whoever_takes_the_last_application_leaves_none_to_the_next_who_asks_at_the_same_time() {
    let shop = Shop::new().await;
    let person = shop.buyer().await;
    let db = &shop.test.server.db;
    let mut first = db.begin().await.unwrap();
    assert_eq!(hold_left(&mut first, person.id).await.unwrap(), left(25, 0));
    let next = async {
        let mut second = db.begin().await.unwrap();
        hold_left(&mut second, person.id).await.unwrap()
    };
    let last = async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        take(&mut first, person.id, 25).await.unwrap();
        first.commit().await.unwrap();
    };
    assert_eq!(tokio::join!(next, last).0, left(0, 0));
}
