//! Sends one application that is written down, the first time or again.

use std::time::Duration;

use base64::prelude::{BASE64_STANDARD, Engine};
use contract::ListingId;
use store::log::facts;
use store::seal::Purpose;
use store::text::clean_line;
use store::{PersonId, hold_person};
use uuid::Uuid;

use super::words::{Refusal, code_of, refusal_of};
use crate::money::give_back;
use crate::service::{ApplicationAccepted, ApplicationBody, ApplicationIds, CatalogJobDetail, Outcome, ServiceError};
use crate::{Error, Result, Server, jobs, resumes};

/// In seconds: the longest wait before what got no answer is sent again.
const LONGEST_WAIT: f64 = 600.0;

/// The body and its key were stored before the first time, so it is taken once however often it arrives. Returns why it
/// was refused, or None when it was accepted or got no answer yet.
pub(super) async fn send(
    server: &Server,
    person: PersonId,
    id: Uuid,
    within: Option<Duration>,
) -> Result<Option<Refusal>> {
    // Counted before it goes out: whoever sends it at the same time, or after this one broke off, knows that they are
    // not the first.
    let waiting: Option<(Vec<u8>, Uuid, Uuid, i32)> = sqlx::query_as(
        "UPDATE applications SET reads = reads + 1 WHERE id = $1 AND person_id = $2 AND state = 'accepting'
         RETURNING request, idempotency_key, resume_version_id, reads - 1",
    )
    .bind(id)
    .bind(person)
    .fetch_optional(&server.db)
    .await?;
    let Some((request, idempotency_key, resume, sent_before)) = waiting else {
        return Ok(None); // settled by someone else in the meantime
    };
    let mut body: ApplicationBody = server.settings.secret.open_json(Purpose::Request, person, &request)?;
    let Some(resume) = resumes::resume_version(server, person, resume).await? else {
        return if is_waiting(server, id).await? {
            Err(Error::Broken(facts([("error", Some("resume_is_gone".into()))])))
        } else {
            Ok(None) // it was accepted a moment ago, and nobody needs the file any more
        };
    };
    body.candidate.resume_base64 = Some(BASE64_STANDARD.encode(resume));
    let ids = ApplicationIds {
        idempotency_key,
        request_id: id,
    };
    let error = match server.service.service(person, within).apply(&body, ids).await {
        Ok(answer) => return accepted(server, person, id, answer).await.map(|()| None),
        Err(error) => error,
    };
    if (is_refused(&error) || error.is_our_trouble())
        && let Some(refusal) = refused(server, person, id, &error).await?
    {
        return Ok(Some(refusal));
    }
    let wait = LONGEST_WAIT.min(5.0 * 2_f64.powi(sent_before));
    sqlx::query(
        "UPDATE applications SET next_read_at = now() + make_interval(secs => $2)
         WHERE id = $1 AND state = 'accepting'",
    )
    .bind(id)
    .bind(wait)
    .execute(&server.db)
    .await?;
    Ok(None)
}

async fn is_waiting(server: &Server, id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM applications WHERE id = $1 AND state = 'accepting')")
        .bind(id)
        .fetch_one(&server.db)
        .await
}

/// Whether it was certainly not taken. A conflict says that something else arrived under this key before, so it may
/// have been.
fn is_refused(error: &ServiceError) -> bool {
    error.outcome() == Outcome::Refused && error.code() != Some("idempotency_conflict")
}

async fn accepted(server: &Server, person: PersonId, id: Uuid, answer: ApplicationAccepted) -> Result<()> {
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person).await?;
    let known: Option<(Option<String>, Option<String>)> = sqlx::query_as(
        "UPDATE applications SET state = 'accepted', sent_id = $2, status = $3, listing_id = coalesce(listing_id, $4),
           resume_version_id = NULL, reads = 0, next_read_at = now() + interval '5 seconds', updated_at = now()
         WHERE id = $1 AND state = 'accepting' RETURNING listing_id, title",
    )
    .bind(id)
    .bind(answer.application_id)
    .bind(answer.status.as_str())
    .bind(answer.listing_id)
    .fetch_optional(&mut tx)
    .await?;
    resumes::drop_unused(&mut tx, person).await?;
    tx.commit().await?;
    let Some((Some(listing), None)) = known else {
        return Ok(());
    };
    // Someone applied with an address. The job is known after all, so the list can show more than the address.
    if let Ok(job) = jobs::job_now(server, person, &ListingId::new(listing)).await {
        let (title, company) = name_of(&job);
        sqlx::query("UPDATE applications SET title = $2, company = $3 WHERE id = $1")
            .bind(id)
            .bind(title)
            .bind(company)
            .execute(&server.db)
            .await?;
    }
    Ok(())
}

pub(super) fn name_of(job: &CatalogJobDetail) -> (String, String) {
    (clean_line(&job.title), clean_line(&job.company_name))
}

/// A refusal frees the job for another try and gives the application back. The row stays and says what happened. Trouble
/// with our own account ends it only when nobody else has sent the same: that one may have arrived after all.
async fn refused(server: &Server, person: PersonId, id: Uuid, error: &ServiceError) -> Result<Option<Refusal>> {
    let code = code_of(error);
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person).await?;
    let settled = sqlx::query(
        "UPDATE applications SET state = 'refused', refusal_code = $2, blocks_job = false,
           resume_version_id = NULL, next_read_at = NULL, updated_at = now()
         WHERE id = $1 AND state = 'accepting' AND ($3 OR reads = 1)",
    );
    let settled = settled
        .bind(id)
        .bind(code)
        .bind(is_refused(error))
        .execute(&mut tx)
        .await?
        .rows_affected()
        > 0;
    if settled {
        give_back(&mut tx, id).await?;
    }
    resumes::drop_unused(&mut tx, person).await?;
    tx.commit().await?;
    Ok(settled.then(|| refusal_of(code)))
}
