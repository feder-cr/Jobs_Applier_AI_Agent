//! Jobs as the service gives them. Everyone shares what it lets us ask in a minute, so an answer is kept for ten minutes
//! for whoever asks for the same, and what is not here yet counts against the one who asks for it.
//!
//! What a job asks for is kept for days: it does not change, and comparing jobs with a resume needs it of many at once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use contract::{ListingId, whole_numbers};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use store::PersonId;
use store::log::log_failure;
use store::seal::hash_secret;
use store::text::{clean_line, plain_text};
use tokio::sync::{OwnedRwLockWriteGuard, RwLock};
use tokio::time::timeout;

use super::asker::{Asker, SearchLimits, VISITORS};
use crate::service::{BRIEFLY, CatalogJobDetail, CatalogJobsPage, CatalogJobsQuery, Service, ServiceError};
use crate::{Result, Server};

const MINUTES: i32 = 60;
const DAYS: i32 = 24 * 60 * MINUTES;
const LASTS: i32 = 10 * MINUTES;
const NEEDS_LAST: i32 = 3 * DAYS;
/// As many jobs as the service gives when it is not told how many.
const USUAL_PAGE: usize = 50;

pub(super) async fn page_of_jobs(server: &Server, asker: &Asker, query: &CatalogJobsQuery) -> Result<CatalogJobsPage> {
    let service = server.service_for(asker.customer());
    page(server, &*service, asker.search_limits(), query).await
}

/// For the list that everyone in a country begins with. Someone may wait for it, and there is another one to show.
pub(super) async fn page_for_opening(server: &Server, query: &CatalogJobsQuery) -> Result<CatalogJobsPage> {
    let service = server.service.service(VISITORS, Some(BRIEFLY));
    page(server, &*service, SearchLimits::of_opening_lists(), query).await
}

async fn page(
    server: &Server,
    service: &dyn Service,
    limits: SearchLimits,
    query: &CatalogJobsQuery,
) -> Result<CatalogJobsPage> {
    let asked = written(query);
    let (known, _others_wait) = known_now(server, &asked).await?;
    if let Some(known) = known {
        return Ok(known);
    }
    let most = query.limit.and_then(|most| most.try_into().ok()).unwrap_or(USUAL_PAGE);
    limits.count(&server.db, most).await?;
    let page = service.search_jobs(query).await;
    let brought = page.as_ref().map_or(0, |page| page.jobs.len());
    if brought < most
        && let Err(error) = limits.give_back(&server.db, most - brought).await
    {
        log_failure("jobs_not_given_back", &error, Value::Null);
    }
    let page = page?;
    keep(server, &asked, &page, LASTS).await;
    Ok(page)
}

/// The job as the service has it, or had it a few minutes ago.
pub async fn job_now(server: &Server, person: PersonId, listing: &ListingId) -> Result<CatalogJobDetail> {
    job_for(server, &Asker::Person(person), listing).await
}

pub(super) async fn job_for(server: &Server, asker: &Asker, listing: &ListingId) -> Result<CatalogJobDetail> {
    let (known, _others_wait) = known_now(server, &whole(listing)).await?;
    if let Some(known) = known {
        return Ok(known);
    }
    asker.count_job(&server.db).await?;
    Ok(read_job(server, &*server.service_for(asker.customer()), listing).await?)
}

/// Asks the service, whatever is known here. Whoever calls it has counted it.
pub(super) async fn read_job(
    server: &Server,
    service: &dyn Service,
    listing: &ListingId,
) -> Result<CatalogJobDetail, ServiceError> {
    let job = service.job(listing).await?;
    keep(server, &whole(listing), &job, LASTS).await;
    keep(server, &needed(listing), &Needs::of(&job), NEEDS_LAST).await;
    Ok(job)
}

fn whole(listing: &ListingId) -> String {
    json!({ "listingId": listing }).to_string()
}

fn needed(listing: &ListingId) -> String {
    json!({ "neededFor": listing }).to_string()
}

/// What a job asks for, in its own words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Needs {
    pub skills: Vec<String>,
    pub sentences: String,
}

impl Needs {
    /// Kept of very many jobs, so there is an end to it.
    const MOST_SKILLS: usize = 40;
    const LONGEST_SKILL: usize = 80;
    /// Nine of ten say it all in fewer characters.
    const LONGEST: usize = 6000;

