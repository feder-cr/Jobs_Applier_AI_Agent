//! The API for programs, under `/api/v1`: today's paths, today's JSON. What every route shares is in [`asked`] and
//! [`refused`]. There are no CORS headers on purpose: the clients are terminals, servers and this site's own pages.
mod asked;
mod for_us;
mod refused;

pub use asked::too_large;

use super::Site;
use asked::{Guest, Me, Raw, Sent};
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{from_fn, map_response};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{delete, get, post};
use contract::{Account, ApiError, KeyId, Offer, SignInStart, SignInStarted, SignInVerifyInput, SignedIn};
use refused::{Refused, unexpected};
use serde_json::{Value, json};

type Answer<T> = Result<Json<T>, Refused>;

/// Everything under `/api`.
pub fn router(site: Site) -> Router<dioxus::server::FullstackState> {
    let v1 = Router::new()
        .route("/", get(offer))
        .route("/sign-in/start", post(start_sign_in))
        .route("/sign-in/verify", post(verify_sign_in))
        .route("/account", get(account))
        .route("/keys", get(keys))
        .route("/keys/{key}", delete(revoke_key));
    Router::new()
        .nest("/v1", v1)
        .route("/cron/refresh", get(for_us::refresh))
        .route("/payments", post(for_us::payments))
        .fallback(nothing_here)
        .layer(from_fn(unexpected))
        .layer(map_response(not_kept))
        .with_state(site)
}

async fn not_kept(mut answer: Response) -> Response {
    let headers = answer.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    answer
}

async fn nothing_here() -> Refused {
    ApiError::new(404, "not_found", "There is nothing at this address.").into()
}

async fn offer(State(site): State<Site>) -> Answer<Offer> {
    Ok(Json(site.api.offer().await?))
}

async fn start_sign_in(
    State(site): State<Site>,
    Guest(visitor): Guest,
    Sent(input): Sent<SignInStart>,
) -> Result<(StatusCode, Json<SignInStarted>), Refused> {
    let input = input.map_err(|misfit| {
        let words = "This does not look like an email address. Check it and try again.";
        ApiError {
            code: "invalid_email".into(),
            message: words.into(),
            ..misfit.into()
        }
    })?;
    let started = site.api.start_sign_in(&input.email, &visitor).await?;
    Ok((StatusCode::ACCEPTED, Json(started)))
}

async fn verify_sign_in(State(site): State<Site>, Guest(visitor): Guest, Raw(mut input): Raw) -> Answer<SignedIn> {
    // Whoever has not said yes hears that, and not that a field is missing. What else is wrong is said first.
    let accepts = match input.get("acceptTerms") {
        None | Some(Value::Bool(false)) => false,
        Some(_) => true,
    };
    if let Value::Object(fields) = &mut input
        && !accepts
    {
        fields.insert("acceptTerms".into(), true.into());
    }
    let input: SignInVerifyInput = contract::read(input)?;
    if !accepts {
        return Err(ApiError::new(400, "terms_not_accepted", "Accept the terms to go on.").into());
    }
    Ok(Json(site.api.verify_sign_in(input, &visitor).await?))
}

async fn account(Me(me): Me) -> Answer<Account> {
    Ok(Json(me.account().await?))
}

async fn keys(Me(me): Me) -> Answer<Value> {
    Ok(Json(json!({ "keys": me.keys().await? })))
}

async fn revoke_key(Me(me): Me, Path(key): Path<String>) -> Result<StatusCode, Refused> {
    me.revoke_key(&KeyId::new(key)).await?;
    Ok(StatusCode::NO_CONTENT)
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        let ApiError { status, extra, .. } = &self.0;
        let status = StatusCode::from_u16(*status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
        let mut answer = (status, Json(self.0.body())).into_response();
        let headers = answer.headers_mut();
        if let Some(seconds) = extra.retry_after_seconds {
            headers.insert(header::RETRY_AFTER, seconds.into());
        }
        if status == StatusCode::UNAUTHORIZED {
            headers.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        answer
    }
}

#[cfg(test)]
mod tests;
