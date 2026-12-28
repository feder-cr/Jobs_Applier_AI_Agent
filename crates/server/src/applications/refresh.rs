//! Keeps our copy of each application in step with the service, which is asked because it does not tell us by itself.

use std::time::Duration;

use chrono::{DateTime, Utc};
use contract::GivenAnswer;
use futures_util::future::join_all;
use serde_json::json;
use store::log::{log, log_failure};
use store::seal::Purpose;
use store::{PersonId, hold_person};
use tokio::time::Instant;
use uuid::Uuid;

use super::form::{as_asked, lines_of, together};
use super::row::Kept;
use super::send::send;
use crate::money::give_back;
use crate::service::{ApplicationEvent, ApplicationStatus, BRIEFLY, FailureReason};
use crate::{Result, Server};

/// In seconds, of a form nobody has decided about.
const WAITING_FOR_THE_PERSON: f64 = 30.0 * 60.0;
const AT_ONCE: i64 = 8;
/// One that takes longer is sent once more later, under the same key.
const SENDING_AGAIN: Duration = Duration::from_secs(15);

#[derive(sqlx::FromRow)]
struct Due {
    id: Uuid,
    person_id: PersonId,
    sent_id: Option<String>,
    reads: i32,
    /// How many of this person's applications are on their way.
    moving: i64,
}

/// Reads what is due, of one person or of everyone, and sends again what got no answer, until nothing is due or the time
/// is up. Whoever calls this at the same time gets other rows. Returns how many it read.
pub async fn refresh_due(server: &Server, person: Option<PersonId>, until: Instant) -> Result<usize> {
    // Each takes the next one when it is free, so an answer that is slow to come holds up one of them and not all.
    let first = claim_due(server, person, AT_ONCE).await?;
    let readers: Vec<_> = first
        .into_iter()
        .map(|due| read_on(server, person, until, due))
        .collect();
    // What goes wrong with one is told once all are done, so that none is cut off in the middle of a call.
    join_all(readers).await.into_iter().sum()
}

async fn read_on(server: &Server, person: Option<PersonId>, until: Instant, mut due: Due) -> Result<usize> {
    let mut read = 0;
    loop {
        if let Err(error) = refresh(server, &due).await {
            log_failure("application_not_read", &error, json!({}));
        }
        read += 1;
        if Instant::now() >= until {
            return Ok(read);
        }
        match claim_due(server, person, 1).await?.pop() {
            Some(next) => due = next,
            None => return Ok(read),
        }
    }
}

/// A claimed row is due again in a minute, so one whose read broke off is not lost. No call here takes that long.
async fn claim_due(server: &Server, person: Option<PersonId>, most: i64) -> Result<Vec<Due>> {
    let claimed = sqlx::query_as(
        "WITH due AS (
           SELECT id FROM applications WHERE next_read_at <= now() AND ($1::uuid IS NULL OR person_id = $1)
           ORDER BY next_read_at LIMIT $2 FOR UPDATE SKIP LOCKED
         )
         UPDATE applications SET next_read_at = now() + interval '1 minute' FROM due WHERE applications.id = due.id
         RETURNING applications.id, person_id, sent_id, reads,
           (SELECT count(*) FROM applications AS others WHERE others.person_id = applications.person_id
              AND others.next_read_at IS NOT NULL AND coalesce(others.status, '') NOT LIKE 'NEEDS_%') AS moving",
    );
    Ok(claimed.bind(person).bind(most).fetch_all(&server.db).await?)
}

