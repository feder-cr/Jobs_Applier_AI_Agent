//! The traits of the contract, over HTTP.

use crate::calls::{self, Call};
use crate::door::Door;
use async_trait::async_trait;
use contract::*;
use serde::de::DeserializeOwned;
use std::sync::Arc;

/// What anyone can do.
pub struct Site(Door);

impl Site {
    pub fn new(door: Door) -> Self {
        Self(door)
    }
}

/// The site sees for itself where a visitor comes from, so what is said of them here goes nowhere.
#[async_trait]
impl PublicApi for Site {
    async fn offer(&self) -> Reply<Offer> {
        Ok(self.0.read(&calls::offer()).await?)
    }

    async fn start_sign_in(&self, email: &str, _: &Visitor) -> Reply<SignInStarted> {
        Ok(self.0.read(&calls::start_sign_in(email)).await?)
    }

    async fn verify_sign_in(&self, input: SignInVerifyInput, _: &Visitor) -> Reply<SignedIn> {
        let call = calls::verify_sign_in(&input.sign_in_id, &input.code, &input.device);
        Ok(self.0.read(&call).await?)
    }

    async fn signed_in(&self, key: &ApiKey) -> Reply<Option<Arc<dyn PersonApi>>> {
        match Person::new(self.0.clone(), key).await {
            Ok(person) => Ok(Some(Arc::new(person))),
            Err(refusal) if refusal.status == 401 => Ok(None),
            Err(refusal) => Err(refusal),
        }
    }
}

/// One person, signed in with a key of theirs.
pub struct Person {
    door: Door,
    email: String,
    key_id: KeyId,
}

impl Person {
    pub async fn new(door: Door, key: &ApiKey) -> Reply<Self> {
        let door = door.with_key(key.clone());
        let email = door.read(&calls::account()).await?.email;
        let mut keys = door.read(&calls::keys()).await?.keys;
        keys.retain(|key| key.current);
        let key_id = keys.pop().map_or_else(|| KeyId::new(KeyId::CURRENT), |key| key.key_id);
        Ok(Self { door, email, key_id })
    }

    async fn ask<T: DeserializeOwned>(&self, call: Call<T>) -> Reply<T> {
        Ok(self.door.read(&call).await?)
    }

    async fn file(&self, call: Call<Vec<u8>>) -> Reply<Vec<u8>> {
        Ok(self.door.file(&call).await?)
    }
}

#[async_trait]
impl PersonApi for Person {
    fn email(&self) -> &str {
        &self.email
    }

    fn key_id(&self) -> &KeyId {
        &self.key_id
    }

    async fn account(&self) -> Reply<Account> {
        self.ask(calls::account()).await
    }

    async fn keys(&self) -> Reply<Vec<DeviceKey>> {
        Ok(self.ask(calls::keys()).await?.keys)
    }

    async fn revoke_key(&self, key: &KeyId) -> Reply<()> {
        self.ask(calls::revoke_key(key)).await
    }

    async fn delete_data(&self) -> Reply<Deleted> {
        Ok(self.ask(calls::delete_data()).await?.unwrap_or(Deleted { done: true }))
    }

    async fn profile(&self) -> Reply<Profile> {
        self.ask(calls::profile()).await
    }

    async fn update_profile(&self, patch: ProfilePatch) -> Reply<Profile> {
        self.ask(calls::update_profile(&patch)).await
    }

    async fn put_resume(&self, file: File) -> Reply<ResumeUploaded> {
        self.ask(calls::put_resume(file)).await
    }

    /// Its name is in the profile. Over HTTP it stands only in a header that browsers read.
    async fn get_resume(&self) -> Reply<File> {
        let bytes = self.file(calls::resume()).await?;
        let kept = self.ask(calls::profile()).await?.resume;
        let file_name = kept.map_or_else(|| "resume.pdf".into(), |kept| kept.file_name);
        Ok(File { bytes, file_name })
    }

    async fn delete_resume(&self) -> Reply<()> {
        self.ask(calls::delete_resume()).await
    }

    async fn search_jobs(&self, search: JobSearch) -> Reply<JobPage> {
        self.ask(calls::jobs(&search)).await
    }

    async fn job(&self, listing: &ListingId) -> Reply<JobDetail> {
        self.ask(calls::job(listing)).await
    }

