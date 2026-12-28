//! Jobs without an account, the list that everyone begins with, and how well jobs fit a resume.

use contract::{File, FromAJob, JobDetail, JobMatch, PublicApi, ResumeFacts, Visitor, WayOut};
use futures_util::future::join_all;
use tokio::sync::oneshot;
use tokio::time::{Instant, timeout};

use super::*;
use crate::jobs::VISITORS;
use crate::service::RoleFamily::{
    DataScience, Design, Education, Finance, Healthcare, Marketing, Operations, Sales, SoftwareEngineering,
};
use crate::service::twin::TwinService;
use crate::testing::invented_resume;

/// Far less than the test would wait for an answer that does not come.
const AT_ONCE: Duration = Duration::from_secs(1);

fn from(number: usize, country: &str) -> Visitor {
    Visitor {
        ip: format!("203.0.113.{number}"),
        country: Some(country.into()).filter(|country: &String| !country.is_empty()),
    }
}

impl TestServer {
    async fn shows(&self, asked: Value, visitor: &Visitor) -> Result<JobPage, ApiError> {
        self.server.look_for_jobs(search(asked), None, visitor).await
    }

    async fn compares(&self, asked: Value, facts: ResumeFacts, visitor: &Visitor) -> JobPage {
        let page = self.server.look_for_jobs(search(asked), Some(facts), visitor).await;
        page.unwrap()
    }

    async fn looks_at(&self, listing: &str, visitor: &Visitor) -> Result<JobDetail, ApiError> {
        self.server.look_at_job(&listing.into(), None, visitor).await
    }

    /// What the service does for all visitors together.
    fn for_visitors(&self) -> std::sync::Arc<TwinService> {
        self.twin.member(VISITORS)
    }

    fn visitors_searches(&self) -> Vec<CatalogJobsQuery> {
        let query = |asked| match asked {
            Asked::SearchJobs(query) => Some(*query),
            _ => None,
        };
        let made = self.for_visitors().made(Call::SearchJobs);
        made.into_iter().filter_map(query).collect()
    }

    fn visitors_have(&self, jobs: Vec<CatalogJobDetail>) {
        self.for_visitors().change_jobs(|all| *all = jobs);
    }

    async fn counted(&self, limit: &'static str) -> Option<i32> {
        let sql = "SELECT count FROM rate_limits WHERE key LIKE $1 || ':%'";
        let count = sqlx::query_scalar(sql).bind(limit);
        count.fetch_optional(&self.server.db).await.unwrap()
    }
}

/// Three companies with a job each in every one of nine fields, and one that is ahead of them all with forty.
fn a_country_full(country: &str) -> Vec<CatalogJobDetail> {
    let mut jobs = with(many(40, "Tax Clerk"), |job| {
        job.company_name = "Ledger & Daughters".into();
        job.role_family = Some(Finance);
        job.title = format!("Tax Clerk {}", job.listing_id);
    });
    let fields = [
        SoftwareEngineering,
        Sales,
        Healthcare,
        Marketing,
        Finance,
        DataScience,
        Operations,
        Design,
        Education,
    ];
    for field in fields {
        let title = format!("{field:?}");
        jobs.extend(with(many(3, &title), |job| {
            job.role_family = Some(field.clone());
            job.company_name = format!("{title} {}", job.company_name);
            job.posted_at = ago(TimeDelta::days(2));
        }));
    }
    with(jobs, |job| job.countries = vec![country.into()])
}

fn a_backend_engineer() -> ResumeFacts {
    ResumeFacts {
        titles: vec!["Backend Engineer".into()],
        skills: vec!["Rust".into(), "PostgreSQL".into()],
        text: "Built the booking service that 40 teams use every day.".into(),
        years: Some(5),
        ..ResumeFacts::default()
    }
}

/// So many jobs that ask for one skill of that resume and for one it does not have.
fn wanting_rust(count: i64) -> Vec<CatalogJobDetail> {
    with(many(count, "Backend Engineer"), |job| {
        job.skill_tags = vec!["Rust".into(), "Kafka".into()];
    })
}

