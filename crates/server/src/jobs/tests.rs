mod anyone;

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{SecondsFormat, TimeDelta, Utc};
use contract::{ApiError, Job, JobPage, JobSearch, ListingId, PersonApi, ProfilePatch, Workplace};
use miniz_oxide::deflate::compress_to_vec;
use serde_json::{Value, json};
use store::limits::{Limit, count_times};
use store::seal::Purpose;
use store::testing::heard;

use super::ways_out;
use crate::service::twin::{Asked, Call, Mishap, invented_job, refusal};
use crate::service::{
    CatalogJobDetail, CatalogJobsQuery, EmployerH1b, JobType, Refusal, RoleFamily, ServiceError, Sponsorship,
    WorkplaceType,
};
use crate::testing::{SignedIn, TestServer};
use contract::{Filter, WayOut};

fn search(asked: Value) -> JobSearch {
    contract::read(asked).unwrap()
}

impl SignedIn {
    async fn finds(&self, asked: Value) -> Result<JobPage, ApiError> {
        self.api.search_jobs(search(asked)).await
    }

    /// Everything a search finds, from its first page to its last.
    async fn finds_all(&self, asked: Value, limit: i64) -> Vec<String> {
        let mut page = self.finds(asked).await.unwrap();
        let mut found = ids(&page);
        while let Some(cursor) = page.next_cursor {
            page = self.finds(json!({ "cursor": cursor, "limit": limit })).await.unwrap();
            found.extend(ids(&page));
        }
        found
    }

    fn has_jobs(&self, jobs: Vec<CatalogJobDetail>) {
        self.service.change_jobs(|all| *all = jobs);
    }

    /// The searches that reached the service.
    fn searches(&self) -> Vec<CatalogJobsQuery> {
        let query = |asked| {
            let Asked::SearchJobs(query) = asked else {
                panic!("only searches are asked for")
            };
            *query
        };
        self.service.made(Call::SearchJobs).into_iter().map(query).collect()
    }
}

fn ids(page: &JobPage) -> Vec<String> {
    page.jobs.iter().map(|job| job.listing_id.to_string()).collect()
}

fn sorted(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids
}

fn ago(time: TimeDelta) -> String {
    (Utc::now() - time).to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// So many jobs with this title, the newest first.
fn many(count: i64, title: &str) -> Vec<CatalogJobDetail> {
    let one = |at| CatalogJobDetail {
        title: title.into(),
        company_name: format!("Company {at}"),
        posted_at: ago(TimeDelta::minutes(at)),
        ..invented_job(&format!("{title}-{at}"))
    };
    (0..count).map(one).collect()
}

fn with(jobs: Vec<CatalogJobDetail>, change: impl Fn(&mut CatalogJobDetail)) -> Vec<CatalogJobDetail> {
    let changed = |mut job| {
        change(&mut job);
        job
    };
    jobs.into_iter().map(changed).collect()
}

fn status_and_code(refused: &ApiError) -> (u16, &str) {
    (refused.status, &refused.code)
}

const OUT_OF_DATE: (u16, &str) = (400, "invalid_cursor");

#[tokio::test]
async fn a_job_in_the_words_a_person_reads() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let page = jane
        .finds(json!({ "title": ["backend engineer"], "place": ["Austin"] }))
        .await
        .unwrap();
    let [job] = &page.jobs[..] else { panic!("one job") };
    assert_eq!(
        json!(job),
        json!({
            "listingId": "job_austin",
            "title": "Backend Engineer",
            "company": "Harborlight",
            "logo": "https://logos.context.dev/?publicClientId=logos_test&domain=harborlight.example.com&type=icon&theme=light",
            "locations": ["Austin, TX"],
            "workplace": "onsite",
            "employment": "Full-time",
            "salary": "$120k to $150k a year",
            "postedAt": job.posted_at,
            "url": "https://jobs.example.com/job_austin",
            "application": null,
            "score": null,
            "fit": null,
        })
    );
    assert_eq!((page.next_cursor, page.unknown_places), (None, vec![]));

    let read = jane.api.job(&"job_austin".into()).await.unwrap();
    assert_eq!(read.job, *job);
    assert_eq!(
        read.description.as_deref(),
        Some("You will build the services our customers use every day.\n\n- Go or Python")
    );
    assert_eq!(read.tailored_resume, None);
    let none = jane.api.job(&"job_nowhere".into()).await.unwrap_err();
    assert_eq!(status_and_code(&none), (404, "job_not_found"));

    jane.has_jobs(with(many(1, "Nurse"), |job| job.company_domain = None));
    let page = jane.finds(json!({ "title": ["nurse"] })).await.unwrap();
    assert_eq!(page.jobs[0].logo, None);
}

