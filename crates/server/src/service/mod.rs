//! The one place that talks to Tsenta. AIHawk has one account there, and each person is a member of it: the rest of the
//! server sees the calls below, which are always about one person.

mod client;
mod outcome;
#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "testing"))]
pub mod twin;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use contract::{ListingId, MessageId, WhichJob};
use serde::{Deserialize, Serialize};
use store::PersonId;
use uuid::Uuid;

pub use client::{Live, NoConnection};
pub use outcome::{Outcome, Refusal, ServiceError};
pub use tsenta::types::*;
pub use tsenta::{Nullable, unanswered_fields};

pub type Answered<T> = Result<T, ServiceError>;

/// How long to wait for what a page can be shown without, or what is read again in a minute anyway. Such a call has no
/// second try, so that a service that hangs does not hold up everything else.
pub const BRIEFLY: Duration = Duration::from_secs(5);

/// What an application is sent with. It is stored before the call, sealed, so that a repeat is the same call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationBody {
    #[serde(flatten)]
    pub job: WhichJob,
    pub review_before_submit: bool,
    pub candidate: Candidate,
}

/// Stored before the call as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplicationIds {
    pub idempotency_key: Uuid,
    pub request_id: Uuid,
}

/// A message with what is written in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Letter {
    pub message: InboxMessage,
    pub text: Option<String>,
    pub html: Option<String>,
}

/// Mail of everyone, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct MailPage {
    /// Each with whose it is, or None when it is for nobody we know.
    pub messages: Vec<(Option<PersonId>, InboxMessage)>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// What the service does for one person. An application goes by the id the service gave it.
#[async_trait]
pub trait Service: Send + Sync {
    async fn search_jobs(&self, query: &CatalogJobsQuery) -> Answered<CatalogJobsPage>;
    async fn job(&self, listing: &ListingId) -> Answered<CatalogJobDetail>;
    async fn apply(&self, body: &ApplicationBody, ids: ApplicationIds) -> Answered<ApplicationAccepted>;
    async fn application(&self, id: &str) -> Answered<ApplicationEvent>;
    async fn answer(&self, id: &str, answers: Vec<Answer>) -> Answered<ApplicationAccepted>;
    async fn review(&self, id: &str, decision: &ReviewApplicationRequest) -> Answered<ReviewApplicationResult>;
    /// The address companies write to. Made the first time, and the same one ever after.
    async fn create_inbox(&self, first_name: &str, last_name: &str) -> Answered<String>;
    async fn message(&self, id: &MessageId) -> Answered<Letter>;
    /// Erases what is kept of the person there.
    async fn delete_member(&self) -> Answered<()>;
}

/// The way to the service, or to its twin in a test.
#[async_trait]
pub trait Connections: Send + Sync {
    /// With `within`, a call is given up after that long and not tried again.
    fn service(&self, person: PersonId, within: Option<Duration>) -> Arc<dyn Service>;
    async fn mail(&self, cursor: Option<&str>) -> Answered<MailPage>;
}

impl crate::Server {
    pub(crate) fn service_for(&self, person: PersonId) -> Arc<dyn Service> {
        self.service.service(person, None)
    }
}
