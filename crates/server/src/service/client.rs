//! The service itself, over HTTP.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use contract::{ListingId, MessageId, WhichJob};
use serde_json::json;
use store::PersonId;
use store::log::log_failure;
use store::settings;
use tsenta::{Call, Client};
use uuid::Uuid;

use super::*;

/// Someone is waiting for the answer.
const PATIENCE: Duration = Duration::from_secs(25);

/// TSENTA_API_KEY or TSENTA_API_URL cannot be used.
#[derive(Debug, thiserror::Error)]
#[error("The settings of the service are wrong. {0}")]
pub struct NoConnection(#[source] tsenta::Error);

pub struct Live(Client);

impl Live {
    pub fn new(settings: &settings::Service, outside: reqwest::Client) -> Result<Self, NoConnection> {
        let client = Client::builder()
            .api_key(settings.key.reveal())
            .base_url(settings.url.as_str())
            .transport(outside)
            // The second try is ours, because someone waits for it: see `ask`.
            .max_retries(0);
        client.build().map(Self).map_err(NoConnection)
    }
}

#[async_trait]
impl Connections for Live {
    fn service(&self, person: PersonId, within: Option<Duration>) -> Arc<dyn Service> {
        Arc::new(Member {
            client: self.0.clone(),
            person,
            within,
        })
    }

    async fn mail(&self, cursor: Option<&str>) -> Answered<MailPage> {
        let query = InboxMessagesQuery {
            limit: Some(100),
            cursor: cursor.map(str::to_owned),
            ..Default::default()
        };
        let messages = self.0.inbox().messages();
        let page = ask("mail", Some(BRIEFLY), Repeat::Safe, || messages.list(&query)).await?;
        Ok(MailPage {
            messages: page
                .messages
                .into_iter()
                .map(|message| (person_of(&message.external_user_id), message))
                .collect(),
            next_cursor: page.next_cursor,
            has_more: page.has_more,
        })
    }
}

/// Whose member it is. Other names there are none of ours.
fn person_of(member: &str) -> Option<PersonId> {
    let id = member.strip_suffix(".me")?;
    let person = Uuid::try_parse(id).ok()?;
    (person.to_string() == id).then_some(PersonId(person))
}

/// Whether a call can be made a second time.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Repeat {
    /// Whatever became of the first.
    Safe,
    /// Only when the first was certainly not taken.
    IfNotTaken,
    Never,
}

/// Makes a call, and makes it once more after a second or so when that is safe and may help. A second refusal is passed
/// on, however long the service asked to wait. With `within` there is no second try.
async fn ask<T: 'static, H: 'static>(
    name: &'static str,
    within: Option<Duration>,
    repeat: Repeat,
    call: impl Fn() -> Call<T, H> + Send,
) -> Answered<T> {
    let timeout = within.unwrap_or(PATIENCE);
    let first = match call().timeout(timeout).await.map_err(ServiceError::from) {
        Err(error) => error,
        answer => return answer,
    };
    tell_of_our_trouble(name, &first);
    let wait = first.wait_before_another_try(repeat == Repeat::Safe);
    let Some(wait) = wait.filter(|_| within.is_none() && repeat != Repeat::Never) else {
        return Err(first);
    };
    tokio::time::sleep(wait).await;
    let second = call().timeout(timeout).await.map_err(ServiceError::from);
    second.map_err(|second| {
        tell_of_our_trouble(name, &second);
        // The first may have been taken all the same: that our account is refused now says nothing of it.
        let nobody_knows = first.outcome() == Outcome::Unknown && second.is_our_trouble();
        if nobody_knows { first } else { second }
    })
}

/// It is wrong for everyone, so it is in the log whoever met it and whatever they hear.
fn tell_of_our_trouble(name: &'static str, error: &ServiceError) {
    if error.is_our_trouble() {
        log_failure("OUR_ACCOUNT_WAS_REFUSED", error, json!({ "call": name }));
    }
}

struct Member {
    client: Client,
    person: PersonId,
    within: Option<Duration>,
}

impl Member {
    fn member(&self) -> String {
        format!("{}.me", self.person)
    }

    /// Each person is a customer too, so that they have a request limit of their own.
    fn customer(&self) -> String {
        self.person.to_string()
    }
}

