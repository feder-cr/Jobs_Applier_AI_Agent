//! How a program hears that something did not go.
use super::WAITS;
use crate::server::Site;
use crate::server::headers::background_of;
use axum::extract::{OriginalUri, Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use contract::{ApiError, Extra, Misfit};
use futures_util::FutureExt;
use serde_json::json;
use std::panic::AssertUnwindSafe;
use store::log::{Facts, Failure, facts, log_failure};

/// A refusal on its way out, as JSON with its status.
#[derive(Debug)]
pub struct Refused(pub ApiError);

impl From<ApiError> for Refused {
    fn from(refusal: ApiError) -> Self {
        Self(refusal)
    }
}

impl From<Misfit> for Refused {
    fn from(misfit: Misfit) -> Self {
        Self(misfit.into())
    }
}

struct Panicked;

impl Failure for Panicked {
    fn facts(&self) -> Facts {
        facts([("error", Some("panic".into()))])
    }
}

/// Anything nobody expected is a 503 with an id, and what there is to know of it stays in the log. The path has ids at
/// most. The query can hold what someone searched for, so it stays out.
///
/// Whatever was asked for is done to its end, also when whoever asked has left: half a change is worse than none.
pub async fn unexpected(
    State(site): State<Site>,
    // The request itself has lost its `/api` on the way here.
    OriginalUri(address): OriginalUri,
    request: Request,
    next: Next,
) -> Response {
    let (method, path) = (request.method().to_string(), address.path().to_owned());
    let background = background_of(&site, &request);
    let answer = next.run(request);
    let answer = if path == WAITS {
        AssertUnwindSafe(answer).catch_unwind().await.ok()
    } else {
        background.answer(answer).await
    };
    answer.unwrap_or_else(|| {
        let id = log_failure("request_failed", &Panicked, json!({ "method": method, "path": path }));
        let words = "AIHawk cannot do this right now. Try again in a minute.";
        let refusal = ApiError::new(503, "unavailable", words).with(Extra {
            error_id: Some(id.to_string()),
            ..Extra::default()
        });
        Refused(refusal).into_response()
    })
}
