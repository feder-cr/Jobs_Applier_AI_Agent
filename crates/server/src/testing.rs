//! For tests: a server with a Postgres database of its own, the service behind it invented, and the companies it writes
//! to on this computer.
//!
//! ```text
//! let test = TestServer::new().await;
//! let jane = test.signed_in("jane.doe@example.com").await;
//! jane.api.account().await
//! ```

use std::collections::HashMap;
use std::future::ready;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::Router;
use axum::body::Bytes;
use axum::response::{IntoResponse, Json, Response};
use contract::{ApiKey, File, PersonApi};
use http::{HeaderMap, Method, StatusCode, Uri};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use store::later::AtOnce;
use store::seal::random_secret;
use store::settings::Settings;
use store::testing::TestDatabase;
use store::{Db, PersonId};
use tokio::net::TcpListener;
use url::{Url, form_urlencoded};
use uuid::Uuid;

use crate::people::{Person, Scope, create_key, find_key};
use crate::service::twin::{Twin, TwinService};
use crate::service::{Answered, ApplicationIds, CatalogJobsQuery, Connections, Service, ServiceError};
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

    /// Someone who can apply: with details and a resume.
    pub async fn ready(&self, email: &str) -> SignedIn {
        let someone = self.signed_in(email).await;
        someone.get_ready().await;
        someone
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

impl SignedIn {
    /// With the invented Jane Doe's details and resume, the first time or again.
    pub async fn get_ready(&self) {
        let patch = json!({ "details": {
            "firstName": "Jane",
            "lastName": "Doe",
            "phone": "+1 312 555 0123",
            "country": "US",
            "postalCode": "60616",
        } });
        let patch = serde_json::from_value(patch).expect("this changes details");
        self.api.update_profile(patch).await.expect("these details fit");
        let resume = self.api.put_resume(invented_resume()).await;
        resume.expect("this is a resume");
    }
}

/// The invented Jane Doe's resume, as she would upload it.
pub fn invented_resume() -> File {
    let lines = [
        "Jane Doe",
        "jane.doe@example.com | +1 312 555 0123 | linkedin.com/in/jane-doe-example",
        "Experience",
        "Backend Engineer, Harborlight, Jan 2021 - Present",
        "- Built the booking service that 40 teams use every day.",
        "Software Developer, Paper Lantern, Jun 2017 - Dec 2020",
        "- Kept the print queue running through three moves.",
    ];
    File {
        bytes: pdf_saying(&lines),
        file_name: "Jane-Doe.pdf".into(),
    }
}

/// A PDF of one page with these lines on it.
pub fn pdf_saying(lines: &[&str]) -> Vec<u8> {
    let escaped = |line: &str| line.replace('\\', r"\\").replace('(', r"\(").replace(')', r"\)");
    let lines: String = lines
        .iter()
        .map(|line| format!("({}) Tj T*\n", escaped(line)))
        .collect();
    let page = format!("BT /F1 11 Tf 14 TL 60 740 Td {lines}ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
        &format!("<< /Length {} >>\nstream\n{page}\nendstream", page.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ];
    let (mut file, mut table) = (String::from("%PDF-1.4\n"), String::new());
    for (number, object) in (1..).zip(objects) {
        table += &format!("{:010} 00000 n \n", file.len());
        file += &format!("{number} 0 obj\n{object}\nendobj\n");
    }
    let start = file.len();
    file += &format!("xref\n0 6\n0000000000 65535 f \n{table}trailer\n<< /Size 6 /Root 1 0 R >>\n");
    file += &format!("startxref\n{start}\n%%EOF\n");
    file.into_bytes()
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

/// The twin of the service as the service is, over HTTP: for another program that asks it about the same people.
pub async fn over_http(twin: Arc<Twin>) -> Company {
    Company::new(move |request| answer_of(twin.clone(), request)).await
}

async fn answer_of(twin: Arc<Twin>, request: Request) -> Response {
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
    let person = person.and_then(|person| person.parse().ok()).map(PersonId);
    let path: Vec<_> = uri.path().split('/').skip(2).collect();
    if path == ["inbox", "messages"] {
        let query = form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes());
        let cursor = query
            .into_owned()
            .find_map(|(name, value)| (name == "cursor").then_some(value));
        let page = Connections::mail(&*twin, cursor.as_deref()).await;
        return said(page.map(|page| {
            let messages: Vec<_> = page.messages.into_iter().map(|(_, message)| message).collect();
            json!({ "messages": messages, "nextCursor": page.next_cursor, "hasMore": page.has_more })
        }));
    }
    let service = twin.member(person.expect("a call says who it is for"));
    match (method, &path[..]) {
        (Method::GET, ["catalog", "jobs"]) => {
            let query = query_of(uri.query().unwrap_or_default());
            said(service.search_jobs(&query).await)
        }
        (Method::GET, ["catalog", "jobs", listing]) => said(service.job(&(*listing).into()).await),
        (Method::POST, ["applications"]) => {
            for only_there in ["externalUserId", "mailSource"] {
                body.as_object_mut().and_then(|body| body.remove(only_there));
            }
            let id = |name: &str| headers.get(name).and_then(|id| id.to_str().ok()?.parse().ok());
            let ids = ApplicationIds {
                idempotency_key: id("idempotency-key").expect("it says which application this is"),
                request_id: id("x-request-id").expect("it says which call this is"),
            };
            said(service.apply(&read(body), ids).await)
        }
        (Method::GET, ["applications", id]) => said(service.application(id).await),
        (Method::POST, ["applications", id, "answers"]) => said(service.answer(id, read(body["answers"].take())).await),
        (Method::POST, ["applications", id, "review"]) => said(service.review(id, &read(body)).await),
        (Method::DELETE, ["users", _]) => match service.delete_member().await {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(error) => said::<()>(Err(error)),
        },
        (Method::POST, ["users", _, "inbox"]) => {
            let name = |of: &str| body[of].as_str().unwrap_or_default().to_owned();
            let address = service.create_inbox(&name("firstName"), &name("lastName")).await;
            said(address.map(|address| json!({ "address": address })))
        }
        (Method::GET, ["inbox", "messages", id]) => {
            let letter = service.message(&(*id).into()).await;
            said(letter.map(|letter| {
                let mut detail = json!(letter.message);
                detail["cc"] = json!([]);
                detail["replyTo"] = Value::Null;
                detail["text"] = json!(letter.text);
                detail["html"] = json!(letter.html);
                detail
            }))
        }
        other => panic!("nobody answers {other:?}"),
    }
}

fn read<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("the other program sends what the service takes")
}

fn said<T: Serialize>(answer: Answered<T>) -> Response {
    match answer {
        Ok(value) => Json(value).into_response(),
        Err(ServiceError::Refused(refusal)) => {
            let status = StatusCode::from_u16(refusal.status).expect("a test refuses with a status");
            let body = json!({ "code": refusal.code, "missingFields": refusal.missing_fields, "message": "No." });
            (status, Json(body)).into_response()
        }
        // No answer: as when something on the way gave up on it.
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}

fn query_of(query: &str) -> CatalogJobsQuery {
    /// Numbers and flags are written like texts in an address.
    fn read<T: DeserializeOwned>(value: &str) -> T {
        let as_text = serde_json::from_value(value.into());
        as_text.unwrap_or_else(|_| serde_json::from_str(value).expect("the other program asks for what there is"))
    }
    let given: HashMap<String, String> = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    let given = |name: &str| given.get(name).map(String::as_str);
    CatalogJobsQuery {
        q: given("q").map(Into::into),
        sort: given("sort").map(read),
        role_family: given("roleFamily").map(read),
        job_type: given("jobType").map(read),
        employment_type: given("employmentType").map(read),
        country: given("country").map(Into::into),
        state: given("state").map(Into::into),
        city: given("city").map(Into::into),
        workplace_type: given("workplaceType").map(read),
        posted_within_days: given("postedWithinDays").map(read),
        salary_min: given("salaryMin").map(read),
        salary_currency: given("salaryCurrency").map(Into::into),
        salary_period: given("salaryPeriod").map(read),
        employer_h1b: given("employerH1b").map(read),
        exclude_clearance: given("excludeClearance").map(read),
        exclude_citizen_only: given("excludeCitizenOnly").map(read),
        company_name: given("companyName").map(Into::into),
        can_apply: given("canApply").map(read),
        cursor: given("cursor").map(Into::into),
        limit: given("limit").map(read),
        ..Default::default()
    }
}
