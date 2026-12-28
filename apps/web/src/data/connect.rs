//! The two doors of the site, for a computer that asks to be linked and for an app that asks to be let in, and which apps
//! are in already. Nothing here opens a door but [`link_computer`]: the yes to an app is a form, which goes to
//! `/oauth/decision`.
use super::Refusal;
use contract::DeviceKey;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, invalid};
#[cfg(feature = "server")]
use ::server::{agents, ai, told};
#[cfg(feature = "server")]
use contract::{ApiError, Reply};
#[cfg(feature = "server")]
use url::{Position, Url};

/// What stands at the address of a door.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Door<T> {
    /// They sign in first, and come back.
    SignedOut,
    /// This site has none.
    Nowhere,
    Here(T),
}

#[cfg(feature = "server")]
fn door<T>(answer: Reply<T>) -> Reply<Door<T>> {
    match answer {
        Ok(here) => Ok(Door::Here(here)),
        Err(refusal) if refusal.status == 401 => Ok(Door::SignedOut),
        Err(refusal) if refusal.status == 404 => Ok(Door::Nowhere),
        Err(refusal) => Err(refusal),
    }
}

/// Before the code of a computer is typed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkDoor {
    /// Whose account the computer will work for.
    pub email: String,
    /// "ChatGPT or Claude"
    pub plans: String,
}

/// The computer behind a code, for the person to look at before they say yes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AsksToLink {
    pub code: String,
    /// What it calls itself.
    pub device: String,
    /// Where it asked from, as far as its address on the internet tells.
    pub place: Option<String>,
    pub minutes_ago: i64,
}

#[get("/data/link")]
pub async fn link_door() -> Result<Door<LinkDoor>, Refusal> {
    call(|session| async move {
        let here = async {
            let server = session.server()?;
            told("link_door", ai::require_offered(server))?;
            Ok(LinkDoor {
                email: session.person().await?.email().to_owned(),
                plans: rules::ai_work::offered_words(&ai::offered_plans(server)),
            })
        };
        door(here.await)
    })
    .await
}

/// The code is typed and stands in no address, so that a link cannot bring one.
#[post("/data/link/find")]
pub async fn find_computer(code: String) -> Result<AsksToLink, Refusal> {
    call(|session| async move {
        let person = session.person_here().await?;
        let found = ai::find_link(session.server()?, &person, a_code(&code)?).await;
        let gone = || {
            let words = "This code is wrong or too old. Look at your terminal again.";
            ApiError::new(404, "code_expired", words)
        };
        let found = told("find_link", found)?.ok_or_else(gone)?;
        Ok(AsksToLink {
            minutes_ago: (chrono::Utc::now() - found.asked_at).num_minutes(),
            code: found.code,
            device: found.device,
            place: found.place,
        })
    })
    .await
}

/// The person's yes to the computer they were shown.
#[post("/data/link/approve")]
pub async fn link_computer(code: String) -> Result<(), Refusal> {
    call(|session| async move {
        let person = session.person_here().await?;
        let linked = ai::approve_link(session.server()?, &person, a_code(&code)?).await;
        let late = || {
            let words = "This code is too old or was used. Get a new one.";
            ApiError::new(404, "code_expired", words)
        };
        told("approve_link", linked)?.then_some(()).ok_or_else(late)
    })
    .await
}

#[cfg(feature = "server")]
fn a_code(typed: &str) -> Reply<&str> {
    (typed.len() <= 100).then_some(typed).ok_or_else(invalid)
}

/// An app at the door.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AsksIn {
    App {
        name: String,
        /// The site that says so. None when nobody but the app itself does.
        site: Option<String>,
        /// Who gets the answer.
        answers: String,
        /// That is a program on the computer of the person, and no site.
        is_here: bool,
        /// Whose account it asks for.
        email: String,
    },
    /// It asked in a way that is not known here. This address, which it gave before, tells it so.
    Wrongly { back: String, answers: String },
    /// Nobody can be told but the person.
    Never { words: String },
}

/// Who asks to be let in with this query. Nothing in it is taken for true. It is sent as a POST for its length, and
/// changes nothing.
#[post("/data/oauth/asks")]
pub async fn who_asks(query: String) -> Result<Door<AsksIn>, Refusal> {
    call(|session| async move {
        let here = async {
            let server = session.server()?;
            let email = session.person().await?.email().to_owned();
            let asked = match told("read_request", agents::read_request(server, &query).await) {
                Ok(asked) => asked,
                // The server's words begin with the name the app gave itself, and nobody vouches for that here.
                Err(refusal) if refusal.code == "invalid_redirect_uri" => {
                    let words =
                        "This app wants the answer sent to an address it did not name before, so AIHawk stopped here.";
                    return Ok(AsksIn::Never { words: words.into() });
                }
                Err(refusal) if refusal.status < 500 => return Ok(AsksIn::Never { words: refusal.message }),
                Err(broken) => return Err(broken),
            };
            Ok(match asked {
                agents::Request::Asked(asked) => {
                    let to = address(&asked.redirect_uri);
                    AsksIn::App {
                        name: asked.client.name,
                        site: asked.client.site,
                        answers: host(&to),
                        is_here: agents::is_this_computer(&to),
                        email,
                    }
                }
                agents::Request::Wrong(back) => AsksIn::Wrongly {
                    answers: host(&address(&back)),
                    back,
                },
            })
        };
        door(here.await)
    })
    .await
}

#[cfg(feature = "server")]
fn address(text: &str) -> Url {
    Url::parse(text).expect("nobody is asked before the address for the answer was read")
}

/// "claude.ai", "localhost:1234"
#[cfg(feature = "server")]
fn host(address: &Url) -> String {
    address[Position::BeforeHost..Position::AfterPort].to_owned()
}

/// Which apps are in. The page that says how to connect them is as good without knowing, so nothing that goes wrong here
/// keeps it from opening.
#[get("/data/connect/apps")]
pub async fn devices() -> Result<Vec<DeviceKey>, Refusal> {
    call(|session| async move {
        Ok(match session.someone().await {
            Ok(Some(me)) => me.keys().await.unwrap_or_default(),
            _ => Vec::new(),
        })
    })
    .await
}
