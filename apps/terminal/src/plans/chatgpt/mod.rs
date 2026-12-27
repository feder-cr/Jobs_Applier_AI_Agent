//! The person's ChatGPT sign-in on this computer, as OpenAI describes it for open source programs that run where the person
//! is: https://developers.openai.com/siwc/token-sharing-open-source. It is kept in one file here and goes to OpenAI and to
//! nobody else: it is in no message or log, and AIHawk's own servers never see it.

#[cfg(test)]
pub mod fake;
mod identity;
mod listener;
mod openai;
pub mod plan;
mod sign_in;

use super::{PlanError, Trouble};
use crate::home::{Home, save_private};
use crate::json::pretty;
use crate::locks::{Lock, lock};
use chrono::Utc;
pub use openai::OpenAi;
use openai::Said;
use serde::{Deserialize, Serialize};
use serde_json::json;
pub use sign_in::ssh_words;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::spawn_blocking;
use tokio::time::sleep;
use tokio_util::task::TaskTracker;

/// Where the person sees what was used, and sets how much AIHawk may use.
pub const USAGE_URL: &str = "https://chatgpt.com/settings/usage";
/// How long before its end a token is renewed, in seconds.
const MARGIN: f64 = 120.0;
/// Between two tries to end a sign-in at OpenAI.
const PAUSES: [Duration; 2] = [Duration::from_millis(500), Duration::from_secs(2)];
/// What OpenAI answers a renewal with once the sign-in is over.
const OVER: [&str; 6] = [
    "invalid_grant",
    "invalid_refresh_token",
    "token_expired",
    "refresh_token_expired",
    "refresh_token_invalidated",
    "refresh_token_reused",
];

const SIGNED_OUT: &str = "This computer is not signed in to ChatGPT any more.";
const TROUBLE: &str = "ChatGPT has a problem on its side. Try again in a few minutes.";
const BUSY: &str = "Another window of AIHawk is busy with ChatGPT. Try again in a minute.";
const NOT_KEPT: &str = "AIHawk could not write the ChatGPT sign-in to its folder.";

const fn failed(words: &'static str) -> PlanError {
    PlanError {
        trouble: Trouble::Failed,
        words: std::borrow::Cow::Borrowed(words),
    }
}

/// What `chatgpt.json` holds: which account, and the sign-in while there is one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// Names this computer to OpenAI, and says nothing about it. Made once.
    host_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subject: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    /// The model the person chose, in the app of an earlier version.
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(flatten)]
    tokens: Option<Tokens>,
    /// They signed in, and did not allow the plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    declined: Option<bool>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
    /// In seconds since 1970.
    expires_at: f64,
}

/// Not in a message, and not in a log.
impl std::fmt::Debug for Tokens {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str("Tokens(…)")
    }
}

/// What OpenAI gives for a code, or for the token before.
#[derive(Deserialize)]
struct Given {
    access_token: String,
    refresh_token: String,
    expires_in: f64,
}

impl From<Given> for Tokens {
    fn from(given: Given) -> Self {
        Self {
            access_token: given.access_token,
            refresh_token: given.refresh_token,
            expires_at: now() + given.expires_in,
        }
    }
}

fn now() -> f64 {
    Utc::now().timestamp_millis() as f64 / 1000.0
}

/// The ChatGPT account this computer is signed in to.
#[derive(Clone)]
pub struct ChatGpt {
    file: PathBuf,
    lock: PathBuf,
    openai: Arc<OpenAi>,
    /// What has to come to its end.
    begun: TaskTracker,
}

impl ChatGpt {
    pub fn new(home: &Home, openai: Arc<OpenAi>) -> Self {
        Self {
            file: home.chatgpt_file(),
            lock: home.data("chatgpt.lock"),
            openai,
            begun: TaskTracker::new(),
        }
    }

    fn kept(&self) -> Kept {
        let kept = fs::read(&self.file).ok();
        kept.and_then(|kept| serde_json::from_slice(&kept).ok())
            .unwrap_or_default()
    }

    fn keep(&self, kept: &Kept) -> Result<(), PlanError> {
        save_private(&self.file, &pretty(&json!(kept))).map_err(|_| failed(NOT_KEPT))
    }