#[tokio::test]
async fn with_no_wish_given_the_saved_one_is_used() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let patch = json!({ "search": { "titles": ["Data Analyst"], "postedWithinDays": 7 } });
    let patch: ProfilePatch = contract::read(patch).unwrap();
    jane.api.update_profile(patch).await.unwrap();
    // How many and in which order says nothing of what they look for.
    let page = jane.finds(json!({ "limit": 10, "sort": "newest" })).await.unwrap();
    assert_eq!(ids(&page), ["job_data"]);
    let [query] = &jane.searches()[..] else {
        panic!("one search")
    };
    assert_eq!(
        (query.q.as_deref(), query.posted_within_days),
        (Some("Data Analyst"), Some(7))
    );
}

#[tokio::test]
async fn filters_hold_for_every_job_that_is_shown_whatever_page_it_is_on() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let nurses = with(many(30, "Nurse"), |job| {
        job.job_type = JobType::EntryLevel;
        job.workplace_type = WorkplaceType::Hybrid;
    });
    let others = with(many(30, "Night Nurse"), |job| job.job_type = JobType::Experienced);
    let heads = with(many(3, "Head Nurse"), |job| {
        job.job_type = JobType::EntryLevel;
        job.workplace_type = WorkplaceType::Remote;
    });
    let wanted = nurses.iter().chain(&heads).map(|job| job.listing_id.clone()).collect();
    jane.has_jobs([nurses, others, heads].concat());
    let asked = json!({
        "title": ["Nurse"],
        "place": ["Austin, TX"],
        "level": ["entry"],
        "workplace": ["remote", "hybrid"],
        "limit": 20,
    });
    assert_eq!(sorted(jane.finds_all(asked, 20).await), sorted(wanted));
}

#[tokio::test]
async fn companies_are_left_out_by_whole_words_and_so_are_those_that_say_no_to_a_visa() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let filed = Some(EmployerH1b {
        has_filings: true,
        ..EmployerH1b::default()
    });
    let at = |id: &str, company: &str, employer_h1b, sponsorship| CatalogJobDetail {
        company_name: company.into(),
        employer_h1b,
        sponsorship,
        ..invented_job(id)
    };
    jane.has_jobs(vec![
        at("yes", "Metalworks", filed.clone(), None),
        at("no", "Paper Lantern", filed.clone(), Some(Sponsorship::NoSponsorship)),
        at("never", "Tidewater", None, None),
        at("not_there", "Meta Systems", filed, None),
    ]);
    let title = ["Backend Engineer"];
    let visa = json!({ "title": title, "visa": true, "excludeCompany": ["meta"] });
    assert_eq!(ids(&jane.finds(visa).await.unwrap()), ["yes"]);
    let only = json!({ "title": title, "company": ["lantern", "tide"] });
    assert_eq!(sorted(ids(&jane.finds(only).await.unwrap())), ["never", "no"]);
}

#[tokio::test]
async fn unwanted_titles_are_left_out_by_whole_words() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let titles = ["Senior Auditor", "Internal Auditor", "Auditor (Intern)", "Auditor, C++"];
    jane.has_jobs(titles.iter().flat_map(|title| many(1, title)).collect());
    let asked = json!({ "title": ["auditor"], "exclude": ["senior", "intern", "c++", "-"] });
    assert_eq!(ids(&jane.finds(asked).await.unwrap()), ["Internal Auditor-0"]);
}

