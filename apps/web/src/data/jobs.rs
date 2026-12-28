//! What the page of jobs asks of the server: what stands around a search, the jobs it finds, one of them, and the one yes
//! to a set of applications.
use super::Refusal;
use contract::{Account, ApplyInput, ApplyResult, JobDetail, JobPage, ListingId, MissingPart, Search, WayOut};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, fit, invalid};
#[cfg(feature = "server")]
use contract::{ApiError, JobSearch, PersonApi, ProfilePatch, SearchPatch, Typed};
#[cfg(feature = "server")]
use rules::search::Wanted;

/// What is known of the person before anything is looked for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Around {
    /// The search the page opens with.
    pub saved: Search,
    /// What has to be there before they can apply.
    pub missing: Vec<MissingPart>,
    /// None when it cannot be read, which keeps nobody from looking.
    pub account: Option<Account>,
}

#[get("/data/jobs/around")]
pub async fn around() -> Result<Around, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let (profile, account) = tokio::join!(me.profile(), me.account());
        let profile = profile?;
        Ok(Around {
            saved: profile.search,
            missing: profile.ready.missing,
            account: account.ok(),
        })
    })
    .await
}

/// The search in the query of an address, or the one they saved. Nothing in it is refused: what does not fit is left out,
/// as it is where the address is opened.
#[cfg(feature = "server")]
async fn asked_for(me: &dyn PersonApi, search: Option<String>) -> Result<JobSearch, ApiError> {
    let wanted = match search.as_deref().and_then(Wanted::read) {
        Some(wanted) => wanted,
        None => Wanted::saved(me.profile().await?.search),
    };
    Ok(wanted.ask_for())
}

/// One page of jobs. `cursor` is what the page before it ended with.
#[get("/data/jobs?search&cursor")]
pub async fn find(search: Option<String>, cursor: Option<String>) -> Result<JobPage, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let search = asked_for(&*me, search).await?;
        me.search_jobs(fit(JobSearch { cursor, ..search })?).await
    })
    .await
}

/// For a search that found nothing: what to let go of. It costs a few searches, so it is asked for once.
#[get("/data/jobs/ways?search")]
pub async fn ways_out(search: Option<String>) -> Result<Vec<WayOut>, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let search = asked_for(&*me, search).await?;
        me.ways_out(fit(search)?).await
    })
    .await
}

#[get("/data/jobs/one?listing")]
pub async fn job(listing: ListingId) -> Result<JobDetail, Refusal> {
    call(|session| async move {
        let listing = Typed::<1, 128>::new(listing.as_str()).ok_or_else(invalid)?;
        session
            .person()
            .await?
            .job(&ListingId::new(listing.into_string()))
            .await
    })
    .await
}

/// Keeps a search, so that the page opens with it. The answer is what is kept now.
#[post("/data/jobs/keep")]
pub async fn keep_search(search: String) -> Result<Search, Refusal> {
    call(|session| async move {
        let search = Wanted::read(&search).ok_or_else(invalid)?.to_save();
        let patch = fit(ProfilePatch {
            details: None,
            search: Some(SearchPatch {
                titles: Some(search.titles),
                places: Some(search.places),
                remote: Some(search.remote),
                exclude: Some(search.exclude),
                posted_within_days: Some(search.posted_within_days),
                workplace: Some(search.workplace),
                level: Some(search.level),
                employment: Some(search.employment),
                field: Some(search.field),
                pay_from: Some(search.pay_from),
                pay_currency: Some(search.pay_currency),
                company: Some(search.company),
                exclude_company: Some(search.exclude_company),
                visa: Some(search.visa),
                no_clearance: Some(search.no_clearance),
            }),
        })?;
        Ok(session.person().await?.update_profile(patch).await?.search)
    })
    .await
}

/// The person's one yes to these jobs. The same `request_id` again is the same yes.
#[post("/data/jobs/apply")]
pub async fn apply(asked: ApplyInput) -> Result<ApplyResult, Refusal> {
    call(|session| async move { session.person().await?.apply(fit(asked)?).await }).await
}
