//! The calls to OpenAI: to its sign-in, and to the models with the person's token. What is sent goes to these two
//! addresses, and a redirect is not followed.

use super::{PlanError, TROUBLE, Trouble};
use client::{CannotCall, outside};
use reqwest::{Client, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::time::Duration;

pub(super) const UNREACHABLE: &str = "Cannot reach ChatGPT. Check your internet connection and try again.";
const PATIENCE: Duration = Duration::from_secs(15);

pub struct OpenAi {
    http: Client,
    /// Who signs people in.
    pub(super) issuer: String,
    /// What the token is for: the models.
    pub(super) resource: String,
}

/// OpenAI's sign-in did not do what was asked.
pub(super) enum Said {
    /// With this code.
    No(String),
    /// It could not be reached, or had a problem.
    Nothing(PlanError),
}

impl Said {
    /// What this means for the person, where OpenAI's no is `no`.
    pub fn or(self, no: PlanError) -> PlanError {
        match self {
            Self::No(_) => no,
            Self::Nothing(error) => error,
        }
    }
}

/// The code of a refusal, which OpenAI writes as `{"error": "code"}` in one place and as `{"error": {"code": "code"}}` in
/// another.
pub(super) fn code_in(body: &Value) -> &str {
    let error = &body["error"];
    error["code"].as_str().or(error.as_str()).unwrap_or_default()
}

pub(super) fn unreachable() -> PlanError {
    PlanError::new(Trouble::Busy, UNREACHABLE)
}

impl OpenAi {
    pub fn new() -> Result<Self, CannotCall> {
        Self::at("https://auth.openai.com", "https://api.openai.com/v1")
    }

    /// A test has one of its own.
    pub fn at(issuer: &str, resource: &str) -> Result<Self, CannotCall> {
        Ok(Self {
            http: outside()?.read_timeout(Duration::from_secs(120)).build()?,
            issuer: issuer.into(),
            resource: resource.into(),
        })
    }

    async fn answer<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, Said> {
        let sent = request.timeout(PATIENCE).send().await;
        let answer = sent.map_err(|_| Said::Nothing(unreachable()))?;
        let status = answer.status();
        let body = answer.bytes().await.map_err(|_| Said::Nothing(unreachable()))?;
        let body: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
        if status.is_success() {
            // Another shape than its documentation has is no yes.
            return T::deserialize(&body).map_err(|_| Said::No(String::new()));
        }
        if status.as_u16() == 429 || status.is_server_error() {
            return Err(Said::Nothing(PlanError::new(Trouble::Busy, TROUBLE)));
        }
        Err(Said::No(code_in(&body).into()))
    }

    /// Tokens for a code, or for the token before.
    pub(super) async fn grant<T: DeserializeOwned>(
        &self,
        kind: &str,
        client: &str,
        proof: &[(&str, &str)],
    ) -> Result<T, Said> {
        let mut form = vec![
            ("grant_type", kind),
            ("client_id", client),
            ("resource", &self.resource),
        ];
        form.extend(proof);
        let address = format!("{}/api/accounts/oauth/token", self.issuer);
        Self::answer(self.http.post(address).form(&form)).await
    }

    /// The keys that OpenAI signs with.
    pub(super) async fn signing_keys<T: DeserializeOwned>(&self) -> Result<T, Said> {
        Self::answer(self.http.get(format!("{}/.well-known/jwks.json", self.issuer))).await
    }

    pub(super) async fn revoke(&self, client: &str, token: &str) -> Result<(), Said> {
        let address = format!("{}/.well-known/openid-configuration", self.issuer);
        let known: Value = Self::answer(self.http.get(address)).await?;
        let address = known["revocation_endpoint"].as_str().unwrap_or_default();
        // The token goes to OpenAI's sign-in, whatever an answer says.
        if !address.starts_with(&format!("{}/", self.issuer)) {
            return Err(Said::No(String::new()));
        }
        let form = [
            ("token", token),
            ("token_type_hint", "refresh_token"),
            ("client_id", client),
        ];
        let _: Value = Self::answer(self.http.post(address).form(&form)).await?;
        Ok(())
    }

    /// A call to the models with the person's token, whatever comes back.
    pub(super) async fn ask(&self, path: &str, token: &str, body: Option<&Value>) -> Result<Response, PlanError> {
        let address = format!("{}{path}", self.resource);
        let request = match body {
            Some(body) => self.http.post(address).json(body),
            None => self.http.get(address),
        };
        let sent = request.bearer_auth(token).send().await;
        sent.map_err(|_| unreachable())
    }
}