    pub fn of(job: &CatalogJobDetail) -> Self {
        let mut skills: Vec<String> = Vec::new();
        for skill in job.skill_tags.iter().map(|skill| clean_line(skill)) {
            let is_new = skills.iter().all(|known| known.to_lowercase() != skill.to_lowercase());
            if is_new && (1..=Self::LONGEST_SKILL).contains(&skill.chars().count()) {
                skills.push(skill);
            }
        }
        skills.truncate(Self::MOST_SKILLS);
        // What it asks for comes first, for when there is more than is kept.
        let mut sentences = job.qualifications_must_have.clone();
        sentences.extend(job.description.clone());
        Self {
            skills,
            sentences: plain_text(&sentences.join("\n")).chars().take(Self::LONGEST).collect(),
        }
    }
}

/// For one that is closed, so that it is not looked for again for everyone whose list still has it.
pub(super) async fn needs_nothing(server: &Server, listing: &ListingId) {
    keep(server, &needed(listing), &Needs::default(), LASTS).await;
}

/// What is known here of what these jobs ask for. It is for comparing them with a resume, which can also go without.
pub(super) async fn needs_known(server: &Server, listings: &[ListingId]) -> HashMap<ListingId, Needs> {
    let keys: HashMap<_, _> = listings.iter().map(|one| (hash_secret(needed(one)), one)).collect();
    let rows: Result<Vec<([u8; 32], Json<Needs>)>, _> =
        sqlx::query_as("SELECT key, answer FROM catalog WHERE key = ANY($1) AND ends_at > now()")
            .bind(keys.keys().copied().collect::<Vec<_>>())
            .fetch_all(&server.db)
            .await;
    let rows = rows.unwrap_or_else(|error| {
        log_failure("needs_not_known", &error, Value::Null);
        Vec::new()
    });
    let named = |(key, Json(needs))| Some((ListingId::clone(keys.get(&key)?), needs));
    rows.into_iter().filter_map(named).collect()
}

/// What the service is being asked at this moment. When a link is passed around, a thousand people open it at once: the
/// first of them asks, and the others wait for that answer.
#[derive(Default)]
pub(crate) struct Underway(Mutex<HashMap<[u8; 32], Weak<RwLock<()>>>>);

/// Whoever holds it asks, and lets go of it once the answer is kept.
type First = OwnedRwLockWriteGuard<()>;

impl Underway {
    /// Who waits longer than this asks as well, as far as the limits go.
    const PATIENCE: Duration = Duration::from_secs(3);

    /// Nothing for all but the first, once the first is done.
    async fn first(&self, asked: &str) -> Option<First> {
        let same = {
            let mut all = self.0.lock().expect("nothing in here panics while it holds this");
            all.retain(|_, one| one.strong_count() > 0);
            let known = all.entry(hash_secret(asked)).or_default();
            known.upgrade().unwrap_or_else(|| {
                let new = Arc::default();
                *known = Arc::downgrade(&new);
                new
            })
        };
        if let Ok(first) = same.clone().try_write_owned() {
            return Some(first);
        }
        drop(timeout(Self::PATIENCE, same.read()).await);
        None
    }
}

/// What is known, or was asked for by someone else at this moment. Whoever has to ask holds the others back meanwhile.
async fn known_now<T>(server: &Server, asked: &str) -> Result<(Option<T>, Option<First>), sqlx::Error>
where
    T: DeserializeOwned + Send + Unpin + 'static,
{
    if let Some(known) = known(server, asked).await? {
        return Ok((Some(known), None));
    }
    if let Some(first) = server.underway.first(asked).await {
        return Ok((None, Some(first)));
    }
    Ok((known(server, asked).await?, None))
}

/// What was asked is kept as a hash, and what is kept with it is about jobs alone.
async fn known<T>(server: &Server, asked: &str) -> Result<Option<T>, sqlx::Error>
where
    T: DeserializeOwned + Send + Unpin + 'static,
{
    let known = sqlx::query_scalar("SELECT answer FROM catalog WHERE key = $1 AND ends_at > now()")
        .bind(hash_secret(asked))
        .fetch_optional(&server.db)
        .await?;
    Ok(known.map(|Json(answer)| answer))
}

/// When it cannot be kept, it is an answer all the same.
async fn keep<T: Serialize + Sync>(server: &Server, asked: &str, answer: &T, seconds: i32) {
    let kept = sqlx::query(
        "INSERT INTO catalog (key, answer, ends_at) VALUES ($1, $2, now() + make_interval(secs => $3))
         ON CONFLICT (key) DO UPDATE SET answer = excluded.answer, ends_at = excluded.ends_at",
    )
    .bind(hash_secret(asked))
    .bind(Json(answer))
    .bind(f64::from(seconds))
    .execute(&server.db);
    if let Err(error) = kept.await {
        log_failure("answer_not_kept", &error, Value::Null);
    }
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