/// Whether what the job asks for was put beside the resume, or only what the list says of it.
fn was_read(job: &Job) -> bool {
    let JobMatch { has, lacks, .. } = job.fit.as_ref().expect("it was compared");
    let (rust, kafka) = (has.contains(&"Rust".into()), lacks.contains(&"Kafka".into()));
    assert_eq!(rust, kafka, "{has:?} {lacks:?}");
    rust
}

#[tokio::test]
async fn whoever_looks_for_nothing_sees_many_kinds_of_work_and_no_company_more_than_twice() {
    let test = TestServer::new().await;
    test.visitors_have(a_country_full("DE"));
    let me = from(1, "DE");
    let page = test.shows(json!({}), &me).await.unwrap();
    let companies: Vec<_> = page.jobs.iter().map(|job| job.company.as_str()).collect();
    assert_eq!(companies.iter().take(10).collect::<BTreeSet<_>>().len(), 10);
    let kinds: BTreeSet<_> = page.jobs[..10]
        .iter()
        .filter_map(|job| job.title.split(' ').next())
        .collect();
    assert_eq!(kinds.len(), 9, "{kinds:?}");
    let of = |company: &str| companies.iter().filter(|one| **one == company).count();
    assert_eq!((of("Ledger & Daughters"), page.jobs.len()), (2, 26));
    assert!(page.jobs.iter().all(|job| job.fit.is_none()));
    for query in test.visitors_searches() {
        assert_eq!(
            (query.country.as_deref(), query.can_apply, query.posted_within_days),
            (Some("DE"), Some(true), Some(14))
        );
    }

    // From there it goes on with all the others, and with none of these again.
    let shown: BTreeSet<_> = ids(&page).into_iter().collect();
    let (mut cursor, mut rest) = (page.next_cursor, Vec::new());
    while let Some(next) = cursor {
        test.run("DELETE FROM rate_limits").await;
        let page = test.shows(json!({ "cursor": next }), &me).await.unwrap();
        rest.extend(ids(&page));
        cursor = page.next_cursor;
    }
    assert_eq!(rest.len(), 41);
    assert!(rest.iter().all(|one| !shown.contains(one)));
}

#[tokio::test]
async fn someone_with_an_account_who_saved_no_search_begins_with_the_same_list() {
    let test = TestServer::new().await;
    test.visitors_have([a_country_full("US"), a_country_full("DE")].concat());
    let jane = test.signed_in("jane.doe@example.com").await;
    // Nobody knows yet where she is, and then she says it.
    let nowhere = jane.finds(json!({ "limit": 10 })).await.unwrap();
    assert_eq!(nowhere.jobs.len(), 0, "none of them is remote");
    let details = json!({ "details": {
        "firstName": "Jane", "lastName": "Doe", "phone": "+49 30 555 0123", "country": "DE", "postalCode": "10115",
        "city": "Berlin", "street": "Linienstraße 1",
    } });
    jane.api.update_profile(contract::read(details).unwrap()).await.unwrap();
    let hers = jane.finds(json!({ "limit": 10 })).await.unwrap();
    let theirs = test.shows(json!({ "limit": 10 }), &from(1, "DE")).await.unwrap();
    assert_eq!((hers.jobs.len(), ids(&hers)), (10, ids(&theirs)));
    assert_eq!(jane.searches().len(), 0, "it is nobody's own search");
    // It goes on for her as a search of her own.
    let next = jane.finds(json!({ "cursor": hers.next_cursor })).await.unwrap();
    assert_eq!(ids(&next), ["job_berlin"], "what the service has for her in this test");
    let refused = test.shows(json!({ "cursor": hers.next_cursor }), &from(1, "DE")).await;
    assert_eq!(status_and_code(&refused.unwrap_err()), OUT_OF_DATE);
}

