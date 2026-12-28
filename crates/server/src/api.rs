//! The contract's traits, put together from one module for each area. The HTTP API, the pages and the tools for AI apps
//! all come through here, and whatever goes wrong is in words when it leaves.

use std::sync::Arc;

use async_trait::async_trait;
use contract::*;
use store::limits::{Limit, count_against};

use crate::error::told;
use crate::people::{Person, Scope, find_key};
use crate::{Result, Server, ai, applications, counts, jobs, mail, money, people, resumes};

#[async_trait]
impl PublicApi for Server {
    async fn offer(&self) -> Reply<Offer> {
        Ok(people::read_offer(self))
    }
    async fn start_sign_in(&self, email: &str, visitor: &Visitor) -> Reply<SignInStarted> {
        told("start_sign_in", people::start_sign_in(self, email, visitor).await)
    }
    async fn verify_sign_in(&self, input: SignInVerifyInput, visitor: &Visitor) -> Reply<SignedIn> {
        told("verify_sign_in", people::verify_sign_in(self, input, visitor).await)
    }
    async fn signed_in(&self, key: &ApiKey) -> Reply<Option<Arc<dyn PersonApi>>> {
        let me = async {
            let Some(person) = find_key(self, key, Scope::Person).await? else {
                return Ok(None);
            };
            count_against(&self.db, Limit::Person, person.id).await?;
            Result::Ok(Some(Arc::new(self.api_for(person)) as Arc<dyn PersonApi>))
        };
        told("signed_in", me.await)
    }

    async fn look_for_jobs(&self, search: JobSearch, facts: Option<ResumeFacts>, visitor: &Visitor) -> Reply<JobPage> {
        let page = self.visited(visitor, jobs::look_for_jobs(self, search, facts, visitor));
        told("look_for_jobs", page.await)
    }
    async fn look_at_job(
        &self,
        listing: &ListingId,
        facts: Option<ResumeFacts>,
        visitor: &Visitor,
    ) -> Reply<JobDetail> {
        let job = self.visited(visitor, jobs::look_at_job(self, listing, facts, visitor));
        told("look_at_job", job.await)
    }
    async fn look_elsewhere(&self, search: JobSearch, visitor: &Visitor) -> Reply<Vec<WayOut>> {
        let ways = self.visited(visitor, jobs::look_elsewhere(self, search, visitor));
        told("look_elsewhere", ways.await)
    }
    async fn read_resume(&self, file: File, visitor: &Visitor) -> Reply<ResumeFacts> {
        let facts = self.visited(visitor, resumes::read_visitors_resume(self, file, visitor));
        told("read_resume", facts.await)
    }
    async fn noted(&self, how_far: FromAJob, visitor: &Visitor) -> Reply<()> {
        let noted = self.visited(visitor, counts::noted(self, how_far, visitor));
        told("noted", noted.await)
    }
}

impl Server {
    /// What someone without an account asks for counts before anything is read for it, as in `signed_in`.
    async fn visited<T>(&self, visitor: &Visitor, answer: impl Future<Output = Result<T>>) -> Result<T> {
        count_against(&self.db, Limit::Visitor, &visitor.ip).await?;
        answer.await
    }

    /// For whoever knows already who is asking.
    pub fn api_for(&self, person: Person) -> Me {
        let server = self.clone();
        Me { server, person }
    }
}

/// What one person can do here.
pub struct Me {
    server: Server,
    person: Person,
}

#[async_trait]
impl PersonApi for Me {
    fn email(&self) -> &str {
        &self.person.email
    }
    fn key_id(&self) -> &KeyId {
        &self.person.key_id
    }

