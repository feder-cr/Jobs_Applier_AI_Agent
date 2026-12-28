//! Applications, and what happens to them by themselves.

use crate::forms::{Form, Shape};
use crate::person::State;
use crate::refuse;
use crate::search::page;
use chrono::{DateTime, TimeDelta, Utc};
use contract::{
    AnswersInput, Application, ApplicationDetail, ApplicationId, ApplicationList, ApplicationPage, ApplicationStatus,
    Applied, ApplyInput, ApplyRefusal, ApplyResult, Counts, Edit, Extra, Failure, GivenAnswer, JobApplication,
    JobDetail, No, Question, Reply, RequestId, ReviewField, WhichJob, Words, Yes,
};
use rules::review_form::in_words;
use std::cmp::Reverse;

/// An application, and what happens to it by itself later.
pub(crate) struct Kept {
    pub app: Application,
    pub next: Option<(DateTime<Utc>, Next)>,
    pub form: Form,
    pub edits: Vec<Edit>,
    pub questions: Vec<Question>,
    pub sent_form: Option<Vec<ReviewField>>,
}

#[derive(Clone, Copy)]
pub(crate) enum Next {
    /// The form is filled in and waits for the person.
    Ready,
    Sent,
}

impl Kept {
    pub fn change(&mut self, now: DateTime<Utc>, change: impl FnOnce(&mut Application)) {
        change(&mut self.app);
        self.app.updated_at = now.into();
    }

    pub fn sent(&mut self, now: DateTime<Utc>) {
        self.change(now, |app| {
            app.status = ApplicationStatus::Sent;
            app.sent_at = Some(now.into());
            app.confirmed = Some(true);
            app.charged = Some(true);
            app.question_count = 0;
            app.review_expires_at = None;
        });
    }

    pub fn fail(&mut self, now: DateTime<Utc>, reason: &str, message: &str, can_retry: bool) {
        self.change(now, |app| {
            app.status = ApplicationStatus::Failed;
            app.failure = Some(Failure {
                reason: reason.into(),
                message: message.into(),
                can_retry,
            });
            app.charged = Some(false);
            app.question_count = 0;
            app.review_expires_at = None;
        });
    }
}

pub(crate) const NOT_SENT: &str = "You decided not to send this one.";

impl State {
    /// An application to one of the jobs, just begun.
    pub(crate) fn fresh(&self, listing: usize, at: DateTime<Utc>) -> Kept {
        let job = &self.jobs[listing].job;
        let before = self
            .mine
            .iter()
            .filter(|kept| kept.app.listing_id.as_ref() == Some(&job.listing_id));
        let number = job.listing_id.as_str().trim_start_matches("lst_");
        Kept {
            next: None,
            form: Form::default(),
            edits: vec![],
            questions: vec![],
            sent_form: None,
            app: Application {
                application_id: format!("app_{number}_{}", before.count() + 1).into(),
                status: ApplicationStatus::Sending,
                listing_id: Some(job.listing_id.clone()),
                title: Some(job.title.clone()),
                company: Some(job.company.clone()),
                url: Some(job.url.clone()),
                created_at: at.into(),
                updated_at: at.into(),
                sent_at: None,
                confirmed: None,
                failure: None,
                charged: None,
                question_count: 0,
                review: true,
                review_expires_at: None,
            },
        }
    }

    /// Moves on what is due.
    pub(crate) fn settle_applications(&mut self) {
        let now = self.now;
        for at in 0..self.mine.len() {
            let Some((_, next)) = self.mine[at].next.take_if(|(due, _)| *due <= now) else {
                continue;
            };
            match next {
                Next::Sent => self.mine[at].sent(now),
                Next::Ready => {
                    self.mine[at].form.shape = Shape::Short;
                    let open = self
                        .form(&self.mine[at])
                        .iter()
                        .filter(|field| field.needs_answer)
                        .count();
                    self.mine[at].change(now, |app| {
                        app.status = ApplicationStatus::NeedsReview;
                        app.question_count = i64::try_from(open).unwrap_or(i64::MAX);
                        app.review_expires_at = Some((now + TimeDelta::days(7)).into());
                    });
                }
            }
        }
    }

