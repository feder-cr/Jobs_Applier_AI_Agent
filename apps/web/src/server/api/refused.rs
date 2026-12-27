//! How a program hears that something did not go.
use axum::extract::Request;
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
pub async fn unexpected(request: Request, next: Next) -> Response {
    let (method, path) = (request.method().to_string(), request.uri().path().to_owned());
    let answer = AssertUnwindSafe(next.run(request)).catch_unwind().await;
    answer.unwrap_or_else(|_| {
        let id = log_failure("request_failed", &Panicked, json!({ "method": method, "path": path }));
        let words = "AIHawk cannot do this right now. Try again in a minute.";
        let refusal = ApiError::new(503, "unavailable", words).with(Extra {
            error_id: Some(id.to_string()),
            ..Extra::default()
        });
        Refused(refusal).into_response()
    })
}
