//! The door to the API: how a call is made, what is tried again and what never is, and what a refusal says.

use crate::calls::{Body, Call};
use crate::plain::{clean, read_json};
use contract::{ApiError, ApiKey};
use reqwest::{Response, header};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::error::Error;
use std::io;
use std::marker::PhantomData;
use std::time::Duration;

/// How long to wait before each new try when the site says nothing about it.
const PAUSES: [Duration; 3] = [
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
];
/// A site that asks to wait longer than this is not waited for: the person is told instead.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

const UNREACHABLE: &str = "Cannot reach AIHawk. Check your internet connection and try again.";
const UNTRUSTED: &str = "The connection to AIHawk is not trusted. Check this computer's date and time. On a company network, ask whoever runs it.";
const UNAVAILABLE: &str = "AIHawk has a problem on its side. Try again in a few minutes.";
const TOO_NEW: &str = "AIHawk answered in a way this program does not know yet. Bring it up to date and try again.";
const DRY_RUN: &str = "This is a dry run: nothing was sent.";

/// The person's key goes with every call: never in the clear over a network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("this is not an https address, or an http one on this computer")]
pub struct NotSafe;

/// A call that did not give what was asked. [`ApiError`] is the same for whoever goes through the traits; here is also what
/// only a program at the end of the line needs.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct Refusal {
    /// 0 when no answer came.
    pub status: u16,
    pub code: String,
    pub message: String,
    /// What else the site said, as it said it. In a box, because a refusal is carried through every call and is seldom there.
    pub extra: Box<Map<String, Value>>,
    /// How long the site asks to be left alone.
    pub wait: Option<Duration>,
}

impl Refusal {
    pub fn new(status: u16, code: &str, message: &str) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            extra: Box::default(),
            wait: None,
        }
    }

    /// Whether it is not known what came of the call: it may have been done.
    pub fn is_unanswered(&self) -> bool {
        self.code == "unreachable" || self.status >= 500
    }

    fn unreachable(error: &reqwest::Error) -> Self {
        let words = if is_untrusted(error) { UNTRUSTED } else { UNREACHABLE };
        Self::new(0, "unreachable", words)
    }

    fn from_answer(status: u16, body: &[u8]) -> Self {
        let mut body = read_json(body).unwrap_or_default();
        clean(&mut body);
        let Value::Object(mut extra) = body else {
            return Self::new(status, "unavailable", UNAVAILABLE);
        };
        let mut take = |name| match extra.shift_remove(name) {
            Some(Value::String(text)) => text,
            _ => String::new(),
        };
        let (code, message) = (take("code"), take("message"));
        if message.is_empty() {
            // Not AIHawk's words: another server's page on the way, or an outage.
            return Self::new(status, "unavailable", UNAVAILABLE);
        }
        let code = if code.is_empty() { "unavailable" } else { &code };
        Self {
            extra: Box::new(extra),
            ..Self::new(status, code, &message)
        }
    }
}

impl From<Refusal> for ApiError {
    fn from(refusal: Refusal) -> Self {
        let mut body = Value::Object(*refusal.extra);
        body["code"] = json!(refusal.code);
        body["message"] = json!(refusal.message);
        Self::from_body(refusal.status, &body)
            .unwrap_or_else(|| Self::new(refusal.status, refusal.code, refusal.message))
    }
}

/// Whether the other side's certificate was refused, which is what a clock that is far off looks like.
fn is_untrusted(error: &reqwest::Error) -> bool {
    let mut next: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(error) = next {
        if let Some(rustls::Error::InvalidCertificate(_)) = error.downcast_ref() {
            return true;
        }
        // An io::Error gives the source of what it carries, and never the thing itself.
        let carried = error.downcast_ref::<io::Error>().and_then(io::Error::get_ref);
        next = carried.map(|error| error as _).or_else(|| error.source());
    }
    false
}

/// What came back, as it came: a field that is new to this program is still in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer<T> {
    pub json: Value,
    kind: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned> Answer<T> {
    pub fn read(&self) -> Result<T, Refusal> {
        T::deserialize(&self.json).map_err(|_| Refusal::new(200, "update_needed", TOO_NEW))
    }
}

/// The API at one address, for one person by their key, or for anyone.
#[derive(Clone)]
pub struct Door {
    http: reqwest::Client,
    base: String,
    key: Option<ApiKey>,
    is_trial: bool,
}