    /// A job as this person sees it: with their last application to it, unless that failed and they may try again.
    pub(crate) fn with_application(&self, job: &JobDetail) -> JobDetail {
        let is_for_it = |kept: &&Kept| kept.app.listing_id.as_ref() == Some(&job.job.listing_id);
        let last = self.mine.iter().rfind(is_for_it).map(|kept| &kept.app);
        let still_counts = |app: &&Application| {
            app.status != ApplicationStatus::Failed
                || app
                    .failure
                    .as_ref()
                    .is_some_and(|failure| failure.reason == "job_closed")
        };
        let mut job = job.clone();
        job.job.application = last.filter(still_counts).map(|app| JobApplication {
            application_id: app.application_id.clone(),
            status: app.status,
        });
        job
    }

    pub(crate) fn apply(&mut self, input: ApplyInput) -> Reply<ApplyResult> {
        let missing = self.check().ready.missing;
        if !missing.is_empty() {
            let words = "A few things are missing before you can apply.";
            return Err(refuse(409, "profile_incomplete", words).with(Extra {
                missing,
                ..Extra::default()
            }));
        }
        if self.left().total == 0 {
            return Err(refuse(402, "no_applications_left", "You have no applications left."));
        }
        let review = input.review.unwrap_or(true);
        let jobs = input.jobs.iter();
        let results = jobs.map(|job| self.apply_to(&input.request_id, job, review)).collect();
        Ok(ApplyResult {
            results,
            applications_left: self.left(),
        })
    }

    fn apply_to(&mut self, request: &RequestId, asked: &WhichJob, review: bool) -> Applied {
        let (listing_id, job_url) = match asked {
            WhichJob::Listing { listing_id } => (Some(listing_id.clone()), None),
            WhichJob::Address { job_url } => (None, Some(job_url.as_str().to_owned())),
        };
        let started = |application: Application| Applied::Started {
            ok: Yes::default(),
            listing_id: listing_id.clone(),
            job_url: job_url.clone(),
            application: Box::new(application),
        };
        let no = |code, message: &str| Applied::NotStarted {
            ok: No::default(),
            listing_id: listing_id.clone(),
            job_url: job_url.clone(),
            code,
            message: message.into(),
            application: None,
        };
        let is_it = |job: &JobDetail| Some(&job.job.listing_id) == listing_id.as_ref();
        let Some(listing) = self.jobs.iter().position(is_it) else {
            let words = "AIHawk cannot apply on this company’s site.";
            return no(ApplyRefusal::NotSupported, words);
        };
        let request = (request.clone(), listing);
        let asked_before = self
            .requests
            .get(&request)
            .and_then(|id| self.mine.iter().find(|kept| kept.app.application_id == *id));
        if let Some(kept) = asked_before {
            return started(kept.app.clone());
        }
        let job = &self.jobs[listing];
        if self.with_application(job).job.application.is_some() {
            return no(ApplyRefusal::AlreadyApplied, "You have applied for this job already.");
        }
        match job.job.company.as_str() {
            "Fennel" if review => {
                let words = "This company’s form cannot be shown before it is sent.";
                return no(ApplyRefusal::NotReviewable, words);
            }
            "Quill and Post" => return no(ApplyRefusal::JobClosed, "The company has closed this job."),
            "Ostrava Works" => {
                let words = "The company’s site is not answering. Try again later.";
                return no(ApplyRefusal::TryLater, words);
            }
            _ => {}
        }
        if self.free > 0 {
            self.free -= 1;
        } else if self.paid > 0 {
            self.paid -= 1;
        } else {
            let words = "You have no applications left for this one.";
            return no(ApplyRefusal::NoApplicationsLeft, words);
        }
        let mut kept = self.fresh(listing, self.now);
        kept.app.review = review;
        let seconds = 6 + i64::try_from(self.mine.len() % 5).unwrap_or(0);
        let next = if review { Next::Ready } else { Next::Sent };
        kept.next = Some((self.now + TimeDelta::seconds(seconds), next));
        let application = kept.app.clone();
        self.requests.insert(request, application.application_id.clone());
        self.mine.push(kept);
        self.profile.mail.address = Some(crate::people::ADDRESS.into());
        started(application)
    }

