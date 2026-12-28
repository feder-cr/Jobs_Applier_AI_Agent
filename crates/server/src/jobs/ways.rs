//! When a search finds nothing: which of its filters to let go of, so that jobs come back.

use contract::{Employment, Filter, JobSearch, Level, Search, Visitor, WayOut, Workplace};
use store::log::log_failure;

use super::asker::Asker;
use super::catalog::page_of_jobs;
use super::plan::{Wish, plan_of, some};
use super::progress::Seen;
use super::search::{fresh, in_words, wish_in, wish_of};
use crate::people::Person;
use crate::service::CatalogJobsQuery;
use crate::{Error, Result, Server};

/// Each way costs one of the searches that everyone shares.
const MOST_WAYS: usize = 3;
/// As many as a page of jobs has.
const A_PAGE: i64 = 50;
const ALL_DAYS: i64 = 30;

/// Those that leave out the most come first: few jobs say what they pay.
const TRIED_IN_TURN: [Filter; 11] = [
    Filter::PayFrom,
    Filter::Company,
    Filter::Visa,
    Filter::Workplace,
    Filter::Level,
    Filter::Field,
    Filter::Employment,
    Filter::PostedWithinDays,
    Filter::NoClearance,
    Filter::ExcludeCompany,
    Filter::Exclude,
];

/// The search without it, or None when it asks for nothing.
fn let_go(filter: Filter, search: &Search) -> Option<Search> {
    let mut less = search.clone();
    let in_use = match filter {
        Filter::PayFrom => std::mem::take(&mut less.pay_from) > 0,
        Filter::Company => !std::mem::take(&mut less.company).is_empty(),
        Filter::Visa => std::mem::take(&mut less.visa),
        Filter::Workplace => {
            // Without a place, "remote jobs too" can only mean remote jobs.
            let only_remote = std::mem::take(&mut less.remote) && search.places.is_empty();
            let ways = std::mem::take(&mut less.workplace);
            !some(&ways, Workplace::ALL).is_empty() || (ways.is_empty() && only_remote)
        }
        Filter::Level => !some(&std::mem::take(&mut less.level), Level::ALL).is_empty(),
        Filter::Field => !std::mem::take(&mut less.field).is_empty(),
        Filter::Employment => !some(&std::mem::take(&mut less.employment), Employment::ALL).is_empty(),
        Filter::PostedWithinDays => std::mem::replace(&mut less.posted_within_days, ALL_DAYS) < ALL_DAYS,
        Filter::NoClearance => std::mem::take(&mut less.no_clearance),
        Filter::ExcludeCompany => !std::mem::take(&mut less.exclude_company).is_empty(),
        Filter::Exclude => !std::mem::take(&mut less.exclude).is_empty(),
    };
    in_use.then_some(less)
}

/// For a search that found nothing.
pub async fn ways_out(server: &Server, person: &Person, search: JobSearch) -> Result<Vec<WayOut>> {
    let wish = wish_of(server, person, search).await?;
    ways_from(server, &Asker::from(person), wish).await
}

/// The same for someone without an account.
pub async fn look_elsewhere(server: &Server, search: JobSearch, visitor: &Visitor) -> Result<Vec<WayOut>> {
    ways_from(server, &Asker::from(visitor), wish_in(search)).await
}

/// The way that brings back the most comes first.
async fn ways_from(server: &Server, asker: &Asker, Wish { search, sort }: Wish) -> Result<Vec<WayOut>> {
    let ways = TRIED_IN_TURN.into_iter().filter_map(|without| {
        let search = let_go(without, &search)?;
        Some((without, Wish { search, sort }))
    });
    let tries = ways
        .take(MOST_WAYS)
        .map(async |(without, wish)| try_way(server, asker, without, &wish).await);
    let mut found = Vec::new();
    let mut failure = None;
    let mut answered = false;
    for tried in futures_util::future::join_all(tries).await {
        match tried {
            Ok(way) => {
                answered = true;
                found.extend(way);
            }
            Err(error @ Error::Broken(_)) => return Err(error),
            Err(error) => failure = Some(error),
        }
    }
    if let Some(error) = failure {
        if !answered {
            return Err(in_words(error));
        }
        log_failure("search_incomplete", &error, asker.in_log());
    }
    found.sort_by_key(|way| std::cmp::Reverse((way.jobs, way.more)));
    Ok(found)
}

/// Makes the first search of its plan, which is the most telling one.
async fn try_way(server: &Server, asker: &Asker, without: Filter, wish: &Wish) -> Result<Option<WayOut>> {
    let plan = plan_of(wish);
    let Some(step) = plan.first() else { return Ok(None) };
    let query = CatalogJobsQuery {
        limit: Some(A_PAGE),
        ..step.query.clone()
    };
    let page = page_of_jobs(server, asker, &query).await?;
    let more = page.pagination.next_cursor.is_some() || plan.len() > 1;
    let jobs = fresh(vec![page.jobs], wish, &mut Seen::default()).len();
    Ok((jobs > 0).then_some(WayOut { without, jobs, more }))
}
