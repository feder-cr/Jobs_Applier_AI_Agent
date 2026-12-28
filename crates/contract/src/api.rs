//! The one seam. The HTTP API, the pages and the tools for AI apps all go through these traits, so a rule lives in one
//! place and they can never disagree.
//!
//! There are four ways to the same [`PersonApi`]: the server itself, named calls to it from a page in the browser, the
//! HTTP API with a person's key, and one invented in memory. A server moves its work between threads and a browser
//! cannot, so each implementation says both, as the traits do:
//!
//! ```text
//! #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
//! #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
//! impl PersonApi for Mine { … }
//! ```

use crate::*;
use async_trait::async_trait;
use std::sync::Arc;

pub type Reply<T> = Result<T, ApiError>;

/// Who is asking, for limits that count a visitor and not a person.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Visitor {
    pub ip: String,
    /// The country their network is in, in two letters. None when nobody knows.
    pub country: Option<String>,
}

/// A file with its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub bytes: Vec<u8>,
    pub file_name: String,
}

/// What anyone can do.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait PublicApi: Send + Sync {
    async fn offer(&self) -> Reply<Offer>;
    async fn start_sign_in(&self, email: &str, visitor: &Visitor) -> Reply<SignInStarted>;
    async fn verify_sign_in(&self, input: SignInVerifyInput, visitor: &Visitor) -> Reply<SignedIn>;
    /// The person behind an AIHawk key, or None when it is unknown or revoked. Counts one request against their limit.
    async fn signed_in(&self, key: &ApiKey) -> Reply<Option<Arc<dyn PersonApi>>>;

    /// Open jobs for someone who is not signed in. Each says how it fits when they bring what their resume says. A search
    /// for nothing finds a little of everything in their country, the newest first.
    async fn look_for_jobs(&self, _: JobSearch, _: Option<ResumeFacts>, _: &Visitor) -> Reply<JobPage> {
        Err(only_on_the_site())
    }
    async fn look_at_job(&self, _: &ListingId, _: Option<ResumeFacts>, _: &Visitor) -> Reply<JobDetail> {
        Err(only_on_the_site())
    }
    /// For a search that found nothing. Empty where nobody can say.
    async fn look_elsewhere(&self, _: JobSearch, _: &Visitor) -> Reply<Vec<WayOut>> {
        Ok(Vec::new())
    }
    /// What a resume says that jobs can be compared with. Nothing of the file is kept.
    async fn read_resume(&self, _: File, _: &Visitor) -> Reply<ResumeFacts> {
        Err(only_on_the_site())
    }
    /// Counts for the day that this happened, and not to whom. Never a reason for a page to wait or to fail.
    async fn noted(&self, _: FromAJob, _: &Visitor) -> Reply<()> {
        Ok(())
    }
}

/// What only the pages of the site ask for. It has no address in the API.
fn only_on_the_site() -> ApiError {
    ApiError::new(404, "not_found", "There is nothing at this address.")
}

