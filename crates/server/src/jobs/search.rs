//! Looks for what a person wants, a few searches at a time, and never shows a job twice.

use contract::{ApiError, Extra, Job, JobPage, JobSearch, Sort};
use futures_util::{StreamExt, stream};
use rules::search::empty_search;
use serde_json::json;
use store::log::log_failure;

use super::catalog::page_of_jobs;
use super::plan::{Step, Wish, fits, plan_of};
use super::progress::{Progress, Seen, out_of_date};
use super::words::job_of;
use crate::people::{Person, read_profile};
use crate::service::{CatalogJob, CatalogJobsPage, CatalogJobsQuery, Outcome, Refusal, ServiceError};
use crate::{Error, Result, Server, ai, applications};

/// What one page may cost: everyone who searches here shares one limit for it.
const SEARCHES: usize = 4;
const AT_ONCE: usize = 3;

pub async fn search_jobs(server: &Server, person: &Person, search: JobSearch) -> Result<JobPage> {
    let limit = search.limit.unwrap_or(50).clamp(1, 100) as usize;
    // An address with nothing behind `cursor=` asks for the beginning.
    let cursor = search.cursor.as_deref().filter(|cursor| !cursor.is_empty());
    let goes_on = cursor.is_some();
    let mut progress = match cursor {
        Some(cursor) => Progress::open(server, person.id, cursor)?,
        None => Progress::begin(wish_of(server, person, search).await?),
    };
    let plan = plan_of(&progress.wish);
    if progress.open.iter().any(|(step, _)| *step >= plan.len()) {
        return Err(out_of_date().into());
    }
    // Places nobody here knows, until a job turns up in one.
    let mut silent: Vec<&str> = Vec::new();
    for place in plan.iter().filter_map(|step| step.unknown_place.as_deref()) {
        if !silent.contains(&place) {
            silent.push(place);
        }
    }
    let mut found: Vec<CatalogJob> = Vec::new();
    let mut failure = None;
    let mut answered = false;

    let mut left = SEARCHES;
    while left > 0 && found.len() * 2 < limit && failure.is_none() {
        while progress.open.len() < SEARCHES && progress.next < plan.len() {
            progress.open.push((progress.next, None));
            progress.next += 1;
        }
        let room = limit - found.len();
        let count = left.min(room).min(progress.open.len());
        if count == 0 {
            break;
        }
        left -= count;
        let round: Vec<_> = progress.open.drain(..count).collect();
        let share = (room / count) as i64;
        let pages = pages_of(server, person, &plan, &round, share).await;
        let mut lists = Vec::with_capacity(count);
        for ((step, cursor), page) in round.into_iter().zip(pages) {
            match page {
                Ok(CatalogJobsPage { jobs, pagination }) => {
                    answered = true;
                    if !jobs.is_empty() {
                        silent.retain(|place| plan[step].unknown_place.as_deref() != Some(place));
                    }
                    lists.push(jobs);
                    if pagination.next_cursor.is_some() {
                        progress.open.push((step, pagination.next_cursor));
                    }
                }
                Err(Error::Service(error)) if error.code() == Some("invalid_cursor") => {
                    return Err(out_of_date().into());
                }
                Err(error @ Error::Broken(_)) => return Err(error),
                Err(error) => {
                    // What got no answer is left for the next page. What was refused would be refused again.
                    if !matches!(&error, Error::Service(error) if error.outcome() == Outcome::Refused) {
                        progress.open.push((step, cursor));
                    }
                    failure = Some(error);
                }
            }
        }
        found.extend(fresh(lists, &progress.wish, &mut progress.seen));
    }
    if let Some(error) = failure {
        if !answered {
            return Err(in_words(error));
        }
        log_failure("search_incomplete", &error, json!({ "person": person.id }));
    }

    let begun = progress.open.iter().map(|(step, _)| &plan[*step]);
    let to_come: Vec<_> = begun.chain(plan.iter().skip(progress.next)).collect();
    silent.retain(|place| to_come.iter().all(|step| step.unknown_place.as_deref() != Some(place)));
    let unknown_places = if goes_on {
        Vec::new()
    } else {
        silent.into_iter().map(Into::into).collect()
    };
    let next_cursor = if to_come.is_empty() {
        None
    } else {
        progress.seal(server, person.id)
    };
    let jobs = found.into_iter().map(|job| job_of(server, job)).collect();
    Ok(JobPage {
        jobs: with_theirs(server, person, jobs).await?,
        next_cursor,
        unknown_places,
    })
}

