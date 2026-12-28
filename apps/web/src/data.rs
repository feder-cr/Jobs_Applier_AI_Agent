//! What a page asks of the server, by name. The browser calls these over HTTP, and the server as it draws a page calls
//! them in place. Their addresses stay and their types only ever grow, because an app on a phone is older than the site.
pub mod ai;
pub mod applications;
pub mod connect;
pub mod inbox;
pub mod jobs;
pub mod person;
pub mod resume;

use contract::{ApiError, Details, Pack, SignInId, SignInStarted};
use dioxus::core::spawn_forever;
use dioxus::fullstack::AsStatusCode;
use dioxus::prelude::*;
use futures_util::FutureExt;
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

#[cfg(feature = "server")]
use crate::server::{call, fit, forget_key, invalid, keep_dark, keep_key};
#[cfg(feature = "server")]
use contract::{ApplicationList, KeyId, PageInput, SignInVerifyInput, Typed, Yes};

/// A refusal of the contract on its way through Dioxus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Refusal(pub ApiError);

impl From<ApiError> for Refusal {
    fn from(refusal: ApiError) -> Self {
        Self(refusal)
    }
}

impl From<Refusal> for ApiError {
    fn from(Refusal(refusal): Refusal) -> Self {
        refusal
    }
}

impl Display for Refusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.message)
    }
}

impl std::error::Error for Refusal {}

impl AsStatusCode for Refusal {
    fn as_status_code(&self) -> StatusCode {
        StatusCode::from_u16(self.0.status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE)
    }
}

/// What Dioxus itself says when the server did not answer, or with something that is no answer.
impl From<ServerFnError> for Refusal {
    fn from(error: ServerFnError) -> Self {
        Self(match error {
            ServerFnError::Request(_) => {
                let words = "AIHawk could not be reached. Check your connection and try again.";
                ApiError::new(0, "unreached", words)
            }
            ServerFnError::ServerError { code: 422, .. } | ServerFnError::Args(_) => {
                let words = "Something in this form is not right. Check it and try again.";
                ApiError::new(400, "invalid", words)
            }
            _ => {
                let words = "AIHawk cannot do this right now. Try again in a minute.";
                ApiError::new(503, "unavailable", words)
            }
        })
    }
}

/// Does what a person said yes or no to, also when they go on to another page before the answer is there. Otherwise it would
/// be broken off halfway with the page it was asked on, and nobody would hear what came of it.
pub async fn to_its_end<T: Clone + 'static>(asked: impl Future<Output = T> + 'static) -> T {
    let asked = asked.boxed_local().shared();
    spawn_forever(asked.clone().map(|_| ()));
    asked.await
}

/// What the frame around the app says of the person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Me {
    /// Their name, or their address while they have not said it.
    pub name: String,
    /// How many applications wait for them.
    pub waiting: u32,
    /// How many can still be sent. None when that cannot be read, so that the page itself still opens.
    pub left: Option<u32>,
    /// The smallest pack, for the way to more of them. None where packs are not on sale.
    pub more: Option<Pack>,
}

/// None while they have not said it.
pub fn full_name(details: &Details) -> Option<String> {
    let name = format!("{} {}", details.first_name, details.last_name);
    Some(name.trim().to_owned()).filter(|name| !name.is_empty())
}

/// None for someone who is signed out.
#[get("/data/me")]
pub async fn me() -> Result<Option<Me>, Refusal> {
    call(|session| async move {
        let Some(me) = session.someone().await? else {
            return Ok(None);
        };
        let newest = ApplicationList {
            limit: Some(1),
            ..ApplicationList::default()
        };
        let (listed, account, profile) = tokio::join!(me.applications(newest), me.account(), me.profile());
        let number = |number: i64| u32::try_from(number).unwrap_or(0);
        let account = account.ok();
        Ok(Some(Me {
            name: profile
                .ok()
                .and_then(|profile| full_name(&profile.details))
                .unwrap_or_else(|| me.email().to_owned()),
            waiting: listed.map_or(0, |listed| number(listed.counts.waiting)),
            left: account.as_ref().map(|account| number(account.applications_left.total)),
            more: account
                .filter(|account| account.packs_on_sale)
                .and_then(|account| account.packs.into_iter().min_by_key(|pack| pack.applications)),
        }))
    })
    .await
}

#[get("/data/signed-in")]
pub async fn signed_in() -> Result<bool, Refusal> {
    call(|session| async move { Ok(session.someone().await?.is_some()) }).await
}

/// How much of their mail seems to wait for an answer. Asked for after the page, because reading mail can take a while.
#[get("/data/mail/waiting")]
pub async fn mail_waiting() -> Result<u32, Refusal> {
    call(|session| async move {
        let page = PageInput {
            limit: Some(30),
            ..PageInput::default()
        };
        let mail = session.person().await?.inbox(page).await?.messages;
        let now = chrono::Utc::now();
        let waits = mail
            .iter()
            .filter(|mail| rules::mail::asks_something(mail, now))
            .count();
        Ok(u32::try_from(waits).unwrap_or(u32::MAX))
    })
    .await
}

#[post("/data/sign-in/start")]
pub async fn start_sign_in(email: String) -> Result<SignInStarted, Refusal> {
    call(|session| async move {
        let email = Typed::<3, 254>::new(&email).ok_or_else(invalid)?;
        session.api().start_sign_in(&email, session.visitor()).await
    })
    .await
}

/// Whether they are new. The key stays between the server and the cookie: the page is told nothing of it.
#[post("/data/sign-in/verify")]
pub async fn verify_sign_in(sign_in_id: SignInId, code: String) -> Result<bool, Refusal> {
    let signed_in = call(|session| async move {
        let proof = fit(SignInVerifyInput {
            sign_in_id,
            code: Typed::new(&code).ok_or_else(invalid)?,
            // The page says what is agreed to above the button that asks for the code.
            accept_terms: Yes::default(),
            device: Typed::new("AIHawk website").ok_or_else(invalid)?,
        })?;
        session.api().verify_sign_in(proof, session.visitor()).await
    })
    .await?;
    keep_key(&signed_in.api_key);
    Ok(signed_in.created)
}

/// Whatever the server says, this browser forgets the key.
#[post("/data/sign-out")]
pub async fn sign_out() -> Result<(), Refusal> {
    let told = call(|session| async move {
        let me = session.person().await?;
        me.revoke_key(&KeyId::new(KeyId::CURRENT)).await
    })
    .await;
    forget_key();
    told
}

/// Dark or light, for this browser alone.
#[post("/data/look")]
pub async fn look(on: bool) -> Result<(), Refusal> {
    keep_dark(on);
    Ok(())
}
