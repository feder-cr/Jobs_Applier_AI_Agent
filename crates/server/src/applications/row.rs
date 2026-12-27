//! An application as the database has it, and as the person sees it.

use chrono::{DateTime, Utc};
use contract::{Application, ApplicationStatus, ApplyRefusal, Failure};
use serde::{Deserialize, Serialize};
use store::PersonId;
use store::db::Named;
use store::seal::{OpenError, Purpose, Secret};
use store::text::web_link;
use uuid::Uuid;

use super::words::{failure_words, refusal_of};
use crate::service::{self, FailureReason, Question, Submission, SubmissionProof};

/// How far it is with the service. A refused one was not taken, and cost nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(super) enum State {
    /// Written down, and sent once or more. Nobody knows yet whether it arrived.
    Accepting,
    Accepted,
    Refused,
}

/// What the person hears of where it is. One that may have arrived stays in the way of another one, and that is how it
/// is told from a failed one.
macro_rules! shown {
    () => {
        "CASE
           WHEN state = 'refused' THEN 'failed'
           WHEN status = 'NEEDS_REVIEW' THEN 'needs_review'
           WHEN status = 'NEEDS_ANSWERS' THEN 'needs_answers'
           WHEN status = 'SUBMITTED' THEN 'sent'
           WHEN status = 'FAILED' THEN CASE WHEN blocks_job THEN 'not_confirmed' ELSE 'failed' END
           ELSE 'sending' END"
    };
}

/// The columns of a [`Row`]. The request and the answers are large, so only who needs them asks for them.
macro_rules! row {
    () => {
        concat!(
            "applications.id, person_id, job_key, listing_id, job_url, title, company, review, state, refusal_code,
             sent_id, event, review_id, review_expires_at, question_count, submitted_at, applications.created_at,
             applications.updated_at, ",
            $crate::applications::row::shown!(),
            " AS shown"
        )
    };
}
pub(super) use {row, shown};

#[derive(sqlx::FromRow)]
pub(super) struct Row {
    pub id: Uuid,
    pub person_id: PersonId,
    pub job_key: String,
    pub listing_id: Option<String>,
    pub job_url: Option<String>,
    pub title: Option<String>,
    pub company: Option<String>,
    pub review: bool,
    pub state: State,
    pub refusal_code: Option<String>,
    pub sent_id: Option<String>,
    pub event: Option<Vec<u8>>,
    pub review_id: Option<String>,
    pub review_expires_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "i32")]
    pub question_count: i64,
    pub submitted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub shown: Named<ApplicationStatus>,
    /// None too where nobody asked for them.
    #[sqlx(default)]
    pub answers: Option<Vec<u8>>,
}

/// What is kept of the service's last word: no form, and no links that stop working in minutes.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Kept {
    pub status: service::ApplicationStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<Question>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submission: Option<Submission>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<service::Failure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
    pub refunded: bool,
}

impl Kept {
    /// One that ended without a word from the service about it.
    pub fn failed(reason: FailureReason, refunded: bool) -> Self {
        Self {
            status: service::ApplicationStatus::Failed,
            failure_reason: Some(reason.as_str().to_owned()),
            refunded,
            ..Self::default()
        }
    }
}

impl Row {
    pub fn kept(&self, secret: &Secret) -> Result<Option<Kept>, OpenError> {
        let open = |event: &Vec<u8>| secret.open_json(Purpose::Event, self.person_id, event);
        self.event.as_ref().map(open).transpose()
    }

    pub fn application(self, secret: &Secret) -> Result<Application, OpenError> {
        use ApplicationStatus::{NeedsAnswers, NeedsReview, Sent};
        let kept = self.kept(secret)?;
        let status = self.shown.0;
        let failure = self.failure(kept.as_ref());
        let given_back = self.state == State::Refused || kept.as_ref().is_some_and(|kept| kept.refunded);
        let is_confirmed = || {
            let submission = kept.as_ref().and_then(|kept| kept.submission.as_ref());
            submission.is_some_and(|submission| match &submission.proof {
                SubmissionProof::None | SubmissionProof::NotRecorded => false,
                proof => !proof.as_str().is_empty(),
            })
        };
        Ok(Application {
            application_id: self.id.to_string().into(),
            status,
            listing_id: self.listing_id.map(Into::into),
            title: self.title,
            company: self.company,
            url: self.job_url.as_deref().and_then(web_link),
            created_at: self.created_at.into(),
            updated_at: self.updated_at.into(),
            sent_at: self.submitted_at.map(Into::into),
            confirmed: (status == Sent).then(is_confirmed),
            failure,
            charged: match status {
                Sent => Some(true),
                _ => given_back.then_some(false),
            },
            question_count: match status {
                NeedsReview | NeedsAnswers => self.question_count,
                _ => 0,
            },
            review: self.review,
            review_expires_at: self.review_expires_at.filter(|_| status == NeedsReview).map(Into::into),
        })
    }

    fn failure(&self, kept: Option<&Kept>) -> Option<Failure> {
        if self.state == State::Refused {
            let refusal = refusal_of(self.refusal_code.as_deref());
            let reason = self.refusal_code.as_deref().unwrap_or(refusal.code.as_str());
            return Some(Failure {
                reason: reason.to_owned(),
                message: refusal.message.to_owned(),
                can_retry: !matches!(refusal.code, ApplyRefusal::AlreadyApplied | ApplyRefusal::JobClosed),
            });
        }
        let kept = kept.filter(|kept| kept.status == service::ApplicationStatus::Failed)?;
        Some(match &kept.failure {
            Some(failure) => failure_words(failure),
            None => failure_words(&service::Failure {
                reason: kept.failure_reason.as_deref().unwrap_or("submission_failed").into(),
                ..Default::default()
            }),
        })
    }
}
