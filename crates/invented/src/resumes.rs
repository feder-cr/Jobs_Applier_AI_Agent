//! The resume builder of the invented people. It checks with the same code as the server does.

use crate::people::{GUESSES, adas_resume};
use crate::person::{Person, State};
use crate::refuse;
use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use contract::{
    ApiError, Extra, File, JobDetail, Language, ListingId, Paper, Profile, Reply, ResumeApi, ResumeDocument,
    ResumeDraft, ResumeDraftInput, ResumeLook, ResumeUploaded, TailoredResume, TailoredState, Template, Time, trimmed,
};
use resume::{
    background_of, changes_between, check_tailored, clean_document, file_name_for, length_of, refuse_too_long,
};
use std::cmp::Reverse;

const MODERN: ResumeLook = ResumeLook {
    template: Template::Modern,
    paper: Paper::A4,
    language: Language::En,
};

/// What goes beside the resume in fields.
#[derive(Default, PartialEq)]
pub(crate) enum Background {
    /// All that Ada's own says, which she has looked at.
    #[default]
    Adas,
    /// A PDF was read, and nobody has looked at that.
    Read,
    Checked(Box<ResumeDocument>),
    /// The resume was written here.
    Written,
}

/// The files and versions of one person.
#[derive(Default)]
pub(crate) struct Resumes {
    pub background: Background,
    /// The file they uploaded, once there is one other than Ada's.
    pub pdf: Option<Vec<u8>>,
    draft: Option<ResumeDraft>,
    tailored: Vec<TailoredResume>,
}

/// What an AI makes of Ada's resume: other words, another order, less, and nothing new.
fn proposal_for(own: &ResumeDocument) -> ResumeDocument {
    let mut made = own.clone();
    let summary = "Backend engineer with six years in freight and port software, used to systems that people depend on at bad hours.";
    made.basics.summary = Some(summary.into());
    if let Some(marlin) = made.work.first_mut()
        && let [_, rates, more @ ..] = marlin.highlights.as_slice()
    {
        let rates = rates.replace(
            "Kept the rates service up",
            "Kept the rates service, Python on PostgreSQL, up",
        );
        let booking = "Worked on the booking system that 340 shippers use, in Python and PostgreSQL.";
        let more = more.iter().take(2).cloned();
        marlin.highlights = [rates, booking.into()].into_iter().chain(more).collect();
    }
    if let Some(tidepool) = made.work.get_mut(1) {
        tidepool.highlights.truncate(2);
    }
    made.skills.reverse();
    made
}

fn refuse_unfinished(document: &ResumeDocument) -> Reply<()> {
    if !trimmed(&document.basics.name).is_empty() && length_of(document) >= 200 {
        return Ok(());
    }
    let words = "This resume is not ready to send. Add your name and your work or your education first.";
    Err(refuse(422, "resume_unfinished", words))
}

fn version(
    job: &JobDetail,
    own: &ResumeDocument,
    document: ResumeDocument,
    state: TailoredState,
    at: DateTime<Utc>,
) -> TailoredResume {
    TailoredResume {
        listing_id: job.job.listing_id.clone(),
        job_title: Some(job.job.title.clone()),
        company: Some(job.job.company.clone()),
        state,
        look: MODERN,
        changes: changes_between(own, &document),
        document,
        created_at: at.into(),
    }
}

impl State {
    /// The versions Ada has already, for the jobs that say so.
    pub(crate) fn seed_resumes(&mut self) {
        let own = adas_resume();
        let made = (0..).zip(&self.jobs).filter_map(|(days, job)| {
            let at = self.now - TimeDelta::days(days);
            Some(version(job, &own, proposal_for(&own), job.tailored_resume?, at))
        });
        self.resumes.tailored = made.collect();
    }

    pub(crate) fn forget_resumes(&mut self) {
        self.resumes = Resumes::default();
        for job in &mut self.jobs {
            job.tailored_resume = None;
        }
    }

