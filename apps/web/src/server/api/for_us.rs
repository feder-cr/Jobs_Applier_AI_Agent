//! Two addresses that are for nobody's program: the schedule calls one each minute, and the payment company the other.
use super::Answer;
use super::asked::read_bytes;
use super::refused::Refused;
use crate::server::Site;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::response::Json;
use contract::ApiError;
use serde_json::{Value, json};
use server::{Server, every_minute, money, told};
use store::seal::same_secret;

const MAX_EVENT_BYTES: usize = 1024 * 1024;

pub fn real(site: &Site) -> Result<&Server, Refused> {
    let nothing = || ApiError::new(404, "not_found", "There is nothing at this address.");
    Ok(site.server.as_ref().ok_or_else(nothing)?)
}

/// The answer comes within a minute. What AIs still have to do, and the emails, go on after it.
pub async fn refresh(State(site): State<Site>, headers: HeaderMap) -> Answer<Value> {
    let server = real(&site)?;
    let sent = headers.get(header::AUTHORIZATION).and_then(|sent| sent.to_str().ok());
    let is_schedule = server
        .settings
        .cron_secret
        .as_ref()
        .is_some_and(|secret| same_secret(sent.unwrap_or_default(), &format!("Bearer {}", secret.reveal())));
    if !is_schedule {
        return Err(ApiError::new(401, "unauthorized", "Only the schedule may call this.").into());
    }
    let read = told("every_minute", every_minute(server).await)?;
    Ok(Json(json!({ "read": read })))
}

/// Where the payment company says that something happened. Anything but a 200 makes it say so again later.
pub async fn payments(State(site): State<Site>, request: Request) -> Answer<Value> {
    let server = real(&site)?;
    let (parts, body) = request.into_parts();
    let body = read_bytes(body, MAX_EVENT_BYTES).await?;
    told("payments", money::hear(server, &parts.headers, &body).await)?;
    Ok(Json(json!({ "received": true })))
}
