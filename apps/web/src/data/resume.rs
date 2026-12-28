//! What the pages about the resume ask of the server: the one a person writes, its pages as pictures, and its versions
//! for one job each.
use super::Refusal;
use contract::{
    ListingId, Profile, ResumeDocument, ResumeDraft, ResumeDraftInput, ResumeFile, TailoredResume, TailoredState, Time,
};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, fit, invalid};
#[cfg(feature = "server")]
use contract::{ApiError, PersonApi, Reply, Typed};

/// Everything the builder opens with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Desk {
    /// The address they sign in with, for what is kept in this browser of what was written. It is the same when they had to
    /// sign in again meanwhile.
    pub who: String,
    pub draft: ResumeDraft,
    /// The file that goes with applications now.
    pub in_use: Option<ResumeFile>,
    /// That file is what comes out of the draft.
    pub is_used: bool,
    pub made: Vec<Made>,
}

/// A version for one job, for its row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub listing_id: ListingId,
    pub job_title: Option<String>,
    pub company: Option<String>,
    pub state: TailoredState,
    pub changes: usize,
    pub created_at: Time,
}

#[cfg(feature = "server")]
impl Made {
    fn of(made: TailoredResume) -> Self {
        Self {
            changes: made.changes.len(),
            listing_id: made.listing_id,
            job_title: made.job_title,
            company: made.company,
            state: made.state,
            created_at: made.created_at,
        }
    }
}

/// Nothing was written since the draft went into use, and the same PDF comes out of it. One that was uploaded later has
/// another size.
#[cfg(feature = "server")]
async fn is_used(me: &dyn PersonApi, draft: &ResumeDraft, in_use: Option<&ResumeFile>) -> bool {
    let (Some(file), Some(saved)) = (in_use, draft.updated_at.as_ref().and_then(Time::utc)) else {
        return false;
    };
    if file.uploaded_at.utc().is_none_or(|at| at < saved) {
        return false;
    }
    let drawn = me.resumes().render(written(draft.clone(), None)).await;
    drawn.is_ok_and(|pdf| i64::try_from(pdf.len()) == Ok(file.bytes))
}

#[cfg(feature = "server")]
fn written(draft: ResumeDraft, replaces: Option<Option<Time>>) -> ResumeDraftInput {
    ResumeDraftInput {
        document: draft.document,
        look: draft.look,
        unsure: Some(draft.unsure),
        replaces,
    }
}

#[get("/data/resume/desk")]
pub async fn resume_desk() -> Result<Desk, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let resumes = me.resumes();
        let (draft, profile, made) = tokio::try_join!(resumes.draft(), me.profile(), resumes.tailored())?;
        Ok(Desk {
            who: me.email().to_owned(),
            is_used: is_used(&*me, &draft, profile.resume.as_ref()).await,
            draft,
            in_use: profile.resume,
            made: made.into_iter().map(Made::of).collect(),
        })
    })
    .await
}

/// When it was saved, to say with the next one what that one takes the place of.
#[post("/data/resume/save")]
pub async fn save_resume(draft: ResumeDraftInput) -> Result<Time, Refusal> {
    call(|session| async move {
        let saved = session.person().await?.resumes().save_draft(fit(draft)?).await?;
        saved.updated_at.ok_or_else(invalid)
    })
    .await
}

/// The person's yes: what is on their screen, saved at `saved`, goes with their applications from now on.
#[post("/data/resume/use")]
pub async fn use_resume(saved: Time) -> Result<ResumeFile, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        if me.resumes().draft().await?.updated_at != Some(saved) {
            let words = "Your resume was changed in another tab or app. Look at it again first.";
            return Err(ApiError::new(409, "draft_changed", words));
        }
        Ok(me.resumes().use_draft().await?.resume)
    })
    .await
}

/// The work and education that go with an uploaded PDF. None when their resume was written here.
#[get("/data/resume/background")]
pub async fn background() -> Result<Option<ResumeDocument>, Refusal> {
    call(|session| async move { session.person().await?.resumes().background().await }).await
}

