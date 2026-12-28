//! What everyone begins with who has not said what they look for: the newest jobs of their country, of many kinds and at
//! many companies. Simply the newest would be the forty openings that one employer posted this morning.
//!
//! Each country has one list, for everyone in it. Whoever comes first waits for it. From then on nobody does: one that is
//! getting old is still shown, and a new one is made behind the answer.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use contract::{ApiError, Search, Sort};
use futures_util::future::{BoxFuture, FutureExt, join_all};
use rules::search::empty_search;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json;
use store::later::later;
use store::limits::{Limit, wait_for};
use store::log::log_failure;
use store::seal::hash_secret;
use tokio::sync::oneshot;
use tokio::time::sleep;

use super::asker::Asker;
use super::catalog::page_for_opening;
use super::fit::Listed;
use super::places::words_for;
use super::plan::Wish;
use super::progress::Progress;
use super::search::{Found, in_order, in_words};
use crate::service::{CatalogJob, CatalogJobsQuery, RoleFamily, WorkplaceType};
use crate::{Error, Result, Server};

/// One of each stands in the first ten.
const KINDS: [RoleFamily; 10] = [
    RoleFamily::SoftwareEngineering,
    RoleFamily::Sales,
    RoleFamily::Healthcare,
    RoleFamily::Marketing,
    RoleFamily::Finance,
    RoleFamily::DataScience,
    RoleFamily::Operations,
    RoleFamily::Design,
    RoleFamily::Education,
    RoleFamily::MechanicalEngineering,
];
/// Of each kind. Many of them can be of one company.
const OF_EACH: i64 = 12;
const MOST: usize = 50;
/// With fewer in their country, remote jobs from elsewhere stand below.
const FEW: usize = 10;
const DAYS: i64 = 14;

/// In minutes: a list is a new one for two hours, and is shown for three days while there is no newer one.
const LASTS: i32 = 72 * 60;
const OLD_LASTS: i32 = 70 * 60;
/// Not every search had an answer. Those that had are kept for ten minutes, so soon the others are asked for again.
const PART_LASTS: i32 = OLD_LASTS + 5;
/// Until then nobody waits for a list that cannot be made.
const NOT_MADE_LASTS: i32 = 1;

/// In milliseconds, when to look again for the list that someone else is making. It takes them as long as one search.
const LOOKS: [u64; 5] = [300, 500, 800, 1400, 2000];

/// Where the jobs of a list are. `None` is for whoever is nowhere we know: remote jobs, wherever they are offered.
type Country = Option<&'static str>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Opening {
    jobs: Vec<CatalogJob>,
    /// Some of them are remote jobs from elsewhere, because the country has so few.
    from_elsewhere: bool,
}

/// Whether nothing is asked for. A search of the last few days asks for something, and so does one in another order.
pub(super) fn is_for_nothing(Wish { search, sort }: &Wish) -> bool {
    let empty = empty_search();
    let asks = Search {
        posted_within_days: empty.posted_within_days,
        pay_currency: empty.pay_currency,
        ..search.clone()
    };
    asks == empty && search.posted_within_days >= DAYS && *sort == Sort::Relevance
}

/// The list as a page, which goes on with an ordinary search for what is not on it.
pub(super) async fn opening_page(server: &Server, asker: &Asker, country: Country, limit: usize) -> Result<Found> {
    let Opening { jobs, from_elsewhere } = opening_list(server, country).await?;
    let from_elsewhere = from_elsewhere || country.is_none();
    let mut goes_on = Progress::begin(rest_of(country, from_elsewhere));
    let jobs: Vec<_> = jobs
        .into_iter()
        .filter(|job| goes_on.seen.is_new(job))
        .take(limit)
        .map(|job| Listed::of(server, job))
        .collect();
    Ok(Found {
        jobs,
        next_cursor: goes_on.seal(server, asker),
        unknown_places: Vec::new(),
        from_elsewhere,
    })
}

fn rest_of(country: Country, from_elsewhere: bool) -> Wish {
    let here = country.and_then(words_for);
    let remote = from_elsewhere.then_some("remote");
    Wish {
        search: Search {
            places: here.into_iter().chain(remote).map(str::to_owned).collect(),
            posted_within_days: DAYS,
            ..empty_search()
        },
        sort: Sort::Newest,
    }
}

/// For the schedule: the list for nowhere is always there, because it is what everyone gets whose own cannot be made. While
/// it is fresh this is one short question to the database. The schedule makes one that got old anew once a day, whether
/// that goes well or not, so that most of what such lists may cost is left for the countries that people come from.
/// Whoever is shown an old one has it made sooner.
pub async fn keep_one_ready(server: &Server) -> Result<()> {
    let is_fresh: Option<bool> = sqlx::query_scalar(
        "SELECT ends_at > now() + make_interval(mins => $2) FROM catalog
         WHERE key = $1 AND ends_at > now() AND answer <> 'null'",
    )
    .bind(key_of(None))
    .bind(OLD_LASTS)
    .fetch_optional(&server.db)
    .await?;
    let is_due = match is_fresh {
        Some(true) => false,
        Some(false) => wait_for(&server.db, Limit::OpeningListAgain, "nowhere").await? == 0,
        None => true,
    };
    if is_due {
        drop(make_behind(server, None));
    }
    Ok(())
}

