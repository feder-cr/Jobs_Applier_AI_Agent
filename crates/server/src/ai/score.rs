//! How well jobs fit the person's resume, as their AI judges it.

use std::collections::{BTreeMap, HashMap};

use contract::{ApiError, JobAsData, JobDetail, JobScore, JobToScore, JobsToScore, ListingId, Saved, Score};
use futures_util::{StreamExt, stream};
use rules::ai_tasks::Scores;
use store::seal::Purpose;
use store::text::clean_line;

use super::{first, length, no_answer, resume_text};
use crate::people::Person;
use crate::{Error, Result, Server, jobs};

const LONGEST_DESCRIPTION: usize = 6000;
/// The contract's.
const LONGEST_REASON: usize = 400;
/// More than anyone reads. The oldest go first.
const MOST: i64 = 5000;

pub async fn data(server: &Server, person: &Person, listings: &[ListingId]) -> Result<JobsToScore> {
    let (resume, jobs) = tokio::try_join!(resume_of(server, person), open_jobs(server, person, listings))?;
    let jobs = jobs.into_iter().map(|job| JobToScore {
        listing_id: job.job.listing_id.clone(),
        about: as_data(job),
    });
    Ok(JobsToScore {
        resume,
        jobs: jobs.collect(),
    })
}

/// Only what was asked about counts.
pub async fn keep(server: &Server, person: &Person, listings: &[ListingId], Scores { scores }: Scores) -> Result<()> {
    let asked = scores.into_iter().filter(|score| listings.contains(&score.listing_id));
    let asked: Vec<_> = asked
        .map(|score| JobScore {
            listing_id: score.listing_id,
            score: Score {
                value: score.value,
                reason: shortened(&clean_line(&score.reason), LONGEST_REASON),
            },
        })
        .collect();
    if asked.is_empty() {
        return Err(no_answer());
    }
    save_scores(server, person, asked).await.map(drop)
}

/// What a job says about itself, without what other calls know about it.
pub fn as_data(JobDetail { job, description, .. }: JobDetail) -> JobAsData {
    let mut locations = job.locations;
    locations.truncate(10);
    JobAsData {
        title: job.title,
        company: job.company,
        locations,
        workplace: job.workplace,
        employment: job.employment,
        salary: job.salary,
        description: shortened(&description.unwrap_or_default(), LONGEST_DESCRIPTION),
    }
}

pub async fn resume_of(server: &Server, person: &Person) -> Result<String> {
    let text = resume_text(server, person).await?.text;
    if text.is_empty() {
        let words = "Your resume has no text that can be read. Upload one that has.";
        return Err(ApiError::new(422, "resume_no_text", words).into());
    }
    Ok(text)
}

/// Without those that closed in the meantime.
async fn open_jobs(server: &Server, person: &Person, listings: &[ListingId]) -> Result<Vec<JobDetail>> {
    let reads: Vec<_> = listings
        .iter()
        .map(|listing| jobs::read_job(server, person, listing))
        .collect();
    let mut read = stream::iter(reads).buffered(5);
    let mut open = Vec::new();
    while let Some(job) = read.next().await {
        match job {
            Ok(job) => open.push(job),
            Err(Error::Refused(refusal)) if refusal.code == "job_not_found" => {}
            Err(error) => return Err(error),
        }
    }
    if open.is_empty() {
        return Err(ApiError::new(404, "job_not_found", "These jobs are not open any more.").into());
    }
    Ok(open)
}

pub fn shortened(text: &str, most: usize) -> String {
    if length(text) <= most {
        return text.to_owned();
    }
    format!("{}...", first(text, most - 3).trim_end())
}

pub async fn save_scores(server: &Server, person: &Person, scores: Vec<JobScore>) -> Result<Saved> {
    // The last word on a job counts: Postgres refuses to write one row twice in a statement. The rows are in one order,
    // or two calls at once could each wait for the other.
    let scores = scores.into_iter().map(|one| (one.listing_id.into_string(), one.score));
    let latest: BTreeMap<_, _> = scores.collect();
    let (listings, sealed): (Vec<_>, Vec<_>) = latest
        .into_iter()
        .map(|(listing, Score { value, reason })| {
            let reason = clean_line(&reason);
            let secret = &server.settings.secret;
            let sealed = secret.seal_json(Purpose::Score, person.id, &Score { value, reason });
            (listing, sealed)
        })
        .unzip();
    sqlx::query(
        "INSERT INTO job_scores (person_id, listing_id, content)
         SELECT $1, * FROM unnest($2::text[], $3::bytea[])
         ON CONFLICT (person_id, listing_id) DO UPDATE SET content = excluded.content, scored_at = now()",
    )
    .bind(person.id)
    .bind(&listings)
    .bind(sealed)
    .execute(&server.db)
    .await?;
    sqlx::query(
        "DELETE FROM job_scores WHERE person_id = $1 AND listing_id IN
           (SELECT listing_id FROM job_scores WHERE person_id = $1 ORDER BY scored_at DESC, listing_id OFFSET $2)",
    )
    .bind(person.id)
    .bind(MOST)
    .execute(&server.db)
    .await?;
    Ok(Saved {
        saved: listings.len() as i64,
    })
}

/// The saved scores of these jobs.
pub async fn scores_for(server: &Server, person: &Person, listings: &[ListingId]) -> Result<HashMap<ListingId, Score>> {
    let listings: Vec<_> = listings.iter().map(ListingId::as_str).collect();
    let rows: Vec<(String, Vec<u8>)> =
        sqlx::query_as("SELECT listing_id, content FROM job_scores WHERE person_id = $1 AND listing_id = ANY($2)")
            .bind(person.id)
            .bind(listings)
            .fetch_all(&server.db)
            .await?;
    let opened = |(listing, content): (String, Vec<u8>)| {
        let score = server.settings.secret.open_json(Purpose::Score, person.id, &content)?;
        Ok((listing.into(), score))
    };
    rows.into_iter().map(opened).collect()
}