#[tokio::test]
async fn two_searches_share_a_page_best_of_each_first_and_nothing_comes_twice() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let both = CatalogJobDetail {
        title: "Nurse Teacher".into(),
        posted_at: ago(TimeDelta::zero()),
        ..invented_job("both")
    };
    let repost = CatalogJobDetail {
        listing_id: "repost".into(),
        posted_at: ago(TimeDelta::days(1)),
        ..both.clone()
    };
    jane.has_jobs([vec![both, repost], many(3, "Nurse"), many(3, "Teacher")].concat());
    let page = jane.finds(json!({ "title": ["Nurse", "Teacher"] })).await.unwrap();
    assert_eq!(
        ids(&page),
        [
            "both",
            "Nurse-0",
            "Teacher-0",
            "Nurse-1",
            "Teacher-1",
            "Nurse-2",
            "Teacher-2"
        ]
    );
    assert_eq!(page.next_cursor, None);
}

#[tokio::test]
async fn newest_first_when_asked() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let one = |id: &str, title: &str, days| CatalogJobDetail {
        title: title.into(),
        company_name: id.into(),
        posted_at: ago(TimeDelta::days(days)),
        ..invented_job(id)
    };
    jane.has_jobs(vec![
        one("old", "Nurse", 3),
        one("new", "Teacher", 1),
        one("middle", "Nurse", 2),
    ]);
    let asked = json!({ "title": ["Nurse", "Teacher"], "sort": "newest" });
    assert_eq!(ids(&jane.finds(asked).await.unwrap()), ["new", "middle", "old"]);
}

#[tokio::test]
async fn page_after_page_shows_every_job_once_with_a_cursor_alone() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.has_jobs([many(70, "Nurse"), many(30, "Teacher"), many(9, "Nurse Teacher")].concat());
    let mut page = jane
        .finds(json!({ "title": ["Nurse", "Teacher"], "limit": 20 }))
        .await
        .unwrap();
    let mut found = ids(&page);
    while let Some(cursor) = page.next_cursor {
        page = jane.finds(json!({ "cursor": cursor })).await.unwrap();
        assert!(page.jobs.len() <= 50);
        found.extend(ids(&page));
    }
    assert_eq!(found.len(), 109);
    assert_eq!(found.into_iter().collect::<BTreeSet<_>>().len(), 109);
}

#[tokio::test]
async fn one_call_never_costs_more_than_four_searches_and_later_pages_get_to_every_combination() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let titles = ["One", "Two", "Three", "Four"];
    let jobs = titles.iter().flat_map(|title| many(1, title)).collect();
    jane.has_jobs(with(jobs, |job| job.cities = vec!["Boston".into()]));
    let asked = json!({ "title": titles, "place": ["Berlin", "Austin", "Boston"] });
    let mut page = jane.finds(asked).await.unwrap();
    let mut found = ids(&page);
    let mut made = 4;
    assert_eq!(jane.searches().len(), made);
    while let Some(cursor) = page.next_cursor {
        page = jane.finds(json!({ "cursor": cursor })).await.unwrap();
        found.extend(ids(&page));
        assert!(jane.searches().len() - made <= 4);
        made = jane.searches().len();
    }
    assert_eq!(sorted(found), ["Four-0", "One-0", "Three-0", "Two-0"]);
    assert_eq!(made, 12);
}

#[tokio::test]
async fn a_cursor_opens_only_for_its_owner_and_a_page_size_of_one_still_moves_on() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    jane.has_jobs(many(3, "Nurse"));
    let first = jane
        .finds(json!({ "title": ["Nurse", "Teacher"], "limit": 1 }))
        .await
        .unwrap();
    assert_eq!(first.jobs.len(), 1);
    let cursor = first.next_cursor.unwrap();
    let next = jane.finds(json!({ "cursor": cursor, "limit": 1 })).await.unwrap();
    assert_eq!(next.jobs.len(), 1);
    assert_ne!(ids(&next), [first.jobs[0].listing_id.as_str()]);
    // An address may say `cursor=` and nothing more.
    let begun = jane.finds(json!({ "title": ["Nurse"], "cursor": "" })).await.unwrap();
    assert_eq!(begun.jobs.len(), 3);
    for (someone, wrong) in [(&john, cursor.as_str()), (&jane, "made-up")] {
        let refused = someone.finds(json!({ "cursor": wrong })).await.unwrap_err();
        assert_eq!(status_and_code(&refused), OUT_OF_DATE);
        assert_eq!(refused.message, "This list is out of date. Search again.");
    }
    let refused = Mishap::Refused(refusal(400, "invalid_cursor"));
    jane.service.next(Call::SearchJobs, [refused]);
    let refused = jane.finds(json!({ "cursor": cursor })).await.unwrap_err();
    assert_eq!(status_and_code(&refused), OUT_OF_DATE);
}

