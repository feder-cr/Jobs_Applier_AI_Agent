//! Jobs as the service gives them. Everyone shares what it lets us ask in a minute, so an answer is kept for ten minutes
//! for whoever asks for the same, and what is not here yet counts against the one person who asks for it.

use contract::{ListingId, whole_numbers};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use store::PersonId;
use store::limits::{Limit, count_against};
use store::log::log_failure;
use store::seal::hash_secret;

use crate::service::{CatalogJobDetail, CatalogJobsPage, CatalogJobsQuery};
use crate::{Result, Server};

pub(super) async fn page_of_jobs(
    server: &Server,
    person: PersonId,
    query: &CatalogJobsQuery,
) -> Result<CatalogJobsPage> {
    kept(server, &written(query), async {
        count_against(&server.db, Limit::Search, person).await?;
        Ok(server.service_for(person).search_jobs(query).await?)
    })
    .await
}

/// The job as the service has it, or had it a few minutes ago.
pub async fn job_now(server: &Server, person: PersonId, listing: &ListingId) -> Result<CatalogJobDetail> {
    kept(server, &json!({ "listingId": listing }).to_string(), async {
        count_against(&server.db, Limit::Job, person).await?;
        Ok(server.service_for(person).job(listing).await?)
    })
    .await
}

/// What was asked is kept as a hash, and what is kept with it is about jobs alone.
async fn kept<T>(server: &Server, asked: &str, read: impl Future<Output = Result<T>>) -> Result<T>
where
    T: Serialize + DeserializeOwned + Send + Sync + Unpin + 'static,
{
    let key = hash_secret(asked);
    let known = sqlx::query_scalar("SELECT answer FROM catalog WHERE key = $1 AND ends_at > now()")
        .bind(key)
        .fetch_optional(&server.db)
        .await?;
    if let Some(Json(answer)) = known {
        return Ok(answer);
    }
    let answer = read.await?;
    let kept = sqlx::query(
        "INSERT INTO catalog (key, answer, ends_at) VALUES ($1, $2, now() + interval '10 minutes')
         ON CONFLICT (key) DO UPDATE SET answer = excluded.answer, ends_at = excluded.ends_at",
    )
    .bind(key)
    .bind(Json(&answer))
    .execute(&server.db);
    if let Err(error) = kept.await {
        log_failure("answer_not_kept", &error, Value::Null); // it is an answer all the same
    }
    Ok(answer)
}

/// All that a plan asks for, in the order in which the version of the site before this one writes it, so that each finds
/// what the other kept.
pub(super) fn written(query: &CatalogJobsQuery) -> String {
    let text = |text: &Option<String>| text.as_deref().map(Value::from);
    let fields = [
        ("employmentType", query.employment_type.as_ref().map(|one| json!(one))),
        ("jobType", query.job_type.as_ref().map(|one| json!(one))),
        ("roleFamily", query.role_family.as_ref().map(|one| json!(one))),
        ("companyName", text(&query.company_name)),
        ("salaryMin", query.salary_min.map(Value::from)),
        ("salaryCurrency", text(&query.salary_currency)),
        ("salaryPeriod", query.salary_period.as_ref().map(|one| json!(one))),
        ("q", text(&query.q)),
        ("sort", query.sort.as_ref().map(|one| json!(one))),
        ("country", text(&query.country)),
        ("state", text(&query.state)),
        ("city", text(&query.city)),
        ("workplaceType", query.workplace_type.as_ref().map(|one| json!(one))),
        ("canApply", query.can_apply.map(Value::from)),
        ("postedWithinDays", query.posted_within_days.map(Value::from)),
        ("employerH1b", query.employer_h1b.map(Value::from)),
        ("excludeClearance", query.exclude_clearance.map(Value::from)),
        ("excludeCitizenOnly", query.exclude_citizen_only.map(Value::from)),
        ("limit", query.limit.map(Value::from)),
        ("cursor", text(&query.cursor)),
    ];
    let fields = fields.into_iter();
    let mut written = Value::Object(
        fields
            .filter_map(|(name, value)| Some((name.to_owned(), value?)))
            .collect::<Map<_, _>>(),
    );
    whole_numbers(&mut written);
    written.to_string()
}