async fn refresh(server: &Server, due: &Due) -> Result<()> {
    let Some(sent_id) = &due.sent_id else {
        if let Some(refusal) = send(server, due.person_id, due.id, Some(SENDING_AGAIN)).await? {
            let facts = json!({ "person": due.person_id, "code": refusal.code });
            log("application_refused_later", facts);
        }
        return Ok(());
    };
    let Some(event) = read_event(server, due.person_id, due.id, sent_id, Some(BRIEFLY)).await? else {
        return Ok(());
    };
    let wait = wait_after(&event, due);
    let (ended, event_id) = (is_last(&event), event.event_id.clone());
    if !apply_event(server, due.person_id, due.id, event).await? {
        // Nothing new, so it is read later each time. What is known to have ended, also through someone else in the
        // meantime, is read no more.
        sqlx::query(
            "UPDATE applications SET reads = reads + 1,
               next_read_at = CASE WHEN NOT ($3 AND last_event_id = $4) THEN now() + make_interval(secs => $2) END
             WHERE id = $1 AND next_read_at IS NOT NULL",
        )
        .bind(due.id)
        .bind(wait)
        .bind(ended)
        .bind(event_id)
        .execute(&server.db)
        .await?;
    }
    Ok(())
}

/// In seconds. The more a person has on the way, the slower each one is read: all of them share the requests that may be
/// made for one person.
fn wait_after(event: &ApplicationEvent, due: &Due) -> f64 {
    if waits_for_them(event) {
        until_they_answer(event)
    } else {
        let moving = i32::try_from(due.moving).unwrap_or(i32::MAX);
        f64::from(moving.max(5)) * (1.0 + f64::from(due.reads) / 2.0).min(6.0)
    }
}

/// Whether nothing comes after it.
fn is_last(event: &ApplicationEvent) -> bool {
    matches!(event.status, ApplicationStatus::Submitted | ApplicationStatus::Failed)
}

fn waits_for_them(event: &ApplicationEvent) -> bool {
    matches!(
        event.status,
        ApplicationStatus::NeedsReview | ApplicationStatus::NeedsAnswers
    )
}

/// Half an hour, or less when the form expires before that.
fn until_they_answer(event: &ApplicationEvent) -> f64 {
    let expires_at = event.review.as_ref().and_then(|review| review.expires_at.parse().ok());
    let left = expires_at.map_or(f64::INFINITY, |at: DateTime<Utc>| {
        (at - Utc::now()).as_seconds_f64() + 5.0
    });
    left.clamp(60.0, WAITING_FOR_THE_PERSON)
}