/// The person has looked at them, and they go with applications from now on.
#[post("/data/resume/background/check")]
pub async fn check_background(file: Time, document: ResumeDocument) -> Result<Profile, Refusal> {
    call(|session| async move {
        session
            .person()
            .await?
            .resumes()
            .check_background(&file, fit(document)?)
            .await
    })
    .await
}

/// What their PDF says. Nothing is saved.
#[post("/data/resume/read")]
pub async fn read_resume_again() -> Result<ResumeDraft, Refusal> {
    call(|session| async move { session.person().await?.resumes().read_upload().await }).await
}

/// The PDF they just uploaded takes the place of what they had begun to write.
#[post("/data/resume/start")]
pub async fn start_from_upload(replaces: Option<Time>) -> Result<(), Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let read = me.resumes().read_upload().await?;
        me.resumes().save_draft(written(read, Some(replaces))).await?;
        Ok(())
    })
    .await
}

/// What is being written, as pictures of its pages: an SVG each.
#[post("/data/resume/pages")]
pub async fn resume_pages(draft: ResumeDraftInput) -> Result<Vec<String>, Refusal> {
    call(|session| async move { session.person().await?.resumes().pictures(fit(draft)?).await }).await
}

/// The same as the PDF, to keep.
#[post("/data/resume/pdf")]
pub async fn resume_pdf(draft: ResumeDraftInput) -> Result<Vec<u8>, Refusal> {
    call(|session| async move { session.person().await?.resumes().render(fit(draft)?).await }).await
}

/// What the page of one job's version opens with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForJob {
    pub who: String,
    /// None while nobody has made one.
    pub version: Option<Version>,
    /// None when the job cannot be read now, or is not open any more.
    pub job: Option<JobName>,
    /// Without a resume there is nothing to make a version of.
    pub has_resume: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub made: TailoredResume,
    /// Their own resume as it is now.
    pub own: ResumeDocument,
    /// There is an application to this job already, with the resume it was prepared with.
    pub is_prepared: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobName {
    pub title: String,
    pub company: String,
    pub logo: Option<String>,
}

#[cfg(feature = "server")]
fn job_id(listing: &str) -> Reply<ListingId> {
    let id = Typed::<1, 128>::new(listing).ok_or_else(invalid)?;
    Ok(ListingId::new(id.into_string()))
}

/// None when there is no such job, and no version for it.
#[get("/data/resume/for?listing")]
pub async fn resume_for(listing: String) -> Result<Option<ForJob>, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let Ok(listing) = job_id(&listing) else { return Ok(None) };
        let resumes = me.resumes();
        let (made, job) = tokio::join!(resumes.tailored(), me.job(&listing));
        let made = made?.into_iter().find(|one| one.listing_id == listing);
        if made.is_none() && job.as_ref().is_err_and(|refusal| refusal.code == "job_not_found") {
            return Ok(None);
        }
        let job = job.ok().map(|detail| detail.job);
        let (version, has_resume) = match made {
            Some(made) => {
                let version = Version {
                    made,
                    own: resumes.draft().await?.document,
                    is_prepared: job.as_ref().is_some_and(|job| job.application.is_some()),
                };
                (Some(version), true)
            }
            None => (None, me.profile().await?.resume.is_some()),
        };
        Ok(Some(ForJob {
            who: me.email().to_owned(),
            version,
            has_resume,
            job: job.map(|job| JobName {
                title: job.title,
                company: job.company,
                logo: job.logo,
            }),
        }))
    })
    .await
}

/// The person's yes to a version, as they read it and with their own changes. Nothing is sent.
#[post("/data/resume/for/approve")]
pub async fn approve_resume(listing: String, document: ResumeDocument) -> Result<(), Refusal> {
    call(|session| async move {
        let (listing, document) = (job_id(&listing)?, fit(document)?);
        let me = session.person().await?;
        me.resumes().approve_tailored(&listing, document).await?;
        Ok(())
    })
    .await
}

#[post("/data/resume/for/delete")]
pub async fn delete_resume_for(listing: String) -> Result<(), Refusal> {
    call(|session| async move {
        let listing = job_id(&listing)?;
        session.person().await?.resumes().delete_tailored(&listing).await
    })
    .await
}