/// A cursor with this in it, sealed as ours are.
fn cursor_of(test: &TestServer, person: &SignedIn, progress: &Value) -> String {
    let plain = compress_to_vec(progress.to_string().as_bytes(), 6);
    let secret = &test.server.settings.secret;
    URL_SAFE_NO_PAD.encode(secret.seal(Purpose::JobsCursor, person.person.id, plain))
}

#[tokio::test]
async fn a_search_that_began_before_there_were_filters_goes_on() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.has_jobs(many(3, "Nurse"));
    let wish = json!({
        "titles": ["Nurse"],
        "places": [],
        "exclude": [],
        "remote": false,
        "postedWithinDays": 14,
        "sort": "relevance",
    });
    let cursor = cursor_of(
        &test,
        &jane,
        &json!({ "wish": wish, "open": [], "next": 0, "seen": "" }),
    );
    assert_eq!(jane.finds(json!({ "cursor": cursor })).await.unwrap().jobs.len(), 3);
    // And one of a plan that was made in another way does not lead to a search nobody asked for.
    let cursor = cursor_of(
        &test,
        &jane,
        &json!({ "wish": wish, "open": [[7, null]], "next": 8, "seen": "" }),
    );
    let refused = jane.finds(json!({ "cursor": cursor })).await.unwrap_err();
    assert_eq!(status_and_code(&refused), OUT_OF_DATE);
}

#[tokio::test]
async fn even_the_longest_wish_fits_its_cursor() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let words = |count, length| {
        let word = |_| (0..4).map(|_| uuid::Uuid::new_v4().to_string()).collect::<String>()[..length].to_owned();
        (0..count).map(word).collect::<Vec<_>>()
    };
    jane.has_jobs(many(700, "Nurse"));
    let titles = [vec!["Nurse".to_owned()], words(7, 120)].concat();
    let mut page = jane
        .finds(json!({ "title": titles, "exclude": words(20, 60), "limit": 100 }))
        .await
        .unwrap();
    let mut pages = 1;
    while let Some(cursor) = page.next_cursor {
        assert!(cursor.len() <= 4000);
        test.run("DELETE FROM rate_limits").await; // a minute later
        page = jane.finds(json!({ "cursor": cursor, "limit": 100 })).await.unwrap();
        pages += 1;
    }
    assert!(pages > 3, "{pages}");
}

#[tokio::test]
async fn a_place_nobody_knows_is_tried_as_a_city_and_named_when_nothing_is_there() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.service.change_jobs(|jobs| {
        jobs.push(CatalogJobDetail {
            cities: vec!["Smallville".into()],
            ..invented_job("small")
        });
    });
    let asked = json!({ "title": ["engineer"], "place": ["Smallville", "Blorptown", "Austin"] });
    let page = jane.finds(asked).await.unwrap();
    assert!(ids(&page).contains(&"small".to_owned()));
    assert_eq!(page.unknown_places, ["Blorptown"]);
    // Nobody is told that a place is unknown before it was looked for.
    let asked = json!({ "title": ["aa", "bb", "cc", "dd", "ee"], "place": ["Blorptown"] });
    let page = jane.finds(asked).await.unwrap();
    assert!(page.next_cursor.is_some());
    assert_eq!(page.unknown_places, [""; 0]);
}

