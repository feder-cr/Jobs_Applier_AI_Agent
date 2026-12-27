//! What a program sends: who it is, a body, a query. Each is an extractor of Axum, so a route says in its signature what
//! it needs. The key is looked at before the body is read.
use super::refused::Refused;
use crate::server::Site;
use axum::body::Body;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use bytes::{Bytes, BytesMut};
use contract::{ApiError, ApiKey, Misfit, PersonApi, Visitor, is_blank, trimmed};
use http_body_util::BodyExt;
use schemars::{JsonSchema, schema_for};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::convert::Infallible;
use std::sync::Arc;
use store::limits::visitor_of;
use url::form_urlencoded;

const MAX_JSON_BYTES: usize = 256 * 1024;

/// The person whose key was sent: `Authorization: Bearer ahk_…`.
pub struct Me(pub Arc<dyn PersonApi>);

pub fn key_in(parts: &Parts) -> Option<ApiKey> {
    let sent = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (kind, key) = sent.split_once(' ')?;
    let key = key.trim_start_matches(' ');
    let is_key = kind.eq_ignore_ascii_case("bearer") && !key.is_empty() && !key.contains(char::is_whitespace);
    is_key.then(|| ApiKey::new(key))
}

impl FromRequestParts<Site> for Me {
    type Rejection = Refused;

    async fn from_request_parts(parts: &mut Parts, site: &Site) -> Result<Self, Refused> {
        let person = match key_in(parts) {
            Some(key) => site.api.signed_in(&key).await?,
            None => None,
        };
        let signed_out = || ApiError::new(401, "signed_out", "You are signed out. Sign in to go on.");
        Ok(Self(person.ok_or_else(signed_out)?))
    }
}

/// Whoever asks, for the limits on people who have not signed in.
pub struct Guest(pub Visitor);

impl FromRequestParts<Site> for Guest {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &Site) -> Result<Self, Infallible> {
        Ok(Self(visitor_of(&parts.headers)))
    }
}

/// A query of the contract, read by the shape it has there: a list takes a name as often as it comes, and what is a
/// number or a yes in JSON is written out here.
pub struct Asked<T>(pub T);

impl<T: DeserializeOwned + garde::Validate<Context = ()> + JsonSchema> FromRequestParts<Site> for Asked<T> {
    type Rejection = Refused;

    async fn from_request_parts(parts: &mut Parts, _: &Site) -> Result<Self, Refused> {
        let query = parts.uri.query().unwrap_or_default();
        let given: Vec<_> = form_urlencoded::parse(query.as_bytes())
            .filter(|(_, value)| !value.chars().all(is_blank))
            .collect();
        let shape = schema_for!(T);
        let mut input = Map::new();
        for (name, field) in shape.get("properties").and_then(Value::as_object).into_iter().flatten() {
            let mut values = given.iter().filter(|(one, _)| one == name).map(|(_, value)| &**value);
            let Some(first) = values.next() else { continue };
            let value = match field["type"].as_str() {
                Some("array") => std::iter::once(first).chain(values).collect(),
                // What is no number stays a text, which is refused.
                Some("integer" | "number") => trimmed(first).parse::<f64>().ok().map_or(json!(first), Value::from),
                Some("boolean") => first.parse().map_or(json!(first), Value::Bool),
                _ => json!(first),
            };
            input.insert(name.clone(), value);
        }
        Ok(Self(contract::read(input.into())?))
    }
}

/// A body of the contract, or what does not fit in it. `input?` refuses it as `invalid_request`.
pub struct Sent<T>(pub Result<T, Misfit>);

impl<T: DeserializeOwned + garde::Validate<Context = ()>> FromRequest<Site> for Sent<T> {
    type Rejection = Refused;

    async fn from_request(request: Request, site: &Site) -> Result<Self, Refused> {
        let Raw(input) = Raw::from_request(request, site).await?;
        // serde would read a list as well, by the order of the fields.
        Ok(Self(contract::read(if input.is_object() {
            input
        } else {
            Value::Null
        })))
    }
}

/// Any JSON. Nothing at all counts as `{}`.
pub struct Raw(pub Value);

impl FromRequest<Site> for Raw {
    type Rejection = Refused;

    async fn from_request(request: Request, _: &Site) -> Result<Self, Refused> {
        let bytes = read_bytes(request.into_body(), MAX_JSON_BYTES).await?;
        if bytes.is_empty() {
            return Ok(Self(Value::Object(Map::new())));
        }
        let mut text = String::from_utf8_lossy(&bytes).into_owned().into_bytes();
        without_halves(&mut text);
        let mut input: Value = serde_json::from_slice(&text)
            .map_err(|_| ApiError::new(400, "invalid_request", "This request is not JSON."))?;
        without_nul(&mut input);
        Ok(Self(input))
    }
}

/// Half a letter becomes an unknown one, as JavaScript reads it: a program that cuts a long text can cut an emoji in two.
fn without_halves(json: &mut [u8]) {
    let unit = |json: &[u8], at: usize| {
        let digits = json.get(at..at + 6)?.strip_prefix(br"\u")?;
        u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    };
    let mut at = 0;
    while at < json.len() {
        at += match (unit(json, at), unit(json, at + 6)) {
            (Some(0xd800..=0xdbff), Some(0xdc00..=0xdfff)) => 12,
            (Some(0xd800..=0xdfff), _) => {
                json[at..at + 6].copy_from_slice(br"\ufffd");
                6
            }
            _ if json[at] == b'\\' => 2,
            _ => 1,
        };
    }
}

/// JSON can carry a NUL, and Postgres cannot keep one.
fn without_nul(value: &mut Value) {
    match value {
        Value::String(text) if text.contains('\0') => *text = text.replace('\0', ""),
        Value::Array(items) => items.iter_mut().for_each(without_nul),
        Value::Object(fields) => fields.values_mut().for_each(without_nul),
        _ => {}
    }
}

/// The fields of a form that a page of ours sends.
pub async fn form_of(body: Body, limit: usize) -> Result<Vec<(String, String)>, ApiError> {
    let form = read_bytes(body, limit).await?;
    Ok(form_urlencoded::parse(&form).into_owned().collect())
}

pub fn too_large() -> ApiError {
    ApiError::new(413, "too_large", "This is too large to send.")
}

/// Reads a body and stops at the limit, whatever length it claims.
pub async fn read_bytes(mut body: Body, limit: usize) -> Result<Bytes, ApiError> {
    let claims = axum::body::HttpBody::size_hint(&body).lower();
    if claims > limit as u64 {
        return Err(too_large());
    }
    let mut read = BytesMut::new();
    while let Some(frame) = body.frame().await {
        let broken = |_| ApiError::new(400, "invalid_request", "This request did not arrive whole.");
        let Ok(piece) = frame.map_err(broken)?.into_data() else {
            continue;
        };
        if read.len() + piece.len() > limit {
            return Err(too_large());
        }
        read.extend_from_slice(&piece);
    }
    Ok(read.freeze())
}