#[tokio::test]
async fn an_opening_list_that_gets_old_is_shown_at_once_while_a_new_one_is_made() {
    let test = TestServer::new().await;
    test.visitors_have(a_country_full("DE"));
    let me = from(1, "DE");
    let looks = async || {
        let page = timeout(AT_ONCE, test.shows(json!({}), &me)).await;
        ids(&page.expect("nobody waits").unwrap())
    };
    let first = looks().await;
    let made = test.visitors_searches().len();
    assert_eq!((looks().await, test.visitors_searches().len()), (first.clone(), made));

    // Three hours later there are other jobs, and the service is slow.
    let three_hours_later = "UPDATE catalog SET ends_at = ends_at - interval '3 hours'; DELETE FROM rate_limits";
    let others = with(a_country_full("DE"), |job| {
        job.listing_id = format!("new-{}", job.listing_id)
    });
    test.visitors_have(others);
    test.run(three_hours_later).await;
    let (answers, slowly): (Vec<_>, Vec<_>) = (0..made)
        .map(|_| {
            let (answer, until) = oneshot::channel();
            (answer, Mishap::Slow(until))
        })
        .unzip();
    test.for_visitors().next(Call::SearchJobs, slowly);
    for _ in 0..3 {
        assert_eq!(looks().await, first);
    }
    drop::<Vec<oneshot::Sender<()>>>(answers);
    test.later.idle().await;
    assert_eq!(test.visitors_searches().len(), made * 2, "one of the three made it");
    let second = looks().await;
    assert!(second.iter().all(|one| one.starts_with("new-")), "{second:?}");

    // One that cannot be made anew is shown for three days, and then no more.
    let no_answer = || (0..made).map(|_| Mishap::LostBefore);
    test.run(three_hours_later).await;
    test.for_visitors().next(Call::SearchJobs, no_answer());
    assert_eq!(looks().await, second);
    test.later.idle().await;
    assert_eq!(looks().await, second);
    test.later.idle().await;
    let events: Vec<_> = heard().into_iter().map(|line| line["event"].clone()).collect();
    assert_eq!(events, ["opening_list_not_made"]);
    test.run("UPDATE catalog SET ends_at = ends_at - interval '3 days'; DELETE FROM rate_limits")
        .await;
    test.for_visitors()
        .next(Call::SearchJobs, no_answer().chain(no_answer()));
    let refused = test.shows(json!({}), &me).await.unwrap_err();
    assert_eq!(status_and_code(&refused), (503, "unavailable"));
    // For a minute nobody waits to hear the same.
    let again = timeout(AT_ONCE, test.shows(json!({}), &me)).await;
    assert_eq!(status_and_code(&again.unwrap().unwrap_err()), (503, "unavailable"));
    test.for_visitors().forgive();
    test.run("UPDATE catalog SET ends_at = ends_at - interval '1 minute'; DELETE FROM rate_limits")
        .await;
    assert_eq!(looks().await, second);
}

#[tokio::test]
async fn a_new_list_that_is_not_whole_does_not_take_the_place_of_one_that_is() {
    let test = TestServer::new().await;
    test.visitors_have(a_country_full("DE"));
    let me = from(1, "DE");
    // For the first one there is nothing better.
    test.for_visitors().next(Call::SearchJobs, [Mishap::LostBefore]);
    let part = ids(&test.shows(json!({}), &me).await.unwrap());
    test.run("UPDATE catalog SET ends_at = ends_at - interval '6 minutes'; DELETE FROM rate_limits")
        .await;
    assert_eq!(ids(&test.shows(json!({}), &me).await.unwrap()), part);
    test.later.idle().await;
    let whole = ids(&test.shows(json!({}), &me).await.unwrap());
    // Whichever of the ten it was, two jobs or three are only on the whole one.
    assert!((23..=24).contains(&part.len()) && whole.len() == 26, "{part:?}");
    assert_eq!(
        test.visitors_searches().len(),
        10,
        "only what had no answer is asked for again"
    );
    test.run("UPDATE catalog SET ends_at = ends_at - interval '3 hours'; DELETE FROM rate_limits")
        .await;
    test.for_visitors().next(Call::SearchJobs, [Mishap::LostBefore]);
    test.shows(json!({}), &me).await.unwrap();
    test.later.idle().await;
    assert_eq!(ids(&test.shows(json!({}), &me).await.unwrap()), whole);
}