/// What was asked for, or, when nothing was, the search the person saved.
pub(super) async fn wish_of(server: &Server, person: &Person, search: JobSearch) -> Result<Wish> {
    let sort = search.sort.unwrap_or_default();
    let asked = JobSearch {
        sort: None,
        limit: None,
        cursor: None,
        ..search
    };
    if asked == JobSearch::default() {
        let search = read_profile(server, person).await?.search;
        return Ok(Wish { search, sort });
    }
    let texts = |typed: Option<Vec<_>>| typed.unwrap_or_default();
    let mut search = empty_search();
    search.titles = asked.title.into_iter().flatten().map(|one| one.into_string()).collect();
    search.places = asked.place.into_iter().flatten().map(|one| one.into_string()).collect();
    search.exclude = asked
        .exclude
        .into_iter()
        .flatten()
        .map(|one| one.into_string())
        .collect();
    search.company = texts(asked.company);
    search.exclude_company = texts(asked.exclude_company);
    search.workplace = asked.workplace.unwrap_or_default();
    search.level = asked.level.unwrap_or_default();
    search.employment = asked.employment.unwrap_or_default();
    search.field = asked.field.unwrap_or_default();
    search.remote = asked.remote.unwrap_or_default();
    search.visa = asked.visa.unwrap_or_default();
    search.no_clearance = asked.no_clearance.unwrap_or_default();
    search.pay_from = asked.pay_from.unwrap_or_default();
    search.pay_currency = asked.pay_currency.unwrap_or_default();
    search.posted_within_days = asked.posted_within_days.unwrap_or(search.posted_within_days);
    Ok(Wish { search, sort })
}

/// One page of each of these searches, in their order.
async fn pages_of(
    server: &Server,
    person: &Person,
    plan: &[Step],
    round: &[(usize, Option<String>)],
    limit: i64,
) -> Vec<Result<CatalogJobsPage>> {
    let mut asked = Vec::with_capacity(round.len());
    for (step, cursor) in round {
        let query = CatalogJobsQuery {
            limit: Some(limit),
            cursor: cursor.clone(),
            ..plan[*step].query.clone()
        };
        asked.push(async move { page_of_jobs(server, person.id, &query).await });
    }
    stream::iter(asked).buffered(AT_ONCE).collect().await
}

/// The limit everyone shares, in words. Anything else goes on as it is.
pub(super) fn in_words(error: Error) -> Error {
    match error {
        Error::Service(ServiceError::Refused(Refusal {
            status: 429,
            retry_after,
            ref code,
            ..
        })) if code.as_deref() != Some("jobs_quota_exceeded") => {
            let wait = retry_after.map_or(60.0, |wait| wait.as_secs_f64().ceil());
            let words = "Too many searches at once. Try again in a minute.";
            let extra = Extra {
                retry_after_seconds: Some(wait as i64),
                ..Extra::default()
            };
            ApiError::new(429, "rate_limited", words).with(extra).into()
        }
        other => other,
    }
}

/// Without what was shown already and what is not wanted.
pub(super) fn fresh(lists: Vec<Vec<CatalogJob>>, wish: &Wish, seen: &mut Seen) -> Vec<CatalogJob> {
    let mut jobs = in_order(lists, wish.sort);
    jobs.retain(|job| fits(job, &wish.search) && seen.is_new(job));
    jobs
}

/// The best of each search first, then the second best of each. Or simply by date.
fn in_order(lists: Vec<Vec<CatalogJob>>, sort: Sort) -> Vec<CatalogJob> {
    if sort == Sort::Newest {
        let mut jobs = lists.concat();
        jobs.sort_by(|one, other| other.posted_at.cmp(&one.posted_at));
        return jobs;
    }
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut jobs = Vec::new();
    loop {
        let before = jobs.len();
        jobs.extend(lists.iter_mut().filter_map(Iterator::next));
        if jobs.len() == before {
            return jobs;
        }
    }
}

/// With what is the person's: the application they have there, and how well it fits.
pub(super) async fn with_theirs(server: &Server, person: &Person, jobs: Vec<Job>) -> Result<Vec<Job>> {
    let ids: Vec<_> = jobs.iter().map(|job| job.listing_id.clone()).collect();
    let (mut applications, mut scores) = tokio::try_join!(
        applications::applications_for(server, person, &ids),
        ai::scores_for(server, person, &ids),
    )?;
    let theirs = |job: Job| Job {
        application: applications.remove(&job.listing_id),
        score: scores.remove(&job.listing_id),
        ..job
    };
    Ok(jobs.into_iter().map(theirs).collect())
}