    async fn apply(&self, input: ApplyInput) -> Reply<ApplyResult> {
        self.ask(calls::apply(&input)).await
    }

    async fn applications(&self, list: ApplicationList) -> Reply<ApplicationPage> {
        self.ask(calls::applications(&list)).await
    }

    async fn application(&self, id: &ApplicationId) -> Reply<ApplicationDetail> {
        self.ask(calls::application(id)).await
    }

    async fn answer(&self, id: &ApplicationId, input: AnswersInput) -> Reply<Application> {
        self.ask(calls::answer(id, &input)).await
    }

    async fn review(&self, id: &ApplicationId) -> Reply<Review> {
        self.ask(calls::review(id)).await
    }

    async fn save_review_draft(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<()> {
        self.ask(calls::save_review_draft(id, &input)).await
    }

    async fn approve(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<Application> {
        self.ask(calls::approve(id, &input)).await
    }

    async fn reject(&self, id: &ApplicationId, review: &ReviewId) -> Reply<Application> {
        self.ask(calls::reject(id, review)).await
    }

    async fn inbox(&self, page: PageInput) -> Reply<MessagePage> {
        self.ask(calls::inbox(&page)).await
    }

    async fn message(&self, id: &MessageId) -> Reply<MessageDetail> {
        self.ask(calls::message(id)).await
    }

    async fn start_purchase(&self, input: PurchaseInput) -> Reply<StartedPurchase> {
        self.ask(calls::start_purchase(&input)).await
    }

    async fn purchase(&self, id: &PurchaseId) -> Reply<Purchase> {
        self.ask(calls::purchase(id)).await
    }

    async fn purchases(&self) -> Reply<Vec<Purchase>> {
        Ok(self.ask(calls::purchases()).await?.purchases)
    }

    fn resumes(&self) -> &dyn ResumeApi {
        self
    }

    fn ai(&self) -> &dyn AiApi {
        self
    }
}

#[async_trait]
impl ResumeApi for Person {
    async fn draft(&self) -> Reply<ResumeDraft> {
        self.ask(calls::draft()).await
    }

    async fn read_upload(&self) -> Reply<ResumeDraft> {
        self.ask(calls::read_upload()).await
    }

    async fn save_draft(&self, input: ResumeDraftInput) -> Reply<ResumeDraft> {
        self.ask(calls::save_draft(&input)).await
    }

    async fn render(&self, input: ResumeDraftInput) -> Reply<Vec<u8>> {
        self.file(calls::render(&input)).await
    }

    async fn use_draft(&self) -> Reply<ResumeUploaded> {
        self.ask(calls::use_draft()).await
    }

    async fn tailored(&self) -> Reply<Vec<TailoredResume>> {
        Ok(self.ask(calls::tailored()).await?.tailored)
    }

    async fn propose(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        self.ask(calls::propose(listing, &document)).await
    }

    async fn approve_tailored(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        self.ask(calls::approve_tailored(listing, &document)).await
    }

    async fn delete_tailored(&self, listing: &ListingId) -> Reply<()> {
        self.ask(calls::delete_tailored(listing)).await
    }

    async fn render_tailored(&self, listing: &ListingId) -> Reply<Vec<u8>> {
        self.file(calls::render_tailored(listing)).await
    }
}

#[async_trait]
impl AiApi for Person {
    async fn status(&self) -> Reply<AiStatus> {
        self.ask(calls::ai()).await
    }

    async fn forget_computer(&self, id: &ComputerId) -> Reply<AiStatus> {
        self.ask(calls::forget_computer(id)).await
    }

    async fn start(&self, input: AiTaskInput) -> Reply<AiTask> {
        self.ask(calls::start_task(&input)).await
    }

    async fn task(&self, id: &TaskId) -> Reply<AiTask> {
        self.ask(calls::task(id)).await
    }

    async fn save_scores(&self, scores: Vec<JobScore>) -> Reply<Saved> {
        self.ask(calls::save_scores(&scores)).await
    }

    async fn save_answer_drafts(&self, id: &ApplicationId, drafts: Vec<ProposedAnswer>) -> Reply<Saved> {
        self.ask(calls::save_answer_drafts(id, &drafts)).await
    }
}