#[tokio::test]
async fn a_thousand_who_come_at_once_make_one_list() {
    let test = TestServer::new().await;
    test.visitors_have(a_country_full("DE"));
    let visitors: Vec<_> = (0..1000).map(|number| from(number, "DE")).collect();
    let pages = join_all(visitors.iter().map(|one| test.shows(json!({}), one))).await;
    let pages: Vec<_> = pages.into_iter().map(|page| ids(&page.unwrap())).collect();
    assert_eq!(pages[0].len(), 26);
    assert!(pages.iter().all(|page| *page == pages[0]));
    assert_eq!(test.visitors_searches().len(), 10);
}

#[tokio::test]
async fn a_link_that_a_thousand_open_at_once_is_asked_for_once() {
    let test = TestServer::new().await;
    let visitors: Vec<_> = (0..1000).map(|number| from(number, "DE")).collect();
    let slowly = || {
        let (answer, until) = oneshot::channel();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            drop(answer);
        });
        [Mishap::Slow(until)]
    };
    test.for_visitors().next(Call::SearchJobs, slowly());
    test.for_visitors().next(Call::Job, slowly());
    let asked = json!({ "title": ["analyst"] });
    let pages = join_all(visitors.iter().map(|one| test.shows(asked.clone(), one))).await;
    assert!(pages.into_iter().all(|page| ids(&page.unwrap()) == ["job_data"]));
    let jobs = join_all(visitors.iter().map(|one| test.looks_at("job_data", one))).await;
    assert!(jobs.into_iter().all(|job| job.is_ok()));
    let made = [Call::SearchJobs, Call::Job].map(|call| test.for_visitors().made(call).len());
    assert_eq!(made, [1, 1]);

    // When the first one hears nothing, the others ask, as far as the limits go.
    test.run("TRUNCATE catalog").await;
    test.for_visitors().next(Call::Job, [Mishap::LostBefore]);
    let jobs = join_all(visitors[..20].iter().map(|one| test.looks_at("job_data", one))).await;
    assert_eq!(jobs.into_iter().filter(Result::is_err).count(), 1);
}

#[tokio::test]
async fn where_there_are_few_jobs_remote_ones_from_elsewhere_stand_below_and_it_is_never_an_error() {
    let test = TestServer::new().await;
    let near = with(many(3, "Nurse"), |job| {
        job.role_family = Some(Healthcare);
        job.countries = vec!["NZ".into()];
    });
    let remote = with(a_country_full("US"), |job| job.workplace_type = WorkplaceType::Remote);
    test.visitors_have([near, remote].concat());
    let page = test.shows(json!({}), &from(1, "NZ")).await.unwrap();
    let found = ids(&page);
    assert_eq!(
        (found.len(), &found[..3]),
        (29, &["Nurse-0", "Nurse-1", "Nurse-2"].map(String::from)[..])
    );
    let next = test
        .shows(json!({ "cursor": page.next_cursor }), &from(1, "NZ"))
        .await
        .unwrap();
    assert!(!next.jobs.is_empty() && ids(&next).iter().all(|one| !found.contains(one)));

    // Nobody knows where these are, or no such country is known here.
    for country in ["", "T1"] {
        let page = test.shows(json!({}), &from(1, country)).await.unwrap();
        assert_eq!((page.jobs.len(), page.unknown_places), (26, vec![]));
    }
    // What was kept for nowhere is better than nothing.
    let no_answer = (0..10).map(|_| Mishap::LostBefore);
    test.for_visitors().next(Call::SearchJobs, no_answer);
    test.run("DELETE FROM rate_limits").await;
    let page = test.shows(json!({}), &from(1, "FR")).await.unwrap();
    assert_eq!(page.jobs.len(), 26);
}

