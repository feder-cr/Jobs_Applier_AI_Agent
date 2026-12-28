//! Looks for what someone wants, a few searches at a time, and never shows a job twice.

use contract::{ApiError, Extra, Job, JobPage, JobSearch, ResumeFacts, Sort, Visitor};
use futures_util::{StreamExt, stream};
use rules::details::is_complete;
use rules::search::empty_search;
use store::log::log_failure;

use super::asker::Asker;
use super::catalog::page_of_jobs;
use super::fit::{Listed, best_first, compare};
use super::opening::{is_for_nothing, opening_page};
use super::places::country_of_code;
use super::plan::{Step, Wish, fits, plan_of};
use super::progress::{Progress, Seen, out_of_date};
use crate::people::{Person, read_profile};
use crate::resumes::{facts_for, fitting};
use crate::service::{CatalogJob, CatalogJobsPage, CatalogJobsQuery, Outcome, Refusal, ServiceError};
use crate::{Error, Result, Server, ai, applications};

/// A page with fewer jobs than this looks on, as far as it may.
const FEW: usize = 10;

/// So many searches of a plan take turns.
const OPEN: usize = 4;
const AT_ONCE: usize = 3;

/// What a search found, before anything of the one who asked is put to it.
pub(super) struct Found {
    pub jobs: Vec<Listed>,
    pub next_cursor: Option<String>,
    pub unknown_places: Vec<String>,
    /// See `JobPage`.
    pub from_elsewhere: bool,
}

impl Found {
    fn page(self) -> JobPage {
        JobPage {
            jobs: self.jobs.into_iter().map(|one| one.job).collect(),
            next_cursor: self.next_cursor,
            unknown_places: self.unknown_places,
            from_elsewhere: self.from_elsewhere,
        }
    }
}

/// Where a page begins.
enum Start {
    /// With what everyone in a country begins with.
    Opening,
    Search(Box<Progress>),
}

impl Start {
    /// Whether whoever asks wants the newest first, however well they fit.
    fn is_by_date(&self) -> bool {
        matches!(self, Self::Search(progress) if progress.wish.sort == Sort::Newest)
    }
}

pub async fn search_jobs(server: &Server, person: &Person, search: JobSearch) -> Result<JobPage> {
    let asker = Asker::from(person);
    let limit = limit_of(&search, 100);
    let start = match cursor_in(&search) {
        Some(cursor) => Start::Search(Progress::open(server, &asker, cursor)?.into()),
        None => begin(wish_of(server, person, search).await?),
    };
    let is_by_date = start.is_by_date();
    let (found, facts) = match start {
        // Their resume says where they are, so it comes first.
        Start::Opening => {
            let facts = facts_for(server, person).await;
            let country = country_of(server, person, facts.as_ref()).await?;
            (opening_page(server, &asker, country, limit).await, facts)
        }
        Start::Search(progress) => tokio::join!(look(server, &asker, *progress, limit), facts_for(server, person)),
    };
    let mut found = found?;
    if let Some(facts) = &facts {
        compare(server, &asker, facts, &mut found.jobs).await;
        if !is_by_date {
            best_first(&mut found.jobs);
        }
    }
    let page = found.page();
    Ok(JobPage {
        jobs: with_theirs(server, person, page.jobs).await?,
        ..page
    })
}

/// The same for someone without an account. What their resume says comes with the search and is gone with the answer.
pub async fn look_for_jobs(
    server: &Server,
    search: JobSearch,
    facts: Option<ResumeFacts>,
    visitor: &Visitor,
) -> Result<JobPage> {
    let asker = Asker::from(visitor);
    let limit = limit_of(&search, 50);
    let start = match cursor_in(&search) {
        Some(cursor) => Start::Search(Progress::open(server, &asker, cursor)?.into()),
        None => begin(wish_in(search)),
    };
    let is_by_date = start.is_by_date();
    let mut found = match start {
        Start::Opening => {
            let country = visitor.country.as_deref().and_then(country_of_code);
            opening_page(server, &asker, country, limit).await?
        }
        Start::Search(progress) => look(server, &asker, *progress, limit).await?,
    };
    if let Some(facts) = facts.and_then(fitting) {
        compare(server, &asker, &facts, &mut found.jobs).await;
        if !is_by_date {
            best_first(&mut found.jobs);
        }
    }
    Ok(found.page())
}

