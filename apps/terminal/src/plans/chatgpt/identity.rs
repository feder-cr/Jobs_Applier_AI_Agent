//! Who signed in, once it is sure that OpenAI says so, to this client and in answer to this sign-in.

use super::openai::OpenAi;
use super::sign_in::NOT_FINISHED;
use super::{PlanError, failed, now};
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde::Deserialize;
use subtle::ConstantTimeEq;

const CLOCK: &str =
    "The clock of this computer is wrong, so the sign-in cannot be checked. Set the clock and try again.";
/// How far this computer's clock may be from OpenAI's, in seconds.
const LEEWAY: u32 = 60;

#[derive(Debug, Deserialize)]
pub struct Who {
    #[serde(rename = "sub")]
    pub subject: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(rename = "iat")]
    signed_at: f64,
    nonce: String,
}

pub async fn who(openai: &OpenAi, token: &str, client: &str, nonce: &str) -> Result<Who, PlanError> {
    let keys: JwkSet = openai
        .signing_keys()
        .await
        .map_err(|said| said.or(failed(NOT_FINISHED)))?;
    read(token, &keys, &openai.issuer, client, nonce).map_err(failed)
}

/// Or what to tell the person.
fn read(token: &str, keys: &JwkSet, issuer: &str, client: &str, nonce: &str) -> Result<Who, &'static str> {
    let why = |error: jsonwebtoken::errors::Error| match error.kind() {
        ErrorKind::ExpiredSignature => CLOCK,
        _ => NOT_FINISHED,
    };
    let name = decode_header(token).map_err(why)?.kid.ok_or(NOT_FINISHED)?;
    let key = DecodingKey::from_jwk(keys.find(&name).ok_or(NOT_FINISHED)?).map_err(why)?;
    // The one algorithm is named here, and never taken from the token.
    let mut rules = Validation::new(Algorithm::RS256);
    rules.leeway = LEEWAY.into();
    rules.set_issuer(&[issuer]);
    rules.set_audience(&[client]);
    rules.set_required_spec_claims(&["iss", "aud", "sub", "exp"]);
    let who: Who = decode(token, &key, &rules).map_err(why)?.claims;
    // jsonwebtoken does not look at this one: a token from the future is a clock that is behind.
    if who.signed_at > now() + f64::from(LEEWAY) {
        return Err(CLOCK);
    }
    let is_ours = bool::from(who.nonce.as_bytes().ct_eq(nonce.as_bytes()));
    if is_ours { Ok(who) } else { Err(NOT_FINISHED) }
}
