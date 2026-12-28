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

    /// As if so many had been counted before.
    async fn had(&self, limit: Limit, who: &str, times: i32) {
        count_times(&self.server.db, limit, who, times).await.unwrap();
    }
}

/// What a refusal says to do, without how long to wait.
fn told(refused: &ApiError) -> &str {
    assert_eq!(status_and_code(refused), (429, "rate_limited"));
    assert!(refused.extra.retry_after_seconds.is_some());
    let (what, wait) = refused.message.split_once(" Try again in ").expect("how long to wait");
    assert!(wait.ends_with(", or sign in to go on now."), "{wait}");
    what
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
    assert!(!page.from_elsewhere);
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
    crate::every_minute(&test.server).await.unwrap();
    test.later.idle().await;
    test.run("DELETE FROM rate_limits").await;
    let page = test.shows(json!({}), &from(1, "NZ")).await.unwrap();
    let found = ids(&page);
    assert_eq!(
        (found.len(), &found[..3]),
        (29, &["Nurse-0", "Nurse-1", "Nurse-2"].map(String::from)[..])
    );
    assert!(page.from_elsewhere);
    // It goes on with what is not on it, however far away.
    let (mut cursor, mut rest) = (page.next_cursor, Vec::new());
    while let Some(next) = cursor {
        test.run("DELETE FROM rate_limits").await;
        let page = test.shows(json!({ "cursor": next }), &from(1, "NZ")).await.unwrap();
        assert!(!page.from_elsewhere, "that is an ordinary search");
        rest.extend(ids(&page));
        cursor = page.next_cursor;
    }
    assert_eq!(rest.len(), 41);
    assert!(rest.iter().all(|one| !found.contains(one)));

    // Nobody knows where these are, or no such country is known here.
    for country in ["", "T1"] {
        let page = test.shows(json!({}), &from(1, country)).await.unwrap();
        assert_eq!((page.jobs.len(), page.unknown_places), (26, vec![]));
        assert!(page.from_elsewhere);
    }
    // What was kept for nowhere is better than nothing.
    let no_answer = (0..10).map(|_| Mishap::LostBefore);
    test.for_visitors().next(Call::SearchJobs, no_answer);
    test.run("DELETE FROM rate_limits").await;
    let page = test.shows(json!({}), &from(1, "FR")).await.unwrap();
    assert_eq!((page.jobs.len(), page.from_elsewhere), (26, true));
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

fn titled(at: i32) -> Value {
    json!({ "title": [format!("engineer {at}")] })
}

const SEARCHED: &str = "You searched a lot in a short time.";
const LOOKING: &str = "Many people are looking for jobs right now.";

#[tokio::test]
async fn one_network_has_20_searches_a_minute_and_an_account_goes_on() {
    let test = TestServer::new().await;
    let me = from(1, "US");
    for at in 0..20 {
        test.shows(titled(at), &me).await.unwrap();
    }
    let refused = test.shows(titled(20), &me).await.unwrap_err();
    assert_eq!(told(&refused), SEARCHED);
    // What is known already costs nobody anything.
    test.shows(titled(0), &me).await.unwrap();
    for at in 20..25 {
        test.shows(titled(at), &from(2, "US")).await.unwrap();
    }

    // Now all of them together had their 25, and nobody pays for that with a search of their own.
    let refused = test.shows(titled(25), &from(4, "US")).await.unwrap_err();
    assert_eq!(told(&refused), LOOKING);
    let own = "SELECT sum(count) FROM rate_limits WHERE key LIKE 'visitor_%:203.0.113.4'";
    assert_eq!(test.one::<i64>(own).await, 0);
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.finds(titled(25)).await.unwrap();
}

#[tokio::test]
async fn a_page_costs_a_visitor_two_searches_and_fifty_jobs_and_the_next_one_has_the_other_titles() {
    let test = TestServer::new().await;
    let titles = ["Nurse", "Teacher", "Welder"];
    test.visitors_have(titles.iter().flat_map(|title| many(60, title)).collect());
    let me = from(1, "US");
    let near_and_remote = json!({ "title": titles, "place": ["Austin, TX"], "workplace": ["onsite", "remote"] });
    let page = test.shows(near_and_remote, &me).await.unwrap();
    let of = |page: &JobPage| -> BTreeSet<String> { page.jobs.iter().map(|job| job.title.clone()).collect() };
    let asked = || -> Vec<_> {
        test.visitors_searches()
            .iter()
            .map(|query| query.limit.unwrap())
            .collect()
    };
    assert_eq!((page.jobs.len(), asked()), (50, vec![25, 25]));
    assert_eq!(of(&page), ["Nurse", "Teacher"].map(String::from).into());
    let next = test.shows(json!({ "cursor": page.next_cursor }), &me).await.unwrap();
    assert!(of(&next).contains("Welder"));
    assert_eq!(asked(), [25, 25, 25, 25]);

    // Nor does it look on for more when some of what it found is not wanted.
    test.run("DELETE FROM rate_limits").await;
    let unwanted = with(many(30, "Senior Baker"), |job| job.job_type = JobType::Experienced);
    test.visitors_have([unwanted, many(45, "Baker")].concat());
    let asked = json!({ "title": ["Baker"], "exclude": ["senior"] });
    let page = test.shows(asked, &me).await.unwrap();
    assert!(page.jobs.len() < 25 && page.next_cursor.is_some());
    assert_eq!(test.counted("visitor_jobs_found_today").await, Some(50));
}

/// Nobody hears that there is nothing while one of their titles was not looked for.
#[tokio::test]
async fn a_page_with_next_to_nothing_on_it_looks_for_the_other_titles_at_once() {
    let test = TestServer::new().await;
    test.visitors_have(many(5, "Welder"));
    let titles = json!(["Nurse", "Teacher", "Welder"]);
    let me = from(1, "US");
    let page = test.shows(json!({ "title": titles }), &me).await.unwrap();
    assert_eq!((page.jobs.len(), test.visitors_searches().len()), (5, 3));
    // Three jobs are next to nothing.
    test.visitors_have([many(3, "Nurse"), many(5, "Welder")].concat());
    test.run("DELETE FROM rate_limits; TRUNCATE catalog").await;
    let page = test.shows(json!({ "title": titles }), &me).await.unwrap();
    assert_eq!(page.jobs.len(), 8);

    // As a search from a resume has them: near, and in all of the country when it is done from home.
    let wanted = json!({ "title": titles, "place": ["Texas"], "remote": true });
    for title in ["Nurse", "Teacher", "Welder"] {
        test.run("DELETE FROM rate_limits; TRUNCATE catalog").await;
        test.visitors_have(with(many(5, title), |job| {
            job.workplace_type = WorkplaceType::Remote;
            job.countries = vec!["US".into()];
            (job.states, job.cities) = (vec![], vec![]);
            job.locations = vec!["Remote, United States".into()];
        }));
        let before = test.visitors_searches().len();
        let page = test.shows(wanted.clone(), &me).await.unwrap();
        assert_eq!(page.jobs.len(), 5, "{title}");
        assert!(test.visitors_searches().len() - before <= 6);
    }
    // The minute of a network has room for three pages with nothing at all.
    test.run("DELETE FROM rate_limits; TRUNCATE catalog").await;
    test.visitors_have(vec![]);
    for at in 0..3 {
        let titles = ["a", "b", "c"].map(|title| format!("{title} {at}"));
        let wanted = json!({ "title": titles, "place": ["Texas"], "remote": true });
        assert!(test.shows(wanted, &me).await.unwrap().jobs.is_empty());
    }
    assert_eq!(test.counted("visitor_search").await, Some(18));
}

#[tokio::test]
async fn a_page_goes_on_when_nothing_it_found_is_wanted() {
    let test = TestServer::new().await;
    let me = from(1, "US");
    test.visitors_have([many(60, "Senior Nurse"), many(60, "Senior Teacher"), many(5, "Welder")].concat());
    let wanted = json!({ "title": ["Nurse", "Teacher", "Welder"], "exclude": ["senior"] });
    let page = test.shows(wanted, &me).await.unwrap();
    assert_eq!(page.jobs.len(), 5);
    assert!(test.visitors_searches().len() <= 6);

    // Not for ever.
    test.run("DELETE FROM rate_limits").await;
    test.visitors_have(many(400, "Senior Baker"));
    let before = test.visitors_searches().len();
    let page = test
        .shows(json!({ "title": ["Baker"], "exclude": ["senior"] }), &me)
        .await
        .unwrap();
    assert!(page.jobs.is_empty() && page.next_cursor.is_some());
    assert_eq!(test.visitors_searches().len() - before, 6);
    assert_eq!(test.counted("visitor_jobs_found_today").await, Some(300));
}

#[tokio::test]
async fn what_costs_is_how_many_jobs_come_and_each_has_so_many_a_day() {
    let test = TestServer::new().await;
    let me = from(1, "US");
    let network = me.ip.as_str();
    test.visitors_have([many(3, "Nurse"), many(60, "Teacher"), many(60, "Welder")].concat());
    let of = |title: &str| json!({ "title": [title] });
    let counts = async || {
        let limits = ["visitor_jobs_found_today", "visitors_jobs_found_today"];
        [test.counted(limits[0]).await, test.counted(limits[1]).await].map(Option::unwrap_or_default)
    };
    // The three that came, and not the fifty that could have.
    test.shows(of("Nurse"), &me).await.unwrap();
    assert_eq!(counts().await, [3, 3]);
    test.for_visitors().next(Call::SearchJobs, [Mishap::LostBefore]);
    test.shows(of("Teacher"), &me).await.unwrap_err();
    assert_eq!(counts().await, [3, 3], "none came");

    test.had(Limit::VisitorJobsFoundToday, network, 1447).await;
    test.shows(of("Teacher"), &me).await.unwrap();
    assert_eq!(counts().await, [1500, 53]);
    let refused = test.shows(of("Welder"), &me).await.unwrap_err();
    assert_eq!(told(&refused), "You looked through very many jobs today.");
    test.shows(of("Teacher"), &me).await.unwrap();

    // What all visitors had together is over for each of them, and it costs none of them anything of their own. Nor does
    // it use up the minute they share.
    test.run("DELETE FROM rate_limits").await;
    test.had(Limit::VisitorsJobsFoundToday, "all", 89_951).await;
    for _ in 0..30 {
        let refused = test.shows(of("Welder"), &me).await.unwrap_err();
        assert_eq!(told(&refused), "Many people looked for jobs here today.");
    }
    assert_eq!(counts().await, [0, 89_951]);
    for limit in ["visitor_search", "visitor_search_today", "visitors_search"] {
        assert_eq!(test.counted(limit).await, Some(0), "{limit}");
    }
    assert_eq!(test.visitors_searches().len(), 2);

    // Someone with an account has more of them, for what they look for and what they open.
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.has_jobs([many(60, "Welder"), many(1, "Baker")].concat());
    let hers = jane.person.id.to_string();
    test.had(Limit::JobsFoundToday, &hers, 4949).await;
    jane.finds(of("Welder")).await.unwrap();
    jane.api.job(&"Welder-1".into()).await.unwrap();
    let words = "You looked through very many jobs today. Try again in 24 hours.";
    assert_eq!(jane.finds(of("Baker")).await.unwrap_err().message, words);
    assert_eq!(jane.api.job(&"Baker-0".into()).await.unwrap_err().message, words);
    assert_eq!(test.counted("search").await, Some(1));
}

#[tokio::test]
async fn a_search_that_was_refused_before_anything_was_found_says_so_and_does_not_say_there_is_nothing() {
    let test = TestServer::new().await;
    let me = from(1, "US");
    // Whichever of the two is made finds nothing.
    test.visitors_have(vec![]);
    let asked = json!({ "title": ["Nurse", "Teacher"] });
    test.had(Limit::VisitorsSearch, "all", 24).await;
    let refused = test.shows(asked.clone(), &me).await.unwrap_err();
    assert_eq!(told(&refused), LOOKING);
    test.visitors_have(many(3, "Teacher"));
    test.run("DELETE FROM rate_limits; TRUNCATE catalog").await;
    assert_eq!(test.shows(asked, &me).await.unwrap().jobs.len(), 3);
}

#[tokio::test]
async fn all_requests_of_a_network_count_before_anything_is_read() {
    let test = TestServer::new().await;
    let me = from(1, "US");
    let asked = json!({ "title": ["analyst"] });
    test.shows(asked.clone(), &me).await.unwrap();
    test.looks_at("job_data", &me).await.unwrap();
    assert_eq!(test.counted("visitor").await, Some(2));
    test.had(Limit::Visitor, &me.ip, 298).await;
    test.run("ALTER TABLE catalog RENAME TO elsewhere").await;
    for refused in [
        test.shows(asked.clone(), &me).await.unwrap_err(),
        test.looks_at("job_data", &me).await.unwrap_err(),
        test.server
            .look_elsewhere(search(asked.clone()), &me)
            .await
            .unwrap_err(),
        test.server.read_resume(invented_resume(), &me).await.unwrap_err(),
        test.server.noted(FromAJob::SignedUp, &me).await.unwrap_err(),
    ] {
        assert_eq!(told(&refused), "Too many requests.");
    }
    test.run("ALTER TABLE elsewhere RENAME TO catalog").await;
    test.shows(asked, &from(2, "US")).await.unwrap();
}

#[tokio::test]
async fn however_much_visitors_search_there_is_a_list_to_begin_with() {
    let test = TestServer::new().await;
    test.visitors_have([a_country_full("US"), a_country_full("DE")].concat());
    test.had(Limit::VisitorsSearch, "all", 25).await;
    let refused = test.shows(titled(1), &from(1, "US")).await.unwrap_err();
    assert_eq!(told(&refused), LOOKING);
    assert_eq!(test.shows(json!({}), &from(1, "US")).await.unwrap().jobs.len(), 26);
    // Nor does making one take anything from them, or from someone who saved no search.
    assert_eq!(test.counted("visitors_search").await, Some(25));
    assert_eq!(test.counted("opening_search").await, Some(10));
    assert_eq!(test.counted("opening_jobs_found_today").await, Some(12 + 8 * 3));
    let jane = test.signed_in("jane.doe@example.com").await;
    let details = json!({ "details": {
        "firstName": "Jane", "lastName": "Doe", "phone": "+1 312 555 0123", "country": "US", "postalCode": "60616",
    } });
    jane.api.update_profile(contract::read(details).unwrap()).await.unwrap();
    assert_eq!(jane.finds(json!({})).await.unwrap().jobs.len(), 26);
    assert_eq!(test.counted("search").await, None);
}

#[tokio::test]
async fn the_schedule_keeps_a_list_ready_for_whoever_would_get_none() {
    let test = TestServer::new().await;
    let remote = with(a_country_full("US"), |job| job.workplace_type = WorkplaceType::Remote);
    test.visitors_have(remote);
    let minute = async || {
        crate::every_minute(&test.server).await.unwrap();
        test.later.idle().await;
        test.visitors_searches().len()
    };
    assert_eq!(minute().await, 10);
    let an_hour_later = async || {
        test.run("UPDATE catalog SET ends_at = ends_at - interval '1 hour'; DELETE FROM rate_limits")
            .await;
    };
    an_hour_later().await;
    assert_eq!(minute().await, 10, "it is fresh");
    // Nothing else can be made in this minute, and everyone sees jobs all the same.
    test.had(Limit::OpeningSearch, "all", 15).await;
    for country in ["US", "DE", "FR", ""] {
        let page = test.shows(json!({}), &from(1, country)).await.unwrap();
        assert_eq!((page.jobs.len(), page.from_elsewhere), (26, true), "{country}");
    }
    // Later there are others.
    an_hour_later().await;
    an_hour_later().await;
    assert_eq!(minute().await, 20);
}

#[tokio::test]
async fn one_search_that_never_answers_does_not_use_up_what_the_lists_of_all_countries_may_cost() {
    let test = TestServer::new().await;
    let remote = with(a_country_full("US"), |job| job.workplace_type = WorkplaceType::Remote);
    test.visitors_have(remote);
    for _ in 0..180 {
        test.for_visitors().next(Call::SearchJobs, [Mishap::LostBefore]);
        crate::every_minute(&test.server).await.unwrap();
        test.later.idle().await;
        test.for_visitors().forgive();
        test.run(
            "UPDATE catalog SET ends_at = ends_at - interval '1 minute';
             UPDATE rate_limits SET ends_at = ends_at - interval '1 minute'",
        )
        .await;
    }
    // As much as one whole list, and not one every ten minutes.
    let cost = test.counted("opening_jobs_found_today").await.unwrap();
    assert!(cost <= 12 + 8 * 3, "{cost}");
    drop(heard());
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
    test.had(Limit::JobComparedByAllToday, "visitors", 14_997).await;
    let me = from(1, "US");
    let asked = json!({ "title": ["engineer"] });
    let page = test.compares(asked.clone(), a_backend_engineer(), &me).await;
    assert!(page.jobs.iter().all(|job| job.fit.is_some()));
    assert_eq!(test.for_visitors().made(Call::Job).len(), 3);
    // Only those three count anywhere.
    for limit in [
        "job_compared",
        "job_compared_today",
        "visitors_job",
        "visitors_job_today",
    ] {
        assert_eq!(test.counted(limit).await, Some(3), "{limit}");
    }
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

    // She moved, and says so.
    let in_texas = |job: &mut CatalogJobDetail| {
        job.countries = vec!["US".into()];
        job.locations = vec!["Austin, TX, United States".into()];
    };
    jane.has_jobs(with(wanting_rust(1), in_texas));
    let how_near = async |details: Value| {
        test.run("DELETE FROM rate_limits; TRUNCATE catalog").await;
        let patch = contract::read(json!({ "details": details })).unwrap();
        jane.api.update_profile(patch).await.unwrap();
        let page = jane.finds(asked.clone()).await.unwrap();
        let open = jane.api.job(&page.jobs[0].listing_id).await.unwrap();
        assert_eq!(open.job.fit, page.jobs[0].fit);
        page.jobs[0].fit.clone().unwrap()
    };
    let abroad = how_near(json!({ "country": "DE" })).await;
    let there = how_near(json!({ "country": "US", "city": "Austin", "state": "TX" })).await;
    assert!(
        abroad.reason.contains("another country") && abroad.value < there.value,
        "{abroad:?}"
    );
    assert!(!there.reason.contains("country"), "{there:?}");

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
