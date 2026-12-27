//! The tools of `/mcp`, for Claude, ChatGPT and any other app a person let in. Every message is answered for itself and
//! knows nothing of the one before it, so any server can answer.
//!
//! This speaks the protocol by itself: with one answer to one message and no streams it is short, and the apps get to
//! the letter what they have always got from here.

mod agent;
mod applications;
mod check;
mod jobs;
mod person;
mod protocol;
mod schema;
mod tools;
mod words;

use contract::ApiError;
use http::header::{self, HeaderMap, HeaderValue};
use http::{Method, Request, Response, StatusCode};
use serde_json::{Value, json};
use store::limits::{CountError, Limit, count_against};

use super::door::{LONGEST_MESSAGE, says};
use super::oauth::{SCOPE, find_agent, resource_metadata_url};
use crate::{Result, Server};
use agent::Agent;

pub(super) async fn answer(server: &Server, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>> {
    let token = bearer(request.headers());
    let person = match token {
        Some(token) => find_agent(server, token).await?,
        None => None,
    };
    let Some(person) = person else {
        return Ok(signed_out(server, token.is_some()));
    };
    if request.method() != Method::POST {
        // There is no stream to listen to and no session to end: every answer comes with its question.
        let mut response = not_answered(StatusCode::METHOD_NOT_ALLOWED, -32000, "Send a POST.");
        let known = HeaderValue::from_static("POST, OPTIONS");
        response.headers_mut().insert(header::ALLOW, known);
        return Ok(response);
    }
    match count_against(&server.db, Limit::Person, person.id).await {
        Err(CountError::Over(refusal)) => return Ok(over(&refusal)),
        counted => counted?,
    }
    if request.body().len() > LONGEST_MESSAGE {
        let words = too_large().message;
        return Ok(not_answered(StatusCode::PAYLOAD_TOO_LARGE, -32000, &words));
    }
    let Ok(message) = serde_json::from_str::<Value>(&String::from_utf8_lossy(request.body())) else {
        return Ok(not_answered(StatusCode::BAD_REQUEST, -32700, "This is not JSON."));
    };
    // The protocol dropped lists of messages in 2025-06-18. One would carry many calls past the count above.
    if message.is_array() {
        let words = "Send one message at a time.";
        return Ok(not_answered(StatusCode::BAD_REQUEST, -32600, words));
    }
    let agent = Agent::new(server, person);
    Ok(protocol::answer(&agent, request.headers(), message).await)
}

pub(super) fn too_large() -> ApiError {
    ApiError::new(413, "too_large", "This is too large to send.")
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = headers.get(header::AUTHORIZATION)?.to_str().ok()?.split_once(' ')?;
    let token = token.trim_start_matches(' ');
    let is_one = !token.is_empty() && !token.contains(char::is_whitespace);
    (scheme.eq_ignore_ascii_case("bearer") && is_one).then_some(token)
}

/// What makes an app start signing in: where to read who lets it in, and what to ask for.
fn signed_out(server: &Server, had_token: bool) -> Response<Vec<u8>> {
    let ended = r#"error="invalid_token", error_description="This sign-in has ended.", "#;
    let challenge = format!(
        r#"Bearer {}resource_metadata="{}", scope="{SCOPE}""#,
        if had_token { ended } else { "" },
        resource_metadata_url(server),
    );
    let words = "Sign in to AIHawk to use its tools.";
    let mut response = not_answered(StatusCode::UNAUTHORIZED, -32001, words);
    let challenge = HeaderValue::from_str(&challenge).expect("the address of the site is ASCII");
    response.headers_mut().insert(header::WWW_AUTHENTICATE, challenge);
    response
}

fn over(refusal: &ApiError) -> Response<Vec<u8>> {
    let mut response = not_answered(StatusCode::TOO_MANY_REQUESTS, -32000, &refusal.message);
    if let Some(seconds) = refusal.extra.retry_after_seconds {
        response.headers_mut().insert(header::RETRY_AFTER, seconds.into());
    }
    response
}

fn not_answered(status: StatusCode, code: i32, message: &str) -> Response<Vec<u8>> {
    let error = json!({ "code": code, "message": message });
    says(status, &json!({ "jsonrpc": "2.0", "id": null, "error": error }))
}

#[cfg(test)]
mod tests;
