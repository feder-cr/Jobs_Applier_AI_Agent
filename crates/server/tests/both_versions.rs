//! While both versions of the site run on one database, each has to read what the other wrote. This needs Bun, and the
//! folder `web` with its `node_modules`:
//!
//! ```sh
//! WEB=/path/to/web cargo test -p server --test both_versions -- --ignored
//! ```
#![cfg(feature = "testing")]

use std::process::Command;
use std::sync::{Arc, Mutex};

use axum::response::{IntoResponse, Json};
use contract::{
    ApiKey, Is, KeyId, PackSize, PageInput, ProfilePatch, PublicApi, PurchaseInput, PurchaseStatus, SignInId,
    SignInVerifyInput, SignedIn, Typed, Visitor,
};
use serde::Deserialize;
use serde_json::{Value, json};
use server::testing::{Company, Request, TestServer};
use server::{Server, mail, money, people};
use store::seal::Secret;
use store::settings::Hidden;

const SECRET: &str = "a secret that both versions know";
const WEBHOOKS: &str = "whsec_c2VjcmV0";

/// What the companies outside know: the checkouts that were opened, and who has an inbox, each with one letter in it.
#[derive(Default)]
struct Books {
    orders: Vec<Value>,
    members: Vec<String>,
}

impl Books {
    fn answer(&mut self, request: &Request) -> Value {
        let path: Vec<_> = request.uri.path().split('/').skip(1).collect();
        match path[..] {
            ["checkouts"] => {
                self.orders.push(request.body.clone());
                let session = format!("cks_{}", self.orders.len());
                json!({ "session_id": session, "checkout_url": format!("https://checkout.example.com/{session}") })
            }
            ["payments", id] => {
                let of =
                    |(_, order): &(usize, &Value)| id.ends_with(order["metadata"]["purchase_id"].as_str().unwrap());
                let (at, order) = self.orders.iter().enumerate().find(of).unwrap();
                json!({
                    "payment_id": id,
                    "status": "succeeded",
                    "checkout_session_id": format!("cks_{}", at + 1),
                    "metadata": order["metadata"],
                    "product_cart": [{ "product_id": "pdt_packs", "quantity": 1 }],
                    "currency": "USD",
                    "total_amount": order["product_cart"][0]["amount"],
                    "refunds": [],
                    "disputes": [],
                })
            }
            ["v1", "users", member, "inbox"] => {
                self.members.push(member.into());
                json!({ "address": format!("{}@inbox.example.com", self.members.len()) })
            }
            ["v1", "inbox", "messages"] => {
                let query = request.uri.query().unwrap_or_default();
                let cursor = query.split('&').find_map(|part| part.strip_prefix("cursor="));
                let from = cursor.map_or(0, |cursor| cursor.parse().unwrap());
                let letters: Vec<_> = self.members.iter().enumerate().skip(from).map(letter).collect();
                json!({ "messages": letters, "nextCursor": self.members.len().to_string(), "hasMore": false })
            }
            _ => panic!("nobody answers {}", request.uri),
        }
    }
}

fn letter((at, member): (usize, &String)) -> Value {
    json!({
        "messageId": format!("msg_{at}"),
        "externalUserId": member,
        "to": format!("{}@inbox.example.com", at + 1),
        "from": "jobs@harborlight.example.com",
        "fromName": "Harborlight",
        "subject": "Grüße\u{1b}[2J from \u{202e}Harborlight 🦅",
        "snippet": null,
        "verification": at == 1,
        "attachments": [],
        "receivedAt": "2026-12-24T09:30:00.123Z",
    })
}

/// What the other version says at its end.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Theirs {
    applied: Vec<String>,
    jane: Value,
    mary: Value,
    api_key: ApiKey,
    purchase_id: String,
    sign_in_id: SignInId,
}

struct Site {
    test: TestServer,
    server: Server,
    company: Company,
}

impl Site {
    async fn new() -> Self {
        let books: Arc<Mutex<Books>> = Arc::default();
        let company = Company::new(move |request| {
            let answer = books.lock().unwrap().answer(&request);
            std::future::ready(Json(answer).into_response())
        });
        let company = company.await;
        let test = TestServer::with(|settings| {
            settings.secret = Secret::new(SECRET);
            settings.service.url = company.url.join("/v1").unwrap();
            settings.payments.url = company.url.clone();
            settings.payments.key = Some(Hidden::new("dodo_test_key"));
            settings.payments.product = Some("pdt_packs".into());
            settings.payments.webhook_secret = Some(Hidden::new(WEBHOOKS));
        });
        let test = test.await;
        // Without the twin, so that the client of the service is the real one too.
        let server = Server::new((*test.server.settings).clone(), Arc::new(test.later.clone())).unwrap();
        Self { test, server, company }
    }

    /// The code in the last email.
    fn code(&self) -> String {
        self.test.outbox.sent().pop().unwrap().subject[..8].into()
    }

    async fn start(&self, email: &str) -> SignInId {
        self.server.start_sign_in(email, &visitor()).await.unwrap().sign_in_id
    }

    async fn verify(&self, sign_in_id: SignInId) -> SignedIn {
        let input = SignInVerifyInput {
            sign_in_id,
            code: Typed::new(&self.code()).unwrap(),
            accept_terms: Is,
            device: Typed::new("A test").unwrap(),
        };
        self.server.verify_sign_in(input, &visitor()).await.unwrap()
    }

    /// Everything a person sees of themselves, as it goes out.
    async fn read(&self, key: &ApiKey) -> Value {
        let me = self.server.signed_in(key).await.unwrap().unwrap();
        json!({
            "account": me.account().await.unwrap(),
            "profile": me.profile().await.unwrap(),
            "keys": me.keys().await.unwrap(),
            "purchases": me.purchases().await.unwrap(),
            "inbox": me.inbox(PageInput::default()).await.unwrap(),
        })
    }