    async fn account(&self) -> Reply<Account> {
        told("account", people::read_account(&self.server, &self.person).await)
    }
    async fn keys(&self) -> Reply<Vec<DeviceKey>> {
        told("keys", people::list_keys(&self.server, &self.person).await)
    }
    async fn revoke_key(&self, key: &KeyId) -> Reply<()> {
        told("revoke_key", people::revoke_key(&self.server, &self.person, key).await)
    }
    async fn delete_data(&self) -> Reply<Deleted> {
        told("delete_data", mail::delete_data(&self.server, &self.person).await)
    }

    async fn profile(&self) -> Reply<Profile> {
        told("profile", people::read_profile(&self.server, &self.person).await)
    }
    async fn update_profile(&self, patch: ProfilePatch) -> Reply<Profile> {
        told(
            "update_profile",
            people::update_profile(&self.server, &self.person, patch).await,
        )
    }
    async fn put_resume(&self, file: File) -> Reply<ResumeUploaded> {
        told(
            "put_resume",
            resumes::put_resume(&self.server, &self.person, file).await,
        )
    }
    async fn get_resume(&self) -> Reply<File> {
        told("get_resume", resumes::get_resume(&self.server, &self.person).await)
    }
    async fn delete_resume(&self) -> Reply<()> {
        told(
            "delete_resume",
            resumes::delete_resume(&self.server, &self.person).await,
        )
    }

    async fn search_jobs(&self, search: JobSearch) -> Reply<JobPage> {
        told(
            "search_jobs",
            jobs::search_jobs(&self.server, &self.person, search).await,
        )
    }
    async fn job(&self, listing: &ListingId) -> Reply<JobDetail> {
        told("job", jobs::read_job(&self.server, &self.person, listing).await)
    }
    async fn ways_out(&self, search: JobSearch) -> Reply<Vec<WayOut>> {
        told("ways_out", jobs::ways_out(&self.server, &self.person, search).await)
    }

