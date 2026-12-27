//! Reading the filled-in form, and the yes or no to it.

use crate::applications::{Kept, NOT_SENT, Next};
use crate::forms::{file_name_for, invented_form};
use crate::person::State;
use crate::refuse;
use chrono::TimeDelta;
use contract::{
    Application, ApplicationId, ApplicationStatus, Extra, FieldValue, JobDetail, Place, Problem, Reply, Review,
    ReviewDraftInput, ReviewField, ReviewId, SentWithIt, TailoredState,
};
use rules::review_form::{Edits, is_open};

impl Kept {
    /// Exactly this version of the form: a company changes its own once.
    fn review_id(&self) -> ReviewId {
        let version = if self.form.changed { 2 } else { 1 };
        format!("{}-{version}", self.app.application_id).into()
    }
}

impl State {
    fn job_of(&self, kept: &Kept) -> &JobDetail {
        let job = self
            .jobs
            .iter()
            .find(|job| Some(&job.job.listing_id) == kept.app.listing_id.as_ref());
        job.expect("every application here is to one of the jobs, and those stay")
    }

    pub(crate) fn form(&self, kept: &Kept) -> Vec<ReviewField> {
        invented_form(self.job_of(kept), &self.profile, kept.form)
    }

    fn waiting(&self, id: &ApplicationId) -> Reply<usize> {
        let at = self.find(id)?;
        if self.mine[at].app.status == ApplicationStatus::NeedsReview {
            return Ok(at);
        }
        Err(refuse(409, "not_waiting", "There is nothing to review here any more."))
    }

    pub(crate) fn review(&self, id: &ApplicationId) -> Reply<Review> {
        let kept = &self.mine[self.waiting(id)?];
        let (job, details) = (self.job_of(kept), &self.profile.details);
        let address = self.profile.mail.address.as_ref();
        let in_a_week = self.now + TimeDelta::days(7);
        Ok(Review {
            application: kept.app.clone(),
            review_id: kept.review_id(),
            fields: self.form(kept),
            sent_with_it: SentWithIt {
                name: format!("{} {}", details.first_name, details.last_name),
                email: address.unwrap_or(&details.email).clone(),
                phone: details.phone.clone(),
                place: "10999 Berlin, Germany".into(),
                resume_file_name: file_name_for(job, &self.profile),
                tailored: job.tailored_resume == Some(TailoredState::Approved),
            },
            edits: kept.edits.clone(),
            expires_at: kept.app.review_expires_at.clone().unwrap_or_else(|| in_a_week.into()),
        })
    }

    pub(crate) fn save_review_draft(&mut self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<()> {
        let at = self.waiting(id)?;
        self.mine[at].edits = input.edits;
        Ok(())
    }

    /// Proposes answers. False when the questions still open are for the person alone.
    pub(crate) fn draft_answers(&mut self, id: &ApplicationId) -> bool {
        let Ok(at) = self.find(id) else { return false };
        let drafts = |state: &Self| {
            let form = state.form(&state.mine[at]);
            form.iter().filter(|field| field.draft.is_some()).count()
        };
        let before = drafts(self);
        self.mine[at].form.drafts = true;
        drafts(self) > before
    }

    pub(crate) fn approve(&mut self, id: &ApplicationId, input: ReviewDraftInput) -> Reply<Application> {
        let (at, now) = (self.waiting(id)?, self.now);
        let company = self.job_of(&self.mine[at]).job.company.clone();
        self.mine[at].edits = input.edits;
        if company == "Tessera" && !self.mine[at].form.changed {
            self.mine[at].form.changed = true;
            self.mine[at].change(now, |app| app.question_count = 4);
        }
        if input.review_id != self.mine[at].review_id() {
            let words = "The company changed its form while you were reading. Nothing was sent.";
            return Err(refuse(409, "form_changed", words));
        }
        let form = self.form(&self.mine[at]);
        let edits = self.mine[at].edits.iter();
        let edits: Edits = edits.map(|edit| (edit.field_id.clone(), edit.value.clone())).collect();
        let problems: Vec<_> = form.iter().filter_map(|field| problem(field, &edits)).collect();
        if !problems.is_empty() {
            let words = "Some answers need another look. Nothing was sent.";
            return Err(refuse(422, "fix_answers", words).with(Extra {
                problems,
                ..Extra::default()
            }));
        }
        let was_tried = self.mine[at].sent_form.is_some();
        let sent = form.into_iter().map(|field| match edits.get(&field.field_id) {
            Some(value) => ReviewField {
                value: value.clone(),
                shown: None,
                ..field
            },
            None => field,
        });
        self.mine[at].sent_form = Some(sent.collect());
        if company == "Oakline" && !was_tried {
            let words = "We could not tell whether it was sent. Do not send it again yet.";
            return Err(refuse(503, "unknown_outcome", words));
        }
        let kept = &mut self.mine[at];
        kept.change(now, |app| {
            app.status = ApplicationStatus::Sending;
            app.question_count = 0;
            app.review_expires_at = None;
        });
        kept.next = Some((now + TimeDelta::seconds(8), Next::Sent));
        Ok(kept.app.clone())
    }

    pub(crate) fn reject(&mut self, id: &ApplicationId) -> Reply<Application> {
        let (at, now) = (self.waiting(id)?, self.now);
        self.mine[at].fail(now, "review_rejected", NOT_SENT, false);
        self.free += 1;
        Ok(self.mine[at].app.clone())
    }
}

/// What the company's form does not take.
fn problem(field: &ReviewField, edits: &Edits) -> Option<Problem> {
    let salary = match edits.get(&field.field_id) {
        Some(Some(FieldValue::Text(text))) if field.field_id.as_str() == "q_salary" => text.as_str(),
        _ => "",
    };
    let is_number = |one: char| one.is_ascii_digit() || one.is_whitespace() || matches!(one, '.' | ',');
    let message = if !salary.chars().all(is_number) {
        "This company’s form takes a number only, like 88000."
    } else if is_open(field, edits) {
        "This needs an answer."
    } else {
        return None;
    };
    Some(Problem {
        at: Place::FieldId(field.field_id.clone()),
        message: message.into(),
    })
}