    async fn other_version(&self, given: Value) -> Theirs {
        let web = std::env::var("WEB").expect("WEB is the folder of the other version");
        let settings = &self.server.settings;
        let mut bun = Command::new("bun");
        bun.arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/both_versions.ts"))
            .current_dir(&web)
            .env("WEB", &web)
            .env("GIVEN", given.to_string())
            .env("DATABASE_URL", self.test.database.address())
            .env("AIHAWK_SECRET", SECRET)
            .env("TSENTA_API_KEY", settings.service.key.reveal())
            .env("TSENTA_API_URL", settings.service.url.as_str())
            .env("SITE_URL", settings.site_url.as_str())
            .env("EMAIL_API_URL", settings.email.url.as_str())
            .env("EMAIL_API_KEY", "re_test")
            .env("EMAIL_FROM", "AIHawk <code@aihawk.example.com>")
            .env("PAYMENTS_API_URL", self.company.url.as_str())
            .env("PAYMENTS_API_KEY", "dodo_test_key")
            .env("PAYMENTS_PRODUCT_ID", "pdt_packs")
            .env("PAYMENTS_WEBHOOK_SECRET", WEBHOOKS);
        // On a thread of its own, because the companies it calls answer on this one.
        let ran = tokio::task::spawn_blocking(move || bun.output())
            .await
            .unwrap()
            .expect("Bun is there");
        let said = String::from_utf8(ran.stdout).unwrap();
        assert!(ran.status.success(), "{said}\n{}", String::from_utf8_lossy(&ran.stderr));
        serde_json::from_str(said.lines().last().unwrap()).unwrap()
    }
}

fn visitor() -> Visitor {
    Visitor {
        ip: "203.0.113.7".into(),
    }
}

/// Details with each kind of value, and a search with letters that JSON writes in more than one way.
fn patch() -> Value {
    json!({
        "details": {
            "firstName": "Zoë",
            "lastName": "O'Neill \u{2028}\"</script>",
            "phone": "+49 30 5550123",
            "country": "DE",
            "postalCode": "10115",
            "city": "Köln",
            "github": "github.com/Zoë",
            "website": "HTTPS://Example.com",
            "workAuthorizations": [{ "country": "DE", "authorized": true, "needsSponsorship": false }],
        },
        "search": {
            "titles": ["Büro 🦅", "Nurse"],
            "remote": true,
            "workplace": ["hybrid"],
            "company": ["Kiefernwerk"],
            "payFrom": 50000,
            "payCurrency": "EUR",
        },
    })
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn each_version_reads_what_the_other_wrote() {
    let site = Site::new().await;
    let given: ProfilePatch = serde_json::from_value(patch()).unwrap();

    // All of Jane is written here.
    let started = site.start("jane.doe@example.com").await;
    let jane = site.verify(started).await;
    let api = site.server.signed_in(&jane.api_key).await.unwrap().unwrap();
    let profile = api.update_profile(given).await.unwrap();
    let person = people::find_key(&site.server, &jane.api_key, people::Scope::Person)
        .await
        .unwrap()
        .unwrap();
    mail::address_for(&site.server, &person, &profile).await.unwrap();
    mail::fetch_new(&site.server).await;
    let pack = PurchaseInput {
        applications: PackSize::Hundred,
    };
    let bought = api.start_purchase(pack).await.unwrap().purchase;
    assert_eq!(bought.status, PurchaseStatus::Pending);

    // All of Mary is written there, but for how she began.
    let mary = site.start("mary.major@example.com").await;
    let theirs = site.other_version(json!({
        "apiKey": jane.api_key,
        "payment": format!("pay_{}", bought.purchase_id),
        "mary": { "signInId": mary, "code": site.code() },
        "patch": patch(),
    }));
    let theirs = theirs.await;
    assert_eq!(theirs.applied, Vec::<String>::new(), "the migrations are the same");

    let mut read = site.read(&jane.api_key).await;
    assert_eq!(read, theirs.jane);
    assert_eq!(read["profile"]["details"]["city"], "Köln");
    assert_eq!(
        (
            &read["purchases"][0]["status"],
            &read["account"]["applicationsLeft"]["paid"]
        ),
        (&json!("paid"), &json!(100))
    );
    assert_eq!(read["inbox"]["messages"][0]["subject"], "Grüße[2J from Harborlight 🦅");
    let mut typed_here = read["profile"].take();
    let read = site.read(&theirs.api_key).await;
    assert_eq!(read, theirs.mary);
    assert_eq!(
        (&read["purchases"][0]["status"], &read["inbox"]["messages"][0]["isCode"]),
        (&json!("pending"), &json!(true))
    );
    // The same words were typed there and here.
    typed_here["details"]["email"] = "mary.major@example.com".into();
    assert_eq!(
        (&read["profile"]["details"], &read["profile"]["search"]),
        (&typed_here["details"], &typed_here["search"])
    );

    // And goes on here: she is paid for, and signed out. John began there.
    money::settle(&site.server, &format!("pay_{}", theirs.purchase_id))
        .await
        .unwrap();
    let mary = site.server.signed_in(&theirs.api_key).await.unwrap().unwrap();
    assert_eq!(mary.account().await.unwrap().applications_left.paid, 250);
    mary.revoke_key(&KeyId::from(KeyId::CURRENT)).await.unwrap();
    assert!(site.server.signed_in(&theirs.api_key).await.unwrap().is_none());
    let john = site.verify(theirs.sign_in_id).await;
    assert_eq!((john.email.as_str(), john.created), ("john.roe@example.com", true));
}
