//! One invented person, and everything that is theirs.

use crate::ai::Ai;
use crate::applications::Kept;
use crate::matches::{adas_facts, compare};
use crate::people::{ada_rossi, adas_mail, nobody_yet, suggestions};
use crate::resumes::{Background, Resumes};
use crate::search::page;
use crate::{World, open, refuse};
use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use contract::{
    Account, AiApi, AnswersInput, Application, ApplicationDetail, ApplicationId, ApplicationList, ApplicationPage,
    ApplicationStatus, ApplicationsLeft, ApplyInput, ApplyResult, Deleted, DeviceKey, Extra, File, JobDetail, JobPage,
    JobSearch, KeyId, ListingId, MessageDetail, MessageId, MessagePage, MissingPart, PageInput, PersonApi, Profile,
    ProfilePatch, Purchase, PurchaseId, PurchaseInput, PurchaseStatus, Ready, Reply, RequestId, ResumeApi, ResumeFile,
    ResumeUploaded, Review, ReviewDraftInput, ReviewId, StartedPurchase, WayOut,
};
use rules::details::is_complete;
use rules::offer::{FREE_APPLICATIONS, PRICE_CENTS, packs};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) struct Person {
    email: String,
    key: KeyId,
    state: Mutex<State>,
}

pub(crate) struct State {
    pub world: Arc<World>,
    /// When somebody looked last.
    pub now: DateTime<Utc>,
    pub jobs: Vec<JobDetail>,
    pub profile: Profile,
    pub mine: Vec<Kept>,
    /// What was asked for already, by the request and the place of the job in the list.
    pub requests: HashMap<(RequestId, usize), ApplicationId>,
    pub free: i64,
    pub paid: i64,
    pub resumes: Resumes,
    pub ai: Ai,
    can_buy: bool,
    bought: Vec<Purchase>,
    devices: Vec<DeviceKey>,
    messages: Vec<MessageDetail>,
}

impl Person {
    /// An address that starts with "new" is someone who has just signed up. Everyone else is Ada, nine days in.
    pub(crate) fn new(email: &str, world: Arc<World>) -> Self {
        let key = KeyId::new("key_website");
        let now = world.outside.now();
        let is_new = email.starts_with("new");
        let mut state = State {
            now,
            jobs: crate::jobs::invented_jobs(now),
            profile: if is_new {
                nobody_yet(email)
            } else {
                ada_rossi(email, now)
            },
            mine: vec![],
            requests: HashMap::new(),
            free: FREE_APPLICATIONS,
            paid: 0,
            resumes: Resumes::default(),
            ai: Ai::default(),
            can_buy: !email.starts_with("nopacks"),
            bought: vec![],
            devices: vec![device(&key, "AIHawk website", now - TimeDelta::days(9), Some(now))],
            messages: vec![],
            world,
        };
        if is_new {
            state.forget_resumes();
            // No AI of theirs has judged any.
            state.jobs.iter_mut().for_each(|job| job.job.score = None);
        } else {
            state.settle_in(email.starts_with("buyer"));
        }
        Self {
            email: email.into(),
            key,
            state: Mutex::new(state),
        }
    }

    /// Everything of theirs, moved on to now.
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        let mut state = open(&self.state);
        state.now = state.world.outside.now();
        state.settle_ai();
        state.settle_applications();
        state.settle_purchases();
        state
    }
}

fn device(key: &KeyId, device: &str, created_at: DateTime<Utc>, last_used_at: Option<DateTime<Utc>>) -> DeviceKey {
    DeviceKey {
        key_id: key.clone(),
        device: device.into(),
        created_at: created_at.into(),
        last_used_at: last_used_at.map(Into::into),
        current: key.as_str() == "key_website",
    }
}

fn pack(number: usize, applications: i64, at: DateTime<Utc>) -> Purchase {
    Purchase {
        purchase_id: format!("pur_{number}").into(),
        status: PurchaseStatus::Pending,
        applications,
        taken_back: 0,
        amount_cents: applications * PRICE_CENTS,
        created_at: at.into(),
        paid_at: None,
    }
}

/// The same with what a patch has. Both are the contract's, so the patch says only what is there.
fn patched<T: Serialize + DeserializeOwned>(now: &T, patch: &Option<impl Serialize>) -> T {
    let mut all = json!(now);
    if let (Value::Object(all), Value::Object(patch)) = (&mut all, json!(patch)) {
        all.extend(patch);
    }
    serde_json::from_value(all).expect("a patch has the values of what it changes")
}

