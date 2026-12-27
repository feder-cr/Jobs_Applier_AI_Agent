//! Applications, and what happens to them by themselves.

use crate::forms::{Form, Shape, file_name_for, invented_form};
use crate::person::State;
use crate::refuse;
use crate::search::page;
use chrono::{DateTime, TimeDelta, Utc};
use contract::{
    AnswersInput, Application, ApplicationDetail, ApplicationId, ApplicationList, ApplicationPage, ApplicationStatus,
    Applied, ApplyInput, ApplyRefusal, ApplyResult, Choice, Counts, Edit, Extra, Failure, FieldValue, GivenAnswer,
    JobApplication, JobDetail, No, Place, Problem, Question, QuestionKind, Reply, RequestId, Review, ReviewDraftInput,
    ReviewField, ReviewId, SentWithIt, TailoredState, WhichJob, Words, Yes,
};
use rules::review_form::{Edits, in_words, is_open};
use std::cmp::Reverse;

/// An application, and what happens to it by itself later.
pub(crate) struct Kept {
    pub app: Application,
    next: Option<(DateTime<Utc>, Next)>,
    form: Form,
    edits: Vec<Edit>,
    questions: Vec<Question>,
    sent_form: Option<Vec<ReviewField>>,
}

#[derive(Clone, Copy)]
enum Next {
    /// The form is filled in and waits for the person.
    Ready,
    Sent,
}

impl Kept {
    fn change(&mut self, now: DateTime<Utc>, change: impl FnOnce(&mut Application)) {
        change(&mut self.app);
        self.app.updated_at = now.into();
    }

    fn sent(&mut self, now: DateTime<Utc>) {
        self.change(now, |app| {
            app.status = ApplicationStatus::Sent;
            app.sent_at = Some(now.into());
            app.confirmed = Some(true);
            app.charged = Some(true);
            app.question_count = 0;
            app.review_expires_at = None;
        });
    }

    fn fail(&mut self, now: DateTime<Utc>, reason: &str, message: &str, can_retry: bool) {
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

    /// Exactly this version of the form: a company changes its own once.
    fn review_id(&self) -> ReviewId {
        let version = if self.form.changed { 2 } else { 1 };
        format!("{}-{version}", self.app.application_id).into()
    }
}

const NOT_SENT: &str = "You decided not to send this one.";

fn weekends() -> Vec<Question> {
    let question = |id: &str, label: &str, kind| Question {
        question_id: id.into(),
        label: label.into(),
        kind,
        choices: None,
        context: None,
    };
    let levels = ["Not at all", "Basic", "Working level", "Fluent"].map(|label| Choice {
        label: label.into(),
        value: label.to_lowercase(),
    });
    vec![
        Question {
            context: Some("Two weekends in a quarter, with days off in return.".into()),
            ..question("weekends", "Are you available to work weekends?", QuestionKind::YesNo)
        },
        Question {
            choices: Some(levels.into()),
            ..question("german", "How well do you speak German?", QuestionKind::Choice)
        },
        question(
            "project",
            "Tell us about something you built that you still use.",
            QuestionKind::Text,
        ),
    ]
}

impl State {
    /// Everything Ada has done in nine days.
    pub(crate) fn seed(&mut self) {
        let now = self.now;
        let (minutes, hours, days) = (TimeDelta::minutes, TimeDelta::hours, TimeDelta::days);
        let review = |kept: &mut Kept, open, left: TimeDelta, form| {
            kept.app.status = ApplicationStatus::NeedsReview;
            kept.app.question_count = open;
            kept.app.review_expires_at = Some((now + left).into());
            kept.form = form;
        };
        let form = |shape, complete| Form {
            shape,
            complete,
            ..Form::default()
        };
        self.add(1, minutes(36), |kept| {
            let drafts = Form {
                drafts: true,
                ..Form::default()
            };
            review(kept, 2, hours(24 * 7) - minutes(144), drafts);
        });
        self.add(4, hours(3), |kept| {
            review(kept, 3, days(6) + minutes(576), form(Shape::Consent, false));
        });
        self.add(6, hours(148), |kept| {
            review(kept, 0, hours(20), form(Shape::Short, true))
        });
        self.add(7, hours(2), |kept| {
            kept.app.status = ApplicationStatus::NeedsAnswers;
            kept.app.question_count = 3;
            kept.app.review = false;
            kept.questions = weekends();
        });
        self.add(5, minutes(3), |kept| {
            kept.next = Some((now + TimeDelta::seconds(25), Next::Ready))
        });
        self.add(12, TimeDelta::seconds(72), |kept| {
            kept.app.review = false;
            kept.next = Some((now + TimeDelta::seconds(40), Next::Sent));
        });
        for (listing, ago, confirmed, shape) in [
            (9, 28, true, Shape::Consent),
            (19, 122, true, Shape::Long),
            (13, 80, false, Shape::Short),
        ] {
            self.add(listing, hours(ago), |kept| {
                let updated_at = kept.app.updated_at.clone();
                kept.sent(now - hours(ago - 1));
                kept.app.updated_at = updated_at;
                kept.app.confirmed = Some(confirmed);
                kept.form = form(shape, true);
            });
        }
        self.add(20, hours(50), |kept| {
            kept.change(now - hours(49), |app| app.status = ApplicationStatus::NotConfirmed);
        });
        let stopped = "The company’s site stopped answering while the form was being sent.";
        let closed = "The company closed this job before the application was sent.";
        for (listing, ago, reason, message, can_retry) in [
            (16, 52, "site_unavailable", stopped, true),
            (11, 75, "job_closed", closed, false),
            (21, 100, "review_rejected", NOT_SENT, false),
        ] {
            self.add(listing, hours(ago), |kept| {
                kept.fail(now - hours(ago - 1), reason, message, can_retry);
            });
        }
    }

    fn add(&mut self, listing: usize, ago: TimeDelta, change: impl FnOnce(&mut Kept)) {
        let mut kept = self.fresh(listing, self.now - ago);
        kept.app.updated_at = (self.now - ago + TimeDelta::seconds(40)).into();
        change(&mut kept);
        if kept.app.status == ApplicationStatus::Sent {
            kept.sent_form = Some(self.form(&kept));
        }
        self.mine.push(kept);
    }

    /// An application to one of the jobs, just begun.
    fn fresh(&self, listing: usize, at: DateTime<Utc>) -> Kept {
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
        let is_over = |app: &&Application| {
            app.status != ApplicationStatus::Failed
                || app
                    .failure
                    .as_ref()
                    .is_some_and(|failure| failure.reason == "job_closed")
        };
        let mut job = job.clone();
        job.job.application = last.filter(is_over).map(|app| JobApplication {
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

    fn find(&self, id: &ApplicationId) -> Reply<usize> {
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

    fn job_of(&self, kept: &Kept) -> &JobDetail {
        let job = self
            .jobs
            .iter()
            .find(|job| Some(&job.job.listing_id) == kept.app.listing_id.as_ref());
        job.expect("every application here is to one of the jobs, and those stay")
    }

    fn form(&self, kept: &Kept) -> Vec<ReviewField> {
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