#[tokio::test]
async fn a_visitor_searches_as_everyone_does_and_sees_nothing_of_anyone() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let score = contract::JobScore {
        listing_id: "job_austin".into(),
        score: contract::Score {
            value: 4,
            reason: "Close.".into(),
        },
    };
    jane.api.ai().save_scores(vec![score]).await.unwrap();
    sqlx::query(
        "INSERT INTO applications (person_id, listing_id, job_key, status, blocks_job, request_id, review, request)
         VALUES ($1, 'job_austin', 'listing:job_austin', 'QUEUED', true, gen_random_uuid(), true, '')",
    )
    .bind(jane.person.id)
    .execute(&test.server.db)
    .await
    .unwrap();
    let asked = json!({ "title": ["backend engineer"], "place": ["Austin", "Berlin"], "limit": 1 });
    let hers = jane.finds(asked.clone()).await.unwrap();
    assert!(hers.jobs[0].application.is_some() && hers.jobs[0].score.is_some());

    let me = from(1, "US");
    let page = test.shows(asked.clone(), &me).await.unwrap();
    let seen = test.looks_at("job_austin", &me).await.unwrap();
    for job in [&page.jobs[0], &seen.job] {
        assert_eq!(job.listing_id.as_str(), "job_austin");
        assert_eq!((&job.application, &job.score, &job.fit), (&None, &None, &None));
    }
    assert_eq!(seen.tailored_resume, None);
    assert!(seen.description.unwrap().contains("Go or Python"));
    let next = test
        .shows(json!({ "cursor": page.next_cursor, "limit": 1 }), &me)
        .await
        .unwrap();
    assert_eq!(ids(&next), ["job_berlin"]);
    // Nobody goes on with the list of someone else.
    let theirs = test
        .shows(json!({ "cursor": hers.next_cursor }), &me)
        .await
        .unwrap_err();
    let ours = jane.finds(json!({ "cursor": page.next_cursor })).await.unwrap_err();
    for refused in [theirs, ours] {
        assert_eq!(status_and_code(&refused), OUT_OF_DATE);
    }
    let gone = test.looks_at("job_nowhere", &me).await.unwrap_err();
    assert_eq!(status_and_code(&gone), (404, "job_not_found"));
    // The service knows them as nobody it has met.
    assert_eq!(test.one::<i64>("SELECT count(*) FROM people").await, 1);
}

#[tokio::test]
async fn a_visitor_too_hears_which_filter_to_let_go_of() {
    let test = TestServer::new().await;
    let asked = json!({ "title": ["analyst"], "field": ["sales"], "postedWithinDays": 30 });
    let me = from(1, "US");
    assert_eq!(test.shows(asked.clone(), &me).await.unwrap().jobs, []);
    let way = WayOut {
        without: Filter::Field,
        jobs: 1,
        more: false,
    };
    assert_eq!(test.server.look_elsewhere(search(asked), &me).await.unwrap(), [way]);
}

#[tokio::test]
async fn one_network_has_12_searches_a_minute_and_an_account_goes_on() {
    let test = TestServer::new().await;
    let (me, other) = (from(1, "US"), from(2, "US"));
    let titled = |at: i32| json!({ "title": [format!("engineer {at}")] });
    for at in 0..12 {
        test.shows(titled(at), &me).await.unwrap();
    }
    let refused = test.shows(titled(12), &me).await.unwrap_err();
    assert_eq!(status_and_code(&refused), (429, "rate_limited"));
    assert!(
        refused
            .message
            .starts_with("You searched a lot in a short time. Try again in ")
    );
    assert!(
        refused.message.ends_with(", or sign in to go on now."),
        "{}",
        refused.message
    );
    assert!(refused.extra.retry_after_seconds.is_some());
    // What is known already costs nobody anything.
    test.shows(titled(0), &me).await.unwrap();
    for at in 12..24 {
        test.shows(titled(at), &other).await.unwrap();
    }
    test.shows(titled(24), &from(3, "US")).await.unwrap();

    // Now all of them together had their 25, and nobody pays for that with a search of their own.
    let late = from(4, "US");
    let refused = test.shows(titled(25), &late).await.unwrap_err();
    assert_eq!(status_and_code(&refused), (429, "rate_limited"));
    assert!(
        refused
            .message
            .starts_with("Many people are looking for jobs right now.")
    );
    let own = "SELECT sum(count) FROM rate_limits WHERE key LIKE 'visitor_search%:203.0.113.4'";
    assert_eq!(test.one::<i64>(own).await, 0);
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.finds(titled(25)).await.unwrap();
}