#[tokio::test]
async fn one_search_that_fails_does_not_spoil_the_others_and_is_tried_again_on_the_next_page() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.has_jobs([many(2, "Nurse"), many(2, "Teacher")].concat());
    let titles = json!({ "title": ["Nurse", "Teacher"] });
    jane.service.next(Call::SearchJobs, [Mishap::LostBefore]);
    let page = jane.finds(titles.clone()).await.unwrap();
    assert_eq!(page.jobs.len(), 2);
    let [line] = &heard()[..] else { panic!("one line") };
    assert_eq!(
        (&line["event"], &line["person"]),
        (&json!("search_incomplete"), &json!(jane.person.id))
    );
    let next = jane.finds(json!({ "cursor": page.next_cursor })).await.unwrap();
    assert_eq!(
        sorted([ids(&page), ids(&next)].concat()),
        ["Nurse-0", "Nurse-1", "Teacher-0", "Teacher-1"]
    );

    test.run("TRUNCATE catalog").await;
    jane.service
        .next(Call::SearchJobs, [Mishap::LostBefore, Mishap::LostBefore]);
    let none = jane.finds(titles.clone()).await.unwrap_err();
    assert_eq!(status_and_code(&none), (503, "unavailable"));

    // What was refused would be refused again.
    let refused = Mishap::Refused(refusal(400, "invalid_input"));
    jane.service.next(Call::SearchJobs, [refused]);
    let page = jane.finds(titles).await.unwrap();
    assert_eq!((page.jobs.len(), page.next_cursor), (2, None));
}

#[tokio::test]
async fn a_page_that_was_asked_for_already_is_not_asked_for_twice_in_ten_minutes_whoever_asks() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    jane.has_jobs(many(30, "Nurse"));
    let asked = json!({ "title": ["Nurse"], "limit": 20 });
    let first = jane.finds(asked.clone()).await.unwrap();
    let second = john.finds(asked.clone()).await.unwrap();
    assert_eq!(ids(&second), ids(&first));
    for (someone, page) in [(&jane, first), (&john, second)] {
        let next = someone.finds(json!({ "cursor": page.next_cursor })).await.unwrap();
        assert_eq!(next.jobs.len(), 10);
    }
    assert_eq!((jane.searches().len(), john.searches().len()), (2, 0));
    jane.finds(json!({ "title": ["Nurse"], "limit": 19 })).await.unwrap();
    assert_eq!(jane.searches().len(), 3);
    let sql = "SELECT count(*) FROM catalog WHERE position('Nurse' IN encode(key, 'escape')) > 0";
    assert_eq!(test.one::<i64>(sql).await, 0, "what was looked for is not readable");
    test.run("UPDATE catalog SET ends_at = now()").await;
    jane.finds(asked).await.unwrap();
    assert_eq!(jane.searches().len(), 4);
}

#[tokio::test]
async fn a_search_that_failed_is_not_kept() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let refused = Mishap::Refused(refusal(500, "internal_error"));
    jane.service.next(Call::SearchJobs, [refused]);
    let asked = json!({ "title": ["engineer"] });
    let failed = jane.finds(asked.clone()).await.unwrap_err();
    assert_eq!(status_and_code(&failed), (503, "unavailable"));
    assert!(!jane.finds(asked).await.unwrap().jobs.is_empty());
}

#[tokio::test]
async fn too_many_searches_by_everyone_together_and_trouble_with_our_own_account_are_told_apart() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let busy = ServiceError::Refused(Refusal {
        status: 429,
        code: Some("rate_limited".into()),
        retry_after: Some(Duration::from_millis(11_200)),
        ..Refusal::default()
    });
    jane.service.next(Call::SearchJobs, [Mishap::Refused(busy)]);
    let asked = json!({ "title": ["Nurse"] });
    let refused = jane.finds(asked.clone()).await.unwrap_err();
    assert_eq!(status_and_code(&refused), (429, "rate_limited"));
    assert_eq!(refused.message, "Too many searches at once. Try again in a minute.");
    assert_eq!(refused.extra.retry_after_seconds, Some(12));

    let ours = (503, "unavailable", "AIHawk cannot do this right now. Try again later.");
    let told = |refused: ApiError| assert_eq!((refused.status, &*refused.code, &*refused.message), ours);
    let empty = Mishap::Refused(refusal(429, "jobs_quota_exceeded"));
    jane.service.next(Call::SearchJobs, [empty]);
    told(jane.finds(asked).await.unwrap_err());
    let empty = Mishap::Refused(refusal(402, "out_of_credits"));
    jane.service.next(Call::Job, [empty]);
    told(jane.api.job(&"job_austin".into()).await.unwrap_err());
}