    pub(crate) fn get_resume(&self) -> Reply<File> {
        let Some(resume) = &self.profile.resume else {
            return Err(refuse(404, "no_resume", "There is no resume yet."));
        };
        let bytes = match &self.resumes.pdf {
            Some(pdf) => pdf.clone(),
            None => self.world.outside.draw(&adas_resume(), &MODERN)?,
        };
        Ok(File {
            bytes,
            file_name: resume.file_name.clone(),
        })
    }

    fn draft(&self) -> Reply<ResumeDraft> {
        if let Some(draft) = &self.resumes.draft {
            return Ok(draft.clone());
        }
        if self.profile.resume.is_some() {
            return self.read_upload();
        }
        let details = &self.profile.details;
        let name = format!("{} {}", details.first_name, details.last_name);
        let mut document = ResumeDocument::default();
        document.basics.name = trimmed(&name).into();
        document.basics.email = Some(details.email.clone());
        Ok(ResumeDraft {
            document,
            look: ResumeLook::default(),
            unsure: vec![],
            updated_at: None,
        })
    }

    fn read_upload(&self) -> Reply<ResumeDraft> {
        let read = match &self.resumes.pdf {
            Some(pdf) => self.world.outside.read(pdf),
            None => Some((adas_resume(), GUESSES.map(String::from).into())),
        };
        let words = "We cannot tell the parts of this PDF apart. Type it in to edit it here.";
        let (document, unsure) = read.ok_or_else(|| refuse(422, "resume_not_read", words))?;
        Ok(ResumeDraft {
            document,
            look: ResumeLook {
                paper: Paper::A4,
                ..ResumeLook::default()
            },
            unsure,
            updated_at: None,
        })
    }

    fn save_draft(&mut self, input: &ResumeDraftInput) -> Reply<ResumeDraft> {
        refuse_too_long(&input.document)?;
        let saved_at = self.resumes.draft.as_ref().and_then(|draft| draft.updated_at.as_ref());
        if input.replaces.as_ref().is_some_and(|read| read.as_ref() != saved_at) {
            let words = "Your resume was changed in another tab or app since you opened it here.";
            return Err(refuse(409, "draft_changed", words));
        }
        let draft = ResumeDraft {
            document: clean_document(&input.document),
            look: input.look,
            unsure: input.unsure.clone().unwrap_or_default(),
            updated_at: Some(self.now.into()),
        };
        self.resumes.draft = Some(draft.clone());
        Ok(draft)
    }

    fn use_draft(&mut self) -> Reply<ResumeUploaded> {
        let Some(draft) = &self.resumes.draft else {
            let words = "There is no resume to use yet. Save it first.";
            return Err(refuse(409, "no_draft", words));
        };
        refuse_unfinished(&draft.document)?;
        let file = File {
            bytes: self.world.outside.draw(&draft.document, &draft.look)?,
            file_name: file_name_for(&draft.document),
        };
        let used = self.put_resume(file)?;
        self.resumes.background = Background::Written;
        self.check();
        Ok(used)
    }

    fn background(&self) -> Reply<Option<ResumeDocument>> {
        if self.profile.resume.is_none() {
            return Ok(None);
        }
        let all = match &self.resumes.background {
            Background::Written => return Ok(None),
            Background::Checked(document) => (**document).clone(),
            Background::Adas => adas_resume(),
            Background::Read => self.read_upload().map(|read| read.document).unwrap_or_default(),
        };
        Ok(Some(background_of(all)))
    }

    fn check_background(&mut self, file: &Time, document: &ResumeDocument) -> Reply<Profile> {
        let of = self.profile.resume.as_ref().map(|resume| &resume.uploaded_at);
        if of != Some(file) || matches!(self.resumes.background, Background::Written) {
            let words = "Your resume was changed in another tab or app. Open this page again.";
            return Err(refuse(409, "resume_changed", words));
        }
        self.resumes.background = Background::Checked(Box::new(clean_document(document)));
        Ok(self.check())
    }