    pub(crate) fn applications(&self, list: ApplicationList) -> ApplicationPage {
        use ApplicationStatus::{Failed, NeedsAnswers, NeedsReview, NotConfirmed, Sending, Sent};
        let mut all: Vec<_> = self.mine.iter().map(|kept| kept.app.clone()).collect();
        all.sort_by_key(|app| Reverse(app.created_at.utc()));
        let count = |these: &[ApplicationStatus]| {
            let count = all.iter().filter(|app| these.contains(&app.status)).count();
            i64::try_from(count).unwrap_or(i64::MAX)
        };
        let counts = Counts {
            waiting: count(&[NeedsReview, NeedsAnswers]),
            sending: count(&[Sending]),
            sent: count(&[Sent, NotConfirmed]),
            failed: count(&[Failed]),
        };
        all.retain(|app| list.status.is_none_or(|status| app.status == status));
        let (applications, next_cursor) = page(all, list.cursor.as_deref(), list.limit, 50);
        ApplicationPage {
            applications,
            next_cursor,
            counts,
        }
    }

    pub(crate) fn find(&self, id: &ApplicationId) -> Reply<usize> {
        let found = self.mine.iter().position(|kept| kept.app.application_id == *id);
        let words = "There is no application at this address.";
        found.ok_or_else(|| refuse(404, "application_not_found", words))
    }

    pub(crate) fn application(&self, id: &ApplicationId) -> Reply<ApplicationDetail> {
        let kept = &self.mine[self.find(id)?];
        let given = |field: &ReviewField| GivenAnswer {
            label: field.label.clone(),
            value: match (&field.value, &field.file_name) {
                (None, Some(file_name)) => file_name.clone(),
                (value, _) => in_words(field, value),
            },
        };
        let is_asked = kept.app.status == ApplicationStatus::NeedsAnswers;
        Ok(ApplicationDetail {
            application: kept.app.clone(),
            questions: if is_asked { kept.questions.clone() } else { vec![] },
            answers: kept.sent_form.iter().flatten().map(given).collect(),
        })
    }

    pub(crate) fn answer(&mut self, id: &ApplicationId, input: &AnswersInput) -> Reply<Application> {
        let (at, now) = (self.find(id)?, self.now);
        let kept = &mut self.mine[at];
        if kept.app.status != ApplicationStatus::NeedsAnswers {
            let words = "These questions were answered already.";
            return Err(refuse(409, "not_waiting", words));
        }
        let is_answered = |question: &&Question| {
            let answer = input
                .answers
                .iter()
                .find(|answer| answer.question_id == question.question_id);
            answer.is_some_and(|answer| match &answer.value {
                Words::One(text) => !text.is_empty(),
                Words::Several(texts) => !texts.is_empty(),
            })
        };
        if let Some(question) = kept.questions.iter().find(|question| !is_answered(question)) {
            let refused = refuse(422, "invalid_answer", "One question has no answer yet.");
            return Err(refused.with(Extra {
                question_id: Some(question.question_id.clone()),
                ..Extra::default()
            }));
        }
        kept.change(now, |app| {
            app.status = ApplicationStatus::Sending;
            app.question_count = 0;
        });
        kept.next = Some((now + TimeDelta::seconds(6), Next::Sent));
        Ok(kept.app.clone())
    }
}