    /// Two runs of AIHawk never change the sign-in at once.
    async fn alone(&self) -> Result<Lock, PlanError> {
        let path = self.lock.clone();
        let held = spawn_blocking(move || lock(&path, Duration::from_secs(60))).await;
        let held = held.ok().and_then(Result::ok);
        held.ok_or(PlanError::new(Trouble::Busy, BUSY))
    }

    /// What has begun ends, also when the person presses Ctrl+C meanwhile and nobody waits for it any more: the token
    /// before is dead by then, and the new one has to be kept.
    async fn to_its_end<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T, PlanError>> + Send + 'static,
    ) -> Result<T, PlanError> {
        let done = self.begun.spawn(work).await;
        done.unwrap_or(Err(failed(TROUBLE)))
    }

    /// Waits for what has begun. Whoever ends the program asks this first.
    pub async fn is_settled(&self) {
        self.begun.close();
        self.begun.wait().await;
    }

    pub fn is_signed_in(&self) -> bool {
        self.kept().tokens.is_some()
    }

    /// The account signed in to, or the last one that was.
    pub fn email(&self) -> Option<String> {
        self.kept().email.filter(|email| !email.is_empty())
    }

    fn model(&self) -> Option<String> {
        self.kept().model
    }

    /// A token that is good for some minutes more, renewed when it is due. With `refused`, one that OpenAI no longer
    /// takes, another than that. The second of two runs finds what the first got.
    async fn access_token(&self, refused: Option<&str>) -> Result<String, PlanError> {
        if let Some(token) = good_token(&self.kept(), refused)? {
            return Ok(token);
        }
        let (me, refused) = (self.clone(), refused.map(str::to_owned));
        self.to_its_end(async move { me.renewed(refused.as_deref()).await })
            .await
    }

    async fn renewed(&self, refused: Option<&str>) -> Result<String, PlanError> {
        let _alone = self.alone().await?;
        let mut kept = self.kept();
        if let Some(token) = good_token(&kept, refused)? {
            return Ok(token);
        }
        let Some((client, tokens)) = kept.client_id.as_deref().zip(kept.tokens.as_ref()) else {
            return Err(PlanError::new(Trouble::SignedOut, SIGNED_OUT));
        };
        let proof = [("refresh_token", tokens.refresh_token.as_str())];
        match self.openai.grant::<Given>("refresh_token", client, &proof).await {
            Ok(given) => {
                let tokens = Tokens::from(given);
                let token = tokens.access_token.clone();
                kept.tokens = Some(tokens);
                self.keep(&kept)?;
                Ok(token)
            }
            Err(Said::No(code)) if OVER.contains(&code.as_str()) => {
                self.keep(&without_tokens(kept))?;
                Err(PlanError::new(Trouble::SignedOut, SIGNED_OUT))
            }
            Err(said) => Err(said.or(failed(TROUBLE))),
        }
    }

    /// Ends the sign-in, here and at OpenAI; whether OpenAI heard. Which account it was stays, for the next time.
    pub async fn sign_out(&self) -> Result<bool, PlanError> {
        let me = self.clone();
        self.to_its_end(async move {
            let _alone = me.alone().await?;
            let kept = me.kept();
            let heard = match kept.client_id.as_deref().zip(kept.tokens.as_ref()) {
                Some((client, tokens)) => me.is_revoked(client, &tokens.refresh_token).await,
                None => true,
            };
            me.keep(&without_tokens(kept))?;
            Ok(heard)
        })
        .await
    }

    async fn is_revoked(&self, client: &str, token: &str) -> bool {
        let mut pauses = PAUSES.iter();
        loop {
            match (self.openai.revoke(client, token).await, pauses.next()) {
                (Ok(()), _) => return true,
                (Err(Said::Nothing(_)), Some(pause)) => sleep(*pause).await,
                (Err(_), _) => return false,
            }
        }
    }
}

fn good_token(kept: &Kept, refused: Option<&str>) -> Result<Option<String>, PlanError> {
    let Some(tokens) = &kept.tokens else {
        return Err(PlanError::new(Trouble::SignedOut, SIGNED_OUT));
    };
    let is_good = Some(tokens.access_token.as_str()) != refused && tokens.expires_at - now() > MARGIN;
    Ok(is_good.then(|| tokens.access_token.clone()))
}

fn without_tokens(kept: Kept) -> Kept {
    Kept {
        tokens: None,
        declined: None,
        ..kept
    }
}

#[cfg(test)]
mod tests;
