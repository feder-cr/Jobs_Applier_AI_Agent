//! What the pages about the person ask of the server: their profile and resume, their packs, and their account.
use super::Refusal;
use contract::{Account, AiProviderId, ApiError, Deleted, DeviceKey, Profile, ProfilePatch, Purchase, PurchaseId};
use dioxus::fullstack::{ClientRequest, ClientResponse, IntoRequest, RequestError};
use dioxus::html::FileData;
use dioxus::prelude::*;
use rules::links::{DELETE_WORDS, encoded};
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, fit, invalid};
#[cfg(feature = "server")]
use contract::{File, KeyId, PackSize, PurchaseInput, PurchaseStatus, Typed};

/// What the pages with the forms open with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    /// The address they sign in with, for what is kept in this browser of what was typed. It is the same when they had to
    /// sign in again meanwhile.
    pub who: String,
    pub profile: Profile,
}

#[get("/data/profile")]
pub async fn profile() -> Result<Own, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        Ok(Own {
            who: me.email().to_owned(),
            profile: me.profile().await?,
        })
    })
    .await
}

/// Only what is in the patch changes.
#[post("/data/profile/save")]
pub async fn save_profile(patch: ProfilePatch) -> Result<Profile, Refusal> {
    call(|session| async move { session.person().await?.update_profile(fit(patch)?).await }).await
}

/// A PDF on its way to the server: its bytes are the whole body, and its name is in a header, so that no log has it.
pub struct Pdf {
    pub name: String,
    pub bytes: Vec<u8>,
}

const NAME: &str = "x-file-name";

impl Pdf {
    /// As in `<input accept>`.
    pub const KINDS: &str = "application/pdf,.pdf";

    /// What someone chose or dropped, or why it cannot be a resume.
    pub async fn from_file(file: FileData) -> Result<Self, ApiError> {
        let name = file.name();
        if let Some(why) = refuses(&name, file.size()) {
            return Err(ApiError::new(0, "refused", why));
        }
        let unread = |_| ApiError::new(0, "unread", "This file could not be opened. Choose it once more.");
        let bytes = file.read_bytes().await.map_err(unread)?.into();
        Ok(Self { name, bytes })
    }
}

impl IntoRequest for Pdf {
    async fn into_request(self, request: ClientRequest) -> Result<ClientResponse, RequestError> {
        let request = request.header("content-type", "application/pdf")?;
        request
            .header(NAME, encoded(&self.name))?
            .send_raw_bytes(self.bytes)
            .await
    }
}

#[cfg(feature = "server")]
impl<S: Send + Sync> axum::extract::FromRequest<S> for Pdf {
    type Rejection = axum::extract::rejection::BytesRejection;

    async fn from_request(request: axum::extract::Request, state: &S) -> Result<Self, Self::Rejection> {
        let name = request.headers().get(NAME).map_or(&[][..], |name| name.as_bytes());
        let name = percent_encoding::percent_decode(name).decode_utf8_lossy().into_owned();
        // The router's limit lets a whole resume through, and little more.
        let bytes = bytes::Bytes::from_request(request, state).await?;
        Ok(Self {
            name,
            bytes: bytes.into(),
        })
    }
}

const TOO_LARGE: &str = "This file is over 4 MB. Save a smaller PDF and try again.";

/// Why a file cannot be a resume, as far as its name and its size tell. The rest shows when the server reads it.
fn refuses(name: &str, bytes: u64) -> Option<&'static str> {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending);
    if !ending.is_some_and(|ending| ending.eq_ignore_ascii_case("pdf")) {
        return Some("This file is not a PDF. Save your resume as a PDF and try again.");
    }
    (bytes > contract::MAX_RESUME_BYTES as u64).then_some(TOO_LARGE)
}

#[cfg(feature = "server")]
pub fn as_file(Pdf { name, bytes }: Pdf) -> Result<File, ApiError> {
    if bytes.len() > contract::MAX_RESUME_BYTES {
        return Err(ApiError::new(413, "resume_too_large", TOO_LARGE));
    }
    Ok(File { bytes, file_name: name })
}

/// What the resume says fills in what is still empty in the profile, and nothing else.
#[post("/data/resume")]
pub async fn upload_resume(pdf: Pdf) -> Result<Profile, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        me.put_resume(as_file(pdf)?).await?;
        me.profile().await
    })
    .await
}

#[post("/data/resume/delete")]
pub async fn delete_resume() -> Result<Profile, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        me.delete_resume().await?;
        me.profile().await
    })
    .await
}

/// What there is to buy, and what was bought, the newest first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shop {
    pub account: Account,
    pub bought: Vec<Purchase>,
}

/// Closing the checkout leaves an unpaid one behind each time. Only a fresh one can still turn into a payment.
#[cfg(feature = "server")]
fn is_shown(one: &Purchase, now: chrono::DateTime<chrono::Utc>) -> bool {
    let is_fresh = |at| now - at < chrono::TimeDelta::hours(1);
    one.status != PurchaseStatus::Pending || one.created_at.utc().is_some_and(is_fresh)
}