impl Door {
    /// `base` is the address up to `/api/v1`.
    pub fn new(http: reqwest::Client, base: &str) -> Result<Self, NotSafe> {
        let base = base.trim_end_matches('/');
        let address = url::Url::parse(base).map_err(|_| NotSafe)?;
        let is_here = matches!(address.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        match address.scheme() {
            "https" => {}
            "http" if is_here => {}
            _ => return Err(NotSafe),
        }
        Ok(Self {
            http,
            base: base.into(),
            key: None,
            is_trial: false,
        })
    }

    pub fn with_key(self, key: ApiKey) -> Self {
        Self { key: Some(key), ..self }
    }

    /// From here on everything can be looked at, and nothing goes to an employer and nothing is bought.
    pub fn as_a_trial(self) -> Self {
        Self { is_trial: true, ..self }
    }

    /// The website the API belongs to.
    pub fn site(&self) -> &str {
        self.base.strip_suffix("/api/v1").unwrap_or(&self.base)
    }

    pub async fn ask<T>(&self, call: &Call<T>) -> Result<Answer<T>, Refusal> {
        let (status, body) = self.answered(call).await?;
        let mut json = if body.is_empty() {
            Value::Null
        } else {
            // A hotel's sign-in page answers 200 to everything.
            read_json(&body).ok_or_else(|| Refusal::new(status, "unavailable", UNAVAILABLE))?
        };
        clean(&mut json);
        Ok(Answer {
            json,
            kind: PhantomData,
        })
    }

    pub async fn read<T: DeserializeOwned>(&self, call: &Call<T>) -> Result<T, Refusal> {
        self.ask(call).await?.read()
    }

    /// A file, byte for byte.
    pub async fn file(&self, call: &Call<Vec<u8>>) -> Result<Vec<u8>, Refusal> {
        Ok(self.answered(call).await?.1)
    }

    /// A call that done twice is the same as done once is tried again when no answer came, when the site has a problem and
    /// when it asks to slow down. Any other is made once: whether it was done is then for the caller to find out.
    async fn answered<T>(&self, call: &Call<T>) -> Result<(u16, Vec<u8>), Refusal> {
        if self.is_trial && call.commits {
            return Err(Refusal::new(0, "dry_run", DRY_RUN));
        }
        let mut pauses = PAUSES.iter().take(if call.is_repeatable { PAUSES.len() } else { 0 });
        loop {
            let refusal = match self.once(call).await {
                Err(refusal) if refusal.is_unanswered() || refusal.status == 429 => refusal,
                done => return done,
            };
            let wait = refusal.wait.unwrap_or_default();
            match pauses.next() {
                Some(pause) if wait <= LONGEST_WAIT => tokio::time::sleep(refusal.wait.unwrap_or(*pause)).await,
                _ => return Err(refusal),
            }
        }
    }

    async fn once<T>(&self, call: &Call<T>) -> Result<(u16, Vec<u8>), Refusal> {
        let answer = self.sent(call).await.map_err(|error| Refusal::unreachable(&error))?;
        let status = answer.status();
        let wait = answer.headers().get(header::RETRY_AFTER).and_then(seconds);
        let body = answer.bytes().await.map_err(|error| Refusal::unreachable(&error))?;
        if status.is_success() {
            return Ok((status.as_u16(), body.into()));
        }
        Err(Refusal {
            wait,
            ..Refusal::from_answer(status.as_u16(), &body)
        })
    }

    async fn sent<T>(&self, call: &Call<T>) -> reqwest::Result<Response> {
        let mut request = self
            .http
            .request(call.method.clone(), format!("{}{}", self.base, call.path))
            .timeout(call.patience);
        if !call.query.is_empty() {
            request = request.query(&call.query);
        }
        if let Some(key) = &self.key {
            request = request.bearer_auth(key.secret());
        }
        match &call.body {
            Body::Nothing => request,
            Body::Json(json) => request.json(json),
            Body::Pdf { bytes, name } => request
                .header(header::CONTENT_TYPE, "application/pdf")
                .header("x-file-name", name)
                .body(bytes.clone()),
        }
        .send()
        .await
    }
}

fn seconds(header: &header::HeaderValue) -> Option<Duration> {
    let seconds: f64 = header.to_str().ok()?.trim().parse().ok()?;
    Some(Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::MAX))
}
