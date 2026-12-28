//! The list of applications, one of them, and the ones that stand for jobs.

use std::collections::HashMap;
use std::time::Duration;

use contract::{
    ApiError, Application, ApplicationDetail, ApplicationId, ApplicationList, ApplicationPage, ApplicationStatus,
    Counts, JobApplication, ListingId,
};
use store::db::Named;
use store::later::later;
use store::seal::Purpose;
use tokio::time::Instant;
use uuid::Uuid;

use super::form::question_of;
use super::refresh::refresh_due;
use super::row::{Row, row, shown};
use crate::people::Person;
use crate::{Result, Server};

const WHILE_THEY_LOOK: Duration = Duration::from_secs(10);

pub async fn list_applications(server: &Server, person: &Person, list: ApplicationList) -> Result<ApplicationPage> {
    let limit = list.limit.unwrap_or(50);
    let page = sqlx::query_as(concat!(
        "SELECT ",
        row!(),
        " FROM applications WHERE person_id = $1 AND ($2::text IS NULL OR ",
        shown!(),
        " = $2) AND ($3::text IS NULL OR (created_at, id) <
           (SELECT created_at, id FROM applications AS last WHERE last.person_id = $1 AND last.id::text = $3))
         ORDER BY created_at DESC, id DESC LIMIT $4"
    ))
    .bind(person.id)
    .bind(list.status.map(ApplicationStatus::as_str))
    .bind(list.cursor)
    .bind(limit + 1)
    .fetch_all(&server.db);
    let counted = sqlx::query_as(concat!(
        "SELECT ",
        shown!(),
        ", count(*) FROM applications WHERE person_id = $1 GROUP BY 1"
    ))
    .bind(person.id)
    .fetch_all(&server.db);
    let (mut rows, counted): (Vec<Row>, Vec<(Named<ApplicationStatus>, i64)>) = tokio::try_join!(page, counted)?;
    keep_up(server, person);
    let shown = usize::try_from(limit).unwrap_or(0);
    let more = rows.len() > shown;
    rows.truncate(shown);
    let secret = &server.settings.secret;
    let applications: Vec<_> = rows
        .into_iter()
        .map(|row| row.application(secret))
        .collect::<Result<_, _>>()?;
    let count = |statuses: &[ApplicationStatus]| {
        let of_these = counted.iter().filter(|(Named(status), _)| statuses.contains(status));
        of_these.map(|(_, count)| count).sum()
    };
    use ApplicationStatus::*;
    Ok(ApplicationPage {
        next_cursor: applications
            .last()
            .filter(|_| more)
            .map(|last| last.application_id.to_string()),
        applications,
        counts: Counts {
            waiting: count(&[NeedsReview, NeedsAnswers]),
            sending: count(&[Sending]),
            sent: count(&[Sent, NotConfirmed]),
            failed: count(&[Failed]),
        },
    })
}

pub async fn read_application(server: &Server, person: &Person, id: &ApplicationId) -> Result<ApplicationDetail> {
    use ApplicationStatus::{NeedsAnswers, NotConfirmed, Sending, Sent};
    let row = row_of(server, person, id).await?;
    keep_up(server, person);
    let secret = &server.settings.secret;
    let questions = match row.shown.0 {
        NeedsAnswers => row.kept(secret)?.and_then(|kept| kept.questions),
        _ => None,
    };
    let answers = match (row.shown.0, &row.answers) {
        (Sent | NotConfirmed | Sending, Some(answers)) => secret.open_json(Purpose::Answers, person.id, answers)?,
        _ => Vec::new(),
    };
    Ok(ApplicationDetail {
        application: row.application(secret)?,
        questions: questions.into_iter().flatten().map(question_of).collect(),
        answers,
    })
}

/// Someone is looking, so what may have changed is read once they have their answer. The next look shows it.
fn keep_up(server: &Server, person: &Person) {
    let (looking, id) = (server.clone(), person.id);
    later(&*server.later, "refresh_failed", async move {
        let until = Instant::now() + WHILE_THEY_LOOK;
        refresh_due(&looking, Some(id), until).await.map(drop)
    });
}

/// Refuses with 404 when it is not theirs. What arrives in an address need not be a UUID, so it is compared as text.
pub(super) async fn row_of(server: &Server, person: &Person, id: &ApplicationId) -> Result<Row> {
    let found = sqlx::query_as(concat!(
        "SELECT ",
        row!(),
        ", answers FROM applications WHERE person_id = $1 AND id::text = $2"
    ));
    let found = found.bind(person.id).bind(id.as_str()).fetch_optional(&server.db);
    let words = "This application is not in your list.";
    Ok(found
        .await?
        .ok_or_else(|| ApiError::new(404, "application_not_found", words))?)
}

/// The application as it is now, after something was done to it.
pub(super) async fn application_now(server: &Server, person: &Person, id: &ApplicationId) -> Result<Application> {
    Ok(row_of(server, person, id).await?.application(&server.settings.secret)?)
}

/// The application that stands for each of these jobs. One that failed is no reason not to try again.
pub async fn applications_for(
    server: &Server,
    person: &Person,
    listings: &[ListingId],
) -> Result<HashMap<ListingId, JobApplication>> {
    let listings: Vec<_> = listings.iter().map(ListingId::as_str).collect();
    let standing: Vec<(String, Uuid, Named<ApplicationStatus>)> = sqlx::query_as(concat!(
        "SELECT listing_id, id, ",
        shown!(),
        " FROM applications WHERE person_id = $1 AND listing_id = ANY($2) AND blocks_job"
    ))
    .bind(person.id)
    .bind(listings)
    .fetch_all(&server.db)
    .await?;
    let stands = |(listing, id, Named(status)): (String, Uuid, _)| {
        let application = JobApplication {
            application_id: id.to_string().into(),
            status,
        };
        (listing.into(), application)
    };
    Ok(standing.into_iter().map(stands).collect())
}