#[tokio::test]
async fn one_network_opens_30_jobs_a_minute_and_all_of_them_90() {
    let test = TestServer::new().await;
    test.visitors_have(many(100, "Nurse"));
    let open = async |numbers: std::ops::Range<usize>, visitor: &Visitor| {
        for at in numbers {
            let opened = test.looks_at(&format!("Nurse-{at}"), visitor).await;
            if let Err(refused) = opened {
                assert_eq!(status_and_code(&refused), (429, "rate_limited"));
                return refused.message;
            }
        }
        "all of them".into()
    };
    for (network, from_job) in [(1, 0), (2, 30), (3, 60)] {
        let me = from(network, "US");
        assert_eq!(open(from_job..from_job + 30, &me).await, "all of them");
        let words = open(90..91, &me).await;
        assert!(words.starts_with("You opened many jobs in a short time. "), "{words}");
        assert_eq!(open(0..from_job + 30, &me).await, "all of them", "these are known");
    }
    let words = open(90..91, &from(4, "US")).await;
    assert!(
        words.starts_with("Many people are looking for jobs right now. "),
        "{words}"
    );
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.api.job(&"job_austin".into()).await.unwrap();
    test.later.idle().await;
    let opened = "SELECT count FROM daily_counts WHERE what = 'job_opened'";
    assert_eq!(test.one::<i32>(opened).await, 90 + 180);
}

#[tokio::test]
async fn each_job_of_a_page_says_how_it_fits_what_a_visitor_brings() {
    let test = TestServer::new().await;
    let strange = with(many(1, "Engineer of Bread"), |job| {
        job.skill_tags = vec!["Baking".into()]
    });
    test.visitors_have([wanting_rust(30), strange].concat());
    let me = from(1, "US");
    let asked = json!({ "title": ["engineer"] });
    let mut page = test.compares(asked.clone(), a_backend_engineer(), &me).await;
    assert_eq!(page.jobs.len(), 31);
    // Only the best get a closer look, and from then on what they ask for is known.
    for _ in 0..2 {
        assert_eq!(page.jobs.iter().filter(|job| was_read(job)).count(), 20);
        assert_eq!(test.for_visitors().made(Call::Job).len(), 20);
        page = test.compares(asked.clone(), a_backend_engineer(), &me).await;
    }
    // None of it was a job that they opened.
    assert_eq!(test.counted("visitor_job").await, None);

    // One that is opened says the same, and was read already.
    let listing = &page.jobs[0].listing_id;
    let open = test
        .server
        .look_at_job(listing, Some(a_backend_engineer()), &me)
        .await
        .unwrap();
    assert_eq!(open.job.fit, page.jobs[0].fit);
    assert_eq!(test.for_visitors().made(Call::Job).len(), 20);
    // Without a word in the resume there is nothing to compare.
    let page = test.compares(asked, ResumeFacts::default(), &me).await;
    assert!(page.jobs.iter().all(|job| job.fit.is_none()));
}

#[tokio::test]
async fn the_jobs_that_fit_best_come_first_unless_the_newest_were_asked_for() {
    let test = TestServer::new().await;
    let titles = ["Night Nurse", "Backend Engineer", "Truck Driver", "Java Developer"];
    let mut jobs = many(4, "");
    for (at, (job, title)) in jobs.iter_mut().zip(titles).enumerate() {
        job.title = title.into();
        job.posted_at = ago(TimeDelta::hours(at as i64));
    }
    test.visitors_have(jobs);
    let me = from(1, "DE");
    let in_order = async |asked| -> Vec<String> {
        let page = test.compares(asked, a_backend_engineer(), &me).await;
        page.jobs.into_iter().map(|job| job.title).collect()
    };
    let best = in_order(json!({ "postedWithinDays": 7 })).await;
    assert_eq!(best[..2], ["Backend Engineer", "Java Developer"]);
    assert_eq!(
        in_order(json!({ "postedWithinDays": 7, "sort": "newest" })).await,
        titles
    );
}