impl State {
    /// Nine days of Ada's.
    fn settle_in(&mut self, is_buyer: bool) {
        let now = self.now;
        let ago = |days| now - TimeDelta::days(days);
        let terminal = KeyId::new("key_terminal");
        self.devices.extend([
            device(
                &terminal,
                "AIHawk terminal on ada-laptop",
                ago(6),
                Some(now - TimeDelta::hours(5)),
            ),
            device(&KeyId::new("key_claude"), "Claude (MCP)", ago(2), None),
        ]);
        self.messages = adas_mail(now);
        self.seed();
        self.seed_resumes();
        self.seed_computers();
        self.free = if self.can_buy { 15 } else { 1 };
        // Ada again, with her free ones used and two packs, one of them partly refunded.
        if is_buyer {
            self.free = 0;
            self.paid = 212;
            self.bought = vec![
                Purchase {
                    status: PurchaseStatus::Paid,
                    paid_at: Some(ago(2).into()),
                    ..pack(2, 250, ago(2))
                },
                Purchase {
                    status: PurchaseStatus::Refunded,
                    taken_back: 60,
                    paid_at: Some(ago(6).into()),
                    ..pack(1, 100, ago(6))
                },
            ];
        }
    }

    fn settle_purchases(&mut self) {
        for purchase in &mut self.bought {
            let is_due = purchase
                .created_at
                .utc()
                .is_some_and(|at| self.now - at > TimeDelta::seconds(6));
            if purchase.status == PurchaseStatus::Pending && is_due {
                purchase.status = PurchaseStatus::Paid;
                purchase.paid_at = Some(self.now.into());
                self.paid += purchase.applications;
            }
        }
    }

    pub(crate) fn left(&self) -> ApplicationsLeft {
        ApplicationsLeft {
            free: self.free,
            paid: self.paid,
            total: self.free + self.paid,
        }
    }

    pub(crate) fn job(&self, listing: &ListingId) -> Reply<JobDetail> {
        let job = self.jobs.iter().find(|job| job.job.listing_id == *listing);
        let job = job.ok_or_else(|| refuse(404, "job_not_found", "This job is no longer listed."))?;
        Ok(self.with_application(job))
    }

    /// Says again what is missing, after something changed.
    pub(crate) fn check(&mut self) -> Profile {
        let (resume, details) = (self.profile.resume.is_some(), is_complete(&self.profile.details));
        let parts = [(resume, MissingPart::Resume), (details, MissingPart::Details)];
        let missing = parts
            .into_iter()
            .filter(|(is_there, _)| !is_there)
            .map(|(_, part)| part);
        self.profile.ready = Ready {
            resume,
            details,
            missing: missing.collect(),
            to_check: resume && self.resumes.background == Background::Read,
        };
        self.profile.clone()
    }

    fn update_profile(&mut self, patch: &ProfilePatch) -> Reply<Profile> {
        let phone = patch.details.as_ref().and_then(|details| details.phone.as_ref());
        let digits = |phone: &String| phone.chars().filter(char::is_ascii_digit).count();
        if phone.is_some_and(|phone| !phone.is_empty() && digits(phone) < 7) {
            let words = "This phone number is too short.";
            let refused = refuse(422, "invalid_details", "Check the marked fields.");
            return Err(refused.with(Extra {
                fields: BTreeMap::from([("details.phone".into(), words.into())]),
                ..Extra::default()
            }));
        }
        self.profile.details = patched(&self.profile.details, &patch.details);
        self.profile.search = patched(&self.profile.search, &patch.search);
        Ok(self.check())
    }

    pub(crate) fn put_resume(&mut self, file: File) -> Reply<ResumeUploaded> {
        if !file.bytes.starts_with(b"%PDF-") {
            let words = "This file is not a PDF. Save your resume as a PDF and try again.";
            return Err(refuse(422, "resume_not_pdf", words));
        }
        let resume = ResumeFile {
            file_name: file.file_name,
            bytes: i64::try_from(file.bytes.len()).unwrap_or(i64::MAX),
            uploaded_at: self.now.into(),
        };
        let found = suggestions();
        // What the person wrote themselves stays.
        let details = &mut self.profile.details;
        for (field, found) in [
            (&mut details.first_name, &found.first_name),
            (&mut details.last_name, &found.last_name),
            (&mut details.phone, &found.phone),
        ] {
            if let Some(found) = found.as_ref().filter(|_| field.is_empty()) {
                field.clone_from(found);
            }
        }
        details.linkedin = details.linkedin.take().or_else(|| found.linkedin.clone());
        details.github = details.github.take().or_else(|| found.github.clone());
        if let Some(titles) = found.titles.as_ref().filter(|_| self.profile.search.titles.is_empty()) {
            self.profile.search.titles.clone_from(titles);
        }
        self.profile.resume = Some(resume.clone());
        self.resumes.pdf = Some(file.bytes);
        self.resumes.background = Background::Read;
        self.check();
        Ok(ResumeUploaded {
            resume,
            suggestions: found,
        })
    }

