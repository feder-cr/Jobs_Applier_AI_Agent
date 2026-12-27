//! For tests: a server with a Postgres database of its own, the service behind it invented, and the companies it writes
//! to on this computer.
//!
//! ```ignore
//! let test = TestServer::new().await;
//! let jane = test.signed_in("jane.doe@example.com").await;
//! jane.api.account().await
//! ```

use std::future::ready;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::Router;
use axum::body::Bytes;
use axum::response::{IntoResponse, Json, Response};
use contract::ApiKey;
use http::{HeaderMap, Method, StatusCode, Uri};
use serde_json::{Value, json};
use store::later::AtOnce;
use store::seal::random_secret;
use store::settings::Settings;
use store::testing::TestDatabase;
use store::{Db, PersonId};
use tokio::net::TcpListener;
use url::Url;
use uuid::Uuid;

use crate::people::{Person, Scope, create_key, find_key};
use crate::service::twin::{Twin, TwinService};
use crate::{Me, Server, outside};

pub struct TestServer {
    pub server: Server,
    pub twin: Arc<Twin>,
    /// What runs once an answer is out. Wait for it with `idle`.
    pub later: AtOnce,
    pub outbox: Outbox,
    /// Dropped last, when nobody asks it anything any more.
    pub database: TestDatabase,
}

/// Someone who signed in a moment ago and has done nothing yet.
pub struct SignedIn {
    pub person: Person,
    pub api: Me,
    pub api_key: ApiKey,
    /// What the service does for them.
    pub service: Arc<TwinService>,
}

impl TestServer {
    pub async fn new() -> Self {
        Self::with(|_| {}).await
    }

    /// With other settings than the invented ones.
    pub async fn with(change: impl FnOnce(&mut Settings)) -> Self {
        let database = TestDatabase::new().await;
        let outbox = Outbox::new().await;
        let secret = random_secret();
        let find = |name: &str| {
            let value = match name {
                "DATABASE_URL" => database.address(),
                "AIHAWK_SECRET" => secret.clone(),
                "TSENTA_API_KEY" => "sk_test_aihawk".into(),
                "TSENTA_API_URL" => "https://service.example.com/v1".into(),
                "SITE_URL" => "https://aihawk.example.com".into(),
                "CRON_SECRET" => "a-secret-for-the-tests".into(),
                "LOGOS_CLIENT_ID" => "logos_test".into(),
                "EMAIL_API_URL" => outbox.company.url.to_string(),
                "EMAIL_API_KEY" => "re_test".into(),
                "EMAIL_FROM" => "AIHawk <code@aihawk.example.com>".into(),
                _ => return None,
            };
            Some(value)
        };
        let mut settings = Settings::read(find, false).expect("these settings are right");
        change(&mut settings);
        let (twin, later) = (Arc::new(Twin::default()), AtOnce::default());
        let server = Server {
            settings: Arc::new(settings),
            db: Db::new(database.options()),
            outside: outside::client().expect("a client is made of what is in the program"),
            service: twin.clone(),
            later: Arc::new(later.clone()),
        };
        Self {
            server,
            twin,
            later,
            outbox,
            database,
        }
    }

    /// Changes what is stored.
    pub async fn run(&self, sql: &'static str) {
        let done = sqlx::raw_sql(sql).execute(&self.server.db).await;
        done.expect("the SQL of a test is right");
    }

    /// Looks at one value that is stored.
    pub async fn one<T>(&self, sql: &'static str) -> T
    where
        T: for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Unpin,
    {
        let found = sqlx::query_scalar(sql).fetch_one(&self.server.db).await;
        found.expect("the SQL of a test finds something")
    }

    pub async fn signed_in(&self, email: &str) -> SignedIn {
        let id = PersonId(Uuid::new_v4());
        // The mailbox is made up, so that each test can have more than one Jane.
        sqlx::query("INSERT INTO people (id, email, mailbox, terms_version) VALUES ($1, $2, $1::text, 'test')")
            .bind(id)
            .bind(email)
            .execute(&self.server.db)
            .await
            .expect("anyone can be written down");
        self.on_another_device(id).await
    }

    /// Someone who is in the database already, on one more device.
    pub async fn on_another_device(&self, id: PersonId) -> SignedIn {
        let key = create_key(&self.server.db, id, "A test", Scope::Person).await;
        let api_key = key.expect("whoever is there can have a key").api_key;
        let person = find_key(&self.server, &api_key, Scope::Person).await;
        let person = person.expect("Postgres answers").expect("the key was made just now");
        SignedIn {
            api: self.server.api_for(person.clone()),
            service: self.twin.member(id),
            person,
            api_key,
        }
    }
}

/// A company out in the world: it answers as the test says, and remembers what it was asked.
pub struct Company {
    pub url: Url,
    heard: Kept<Request>,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub method: Method,
    pub uri: Uri,
    pub headers: HeaderMap,
    /// Null when it had none.
    pub body: Value,
}

type Kept<T> = Arc<Mutex<Vec<T>>>;

fn lock<T>(kept: &Mutex<T>) -> MutexGuard<'_, T> {
    kept.lock().expect("nothing panics while it holds this")
}

impl Company {
    pub async fn new<Answer>(answer: impl Fn(Request) -> Answer + Clone + Send + Sync + 'static) -> Self
    where
        Answer: Future<Output = Response> + Send + 'static,
    {
        let heard = Kept::default();
        let kept = heard.clone();
        let hear = move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
            let request = Request {
                method,
                uri,
                headers,
                body: serde_json::from_slice(&body).unwrap_or_default(),
            };
            lock(&kept).push(request.clone());
            answer(request)
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port is free");
        let address = listener.local_addr().expect("it has an address");
        tokio::spawn(async { axum::serve(listener, Router::new().fallback(hear)).await });
        let url = format!("http://{address}").parse().expect("this is an address");
        Self { url, heard }
    }

    pub fn heard(&self) -> Vec<Request> {
        lock(&self.heard).clone()
    }
}

/// The emails of a test, in the order they were sent.
pub struct Outbox {
    company: Company,
    sent: Kept<Sent>,
    mishaps: Kept<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub key: String,
}

impl Outbox {
    async fn new() -> Self {
        let (sent, mishaps) = (Kept::<Sent>::default(), Kept::<u16>::default());
        let (arrived, waiting) = (sent.clone(), mishaps.clone());
        let company = Company::new(move |Request { headers, body, .. }| {
            let mishap = lock(&waiting).pop();
            if mishap.is_none() {
                let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
                lock(&arrived).push(Sent {
                    to: text(&body["to"][0]),
                    subject: text(&body["subject"]),
                    text: text(&body["text"]),
                    key: headers["idempotency-key"].to_str().unwrap_or_default().to_owned(),
                });
            }
            let status = mishap.and_then(|status| StatusCode::from_u16(status).ok());
            let answer = (status.unwrap_or_default(), Json(json!({ "name": "refused" })));
            ready(answer.into_response())
        });
        Self {
            company: company.await,
            sent,
            mishaps,
        }
    }

    pub fn sent(&self) -> Vec<Sent> {
        lock(&self.sent).clone()
    }

    /// So many next ones are answered with this status, and do not arrive.
    pub fn refuse(&self, times: usize, status: u16) {
        lock(&self.mishaps).extend(std::iter::repeat_n(status, times));
    }
}
