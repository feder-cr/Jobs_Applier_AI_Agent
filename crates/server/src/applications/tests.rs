mod both_versions;
mod refresh;
mod review;
mod start;
mod stopped;
mod words;

use std::fmt::Debug;
use std::ops::Deref;
use std::time::Duration;

use contract::{
    Application, ApplicationId, Applied, ApplyInput, ApplyResult, JobUrl, PersonApi, Reply, RequestId, WhichJob,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use store::hold_person;
use tokio::sync::oneshot;
use tokio::time::Instant;
use uuid::Uuid;

use super::*;
use crate::service::twin::{Asked, Call, Mishap, refusal};
use crate::service::{ApplicationBody, ServiceError};
use crate::testing::{SignedIn, TestServer};

const JANE: &str = "jane.doe@example.com";

/// A server with what these tests do to it.
struct Site(TestServer);

impl Deref for Site {
    type Target = TestServer;

    fn deref(&self) -> &TestServer {
        &self.0
    }
}

impl Site {
    async fn new() -> Self {
        Self(TestServer::new().await)
    }

    /// Everything that is stored of their applications, the oldest first.
    async fn rows(&self, of: &SignedIn) -> Vec<Value> {
        sqlx::query_scalar("SELECT to_jsonb(applications) FROM applications WHERE person_id = $1 ORDER BY created_at")
            .bind(of.person.id)
            .fetch_all(&self.server.db)
            .await
            .unwrap()
    }

    /// One column of their applications.
    async fn column(&self, of: &SignedIn, name: &str) -> Vec<Value> {
        self.rows(of).await.iter_mut().map(|row| row[name].take()).collect()
    }

    /// Changes what is stored of one person. They are `$1`.
    async fn change(&self, of: &SignedIn, sql: &'static str) {
        let done = sqlx::query(sql).bind(of.person.id).execute(&self.server.db).await;
        done.unwrap();
    }

    async fn left(&self, of: &SignedIn) -> i64 {
        let left = crate::money::read_left(&self.server.db, of.person.id).await;
        left.unwrap().total
    }

    /// All that is not at its end.
    async fn all_due(&self, of: &SignedIn) {
        let due = "UPDATE applications SET next_read_at = now() WHERE person_id = $1 AND next_read_at IS NOT NULL";
        self.change(of, due).await;
    }

    /// Reads all that is due, as the schedule does. Returns how many.
    async fn refresh(&self) -> usize {
        let until = Instant::now() + Duration::from_secs(20);
        refresh_due(&self.server, None, until).await.unwrap()
    }

    /// Does all of `calls` at the same moment: each of them has begun, and waits for the same row of the person.
    async fn meet<Done: Send>(&self, of: &SignedIn, calls: Vec<impl Future<Output = Done> + Send>) -> Vec<Done> {
        let mut gate = self.server.db.begin().await.unwrap();
        hold_person(&mut gate, of.person.id).await.unwrap();
        let many = i64::try_from(calls.len()).unwrap();
        let open = async {
            self.wait_until(many).await;
            gate.commit().await.unwrap();
        };
        tokio::join!(futures_util::future::join_all(calls), open).0
    }

    /// So many of the database's connections wait for a lock.
    async fn wait_until(&self, many: i64) {
        let sql =
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'";
        while self.one::<i64>(sql).await < many {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

fn listings(ids: &[&str]) -> Vec<WhichJob> {
    let listing = |&id: &&str| WhichJob::Listing { listing_id: id.into() };
    ids.iter().map(listing).collect()
}

fn address(url: &str) -> WhichJob {
    WhichJob::Address {
        job_url: JobUrl::new(url),
    }
}

/// The person's yes to these jobs. The same value a second time is the same call again.
fn yes_to(jobs: Vec<WhichJob>) -> ApplyInput {
    ApplyInput {
        request_id: RequestId::new(Uuid::new_v4().to_string()),
        review: None,
        jobs,
    }
}

/// What became of each job: "ok", or the code it was refused with.
fn became(result: &ApplyResult) -> Vec<&str> {
    let of = |one: &Applied| match one {
        Applied::Started { .. } => "ok",
        Applied::NotStarted { code, .. } => code.as_str(),
    };
    result.results.iter().map(of).collect()
}

/// The application that came with each job, whether it began or stands in its way.
fn applications(result: &ApplyResult) -> Vec<Option<&Application>> {
    fn of(one: &Applied) -> Option<&Application> {
        match one {
            Applied::Started { application, .. } => Some(application),
            Applied::NotStarted { application, .. } => application.as_deref(),
        }
    }
    result.results.iter().map(of).collect()
}

/// The applications that arrived at the service, each as often as it came.
fn sent_by(jane: &SignedIn) -> Vec<(ApplicationBody, crate::service::ApplicationIds)> {
    let sent = |asked| match asked {
        Asked::Apply(body, ids) => (*body, ids),
        other => panic!("{other:?}"),
    };
    jane.service.made(Call::Apply).into_iter().map(sent).collect()
}

#[track_caller]
fn code<T: Debug>(answer: Reply<T>) -> (u16, String) {
    let refusal = answer.unwrap_err();
    (refusal.status, refusal.code)
}

fn refused(status: u16, code: &str) -> Mishap {
    Mishap::Refused(refusal(status, code))
}

/// The service says no, and to which field or question.
fn refused_over(status: u16, code: &str, field: &str) -> Mishap {
    let mut error = refusal(status, code);
    if let ServiceError::Refused(refusal) = &mut error {
        refusal.missing_fields.push(field.into());
    }
    Mishap::Refused(error)
}

fn slow() -> (oneshot::Sender<()>, Mishap) {
    let (answer, until) = oneshot::channel();
    (answer, Mishap::Slow(until))
}

/// Waits for what another one of the calls at the same moment does.
async fn until(happened: impl Fn() -> bool) {
    while !happened() {
        tokio::task::yield_now().await;
    }
}

/// One application on its way.
struct OnItsWay {
    id: ApplicationId,
    /// What the service calls it.
    sent_id: String,
}

impl Site {
    async fn applied(&self, jane: &SignedIn, listing: &str) -> OnItsWay {
        self.applied_with(jane, listing, None).await
    }

    async fn applied_with(&self, jane: &SignedIn, listing: &str, review: Option<bool>) -> OnItsWay {
        let input = ApplyInput {
            review,
            ..yes_to(listings(&[listing]))
        };
        let result = jane.api.apply(input).await.unwrap();
        let [Applied::Started { application, .. }] = &result.results[..] else {
            panic!("{result:?}")
        };
        let id = application.application_id.clone();
        let sent_id = sqlx::query_scalar("SELECT sent_id FROM applications WHERE id::text = $1");
        let sent_id = sent_id.bind(id.as_str()).fetch_one(&self.server.db).await.unwrap();
        OnItsWay { id, sent_id }
    }

    /// Reads this one now, whenever it is due.
    async fn read_now(&self, one: &OnItsWay) {
        self.later.idle().await; // a look before this reads in the background, and could take the row
        self.make_due(one).await;
        self.refresh().await;
    }

    async fn make_due(&self, one: &OnItsWay) {
        let due = sqlx::query("UPDATE applications SET next_read_at = now() WHERE id::text = $1").bind(one.id.as_str());
        due.execute(&self.server.db).await.unwrap();
    }

    /// The seconds until it is read again. None when there is nothing more to read.
    async fn wait_of(&self, one: &OnItsWay) -> Option<f64> {
        let wait = "SELECT extract(epoch FROM next_read_at - now())::float8 FROM applications WHERE id::text = $1";
        let wait = sqlx::query_scalar(wait).bind(one.id.as_str());
        wait.fetch_one(&self.server.db).await.unwrap()
    }
}

/// Whether all of `like` is in what was found, which may have more. Lists have to be as long.
#[track_caller]
fn is_like(found: &impl Serialize, like: Value) {
    fn missing(found: &Value, like: &Value) -> bool {
        match (found, like) {
            (Value::Object(found), Value::Object(like)) => like
                .iter()
                .any(|(name, like)| found.get(name).is_none_or(|found| missing(found, like))),
            (Value::Array(found), Value::Array(like)) => {
                found.len() != like.len() || found.iter().zip(like).any(|(found, like)| missing(found, like))
            }
            _ => found != like,
        }
    }
    let found = serde_json::to_value(found).unwrap();
    assert!(!missing(&found, &like), "{found:#}\nis not like\n{like:#}");
}

/// What arrives as JSON, as the site sends it.
fn given<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

/// The refusal of a call that is refused, as its status, its code and what comes with it.
#[track_caller]
fn refused_with<T: Debug>(answer: Reply<T>, like: Value) {
    is_like(&answer.unwrap_err(), like);
}
