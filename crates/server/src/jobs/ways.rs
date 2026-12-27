//! When a search finds nothing: which of its filters to let go of, so that jobs come back.

use contract::{Employment, JobSearch, Level, Search, Workplace};
use serde::{Deserialize, Serialize};
use serde_json::json;
use store::log::log_failure;

use super::catalog::page_of_jobs;
use super::plan::{Wish, plan_of, some};
use super::progress::Seen;
use super::search::{fresh, in_words, wish_of};
use crate::people::Person;
use crate::service::CatalogJobsQuery;
use crate::{Error, Result, Server};

/// One filter less, and what comes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WayOut {
    pub without: Filter,
    /// How many jobs one search finds then. There is always one.
    pub jobs: usize,
    /// Whether there can be more of them.
    pub more: bool,
}

/// What can be let go of, named as the field of a search that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Filter {
    PayFrom,
    Company,
    Visa,
    Workplace,
    Level,
    Field,
    Employment,
    /// Lets go of the days: as far back as there are jobs.
    PostedWithinDays,
    NoClearance,
    ExcludeCompany,
    Exclude,
}

/// Each way costs one of the searches that everyone shares.
const MOST_WAYS: usize = 3;
/// As many as a page of jobs has.
const A_PAGE: i64 = 50;
const ALL_DAYS: i64 = 30;

impl Filter {
    /// Those that leave out the most come first: few jobs say what they pay.
    const ALL: [Self; 11] = [
        Self::PayFrom,
        Self::Company,
        Self::Visa,
        Self::Workplace,
        Self::Level,
        Self::Field,
        Self::Employment,
        Self::PostedWithinDays,
        Self::NoClearance,
        Self::ExcludeCompany,
        Self::Exclude,
    ];

    /// The search without it, or None when it asks for nothing.
    fn let_go(self, search: &Search) -> Option<Search> {
        let mut less = search.clone();
        let in_use = match self {
            Self::PayFrom => std::mem::take(&mut less.pay_from) > 0,
            Self::Company => !std::mem::take(&mut less.company).is_empty(),
            Self::Visa => std::mem::take(&mut less.visa),
            Self::Workplace => {
                // Without a place, "remote jobs too" can only mean remote jobs.
                let only_remote = std::mem::take(&mut less.remote) && search.places.is_empty();
                let ways = std::mem::take(&mut less.workplace);
                !some(&ways, Workplace::ALL).is_empty() || (ways.is_empty() && only_remote)
            }
            Self::Level => !some(&std::mem::take(&mut less.level), Level::ALL).is_empty(),
            Self::Field => !std::mem::take(&mut less.field).is_empty(),
            Self::Employment => !some(&std::mem::take(&mut less.employment), Employment::ALL).is_empty(),
            Self::PostedWithinDays => std::mem::replace(&mut less.posted_within_days, ALL_DAYS) < ALL_DAYS,
            Self::NoClearance => std::mem::take(&mut less.no_clearance),
            Self::ExcludeCompany => !std::mem::take(&mut less.exclude_company).is_empty(),
            Self::Exclude => !std::mem::take(&mut less.exclude).is_empty(),
        };
        in_use.then_some(less)
    }
}

/// For a search that found nothing. The way that brings back the most comes first.
pub async fn ways_out(server: &Server, person: &Person, search: JobSearch) -> Result<Vec<WayOut>> {
    let Wish { search, sort } = wish_of(server, person, search).await?;
    let ways = Filter::ALL.into_iter().filter_map(|without| {
        let search = without.let_go(&search)?;
        Some((without, Wish { search, sort }))
    });
    let tries = ways
        .take(MOST_WAYS)
        .map(async |(without, wish)| try_way(server, person, without, &wish).await);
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
        log_failure("search_incomplete", &error, json!({ "person": person.id }));
    }
    found.sort_by_key(|way| std::cmp::Reverse((way.jobs, way.more)));
    Ok(found)
}

/// Makes the first search of its plan, which is the most telling one.
async fn try_way(server: &Server, person: &Person, without: Filter, wish: &Wish) -> Result<Option<WayOut>> {
    let plan = plan_of(wish);
    let Some(step) = plan.first() else { return Ok(None) };
    let query = CatalogJobsQuery {
        limit: Some(A_PAGE),
        ..step.query.clone()
    };
    let page = page_of_jobs(server, person.id, &query).await?;
    let more = page.pagination.next_cursor.is_some() || plan.len() > 1;
    let jobs = fresh(vec![page.jobs], wish, &mut Seen::default()).len();
    Ok((jobs > 0).then_some(WayOut { without, jobs, more }))
}