    fn start_purchase(&mut self, input: &PurchaseInput) -> Reply<StartedPurchase> {
        if !self.can_buy {
            return Err(refuse(503, "packs_not_on_sale", "Packs are not on sale yet."));
        }
        let purchase = pack(self.bought.len() + 1, input.applications.applications(), self.now);
        self.bought.insert(0, purchase.clone());
        Ok(StartedPurchase {
            checkout_url: format!("/packs/done?purchase={}", purchase.purchase_id),
            purchase,
        })
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl PersonApi for Person {
    fn email(&self) -> &str {
        &self.email
    }

    fn key_id(&self) -> &KeyId {
        &self.key
    }

    async fn account(&self) -> Reply<Account> {
        let state = self.state();
        Ok(Account {
            email: self.email.clone(),
            applications_left: state.left(),
            has_bought: state.bought.iter().any(|one| one.status == PurchaseStatus::Paid),
            price_cents: PRICE_CENTS,
            packs: packs(),
            packs_on_sale: state.can_buy,
            ready: state.profile.ready.clone(),
        })
    }

    async fn keys(&self) -> Reply<Vec<DeviceKey>> {
        Ok(self.state().devices.clone())
    }

    /// The key of this website carries the address, so there is nothing to forget when it signs out.
    async fn revoke_key(&self, key: &KeyId) -> Reply<()> {
        self.state().devices.retain(|one| one.current || one.key_id != *key);
        Ok(())
    }

    async fn delete_data(&self) -> Reply<Deleted> {
        let mut state = self.state();
        let is_sending = |kept: &Kept| kept.app.status == ApplicationStatus::Sending;
        let done = !state.mine.iter().any(is_sending);
        state.profile = nobody_yet(&self.email);
        state.mine.clear();
        state.requests.clear();
        state.messages.clear();
        state.forget_resumes();
        Ok(Deleted { done })
    }

    async fn profile(&self) -> Reply<Profile> {
        Ok(self.state().profile.clone())
    }

    async fn update_profile(&self, patch: ProfilePatch) -> Reply<Profile> {
        self.state().update_profile(&patch)
    }

    async fn put_resume(&self, file: File) -> Reply<ResumeUploaded> {
        self.state().put_resume(file)
    }

    async fn get_resume(&self) -> Reply<File> {
        self.state().get_resume()
    }

    async fn delete_resume(&self) -> Reply<()> {
        let mut state = self.state();
        state.profile.resume = None;
        state.forget_resumes();
        state.check();
        Ok(())
    }

    async fn search_jobs(&self, search: JobSearch) -> Reply<JobPage> {
        let state = self.state();
        let mut page = state.search_jobs(search);
        if state.profile.resume.is_some() {
            compare(&adas_facts(), &mut page.jobs);
        }
        Ok(page)
    }

    async fn ways_out(&self, search: JobSearch) -> Reply<Vec<WayOut>> {
        Ok(self.state().ways_out(&search))
    }

    async fn job(&self, listing: &ListingId) -> Reply<JobDetail> {
        let state = self.state();
        let mut detail = state.job(listing)?;
        if state.profile.resume.is_some() {
            compare(&adas_facts(), [&mut detail.job]);
        }
        Ok(detail)
    }

    async fn apply(&self, input: ApplyInput) -> Reply<ApplyResult> {
        self.state().apply(input)
    }

    async fn applications(&self, list: ApplicationList) -> Reply<ApplicationPage> {
        Ok(self.state().applications(list))
    }

    async fn application(&self, id: &ApplicationId) -> Reply<ApplicationDetail> {
        self.state().application(id)
    }

    async fn answer(&self, id: &ApplicationId, input: AnswersInput) -> Reply<Application> {
        self.state().answer(id, &input)
    }

    async fn review(&self, id: &ApplicationId) -> Reply<Review> {
        self.state().review(id)
    }

    async fn save_review_draft(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<()> {
        self.state().save_review_draft(id, input)
    }

    async fn approve(&self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<Application> {
        self.state().approve(id, input)
    }

    async fn reject(&self, id: &ApplicationId, _: &ReviewId) -> Reply<Application> {
        self.state().reject(id)
    }

    async fn inbox(&self, input: PageInput) -> Reply<MessagePage> {
        let messages = self.state().messages.iter().map(|one| one.message.clone()).collect();
        let (messages, next_cursor) = page(messages, input.cursor.as_deref(), input.limit, 25);
        Ok(MessagePage { messages, next_cursor })
    }

    async fn message(&self, id: &MessageId) -> Reply<MessageDetail> {
        let state = self.state();
        let message = state.messages.iter().find(|one| one.message.message_id == *id);
        message
            .cloned()
            .ok_or_else(|| refuse(404, "message_not_found", "This message is gone."))
    }

    async fn start_purchase(&self, input: PurchaseInput) -> Reply<StartedPurchase> {
        self.state().start_purchase(&input)
    }

    async fn purchase(&self, id: &PurchaseId) -> Reply<Purchase> {
        let state = self.state();
        let purchase = state.bought.iter().find(|one| one.purchase_id == *id);
        let words = "This purchase belongs to another account.";
        purchase
            .cloned()
            .ok_or_else(|| refuse(404, "purchase_not_found", words))
    }

    async fn purchases(&self) -> Reply<Vec<Purchase>> {
        Ok(self.state().bought.clone())
    }

    fn resumes(&self) -> &dyn ResumeApi {
        self
    }

    fn ai(&self) -> &dyn AiApi {
        self
    }
}