/// None when the service does not know it any more, as after their data was erased there. Then it is closed here too.
pub(super) async fn read_event(
    server: &Server,
    person: PersonId,
    id: Uuid,
    sent_id: &str,
    within: Option<Duration>,
) -> Result<Option<ApplicationEvent>> {
    match server.service.service(person, within).application(sent_id).await {
        Ok(event) => Ok(Some(event)),
        // Any other 404 is about the way there and not about this application.
        Err(error) if matches!(error.code(), Some("application_not_found" | "application_deleted")) => {
            close(server, person, id).await?;
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// Nobody can say any more how it ended. One that waited for the person was not sent. Any other may have arrived, and one
/// that was sent stays sent.
async fn close(server: &Server, person: PersonId, id: Uuid) -> Result<()> {
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person).await?;
    let not_sent = sqlx::query(
        "UPDATE applications SET state = 'refused', refusal_code = 'application_deleted', blocks_job = false,
           next_read_at = NULL, updated_at = now()
         WHERE id = $1 AND status IN ('NEEDS_REVIEW', 'NEEDS_ANSWERS') AND NOT EXISTS
           (SELECT 1 FROM review_decisions AS made WHERE application_id = $1 AND made.review_id = applications.review_id
              AND decision = 'approve' AND outcome <> 'refused')",
    );
    if not_sent.bind(id).execute(&mut tx).await?.rows_affected() > 0 {
        give_back(&mut tx, id).await?;
    } else {
        let unknown = Kept::failed(FailureReason::OutcomeUnconfirmed, false);
        sqlx::query(
            "UPDATE applications SET status = 'FAILED', event = CASE WHEN status = 'FAILED' THEN event ELSE $2 END,
               next_read_at = NULL, updated_at = now()
             WHERE id = $1 AND state = 'accepted' AND status <> 'SUBMITTED'",
        )
        .bind(id)
        .bind(server.settings.secret.seal_json(Purpose::Event, person, &unknown))
        .execute(&mut tx)
        .await?;
    }
    Ok(tx.commit().await?)
}

/// Whether it ended, and for certain without reaching the company.
pub(super) fn was_not_sent(event: &ApplicationEvent) -> bool {
    let reason = match &event.failure {
        Some(failure) => Some(failure.reason.as_str()),
        None => event.failure_reason.as_deref(),
    };
    event.status == ApplicationStatus::Failed && reason != Some(FailureReason::OutcomeUnconfirmed.as_str())
}

/// Records what the service said, once, and gives the application back with it when it says so. An older word never
/// replaces a newer one. Returns whether it was news.
pub(super) async fn apply_event(server: &Server, person: PersonId, id: Uuid, event: ApplicationEvent) -> Result<bool> {
    let ended = is_last(&event);
    let wait = match waits_for_them(&event) {
        true => until_they_answer(&event),
        false => 5.0,
    };
    let not_sent = was_not_sent(&event);
    let open = match (&event.questions, &event.review) {
        (Some(questions), _) => questions.len(),
        (None, Some(review)) => review.fields.iter().filter(|field| field.needs_answer).count(),
        (None, None) => 0,
    };
    let kept = Kept {
        status: event.status.clone(),
        questions: event.questions,
        submission: event.submission,
        failure: event.failure,
        failure_reason: event.failure_reason,
        refunded: event.refunded,
    };
    let secret = &server.settings.secret;
    let mut tx = server.db.begin().await?;
    if event.refunded {
        hold_person(&mut tx, person).await?;
    }
    // The moments go to Postgres as the service wrote them, so that both versions of the site order them the same.
    let news: Option<Option<Vec<u8>>> = sqlx::query_scalar(
        "UPDATE applications SET status = $3, event = $4, last_event_id = $5, last_event_at = $6::timestamptz,
           review_id = $7, review_expires_at = nullif($8, '')::timestamptz, question_count = $9, blocks_job = $10,
           submitted_at = nullif($11, '')::timestamptz, reads = 0, listing_id = coalesce(listing_id, $12),
           job_url = coalesce(job_url, $13), updated_at = now(), next_read_at = now() + make_interval(secs => $14)
         WHERE id = $1 AND person_id = $2 AND state = 'accepted' AND (last_event_at IS NULL
           OR last_event_at < $6::timestamptz OR (last_event_at = $6::timestamptz AND last_event_id <> $5))
         RETURNING answers",
    )
    .bind(id)
    .bind(person)
    .bind(event.status.as_str())
    .bind(secret.seal_json(Purpose::Event, person, &kept))
    .bind(event.event_id)
    .bind(event.occurred_at)
    .bind(event.review.as_ref().map(|review| &review.review_id))
    .bind(event.review.as_ref().map(|review| &review.expires_at))
    .bind(i32::try_from(open).unwrap_or(i32::MAX))
    .bind(!not_sent)
    .bind(kept.submission.as_ref().map(|submission| &submission.submitted_at))
    .bind(event.listing_id)
    .bind(event.job_url)
    .bind((!ended).then_some(wait))
    .fetch_optional(&mut tx)
    .await?;
    let Some(approved) = news else {
        return Ok(false);
    };
    if event.refunded {
        give_back(&mut tx, id).await?;
    }
    if ended {
        let drafts = sqlx::query("DELETE FROM review_drafts WHERE application_id = $1");
        drafts.bind(id).execute(&mut tx).await?;
    }
    if let Some(form) = event.submitted_form {
        let approved: Option<Vec<GivenAnswer>> = approved
            .map(|answers| secret.open_json(Purpose::Answers, person, &answers))
            .transpose()?;
        let sent: Vec<_> = form.fields.into_iter().map(as_asked).collect();
        let answers = together(approved.unwrap_or_default(), lines_of(&sent, &[]));
        sqlx::query("UPDATE applications SET answers = $2 WHERE id = $1")
            .bind(id)
            .bind(secret.seal_json(Purpose::Answers, person, &answers))
            .execute(&mut tx)
            .await?;
    }
    tx.commit().await?;
    Ok(true)
}