    async fn apply(&self, input: ApplyInput) -> Reply<ApplyResult> {
        told("apply", applications::apply(&self.server, &self.person, input).await)
    }
    async fn applications(&self, list: ApplicationList) -> Reply<ApplicationPage> {
        told(
            "applications",
            applications::list_applications(&self.server, &self.person, list).await,
        )
    }
    async fn application(&self, id: &ApplicationId) -> Reply<ApplicationDetail> {
        told(
            "application",
            applications::read_application(&self.server, &self.person, id).await,
        )
    }
    async fn answer(&self, id: &ApplicationId, input: AnswersInput) -> Reply<Application> {
        told(
            "answer",
            applications::answer(&self.server, &self.person, id, input).await,
        )
    }
    async fn review(&self, id: &ApplicationId) -> Reply<Review> {
        told(
            "review",
            applications::read_review(&self.server, &self.person, id).await,
        )
    }
    async fn save_review_draft(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<()> {
        told(
            "save_review_draft",
            applications::save_draft(&self.server, &self.person, id, input).await,
        )
    }
    async fn approve(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<Application> {
        told(
            "approve",
            applications::approve(&self.server, &self.person, id, input).await,
        )
    }
    async fn reject(&self, id: &ApplicationId, review: &ReviewId) -> Reply<Application> {
        told(
            "reject",
            applications::reject(&self.server, &self.person, id, review).await,
        )
    }

    async fn inbox(&self, page: PageInput) -> Reply<MessagePage> {
        told("inbox", mail::read_inbox(&self.server, &self.person, page).await)
    }
    async fn message(&self, id: &MessageId) -> Reply<MessageDetail> {
        told("message", mail::read_message(&self.server, &self.person, id).await)
    }

    async fn start_purchase(&self, input: PurchaseInput) -> Reply<StartedPurchase> {
        told(
            "start_purchase",
            money::start_purchase(&self.server, &self.person, input).await,
        )
    }
    async fn purchase(&self, id: &PurchaseId) -> Reply<Purchase> {
        told("purchase", money::read_purchase(&self.server, &self.person, id).await)
    }
    async fn purchases(&self) -> Reply<Vec<Purchase>> {
        told("purchases", money::list_purchases(&self.server, &self.person).await)
    }

    fn resumes(&self) -> &dyn ResumeApi {
        self
    }
    fn ai(&self) -> &dyn AiApi {
        self
    }
}

#[async_trait]
impl ResumeApi for Me {
    async fn draft(&self) -> Reply<ResumeDraft> {
        told("draft", resumes::read_draft(&self.server, &self.person).await)
    }
    async fn read_upload(&self) -> Reply<ResumeDraft> {
        told("read_upload", resumes::read_upload(&self.server, &self.person).await)
    }
    async fn save_draft(&self, input: ResumeDraftInput) -> Reply<ResumeDraft> {
        told(
            "save_draft",
            resumes::save_draft(&self.server, &self.person, input).await,
        )
    }
    async fn render(&self, input: ResumeDraftInput) -> Reply<Vec<u8>> {
        told("render", resumes::render(&self.server, &self.person, input).await)
    }
    async fn pictures(&self, input: ResumeDraftInput) -> Reply<Vec<String>> {
        told(
            "pictures",
            resumes::draft_pictures(&self.server, &self.person, input).await,
        )
    }
    async fn tailored_pictures(&self, listing: &ListingId) -> Reply<Vec<String>> {
        let pictures = resumes::tailored_pictures(&self.server, &self.person, listing).await;
        told("tailored_pictures", pictures)
    }
    async fn background(&self) -> Reply<Option<ResumeDocument>> {
        told("background", resumes::read_background(&self.server, &self.person).await)
    }
    async fn check_background(&self, file: &Time, document: ResumeDocument) -> Reply<Profile> {
        told(
            "check_background",
            resumes::check_background(&self.server, &self.person, file, &document).await,
        )
    }
    async fn use_draft(&self) -> Reply<ResumeUploaded> {
        told("use_draft", resumes::use_draft(&self.server, &self.person).await)
    }
    async fn tailored(&self) -> Reply<Vec<TailoredResume>> {
        told("tailored", resumes::list_tailored(&self.server, &self.person).await)
    }
    async fn propose(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        told(
            "propose",
            resumes::propose(&self.server, &self.person, listing, document).await,
        )
    }
    async fn approve_tailored(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        let approved = resumes::approve_tailored(&self.server, &self.person, listing, document).await;
        told("approve_tailored", approved)
    }
    async fn delete_tailored(&self, listing: &ListingId) -> Reply<()> {
        told(
            "delete_tailored",
            resumes::delete_tailored(&self.server, &self.person, listing).await,
        )
    }
    async fn render_tailored(&self, listing: &ListingId) -> Reply<Vec<u8>> {
        told(
            "render_tailored",
            resumes::render_tailored(&self.server, &self.person, listing).await,
        )
    }
}

#[async_trait]
impl AiApi for Me {
    async fn status(&self) -> Reply<AiStatus> {
        told("status", ai::status(&self.server, &self.person).await)
    }
    async fn forget_computer(&self, id: &ComputerId) -> Reply<AiStatus> {
        told(
            "forget_computer",
            ai::forget_computer(&self.server, &self.person, id).await,
        )
    }
    async fn start(&self, input: AiTaskInput) -> Reply<AiTask> {
        told("start", ai::start(&self.server, &self.person, input).await)
    }
    async fn task(&self, id: &TaskId) -> Reply<AiTask> {
        told("task", ai::task(&self.server, &self.person, id).await)
    }
    async fn save_scores(&self, scores: Vec<JobScore>) -> Reply<Saved> {
        told("save_scores", ai::save_scores(&self.server, &self.person, scores).await)
    }
    async fn save_answer_drafts(&self, id: &ApplicationId, drafts: Vec<ProposedAnswer>) -> Reply<Saved> {
        told(
            "save_answer_drafts",
            ai::save_answer_drafts(&self.server, &self.person, id, drafts).await,
        )
    }
}
