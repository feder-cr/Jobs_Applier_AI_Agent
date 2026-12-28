//! What the page of jobs asks of the server: what stands around a search, the jobs it finds, one of them, and the one yes
//! to a set of applications.
use super::Refusal;
use super::person::Pdf;
use contract::{
    Account, ApplyInput, ApplyResult, FromAJob, JobDetail, JobPage, ListingId, MissingPart, Search, WayOut,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use super::person::as_file;
#[cfg(feature = "server")]
use crate::server::{Session, call, fit, invalid, search_for};
#[cfg(feature = "server")]
use contract::{JobSearch, PersonApi, ProfilePatch, Reply, ResumeFacts, SearchPatch, Typed};
#[cfg(feature = "server")]
use rules::countries::country_in_words;
#[cfg(feature = "server")]
use rules::search::{Wanted, empty_search};
#[cfg(feature = "server")]
use std::sync::Arc;

/// What is known before anything is looked for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Around {
    /// The search the page opens with.
    pub saved: Search,
    /// What has to be there before they can apply. Nothing is said of it to who is not signed in.
    pub missing: Vec<MissingPart>,
    /// They have not looked over the work and education in their resume, which many forms ask for.
    #[serde(default)]
    pub to_check: bool,
    /// None when it cannot be read, which keeps nobody from looking, and for who is not signed in.
    pub account: Option<Account>,
    /// The country that a visitor sees the jobs of who has not said where to look, as in a sentence: "the Netherlands".
    #[serde(default)]
    pub country: Option<String>,
}

#[get("/data/jobs/around")]
pub async fn around() -> Result<Around, Refusal> {
    call(|session| async move {
        let Some(me) = session.someone().await? else {
            return Ok(Around {
                saved: empty_search(),
                missing: vec![],
                to_check: false,
                account: None,
                country: session.visitor().country.as_deref().and_then(country_in_words),
            });
        };
        let (profile, account) = tokio::join!(me.profile(), me.account());
        let profile = profile?;
        Ok(Around {
            saved: profile.search,
            missing: profile.ready.missing,
            to_check: profile.ready.to_check,
            account: account.ok(),
            country: None,
        })
    })
    .await
}

/// The search in the query of an address, or the one they saved. Nothing in it is refused: what does not fit is left out,
/// as it is where the address is opened.
#[cfg(feature = "server")]
async fn asked_for(me: Option<&Arc<dyn PersonApi>>, search: Option<String>) -> Reply<JobSearch> {
    let wanted = match (search.as_deref().and_then(Wanted::read), me) {
        (Some(wanted), _) => wanted,
        (None, Some(me)) => Wanted::saved(me.profile().await?.search),
        (None, None) => Wanted::saved(empty_search()),
    };
    Ok(wanted.ask_for())
}

/// Who asks, if anyone is signed in. `mine`: the page was drawn for somebody. Signed out meanwhile, they are told so,
/// because what a visitor sees would look as if their applications were gone.
#[cfg(feature = "server")]
async fn asker(session: &Session, mine: Option<bool>) -> Reply<Option<Arc<dyn PersonApi>>> {
    match mine {
        Some(true) => session.person().await.map(Some),
        _ => session.someone().await,
    }
}

/// For anyone. Who is signed in has a resume of their own, and `resume` is what somebody else's says.
#[cfg(feature = "server")]
async fn look_for(
    session: Session,
    search: Option<String>,
    cursor: Option<String>,
    resume: Option<ResumeFacts>,
    mine: Option<bool>,
) -> Reply<JobPage> {
    let me = asker(&session, mine).await?;
    let search = asked_for(me.as_ref(), search).await?;
    let search = fit(JobSearch { cursor, ..search })?;
    match me {
        Some(me) => me.search_jobs(search).await,
        None => session.api().look_for_jobs(search, resume, session.visitor()).await,
    }
}

#[cfg(feature = "server")]
async fn look_at(
    session: Session,
    listing: ListingId,
    resume: Option<ResumeFacts>,
    mine: Option<bool>,
) -> Reply<JobDetail> {
    let listing = Typed::<1, 128>::new(listing.as_str()).ok_or_else(invalid)?;
    let listing = ListingId::new(listing.into_string());
    match asker(&session, mine).await? {
        Some(me) => me.job(&listing).await,
        None => session.api().look_at_job(&listing, resume, session.visitor()).await,
    }
}

/// One page of jobs. `cursor` is what the page before it ended with.
#[get("/data/jobs?search&cursor&mine")]
pub async fn find(search: Option<String>, cursor: Option<String>, mine: Option<bool>) -> Result<JobPage, Refusal> {
    call(|session| look_for(session, search, cursor, None, mine)).await
}

/// For a search that found nothing: what to let go of. It costs a few searches, so it is asked for once.
#[get("/data/jobs/ways?search")]
pub async fn ways_out(search: Option<String>) -> Result<Vec<WayOut>, Refusal> {
    call(|session| async move {
        let me = session.someone().await?;
        let search = fit(asked_for(me.as_ref(), search).await?)?;
        match me {
            Some(me) => me.ways_out(search).await,
            None => session.api().look_elsewhere(search, session.visitor()).await,
        }
    })
    .await
}

#[get("/data/jobs/one?listing&mine")]
pub async fn job(listing: ListingId, mine: Option<bool>) -> Result<JobDetail, Refusal> {
    call(|session| look_at(session, listing, None, mine)).await
}

/// What a resume says that jobs can be compared with, as the server wrote it down. A page only keeps it and sends it along,
/// so nothing in the browser has to know what is in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Facts(String);

#[cfg(feature = "server")]
impl Facts {
    fn of(facts: &ResumeFacts) -> Reply<Self> {
        serde_json::to_string(facts).map(Self).map_err(|_| invalid())
    }

    /// It was in a browser meanwhile, so it can be anything.
    fn open(&self) -> Reply<ResumeFacts> {
        fit(serde_json::from_str(&self.0).map_err(|_| invalid())?)
    }
}

/// What was read in a resume, and the search it makes. Both stay with who gave it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Read {
    pub facts: Facts,
    /// As in an address.
    pub search: String,
}

/// Reads the resume of someone who is not signed in. Nothing of it is kept here.
#[post("/data/jobs/resume")]
pub async fn read_resume(pdf: Pdf) -> Result<Read, Refusal> {
    call(|session| async move {
        let facts = session.api().read_resume(as_file(pdf)?, session.visitor()).await?;
        Ok(Read {
            search: search_for(&facts, session.visitor()).write(),
            facts: Facts::of(&facts)?,
        })
    })
    .await
}

/// The jobs beside what the resume of a visitor says. It comes in the body, so that it is in no address and no log.
#[post("/data/jobs/compared")]
pub async fn find_compared(search: Option<String>, cursor: Option<String>, resume: Facts) -> Result<JobPage, Refusal> {
    call(|session| async move { look_for(session, search, cursor, Some(resume.open()?), None).await }).await
}

#[post("/data/jobs/compared/one")]
pub async fn job_compared(listing: ListingId, resume: Facts) -> Result<JobDetail, Refusal> {
    call(|session| async move { look_at(session, listing, Some(resume.open()?), None).await }).await
}

/// How far a visitor came who wants to apply. It is counted, without who it was.
#[post("/data/jobs/noted")]
pub async fn noted(how_far: FromAJob) -> Result<(), Refusal> {
    call(|session| async move { session.api().noted(how_far, session.visitor()).await }).await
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