#[tokio::test]
async fn one_person_has_30_searches_a_minute_and_what_was_kept_from_someone_else_costs_none() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    count_times(&test.server.db, Limit::Search, jane.person.id, 18)
        .await
        .unwrap();
    let wishes = [0, 1, 2, 3, 4].map(|at| {
        let titles = ["a", "b", "c", "d"].map(|one| format!("{one}{at}"));
        json!({ "title": titles })
    });
    for wish in &wishes[..3] {
        jane.finds(wish.clone()).await.unwrap();
    }
    let refused = jane.finds(wishes[3].clone()).await.unwrap_err();
    assert_eq!(status_and_code(&refused), (429, "rate_limited"));
    let words = "You searched a lot in a short time. Try again in ";
    assert!(refused.message.starts_with(words), "{}", refused.message);
    assert_eq!(jane.searches().len(), 12);
    jane.finds(wishes[0].clone()).await.unwrap();
    for wish in wishes {
        john.finds(wish).await.unwrap();
    }
    assert_eq!(john.searches().len(), 8);
}

#[tokio::test]
async fn a_page_whose_last_searches_are_over_the_limit_shows_what_the_first_ones_found() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.has_jobs([many(2, "Nurse"), many(2, "Teacher")].concat());
    count_times(&test.server.db, Limit::Search, jane.person.id, 29)
        .await
        .unwrap();
    let page = jane.finds(json!({ "title": ["Nurse", "Teacher"] })).await.unwrap();
    assert_eq!(page.jobs.len(), 2);
    test.run("DELETE FROM rate_limits").await;
    let next = jane.finds(json!({ "cursor": page.next_cursor })).await.unwrap();
    let all: BTreeSet<_> = [ids(&page), ids(&next)].concat().into_iter().collect();
    assert_eq!(all.len(), 4);
}

#[tokio::test]
async fn a_job_is_asked_for_once_in_ten_minutes_and_one_person_opens_40_others_in_a_minute() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    let (austin, data): (ListingId, ListingId) = ("job_austin".into(), "job_data".into());
    for someone in [&jane, &jane, &john] {
        someone.api.job(&austin).await.unwrap();
    }
    assert_eq!(jane.service.made(Call::Job), [Asked::Job(austin.clone())]);
    assert_eq!(john.service.made(Call::Job), []);
    count_times(&test.server.db, Limit::Job, jane.person.id, 39)
        .await
        .unwrap();
    let refused = jane.api.job(&data).await.unwrap_err();
    assert_eq!(status_and_code(&refused), (429, "rate_limited"));
    jane.api.job(&austin).await.unwrap();
    john.api.job(&data).await.unwrap();
}

#[tokio::test]
async fn what_the_person_applied_to_is_marked_unless_it_failed_and_so_is_how_well_it_fits() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    for (someone, listing, status, blocks) in [
        (&jane, "job_austin", "QUEUED", true),
        (&jane, "job_data", "FAILED", false),
        (&john, "job_data", "QUEUED", true),
    ] {
        sqlx::query(
            "INSERT INTO applications (person_id, listing_id, job_key, status, blocks_job, request_id, review, request)
             VALUES ($1, $2, 'listing:' || $2, $3, $4, gen_random_uuid(), true, '')",
        )
        .bind(someone.person.id)
        .bind(listing)
        .bind(status)
        .bind(blocks)
        .execute(&test.server.db)
        .await
        .unwrap();
    }
    let close = contract::JobScore {
        listing_id: "job_data".into(),
        score: contract::Score {
            value: 4,
            reason: "Close.".into(),
        },
    };
    jane.api.ai().save_scores(vec![close]).await.unwrap();
    let page = jane
        .finds(json!({ "title": ["engineer", "analyst"], "place": ["Austin"] }))
        .await
        .unwrap();
    let jobs: HashMap<_, _> = page.jobs.iter().map(|job| (job.listing_id.as_str(), job)).collect();
    let marks = |job: &Job| {
        let status = job.application.as_ref().map(|one| one.status.as_str());
        (status, job.score.as_ref().map(|score| score.value))
    };
    assert_eq!(marks(jobs["job_austin"]), (Some("sending"), None));
    assert_eq!(marks(jobs["job_data"]), (None, Some(4)));
}

