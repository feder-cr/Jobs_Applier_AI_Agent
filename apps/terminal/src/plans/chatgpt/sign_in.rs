//! Signing in to ChatGPT, in the person's own browser.

use super::identity::who;
use super::listener::{Brought, Listener};
use super::{ChatGpt, Given, Kept, PlanError, Trouble, failed};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::env;
use std::time::Duration;
use tokio::time::timeout;
use url::Url;
use uuid::Uuid;

/// What a program calls itself before the person made it a client of their own, whose name comes back with the answer.
const NEW_CLIENT: &str = "dynamic_agent_client";
const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// How long AIHawk listens for the browser to come back.
const PATIENCE: Duration = Duration::from_secs(300);

pub(super) const NOT_FINISHED: &str = "ChatGPT did not finish the sign-in. Try again.";
const TOO_SLOW: &str = "Nobody finished the sign-in in the browser. Try again.";
const SAID_NO: &str = "ChatGPT was not connected, because the answer in the browser was no.";
const NO_PLAN: &str = "You are signed in to ChatGPT, but AIHawk was not allowed to use your plan. Try again, and allow it \
     there.";
const OTHER_ACCOUNT: &str = "That is another ChatGPT account than before. Try again, and choose to continue with another \
     account.";

/// What only this computer knows of one sign-in.
struct Secrets {
    state: String,
    nonce: String,
    verifier: String,
}

impl Secrets {
    fn new() -> Self {
        let random = || BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 48]>());
        Self {
            state: random(),
            nonce: random(),
            verifier: random(),
        }
    }
}

/// The code of the callback, for tokens.
struct Proof {
    client: String,
    code: String,
    address: String,
    secrets: Secrets,
}

#[derive(Deserialize)]
struct SignedIn {
    id_token: String,
    scope: String,
    #[serde(flatten)]
    given: Option<Given>,
}

impl ChatGpt {
    /// Signs in: `show` is given the address to open. With the account of last time, if there was one, unless `another` is
    /// asked for.
    pub async fn sign_in<E: From<PlanError>>(
        &self,
        show: impl FnOnce(&str) -> Result<(), E>,
        another: bool,
    ) -> Result<(), E> {
        let mut kept = self.kept();
        if kept.host_id.is_empty() {
            kept.host_id = format!("urn:uuid:{}", Uuid::new_v4());
            self.keep(&kept)?;
        }
        let before = if another {
            Kept {
                host_id: kept.host_id,
                ..Kept::default()
            }
        } else {
            kept
        };
        let secrets = Secrets::new();
        let listener = Listener::open().await.map_err(|_| failed(NOT_FINISHED))?;
        let address = listener.address().map_err(|_| failed(NOT_FINISHED))?;
        show(&self.address(&before, &secrets, &address))?;
        let brought = timeout(PATIENCE, listener.answer(&secrets.state)).await;
        let brought = brought.map_err(|_| failed(TOO_SLOW))?;
        let (client, code) = issued(brought, before.client_id.as_deref()).map_err(failed)?;
        let proof = Proof {
            client,
            code,
            address,
            secrets,
        };
        // A code works once, and what it gives has to be kept.
        let me = self.clone();
        Ok(self.to_its_end(async move { me.finish(before, proof).await }).await?)
    }

    /// OpenAI's page, where the person signs in and allows their plan.
    fn address(&self, before: &Kept, secrets: &Secrets, back: &str) -> String {
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&secrets.verifier));
        let mut asked = vec![
            ("client_id", before.client_id.as_deref().unwrap_or(NEW_CLIENT)),
            ("ext_agent_host_id", &before.host_id),
            ("response_type", "code"),
            ("redirect_uri", back),
            ("scope", SCOPES),
            ("resource", &self.openai.resource),
            ("state", &secrets.state),
            ("nonce", &secrets.nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ];
        asked.push(match before.client_id {
            Some(_) => ("login_hint", before.email.as_deref().unwrap_or_default()),
            None => ("agent_name_hint", "AIHawk"),
        });
        if before.declined == Some(true) {
            // Without it, someone who did not allow the plan last time would not be asked again.
            asked.push(("prompt", "consent"));
        }
        let query: Vec<String> = asked
            .iter()
            .map(|(name, value)| format!("{name}={}", utf8_percent_encode(value, PLAIN)))
            .collect();
        format!("{}/api/accounts/authorize?{}", self.openai.issuer, query.join("&"))
    }

    /// The tokens, kept once it is sure whose they are and what they allow.
    async fn finish(&self, before: Kept, proof: Proof) -> Result<(), PlanError> {
        let Proof {
            client,
            code,
            address,
            secrets,
        } = proof;
        let form = [
            ("code", code.as_str()),
            ("code_verifier", &secrets.verifier),
            ("redirect_uri", &address),
        ];
        let signed_in = self.openai.grant("authorization_code", &client, &form).await;
        let signed_in: SignedIn = signed_in.map_err(|said| said.or(failed(NOT_FINISHED)))?;
        let who = who(&self.openai, &signed_in.id_token, &client, &secrets.nonce).await?;
        let is_allowed = signed_in.scope.split_whitespace().any(|scope| scope == PLAN_SCOPE);
        if before.subject.as_ref().is_some_and(|before| *before != who.subject) {
            return Err(failed(OTHER_ACCOUNT));
        }
        let tokens = signed_in.given.filter(|_| is_allowed);
        if is_allowed && tokens.is_none() {
            return Err(failed(NOT_FINISHED));
        }
        let _alone = self.alone().await?;
        self.keep(&Kept {
            host_id: before.host_id,
            client_id: Some(client),
            subject: Some(who.subject),
            email: Some(who.email.unwrap_or_default()),
            model: before.model,
            tokens: tokens.map(Into::into),
            declined: (!is_allowed).then_some(true),
        })?;
        if is_allowed {
            Ok(())
        } else {
            Err(PlanError::new(Trouble::NotAllowed, NO_PLAN))
        }
    }
}

/// What an address keeps as it is.
const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// The client that OpenAI made for this person, or the one they had, and the code.
fn issued(mut brought: Brought, before: Option<&str>) -> Result<(String, String), &'static str> {
    if let Some(error) = brought.get("error") {
        return Err(if error == "access_denied" {
            SAID_NO
        } else {
            NOT_FINISHED
        });
    }
    let client = brought.remove("client_id").or_else(|| before.map(str::to_owned));
    let code = brought.remove("code").filter(|code| !code.is_empty());
    let (client, code) = client.zip(code).ok_or(NOT_FINISHED)?;
    let is_theirs = !client.is_empty() && client != NEW_CLIENT && before.is_none_or(|before| before == client);
    if is_theirs {
        Ok((client, code))
    } else {
        Err(NOT_FINISHED)
    }
}

/// Over SSH the browser is on another computer, and comes back to a port there: how to bring that port here.
pub fn ssh_words(address: &str) -> Option<String> {
    env::var_os("SSH_CONNECTION").filter(|connection| !connection.is_empty())?;
    let address = Url::parse(address).ok()?;
    let (_, back) = address.query_pairs().find(|(name, _)| name == "redirect_uri")?;
    let port = Url::parse(&back).ok()?.port()?;
    Some(format!(
        "You are here over SSH. First run this where your browser is, with the name of this computer: ssh -L \
         {port}:127.0.0.1:{port} NAME"
    ))
}