#[tokio::test]
async fn a_job_that_is_slow_to_read_does_not_hold_up_the_page_and_is_known_the_next_time() {
    let test = TestServer::new().await;
    test.visitors_have(wanting_rust(3));
    let (answer, until) = oneshot::channel();
    test.for_visitors().next(Call::Job, [Mishap::Slow(until)]);
    let me = from(1, "US");
    let asked = json!({ "title": ["engineer"] });
    let read = |page: &JobPage| page.jobs.iter().filter(|job| was_read(job)).count();
    let start = Instant::now();
    let page = test.compares(asked.clone(), a_backend_engineer(), &me).await;
    assert!(start.elapsed() < Duration::from_secs(4));
    assert_eq!((page.jobs.len(), read(&page)), (3, 2));
    answer.send(()).unwrap();
    test.later.idle().await;
    let page = test.compares(asked, a_backend_engineer(), &me).await;
    assert_eq!(read(&page), 3);
    assert_eq!(test.for_visitors().made(Call::Job).len(), 3);
}

#[tokio::test]
async fn when_no_more_jobs_may_be_read_or_reading_them_fails_what_the_list_says_decides() {
    let test = TestServer::new().await;
    test.visitors_have(wanting_rust(5));
    count_times(&test.server.db, Limit::JobComparedByAllToday, "visitors", 3997)
        .await
        .unwrap();
    let me = from(1, "US");
    let asked = json!({ "title": ["engineer"] });
    let page = test.compares(asked.clone(), a_backend_engineer(), &me).await;
    assert!(page.jobs.iter().all(|job| job.fit.is_some()));
    assert_eq!(test.for_visitors().made(Call::Job).len(), 3);
    test.looks_at("Backend Engineer-0", &me).await.unwrap();

    test.run("DELETE FROM rate_limits; TRUNCATE catalog").await;
    test.for_visitors().close("Backend Engineer-1");
    test.for_visitors().next(Call::Job, [Mishap::LostBefore]);
    let page = test.compares(asked, a_backend_engineer(), &me).await;
    assert!(page.jobs.iter().all(|job| job.fit.is_some()));
    test.later.idle().await;
    let lines = heard();
    let [line] = &lines[..] else { panic!("{lines:?}") };
    assert_eq!(line["event"], "jobs_not_compared");
}

#[tokio::test]
async fn whoever_has_a_resume_here_sees_how_jobs_fit_it() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.has_jobs(wanting_rust(2));
    let asked = json!({ "title": ["engineer"] });
    let fits = async || {
        let page = jane.finds(asked.clone()).await.unwrap();
        let open = jane.api.job(&page.jobs[0].listing_id).await.unwrap();
        assert_eq!(open.job.fit, page.jobs[0].fit);
        page.jobs.iter().filter(|job| job.fit.is_some()).count()
    };
    assert_eq!(fits().await, 0);
    jane.api.put_resume(invented_resume()).await.unwrap();
    test.run("DELETE FROM rate_limits").await;
    assert_eq!(fits().await, 2);
    assert_eq!(
        test.counted("job").await,
        None,
        "she opened none that was not read already"
    );
    jane.api.delete_resume().await.unwrap();
    assert_eq!(fits().await, 0);
}

#[tokio::test]
async fn what_happens_without_an_account_is_counted_for_the_day_and_not_for_anyone() {
    let test = TestServer::new().await;
    let me = from(1, "US");
    for _ in 0..40 {
        test.server.noted(FromAJob::SignUpAsked, &me).await.unwrap();
    }
    test.server.noted(FromAJob::SignedUp, &from(2, "US")).await.unwrap();
    let file = File {
        file_name: "Jane-Doe.pdf".into(),
        ..invented_resume()
    };
    test.server.read_resume(file, &me).await.unwrap();
    test.later.idle().await;
    let counts: Value = test
        .one("SELECT jsonb_object_agg(what, count) FROM daily_counts WHERE day = (now() AT TIME ZONE 'UTC')::date")
        .await;
    assert_eq!(counts, json!({ "sign_up_asked": 30, "signed_up": 1, "resume_read": 1 }));
}