#[tokio::test]
async fn when_nothing_is_found_it_says_which_filter_to_let_go_of() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let paid = with(many(4, "Nurse"), |job| {
        job.salary_min = Some(90_000.0);
        job.salary_currency = Some("USD".into());
        job.salary_period = Some("yearly".into());
    });
    let hybrid = with(many(1, "Night Nurse"), |job| job.workplace_type = WorkplaceType::Hybrid);
    jane.has_jobs([paid, hybrid].concat());
    let asked = json!({
        "title": ["Nurse"],
        "payFrom": 80_000,
        "workplace": ["hybrid"],
        "level": ["mid"],
        "field": ["sales"],
        "exclude": ["junior"],
    });
    assert_eq!(jane.finds(asked.clone()).await.unwrap().jobs, []);
    let before = jane.searches().len();
    // The field alone leaves out everything, so no other filter helps by itself.
    assert_eq!(
        ways_out(&test.server, &jane.person, search(asked.clone()))
            .await
            .unwrap(),
        []
    );
    assert_eq!(
        jane.searches().len() - before,
        3,
        "one search for each of three filters"
    );

    let mut asked = asked;
    asked["field"] = json!([]);
    asked["sort"] = json!("newest");
    let ways = ways_out(&test.server, &jane.person, search(asked)).await.unwrap();
    let way = |without, jobs, more| WayOut { without, jobs, more };
    assert_eq!(
        ways,
        [way(Filter::Workplace, 4, true), way(Filter::PayFrom, 1, false)],
        "the most first, and pay is asked for in two ways, so there can be more"
    );
    assert_eq!(
        json!(ways[0]),
        json!({ "without": "workplace", "jobs": 4, "more": true })
    );
}

#[tokio::test]
async fn a_way_out_lets_go_of_what_is_in_use_and_counts_against_the_same_limits() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let sales = with(many(60, "Nurse"), |job| {
        job.role_family = Some(RoleFamily::Sales);
        job.posted_at = ago(TimeDelta::days(20));
    });
    jane.has_jobs(sales);
    let ways = async |asked: Value| ways_out(&test.server, &jane.person, search(asked)).await;
    // Every level is no filter, and the days are one until they go back as far as there are jobs.
    let all_levels = json!({ "title": ["Nurse"], "level": ["internship", "entry", "mid", "senior"] });
    let days = WayOut {
        without: Filter::PostedWithinDays,
        jobs: 50,
        more: true,
    };
    assert_eq!(ways(all_levels.clone()).await.unwrap(), [days]);
    assert_eq!(jane.searches().len(), 1);
    // Remote alone is a filter too, and it is let go of whole.
    let remote = json!({ "title": ["Nurse"], "remote": true, "postedWithinDays": 30 });
    let ways_of_remote = ways(remote).await.unwrap();
    assert_eq!(ways_of_remote[0].without, Filter::Workplace);
    assert_eq!(jane.searches().last().unwrap().workplace_type, None);
    assert_eq!(
        ways(json!({ "title": ["Nurse"], "postedWithinDays": 30 }))
            .await
            .unwrap(),
        []
    );

    // One that got no answer is left out, and when none did the person hears why.
    let two =
        json!({ "title": ["Nurse"], "field": ["data"], "workplace": [Workplace::Remote], "postedWithinDays": 30 });
    test.run("TRUNCATE catalog").await;
    jane.service.next(Call::SearchJobs, [Mishap::LostBefore]);
    assert_eq!(ways(two.clone()).await.unwrap(), []);
    test.run("TRUNCATE catalog").await;
    count_times(&test.server.db, Limit::Search, jane.person.id, 27)
        .await
        .unwrap();
    let refused = crate::told("ways_out", ways(two).await).unwrap_err();
    assert_eq!(status_and_code(&refused), (429, "rate_limited"));
}