    fn propose(&mut self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        let own = self.draft()?.document;
        let problems = check_tailored(&own, &document);
        if !problems.is_empty() {
            let words = "This version says things that your resume does not.";
            return Err(refuse(422, "not_in_resume", words).with(Extra {
                problems,
                ..Extra::default()
            }));
        }
        self.keep(listing, &own, document, TailoredState::Proposed)
    }

    /// What Ada's AI does for a job.
    pub(crate) fn tailor(&mut self, listing: &ListingId) -> Result<(), ApiError> {
        let own = self.draft()?.document;
        self.propose(listing, proposal_for(&own)).map(drop)
    }

    fn approve_tailored(&mut self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        self.find_tailored(listing)?;
        refuse_unfinished(&document)?;
        let own = self.draft()?.document;
        self.keep(listing, &own, document, TailoredState::Approved)
    }

    fn find_tailored(&self, listing: &ListingId) -> Reply<&TailoredResume> {
        let found = self.resumes.tailored.iter().find(|made| made.listing_id == *listing);
        let words = "There is no resume made for this job.";
        found.ok_or_else(|| refuse(404, "tailored_resume_not_found", words))
    }

    fn keep(
        &mut self,
        listing: &ListingId,
        own: &ResumeDocument,
        document: ResumeDocument,
        state: TailoredState,
    ) -> Reply<TailoredResume> {
        let Some(job) = self.jobs.iter_mut().find(|job| job.job.listing_id == *listing) else {
            return Err(refuse(404, "job_not_found", "This job is not open any more."));
        };
        job.tailored_resume = Some(state);
        let made = version(job, own, document, state, self.now);
        self.resumes.tailored.retain(|one| one.listing_id != *listing);
        self.resumes.tailored.push(made.clone());
        Ok(made)
    }

    fn delete_tailored(&mut self, listing: &ListingId) {
        self.resumes.tailored.retain(|made| made.listing_id != *listing);
        if let Some(job) = self.jobs.iter_mut().find(|job| job.job.listing_id == *listing) {
            job.tailored_resume = None;
        }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl ResumeApi for Person {
    async fn draft(&self) -> Reply<ResumeDraft> {
        self.state().draft()
    }

    async fn read_upload(&self) -> Reply<ResumeDraft> {
        self.state().read_upload()
    }

    async fn save_draft(&self, input: ResumeDraftInput) -> Reply<ResumeDraft> {
        self.state().save_draft(&input)
    }

    async fn render(&self, input: ResumeDraftInput) -> Reply<Vec<u8>> {
        self.state().world.outside.draw(&input.document, &input.look)
    }

    async fn pictures(&self, input: ResumeDraftInput) -> Reply<Vec<String>> {
        self.state().world.outside.pictures(&input.document, &input.look)
    }

    async fn tailored_pictures(&self, listing: &ListingId) -> Reply<Vec<String>> {
        let state = self.state();
        let made = state.find_tailored(listing)?;
        state.world.outside.pictures(&made.document, &made.look)
    }

    async fn background(&self) -> Reply<Option<ResumeDocument>> {
        self.state().background()
    }

    async fn check_background(&self, file: &Time, document: ResumeDocument) -> Reply<Profile> {
        self.state().check_background(file, &document)
    }

    async fn use_draft(&self) -> Reply<ResumeUploaded> {
        self.state().use_draft()
    }

    async fn tailored(&self) -> Reply<Vec<TailoredResume>> {
        let mut made = self.state().resumes.tailored.clone();
        made.sort_by_key(|one| Reverse(one.created_at.utc()));
        Ok(made)
    }

    async fn propose(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        self.state().propose(listing, document)
    }

    async fn approve_tailored(&self, listing: &ListingId, document: ResumeDocument) -> Reply<TailoredResume> {
        self.state().approve_tailored(listing, document)
    }

    async fn delete_tailored(&self, listing: &ListingId) -> Reply<()> {
        self.state().delete_tailored(listing);
        Ok(())
    }

    async fn render_tailored(&self, listing: &ListingId) -> Reply<Vec<u8>> {
        let state = self.state();
        let made = state.find_tailored(listing)?;
        state.world.outside.draw(&made.document, &made.look)
    }
}