#[get("/data/packs")]
pub async fn packs() -> Result<Shop, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let (account, bought) = tokio::try_join!(me.account(), me.purchases())?;
        let now = chrono::Utc::now();
        Ok(Shop {
            account,
            bought: bought.into_iter().filter(|one| is_shown(one, now)).collect(),
        })
    })
    .await
}

/// Starts a purchase, and says where its checkout is. Nothing is paid here.
#[post("/data/packs/buy")]
pub async fn buy(applications: i64) -> Result<String, Refusal> {
    call(|session| async move {
        let applications = PackSize::try_from(applications).map_err(|_| invalid())?;
        let me = session.person().await?;
        Ok(me.start_purchase(PurchaseInput { applications }).await?.checkout_url)
    })
    .await
}

/// A purchase that someone waits for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bought {
    pub purchase: Purchase,
    /// How many can be sent now. None when that cannot be read, which is no reason not to say that the payment is there.
    pub left: Option<i64>,
}

/// None when this person made no such purchase.
#[get("/data/packs/purchase?id")]
pub async fn purchase(id: PurchaseId) -> Result<Option<Bought>, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let purchase = match me.purchase(&id).await {
            Err(refusal) if refusal.status == 404 => return Ok(None),
            read => read?,
        };
        let left = me.account().await.ok().map(|account| account.applications_left.total);
        Ok(Some(Bought { purchase, left }))
    })
    .await
}

/// Who is signed in, and with what.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    pub email: String,
    pub keys: Vec<DeviceKey>,
}

#[get("/data/account")]
pub async fn account() -> Result<Mine, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        Ok(Mine {
            keys: me.keys().await?,
            email: me.email().to_owned(),
        })
    })
    .await
}

/// Signs another device or an app out.
#[post("/data/account/sign-out")]
pub async fn sign_out_other(key: String) -> Result<(), Refusal> {
    call(|session| async move {
        let key = Typed::<1, 200>::new(&key).ok_or_else(invalid)?;
        session.person().await?.revoke_key(&KeyId::new(key.into_string())).await
    })
    .await
}

/// Whether they typed the words that delete everything.
pub fn agrees_to_delete(typed: &str) -> bool {
    typed.trim().to_lowercase() == DELETE_WORDS
}

/// Only with the words that say so.
#[post("/data/account/delete")]
pub async fn delete_data(typed: String) -> Result<Deleted, Refusal> {
    call(|session| async move {
        if !agrees_to_delete(&typed) {
            return Err(invalid());
        }
        session.person().await?.delete_data().await
    })
    .await
}

/// What the page of places on a phone says beside the frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Places {
    pub email: String,
    /// The plan that does the thinking now.
    pub ai: Option<AiProviderId>,
}

#[get("/data/you")]
pub async fn places() -> Result<Places, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        // A place without a word beside it is still a place.
        let ai = me.ai().status().await.ok().and_then(|status| status.active);
        Ok(Places {
            email: me.email().to_owned(),
            ai,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Time;

    #[test]
    fn a_file_that_cannot_be_a_resume_is_told_before_it_is_sent() {
        let most = contract::MAX_RESUME_BYTES as u64;
        for name in ["Ada Rossi.pdf", "ada.v2.PDF"] {
            assert_eq!(refuses(name, most), None, "{name}");
        }
        for name in ["ada.docx", "ada.pdf.exe", "pdf", ""] {
            assert!(refuses(name, 10).is_some_and(|why| why.contains("not a PDF")), "{name}");
        }
        assert!(refuses("ada.pdf", most + 1).is_some_and(|why| why.contains("over 4 MB")));
    }

    #[test]
    fn a_checkout_that_was_closed_long_ago_is_no_purchase() {
        let now = chrono::DateTime::UNIX_EPOCH + chrono::TimeDelta::days(20_000);
        let bought = |status, minutes| {
            let created_at = Time::from(now - chrono::TimeDelta::minutes(minutes));
            let purchase = Purchase {
                purchase_id: "pur_1".into(),
                status,
                applications: 100,
                taken_back: 0,
                amount_cents: 600,
                created_at,
                paid_at: None,
            };
            is_shown(&purchase, now)
        };
        assert!(bought(PurchaseStatus::Pending, 59));
        assert!(!bought(PurchaseStatus::Pending, 61));
        assert!(bought(PurchaseStatus::Paid, 61) && bought(PurchaseStatus::Refunded, 61));
    }

    #[test]
    fn only_the_typed_words_delete_everything() {
        assert!(agrees_to_delete(" Delete my data "));
        for other in [
            "",
            "delete",
            "delete my  data",
            "delete my data!",
            "do not delete my data",
        ] {
            assert!(!agrees_to_delete(other), "{other}");
        }
    }
}