fn limit_of(search: &JobSearch, most: i64) -> usize {
    search.limit.unwrap_or(50).clamp(1, most) as usize
}

/// An address with nothing behind `cursor=` asks for the beginning.
fn cursor_in(search: &JobSearch) -> Option<&str> {
    search.cursor.as_deref().filter(|cursor| !cursor.is_empty())
}

fn begin(wish: Wish) -> Start {
    if is_for_nothing(&wish) {
        Start::Opening
    } else {
        Start::Search(Progress::begin(wish).into())
    }
}

/// Where someone is who saved no search: where they said, once they said it all, or else where their resume says.
async fn country_of(server: &Server, person: &Person, facts: Option<&ResumeFacts>) -> Result<Option<&'static str>> {
    let details = read_profile(server, person).await?.details;
    let theirs = is_complete(&details).then_some(details.country);
    let country = theirs.or_else(|| facts?.country.clone());
    Ok(country.as_deref().and_then(country_of_code))
}

/// One page of a search, from where it has come to.
async fn look(server: &Server, asker: &Asker, mut progress: Progress, limit: usize) -> Result<Found> {
    let goes_on = !progress.is_new();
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
    // Whether it found nothing is not known while one of its searches has no answer.
    let mut unanswered = false;

    let mut cost = asker.page_may_cost(limit);
    while cost.searches > 0 && found.len() * 2 < limit && failure.is_none() {
        while progress.open.len() < OPEN && progress.next < plan.len() {
            progress.open.push((progress.next, None));
            progress.next += 1;
        }
        let room = cost.jobs.min(limit - found.len());
        let count = cost.searches.min(room).min(progress.open.len());
        if count == 0 {
            break;
        }
        cost.searches -= count;
        let round: Vec<_> = progress.open.drain(..count).collect();
        let share = (room / count) as i64;
        let pages = pages_of(server, asker, &plan, &round, share).await;
        let mut lists = Vec::with_capacity(count);
        for ((step, cursor), page) in round.into_iter().zip(pages) {
            match page {
                Ok(CatalogJobsPage { jobs, pagination }) => {
                    answered = true;
                    cost.jobs = cost.jobs.saturating_sub(jobs.len());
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
                        unanswered = true;
                    }
                    failure = Some(error);
                }
            }
        }
        found.extend(fresh(lists, &progress.wish, &mut progress.seen));
        if found.len() < FEW {
            cost.searches += std::mem::take(&mut cost.more_for_few);
            cost.jobs = cost.jobs.max(limit);
        }
    }
    if let Some(error) = failure {
        if !answered || (found.is_empty() && unanswered) {
            return Err(in_words(error));
        }
        log_failure("search_incomplete", &error, asker.in_log());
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
        progress.seal(server, asker)
    };
    Ok(Found {
        jobs: found.into_iter().map(|job| Listed::of(server, job)).collect(),
        next_cursor,
        unknown_places,
        from_elsewhere: false,
    })
}

/// What was asked for, or, when nothing was, the search the person saved.
pub(super) async fn wish_of(server: &Server, person: &Person, search: JobSearch) -> Result<Wish> {
    // How many and in which order says nothing of what they look for.
    let nothing = JobSearch {
        sort: search.sort,
        limit: search.limit,
        cursor: search.cursor.clone(),
        ..JobSearch::default()
    };
    if search != nothing {
        return Ok(wish_in(search));
    }
    Ok(Wish {
        search: read_profile(server, person).await?.search,
        sort: search.sort.unwrap_or_default(),
    })
}

pub(super) fn wish_in(asked: JobSearch) -> Wish {
    let sort = asked.sort.unwrap_or_default();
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
    Wish { search, sort }
}

/// One page of each of these searches, in their order.
async fn pages_of(
    server: &Server,
    asker: &Asker,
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
        asked.push(async move { page_of_jobs(server, asker, &query).await });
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
pub(super) fn in_order(lists: Vec<Vec<CatalogJob>>, sort: Sort) -> Vec<CatalogJob> {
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