/// In a box, because the list of a small country is filled up from the one for nowhere.
fn opening_list(server: &Server, country: Country) -> BoxFuture<'_, Result<Opening>> {
    async move {
        match list_of(server, country).await {
            // Better the jobs of nowhere than none.
            Err(error) if country.is_some() => match opening_list(server, None).await {
                Ok(list) => Ok(Opening {
                    from_elsewhere: true,
                    ..list
                }),
                Err(_) => Err(error),
            },
            answer => answer,
        }
    }
    .boxed()
}

async fn list_of(server: &Server, country: Country) -> Result<Opening> {
    match kept(server, country).await? {
        Some(Kept::Fresh(list)) => return Ok(list),
        Some(Kept::Old(list)) => {
            drop(make_behind(server, country));
            return Ok(list);
        }
        Some(Kept::NotMade) => return Err(not_now()),
        None => {}
    }
    // The first one here. It is made to the end even if they leave.
    if let Some(list) = make_behind(server, country).await.map_err(|_| not_now())?? {
        return Ok(list);
    }
    for milliseconds in LOOKS {
        sleep(Duration::from_millis(milliseconds)).await;
        match kept(server, country).await? {
            Some(Kept::Fresh(list) | Kept::Old(list)) => return Ok(list),
            Some(Kept::NotMade) => break,
            None => {}
        }
    }
    Err(not_now())
}

fn not_now() -> Error {
    let words = "AIHawk cannot look for jobs right now. Try again in a minute.";
    ApiError::new(503, "unavailable", words).into()
}

/// Makes the list behind whatever else happens. Of all who ask for the same one in a minute, one makes it, and the others
/// hear `None`.
fn make_behind(server: &Server, country: Country) -> oneshot::Receiver<Result<Option<Opening>>> {
    let (tell, told) = oneshot::channel();
    let here = server.clone();
    later(&*server.later, "opening_list_not_made", async move {
        let who = country.unwrap_or("nowhere");
        let is_their_turn = wait_for(&here.db, Limit::OpeningList, who).await? == 0;
        let made = if is_their_turn {
            make(&here, country).await.map(Some)
        } else {
            Ok(None)
        };
        if made.is_err() {
            keep(&here, country, None, NOT_MADE_LASTS).await?;
        }
        match tell.send(made) {
            // Whoever waits says what went wrong.
            Ok(()) => Ok(()),
            Err(made) => made.map(drop),
        }
    });
    told
}

async fn make(server: &Server, country: Country) -> Result<Opening> {
    // All at once: the first one in a country waits for them.
    let searches = KINDS.map(|kind| async move {
        let query = CatalogJobsQuery {
            role_family: Some(kind),
            country: country.map(Into::into),
            workplace_type: country.is_none().then_some(WorkplaceType::Remote),
            can_apply: Some(true),
            posted_within_days: Some(DAYS),
            limit: Some(OF_EACH),
            ..CatalogJobsQuery::default()
        };
        page_for_opening(server, &query).await
    });
    let (mut lists, mut failure) = (Vec::new(), None);
    for page in join_all(searches).await {
        match page {
            Ok(page) => lists.push(page.jobs),
            Err(error) => failure = Some(error),
        }
    }
    let mut list = Opening {
        jobs: mixed(in_order(lists, Sort::Relevance)),
        from_elsewhere: false,
    };
    let mut is_whole = failure.is_none();
    match failure {
        None => {}
        Some(error) if !list.jobs.is_empty() => {
            log_failure("opening_list_not_whole", &error, json!({ "country": country }));
        }
        // Whose limit it was says nothing to whoever only opened the page.
        Some(Error::Refused(_)) => return Err(not_now()),
        Some(error) => return Err(in_words(error)),
    }
    if list.jobs.len() < FEW && country.is_some() {
        match opening_list(server, None).await {
            Ok(others) => list.fill_up(others),
            Err(_) => is_whole = false,
        }
    }
    let lasts = if is_whole { LASTS } else { PART_LASTS };
    keep(server, country, Some(&list), lasts).await?;
    Ok(list)
}

impl Opening {
    fn fill_up(&mut self, others: Self) {
        let here: HashSet<_> = self.jobs.iter().map(company_of).collect();
        let others = others.jobs.into_iter().filter(|job| !here.contains(&company_of(job)));
        self.jobs.extend(others);
        self.jobs.truncate(MOST);
        self.from_elsewhere = true;
    }
}

