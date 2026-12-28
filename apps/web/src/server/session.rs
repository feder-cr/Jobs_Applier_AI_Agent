//! Who is asking: the browser's own AIHawk key, in a cookie that no script and no other site can read.
use super::Site;
use super::headers::background_of;
use super::host::Background;
use super::others::Typed;
use crate::data::Refusal;
use axum::extract::Request;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue};
use contract::{ApiError, ApiKey, PersonApi, PublicApi, Reply, Visitor};
use dioxus::fullstack::FullstackContext;
use rules::look::{DARK_COOKIE, DARK_LASTS, is_dark};
use server::people::{Person, Scope, find_key};
use server::{Server, told};
use std::sync::Arc;
use store::limits::visitor_of;
use tokio::sync::OnceCell;

/// `__Host-` makes the browser refuse it from another domain or without HTTPS.
const SESSION_COOKIE: &str = "__Host-aihawk";
const SESSION_LASTS: i64 = 180 * 24 * 60 * 60;

type Someone = Option<Arc<dyn PersonApi>>;

/// One request of a browser.
#[derive(Clone)]
pub struct Session(Arc<Asking>);

struct Asking {
    api: Arc<dyn PublicApi>,
    server: Option<Server>,
    background: Background,
    visitor: Visitor,
    key: Option<ApiKey>,
    wants_dark: bool,
    /// Asked once for each request, however many parts of the page need it.
    person: OnceCell<Reply<Someone>>,
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let lines = headers.get_all(COOKIE).iter().filter_map(|line| line.to_str().ok());
    let mut pairs = lines
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='));
    pairs.find(|(one, _)| *one == name).map(|(_, value)| value)
}

impl Session {
    pub fn of(site: &Site, request: &Request) -> Self {
        let headers = request.headers();
        let key = cookie(headers, SESSION_COOKIE).filter(|key| !key.is_empty());
        Self(Arc::new(Asking {
            api: site.api.clone(),
            server: site.server.clone(),
            background: background_of(site, request),
            visitor: visitor_of(headers),
            key: key.map(ApiKey::new),
            wants_dark: is_dark(cookie(headers, DARK_COOKIE), key.is_some()),
            person: OnceCell::new(),
        }))
    }

    /// Of the page that is being drawn, or of the server function that is being answered.
    fn current() -> Reply<Self> {
        let session = FullstackContext::current().and_then(|context| context.extension());
        session.ok_or_else(unavailable)
    }

    pub fn api(&self) -> &dyn PublicApi {
        &*self.0.api
    }

    pub fn visitor(&self) -> &Visitor {
        &self.0.visitor
    }

    /// Who is signed in, if anyone is.
    pub async fn someone(&self) -> Reply<Someone> {
        let Some(key) = &self.0.key else { return Ok(None) };
        let person = self.0.person.get_or_init(|| self.0.api.signed_in(key));
        person.await.clone()
    }

    pub async fn person(&self) -> Reply<Arc<dyn PersonApi>> {
        self.someone().await?.ok_or_else(signed_out)
    }

    /// What no trait of the contract has, because no app does it: linking a computer and letting an app in. The invented
    /// site has neither, and there this is a 404.
    pub fn server(&self) -> Reply<&Server> {
        let nothing = || ApiError::new(404, "not_found", "There is nothing at this address.");
        self.0.server.as_ref().ok_or_else(nothing)
    }

    /// Who is signed in, as the functions of the server take them.
    pub async fn person_here(&self) -> Reply<Person> {
        let server = self.server()?;
        self.person().await?;
        let found = match &self.0.key {
            Some(key) => told(
                "signed_in",
                find_key(server, key, Scope::Person).await.map_err(Into::into),
            )?,
            None => None,
        };
        found.ok_or_else(signed_out)
    }

    /// The key may be one that was signed out from elsewhere, so that it is there is not enough.
    pub async fn is_dark(&self) -> bool {
        self.0.wants_dark && self.someone().await.is_ok_and(|person| person.is_some())
    }
}

fn signed_out() -> ApiError {
    ApiError::new(401, "signed_out", "You are signed out. Sign in and try again.")
}

fn unavailable() -> ApiError {
    ApiError::new(
        503,
        "unavailable",
        "AIHawk cannot do this right now. Try again in a minute.",
    )
}

/// What a server function does, on the runtime where the server's connections are.
pub async fn call<T, Work>(work: impl FnOnce(Session) -> Work) -> Result<T, Refusal>
where
    T: Send + 'static,
    Work: Future<Output = Reply<T>> + Send + 'static,
{
    let session = Session::current()?;
    let background = session.0.background.clone();
    // Where it panicked is in the log.
    let answer = background
        .answer(work(session))
        .await
        .unwrap_or_else(|| Err(unavailable()));
    Ok(answer?)
}

/// What a page sent, held to the limits of the contract.
pub fn fit<T: garde::Validate<Context = ()>>(input: T) -> Reply<T> {
    let fits = input.validate().is_ok();
    fits.then_some(input).ok_or_else(invalid)
}

pub fn invalid() -> ApiError {
    let words = "Something in this form is not right. Check it and try again.";
    ApiError::new(400, "invalid", words)
}

/// Whether the page that is being drawn is dark. The layer around it has asked who it is for.
pub fn draws_dark() -> bool {
    Session::current().is_ok_and(|session| {
        let person = session.0.person.get();
        session.0.wants_dark && person.is_some_and(|person| matches!(person, Ok(Some(_))))
    })
}

/// The address that the form to sign in brought, sent without the program.
pub fn given_email() -> Option<String> {
    let typed: Typed = FullstackContext::current()?.extension()?;
    Some(typed.email.trim().to_owned())
}

fn set(name: &str, value: &str, lasts: i64) {
    let cookie = format!("{name}={value}; Path=/; Max-Age={lasts}; HttpOnly; Secure; SameSite=Lax");
    if let (Some(context), Ok(cookie)) = (FullstackContext::current(), HeaderValue::from_str(&cookie)) {
        context.add_response_header(SET_COOKIE, cookie);
    }
}

pub fn keep_key(key: &ApiKey) {
    set(SESSION_COOKIE, key.secret(), SESSION_LASTS);
}

pub fn forget_key() {
    set(SESSION_COOKIE, "", 0);
}

/// For this browser alone.
pub fn keep_dark(on: bool) {
    if on {
        set(DARK_COOKIE, "1", DARK_LASTS)
    } else {
        set(DARK_COOKIE, "", 0)
    }
}
