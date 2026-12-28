//! Looking for one of the sixty jobs.

use crate::person::State;
use chrono::TimeDelta;
use contract::{Employment, Filter, Job, JobDetail, JobPage, JobSearch, Level, Sort, Time, Typed, WayOut, Workplace};
use rules::search::Wanted;
use std::cmp::Reverse;

/// Places nobody knows.
const NOWHERE: [&str; 2] = ["atlantis", "narnia"];

/// A part of a list, and the cursor of the next one.
pub(crate) fn page<T>(all: Vec<T>, cursor: Option<&str>, limit: Option<i64>, usual: usize) -> (Vec<T>, Option<String>) {
    let start = cursor.and_then(|cursor| cursor.parse().ok()).unwrap_or(0);
    let limit = limit.and_then(|limit| usize::try_from(limit).ok()).unwrap_or(usual);
    let next = (start + limit < all.len()).then(|| (start + limit).to_string());
    (all.into_iter().skip(start).take(limit).collect(), next)
}

fn is_nowhere(place: &str) -> bool {
    NOWHERE.contains(&place.to_lowercase().as_str())
}

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let words = text.split(|one: char| !one.is_ascii_alphanumeric());
    words.filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

pub(crate) fn level_of(title: &str) -> Level {
    let title = title.to_lowercase();
    if ["senior", "staff", "principal"].iter().any(|word| title.contains(word)) {
        Level::Senior
    } else if title.contains("junior") {
        Level::Entry
    } else {
        Level::Mid
    }
}

/// The most a job pays a year: 95,000 for "€75k to €95k a year". 0 when it does not say.
fn most_paid(salary: &str) -> i64 {
    let thousands = salary.split_inclusive('k').filter_map(|part| {
        let part = part.strip_suffix('k')?;
        let digits = part.rsplit(|one: char| !one.is_ascii_digit()).next()?;
        digits.parse::<i64>().ok()
    });
    thousands.max().unwrap_or(0) * 1000
}

fn has(words: &str, one: &str) -> bool {
    words.to_lowercase().contains(&one.to_lowercase())
}

/// What is left out, or an empty list, asks for nothing.
fn takes<T: PartialEq>(wanted: &Option<Vec<T>>, one: Option<&T>) -> bool {
    let wanted = wanted.as_deref().unwrap_or_default();
    wanted.is_empty() || one.is_some_and(|one| wanted.contains(one))
}

fn fits(detail: &JobDetail, search: &JobSearch) -> bool {
    let job = &detail.job;
    let title = words(&job.title);
    let titles = search.title.as_deref().unwrap_or_default();
    let is_named = |wanted: &str| words(wanted).iter().all(|word| title.contains(word));
    let excluded = search.exclude.iter().flatten();

    let wants_remote =
        search.remote == Some(true) || search.workplace.iter().flatten().any(|one| *one == Workplace::Remote);
    let known = search.place.iter().flatten().filter(|place| !is_nowhere(place));
    let places: Vec<_> = known.collect();
    let is_near = places.iter().any(|place| has(&job.locations.join(" "), place));
    let is_anywhere = places.is_empty() && search.remote != Some(true);
    let is_there = is_anywhere || is_near || (wants_remote && job.workplace == Some(Workplace::Remote));

    let companies = search.company.as_deref().unwrap_or_default();
    let unwanted = search.exclude_company.iter().flatten();
    let named = |words: &str| words.to_lowercase().replace('-', "_");
    let employment = job
        .employment
        .as_deref()
        .and_then(|words| Employment::named(&named(words)));

    (titles.is_empty() || titles.iter().any(|wanted| is_named(wanted)))
        && !excluded.into_iter().any(|word| title.contains(&word.to_lowercase()))
        && is_there
        && takes(&search.workplace, job.workplace.as_ref())
        && (companies.is_empty() || companies.iter().any(|wanted| has(&job.company, wanted)))
        && !unwanted.into_iter().any(|one| has(&job.company, one))
        && takes(&search.level, Some(&level_of(&job.title)))
        && takes(&search.employment, employment.as_ref())
        && search.pay_from.unwrap_or(0) <= most_paid(job.salary.as_deref().unwrap_or_default())
}

/// The search without one of its filters, or None when it does not have it.
fn let_go(filter: Filter, search: &JobSearch) -> Option<JobSearch> {
    let mut less = search.clone();
    let had = match filter {
        Filter::PayFrom => less.pay_from.take().is_some(),
        Filter::Company => less.company.take().is_some(),
        Filter::Visa => less.visa.take().is_some(),
        Filter::Workplace => less.workplace.take().is_some(),
        Filter::Level => less.level.take().is_some(),
        Filter::Field => less.field.take().is_some(),
        Filter::Employment => less.employment.take().is_some(),
        Filter::PostedWithinDays => less.posted_within_days.take().is_some(),
        Filter::NoClearance => less.no_clearance.take().is_some(),
        Filter::ExcludeCompany => less.exclude_company.take().is_some(),
        Filter::Exclude => less.exclude.take().is_some(),
    };
    had.then_some(less)
}

impl State {
    pub(crate) fn ways_out(&self, search: &JobSearch) -> Vec<WayOut> {
        let all = [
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
        let tried = all.into_iter().filter_map(|without| {
            let found = self.search_jobs(let_go(without, search)?);
            let (jobs, more) = (found.jobs.len(), found.next_cursor.is_some());
            Some(WayOut { without, jobs, more })
        });
        let mut found: Vec<_> = tried.take(3).filter(|way| way.jobs > 0).collect();
        found.sort_by_key(|way| Reverse((way.jobs, way.more)));
        found
    }

    pub(crate) fn search_jobs(&self, asked: JobSearch) -> JobPage {
        let only_how = JobSearch {
            sort: asked.sort,
            limit: asked.limit,
            cursor: asked.cursor.clone(),
            ..JobSearch::default()
        };
        // Without a word about what, it is the search the person saved.
        let search = if asked == only_how {
            Wanted::saved(self.profile.search.clone()).ask_for()
        } else {
            asked
        };
        let since = self.now - TimeDelta::days(search.posted_within_days.unwrap_or(30));
        let posted = |job: &Job| job.posted_at.as_ref().and_then(Time::utc);
        let is_new = |job: &&JobDetail| posted(&job.job).is_some_and(|at| at >= since);
        let found = self.jobs.iter().filter(is_new).filter(|job| fits(job, &search));
        let mut found: Vec<_> = found.map(|job| self.with_application(job).job).collect();
        if only_how.sort == Some(Sort::Newest) {
            found.sort_by_key(|job| Reverse(posted(job)));
        }
        let (jobs, next_cursor) = page(found, only_how.cursor.as_deref(), only_how.limit, 25);
        let unknown = search.place.into_iter().flatten().filter(|place| is_nowhere(place));
        JobPage {
            jobs,
            next_cursor,
            unknown_places: unknown.map(Typed::into_string).collect(),
            from_elsewhere: false,
        }
    }
}