/// What a signed-in person can do. Every call is already theirs: no method takes a person's id.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait PersonApi: Send + Sync {
    fn email(&self) -> &str;
    fn key_id(&self) -> &KeyId;

    async fn account(&self) -> Reply<Account>;
    async fn keys(&self) -> Reply<Vec<DeviceKey>>;
    /// [`KeyId::CURRENT`] signs this device out.
    async fn revoke_key(&self, key: &KeyId) -> Reply<()>;
    async fn delete_data(&self) -> Reply<Deleted>;

    async fn profile(&self) -> Reply<Profile>;
    async fn update_profile(&self, patch: ProfilePatch) -> Reply<Profile>;
    async fn put_resume(&self, file: File) -> Reply<ResumeUploaded>;
    async fn get_resume(&self) -> Reply<File>;
    async fn delete_resume(&self) -> Reply<()>;

    async fn search_jobs(&self, search: JobSearch) -> Reply<JobPage>;
    async fn job(&self, listing: &ListingId) -> Reply<JobDetail>;
    /// For a search that found nothing. Empty where nobody can say.
    async fn ways_out(&self, _: JobSearch) -> Reply<Vec<WayOut>> {
        Ok(Vec::new())
    }

    async fn apply(&self, input: ApplyInput) -> Reply<ApplyResult>;
    async fn applications(&self, list: ApplicationList) -> Reply<ApplicationPage>;
    async fn application(&self, id: &ApplicationId) -> Reply<ApplicationDetail>;
    async fn answer(&self, id: &ApplicationId, input: AnswersInput) -> Reply<Application>;
    /// The filled-in form, always read fresh.
    async fn review(&self, id: &ApplicationId) -> Reply<Review>;
    async fn save_review_draft(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<()>;
    /// Sends the application. Only ever called because the person pressed the button on the form they read.
    async fn approve(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<Application>;
    async fn reject(&self, id: &ApplicationId, review: &ReviewId) -> Reply<Application>;

    async fn inbox(&self, page: PageInput) -> Reply<MessagePage>;
    async fn message(&self, id: &MessageId) -> Reply<MessageDetail>;

    async fn start_purchase(&self, input: PurchaseInput) -> Reply<StartedPurchase>;
    async fn purchase(&self, id: &PurchaseId) -> Reply<Purchase>;
    async fn purchases(&self) -> Reply<Vec<Purchase>>;

    fn resumes(&self) -> &dyn ResumeApi;
    fn ai(&self) -> &dyn AiApi;
}

/// The resume builder. The uploaded PDF stays the default; nothing here replaces it until the person says so.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait ResumeApi: Send + Sync {
    /// The saved draft, or one read from the uploaded PDF by rules, or an empty one with their details.
    async fn draft(&self) -> Reply<ResumeDraft>;
    /// Reads the uploaded PDF again and returns the result without saving it.
    async fn read_upload(&self) -> Reply<ResumeDraft>;
    async fn save_draft(&self, input: ResumeDraftInput) -> Reply<ResumeDraft>;
    /// The PDF of a draft.
    async fn render(&self, input: ResumeDraftInput) -> Reply<Vec<u8>>;
    /// The pages of a draft as pictures, one SVG each, to look at beside the editor. Empty where nothing draws them.
    async fn pictures(&self, _: ResumeDraftInput) -> Reply<Vec<String>> {
        Ok(Vec::new())
    }
    /// The work, education and skills that go with an uploaded PDF: as the person left them, or else as it was read. None
    /// without an upload.
    async fn background(&self) -> Reply<Option<ResumeDocument>> {
        Err(only_on_the_site())
    }
    /// The person has looked at them, and they go with applications from now on. `_file` is when the PDF they are from was
    /// uploaded: with another one in use by now, this is refused with 409 `resume_changed`.
    async fn check_background(&self, _file: &Time, _: ResumeDocument) -> Reply<Profile> {
        Err(only_on_the_site())
    }
    /// Makes the saved draft the resume that goes with applications.
    async fn use_draft(&self) -> Reply<ResumeUploaded>;
    async fn tailored(&self) -> Reply<Vec<TailoredResume>>;
    /// Keeps a version for one job as a proposal. Refuses invented facts: 422 `not_in_resume`.
    async fn propose(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume>;
    async fn approve_tailored(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume>;
    async fn delete_tailored(&self, listing: &ListingId) -> Reply<()>;
    async fn render_tailored(&self, listing: &ListingId) -> Reply<Vec<u8>>;
    async fn tailored_pictures(&self, _: &ListingId) -> Reply<Vec<String>> {
        Ok(Vec::new())
    }
}

/// The person's own AI: what is connected, and the work it does for them.
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait AiApi: Send + Sync {
    async fn status(&self) -> Reply<AiStatus>;
    async fn forget_computer(&self, id: &ComputerId) -> Reply<AiStatus>;
    async fn start(&self, input: AiTaskInput) -> Reply<AiTask>;
    async fn task(&self, id: &TaskId) -> Reply<AiTask>;
    /// What an AI outside AIHawk worked out. Same checks as our own tasks.
    async fn save_scores(&self, scores: Vec<JobScore>) -> Reply<Saved>;
    async fn save_answer_drafts(&self, id: &ApplicationId, drafts: Vec<ProposedAnswer>) -> Reply<Saved>;
}

/// The hands of an AI app in a person's name. It is a type of its own around the [`PersonApi`], so that sending,
/// approving, answering an employer and buying are not there to call, whatever tools are added later:
///
/// ```compile_fail,E0599
/// # use contract::{AgentApi, ApplicationId, ReviewDraftInput};
/// async fn send(agent: AgentApi, id: ApplicationId, input: ReviewDraftInput) {
///     agent.approve(&id, input).await;
/// }
/// ```
#[derive(Clone)]
pub struct AgentApi(Arc<dyn PersonApi>);

impl AgentApi {
    pub fn new(person: Arc<dyn PersonApi>) -> Self {
        Self(person)
    }

    pub async fn profile(&self) -> Reply<Profile> {
        self.0.profile().await
    }

    pub async fn update_search(&self, search: SearchPatch) -> Reply<Search> {
        let patch = ProfilePatch {
            search: Some(search),
            details: None,
        };
        Ok(self.0.update_profile(patch).await?.search)
    }

    pub async fn resume(&self) -> Reply<ResumeDocument> {
        Ok(self.0.resumes().draft().await?.document)
    }

    pub async fn propose_resume(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        self.0.resumes().propose(listing, document).await
    }

    pub async fn search_jobs(&self, search: JobSearch) -> Reply<JobPage> {
        self.0.search_jobs(search).await
    }

    pub async fn job(&self, listing: &ListingId) -> Reply<JobDetail> {
        self.0.job(listing).await
    }

    pub async fn save_scores(&self, scores: Vec<JobScore>) -> Reply<Saved> {
        self.0.ai().save_scores(scores).await
    }

    /// Has forms filled in. Always with a review: the person reads each one and sends it themselves.
    pub async fn prepare(&self, request_id: RequestId, listings: Vec<ListingId>) -> Reply<ApplyResult> {
        let jobs = listings
            .into_iter()
            .map(|listing_id| WhichJob::Listing { listing_id })
            .collect();
        self.0
            .apply(ApplyInput {
                request_id,
                review: Some(true),
                jobs,
            })
            .await
    }

    pub async fn applications(&self, list: ApplicationList) -> Reply<ApplicationPage> {
        self.0.applications(list).await
    }

    pub async fn application(&self, id: &ApplicationId) -> Reply<ApplicationDetail> {
        self.0.application(id).await
    }

    pub async fn review(&self, id: &ApplicationId) -> Reply<Review> {
        self.0.review(id).await
    }

    /// Kept beside the questions as proposals, which the person uses or not.
    pub async fn save_answer_drafts(&self, id: &ApplicationId, drafts: Vec<ProposedAnswer>) -> Reply<Saved> {
        self.0.ai().save_answer_drafts(id, drafts).await
    }

    pub async fn messages(&self, page: PageInput) -> Reply<MessagePage> {
        self.0.inbox(page).await
    }

    pub async fn message(&self, id: &MessageId) -> Reply<MessageDetail> {
        self.0.message(id).await
    }
}