/// Each company once, and then those that have another job a second time.
fn mixed(jobs: Vec<CatalogJob>) -> Vec<CatalogJob> {
    let mut titles: HashMap<String, Vec<String>> = HashMap::new();
    let (mut first, mut second) = (Vec::new(), Vec::new());
    for job in jobs {
        let titles = titles.entry(company_of(&job)).or_default();
        let title = job.title.trim().to_lowercase();
        // One job in ten cities is one job.
        if titles.contains(&title) {
            continue;
        }
        match titles.len() {
            0 => first.push(job),
            1 => second.push(job),
            _ => continue,
        }
        titles.push(title);
    }
    first.append(&mut second);
    first.truncate(MOST);
    first
}

fn company_of(job: &CatalogJob) -> String {
    job.company_name.trim().to_lowercase()
}

fn key_of(country: Country) -> [u8; 32] {
    hash_secret(json!({ "opening": country }).to_string())
}

enum Kept {
    Fresh(Opening),
    /// It is time for a new one.
    Old(Opening),
    /// Someone tried a moment ago.
    NotMade,
}

async fn kept(server: &Server, country: Country) -> Result<Option<Kept>> {
    let row: Option<(Json<Option<Opening>>, bool)> = sqlx::query_as(
        "SELECT answer, ends_at > now() + make_interval(mins => $2) FROM catalog WHERE key = $1 AND ends_at > now()",
    )
    .bind(key_of(country))
    .bind(OLD_LASTS)
    .fetch_optional(&server.db)
    .await?;
    Ok(row.map(|(Json(list), is_fresh)| match list {
        Some(list) if is_fresh => Kept::Fresh(list),
        Some(list) => Kept::Old(list),
        None => Kept::NotMade,
    }))
}

/// Nothing less than a whole new list takes the place of another.
async fn keep(server: &Server, country: Country, list: Option<&Opening>, minutes: i32) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO catalog AS known (key, answer, ends_at) VALUES ($1, $2, now() + make_interval(mins => $3))
         ON CONFLICT (key) DO UPDATE SET answer = excluded.answer, ends_at = excluded.ends_at
         WHERE $4 OR known.ends_at < now() OR known.answer = 'null'",
    )
    .bind(key_of(country))
    .bind(Json(list))
    .bind(minutes)
    .bind(minutes == LASTS)
    .execute(&server.db)
    .await
    .map(drop)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn a_search_for_nothing_is_one_without_a_wish() {
        let of = |changes: Value, sort| {
            let mut search = json!(empty_search());
            let changes = changes.as_object().cloned().unwrap_or_default();
            search.as_object_mut().unwrap().extend(changes);
            let search = serde_json::from_value(search).unwrap();
            is_for_nothing(&Wish { search, sort })
        };
        for nothing in [
            json!({}),
            json!({ "postedWithinDays": 30 }),
            json!({ "payCurrency": "EUR" }),
        ] {
            assert!(of(nothing.clone(), Sort::Relevance), "{nothing}");
        }
        for something in [
            json!({ "postedWithinDays": 7 }),
            json!({ "places": ["Germany"] }),
            json!({ "remote": true }),
            json!({ "level": ["entry"] }),
        ] {
            assert!(!of(something.clone(), Sort::Relevance), "{something}");
        }
        assert!(!of(json!({}), Sort::Newest));
    }

    fn at(company: &str, title: &str) -> CatalogJob {
        CatalogJob {
            company_name: company.into(),
            title: title.into(),
            ..CatalogJob::default()
        }
    }

    fn told(jobs: &[CatalogJob]) -> Vec<String> {
        let one = |job: &CatalogJob| format!("{} at {}", job.title, job.company_name);
        jobs.iter().map(one).collect()
    }

    #[test]
    fn every_company_has_its_first_job_shown_before_any_has_its_second() {
        let jobs = vec![
            at("Harborlight", "Nurse"),
            at("Harborlight", "nurse "),
            at("harborlight", "Midwife"),
            at("Kiefernwerk", "Nurse"),
            at("Harborlight", "Porter"),
        ];
        let shown = ["Nurse at Harborlight", "Nurse at Kiefernwerk", "Midwife at harborlight"];
        assert_eq!(told(&mixed(jobs)), shown);
        let many = (0..80).map(|number| at(&number.to_string(), "Nurse"));
        assert_eq!(mixed(many.collect()).len(), MOST);
    }

    #[test]
    fn what_fills_a_short_list_up_is_from_companies_that_are_not_on_it() {
        let mut list = Opening {
            jobs: vec![at("Harborlight", "Nurse")],
            from_elsewhere: false,
        };
        list.fill_up(Opening {
            jobs: vec![at("harborlight", "Midwife"), at("Kiefernwerk", "Nurse")],
            from_elsewhere: false,
        });
        assert_eq!(told(&list.jobs), ["Nurse at Harborlight", "Nurse at Kiefernwerk"]);
        assert!(list.from_elsewhere);
    }
}
