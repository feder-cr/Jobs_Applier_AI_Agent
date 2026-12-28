//! The addresses an app calls by itself. Some apps run in a browser, on a site of their own, so any site may read the
//! answers: nothing here looks at a cookie, and a request is worth only what it carries.

use http::header::{self, HeaderName, HeaderValue};
use http::{Method, Request, Response, StatusCode};
use serde::Serialize;
use serde_json::{Value, json};
use store::log::log_failure;

use super::mcp;
use super::oauth::{OAuthError, authorization_server, exchange, protected_resource, register};
use crate::{Error, Result, Server};

pub const ADDRESSES: [&str; 6] = [
    "/mcp",
    "/oauth/register",
    "/oauth/token",
    "/.well-known/oauth-authorization-server",
    // Some apps look only one level up from where RFC 9728 puts it.
    "/.well-known/oauth-protected-resource",
    "/.well-known/oauth-protected-resource/mcp",
];

/// The longest message to `/mcp`, in bytes.
pub const LONGEST_MESSAGE: usize = 512 * 1024;
/// The longest form, or registration.
const LONGEST_FORM: usize = 16 * 1024;

const ANY_SITE: [(HeaderName, HeaderValue); 5] = [
    (header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*")),
    (
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    ),
    (
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Authorization, Content-Type, Accept, Mcp-Protocol-Version, Mcp-Session-Id, Mcp-Method, Mcp-Name, Last-Event-ID",
        ),
    ),
    (
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("WWW-Authenticate, Retry-After"),
    ),
    (header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("86400")),
];

/// The answer to a request at one of the [`ADDRESSES`], whoever sent it. Whoever reads the request can stop one byte
/// after [`LONGEST_MESSAGE`]: more is refused, whatever it says.
pub async fn answer(server: &Server, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    if request.method() == Method::OPTIONS {
        return for_any_site(empty(StatusCode::NO_CONTENT));
    }
    let (method, path) = (request.method().clone(), request.uri().path().to_owned());
    let Some(answer) = answer_at(server, &path, request).await else {
        return empty(StatusCode::METHOD_NOT_ALLOWED);
    };
    let mut response = for_any_site(answer.unwrap_or_else(|error| refusal(error, &method, &path)));
    let kept = response.headers_mut().entry(header::CACHE_CONTROL);
    kept.or_insert(HeaderValue::from_static("no-store"));
    response
}

/// None when nobody answers this method there.
async fn answer_at(
    server: &Server,
    path: &str,
    request: Request<Vec<u8>>,
) -> Option<Result<Response<Vec<u8>>, OAuthError>> {
    let method = request.method();
    let (reads, posts) = (matches!(*method, Method::GET | Method::HEAD), *method == Method::POST);
    Some(match path {
        "/mcp" if reads || posts || *method == Method::DELETE => mcp::answer(server, request).await.map_err(Into::into),
        "/oauth/register" if posts => registered(server, request.body()),
        "/oauth/token" if posts => match short(request.body()) {
            Ok(form) => exchange(server, &form)
                .await
                .map(|tokens| says(StatusCode::OK, &tokens)),
            Err(error) => Err(error),
        },
        "/.well-known/oauth-authorization-server" if reads => Ok(metadata(&authorization_server(server))),
        "/.well-known/oauth-protected-resource" | "/.well-known/oauth-protected-resource/mcp" if reads => {
            Ok(metadata(&protected_resource(server)))
        }
        _ => return None,
    })
}

fn registered(server: &Server, body: &[u8]) -> Result<Response<Vec<u8>>, OAuthError> {
    let input: Value = serde_json::from_str(&short(body)?)
        .map_err(|_| OAuthError::refused("invalid_client_metadata", "This request is not JSON."))?;
    Ok(says(StatusCode::CREATED, &register(server, &input)?))
}

fn short(body: &[u8]) -> Result<String, OAuthError> {
    if body.len() > LONGEST_FORM {
        return Err(Error::from(mcp::too_large()).into());
    }
    Ok(String::from_utf8_lossy(body).into_owned())
}

/// Metadata is the same for everyone and changes only with a new version of this server.
fn metadata(says_what: &Value) -> Response<Vec<u8>> {
    let mut response = says(StatusCode::OK, says_what);
    let an_hour = HeaderValue::from_static("public, max-age=3600");
    response.headers_mut().insert(header::CACHE_CONTROL, an_hour);
    response
}

fn refusal(error: OAuthError, method: &Method, path: &str) -> Response<Vec<u8>> {
    let refused = |status, code: &str, words: &str| says(status, &json!({ "error": code, "error_description": words }));
    match error {
        OAuthError::Refused { code, message } => refused(StatusCode::BAD_REQUEST, code, &message),
        OAuthError::Other(Error::Refused(refusal)) if refusal.status < 500 => {
            let status = StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::BAD_REQUEST);
            refused(status, "invalid_request", &refusal.message)
        }
        OAuthError::Other(error) => {
            log_failure(
                "request_failed",
                &error,
                json!({ "method": method.as_str(), "path": path }),
            );
            let words = "AIHawk cannot do this right now. Try again in a minute.";
            refused(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable", words)
        }
    }
}

pub(super) fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

pub(super) fn says(status: StatusCode, body: &impl Serialize) -> Response<Vec<u8>> {
    let mut response = empty(status);
    *response.body_mut() = serde_json::to_vec(body).expect("what is said here has texts for names");
    let json = HeaderValue::from_static("application/json");
    response.headers_mut().insert(header::CONTENT_TYPE, json);
    response
}

fn for_any_site(mut response: Response<Vec<u8>>) -> Response<Vec<u8>> {
    response.headers_mut().extend(ANY_SITE);
    response
}