#[async_trait]
impl Service for Member {
    async fn search_jobs(&self, query: &CatalogJobsQuery) -> Answered<CatalogJobsPage> {
        let catalog = self.client.catalog();
        // Never twice: it would count twice against the searches everyone shares.
        ask("search_jobs", self.within, Repeat::Never, || {
            catalog.search_jobs(query).customer(self.customer())
        })
        .await
    }

    async fn job(&self, listing: &ListingId) -> Answered<CatalogJobDetail> {
        let catalog = self.client.catalog();
        ask("job", self.within, Repeat::IfNotTaken, || {
            catalog.get_job(listing.as_str()).customer(self.customer())
        })
        .await
    }

    async fn apply(&self, body: &ApplicationBody, ids: ApplicationIds) -> Answered<ApplicationAccepted> {
        let (listing_id, job_url) = match &body.job {
            WhichJob::Listing { listing_id } => (Some(listing_id.to_string()), None),
            WhichJob::Address { job_url } => (None, Some(job_url.as_str().to_owned())),
        };
        let request = CreateApplicationRequest {
            external_user_id: self.member(),
            listing_id,
            job_url,
            candidate: body.candidate.clone(),
            review_before_submit: Some(body.review_before_submit),
            mail_source: Some(MailSource::TsentaInbox),
            ..Default::default()
        };
        let applications = self.client.applications();
        ask("apply", self.within, Repeat::Safe, || {
            // The one call without the customer: with one, it is counted and billed in another way than AIHawk does.
            applications
                .create(&request)
                .member(self.member())
                .idempotency_key(ids.idempotency_key)
                .request_id(ids.request_id)
        })
        .await
    }

    async fn application(&self, id: &str) -> Answered<ApplicationEvent> {
        let applications = self.client.applications();
        ask("application", self.within, Repeat::Safe, || {
            applications.get(id).customer(self.customer()).member(self.member())
        })
        .await
    }

    async fn answer(&self, id: &str, answers: Vec<Answer>) -> Answered<ApplicationAccepted> {
        let applications = self.client.applications();
        let request = AnswerApplicationRequest { answers };
        ask("answer", self.within, Repeat::IfNotTaken, || {
            applications
                .answer(id, &request)
                .customer(self.customer())
                .member(self.member())
        })
        .await
    }

    async fn review(&self, id: &str, decision: &ReviewApplicationRequest) -> Answered<ReviewApplicationResult> {
        let applications = self.client.applications();
        ask("review", self.within, Repeat::IfNotTaken, || {
            applications
                .review(id, decision)
                .customer(self.customer())
                .member(self.member())
        })
        .await
    }

    async fn create_inbox(&self, first_name: &str, last_name: &str) -> Answered<String> {
        let inbox = self.client.members().inbox();
        let name = CreateInboxRequest {
            first_name: Some(first_name.into()),
            last_name: Some(last_name.into()),
        };
        let made = ask("create_inbox", self.within, Repeat::Safe, || {
            inbox
                .create(&self.member(), &name)
                .customer(self.customer())
                .member(self.member())
        })
        .await?;
        // An inbox was made, and its address was not in the answer.
        made.address.ok_or(ServiceError::Unreadable)
    }

    async fn message(&self, id: &MessageId) -> Answered<Letter> {
        let messages = self.client.inbox().messages();
        let detail = ask("message", self.within, Repeat::Safe, || {
            messages
                .get(id.as_str())
                .customer(self.customer())
                .member(self.member())
        })
        .await?;
        // The service looks whose it is. Should it once not, nobody reads the mail of someone else here.
        if detail.external_user_id != self.member() {
            return Err(ServiceError::Unreadable);
        }
        Ok(Letter {
            message: InboxMessage {
                message_id: detail.message_id,
                external_user_id: detail.external_user_id,
                to: detail.to,
                from: detail.from,
                from_name: detail.from_name,
                subject: detail.subject,
                snippet: detail.snippet,
                verification: detail.verification,
                attachments: detail.attachments,
                received_at: detail.received_at,
            },
            text: detail.text,
            html: detail.html,
        })
    }

    async fn delete_member(&self) -> Answered<()> {
        let members = self.client.members();
        ask("delete_member", self.within, Repeat::Safe, || {
            members
                .delete(&self.member())
                .customer(self.customer())
                .member(self.member())
        })
        .await
    }
}
