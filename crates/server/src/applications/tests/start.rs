use base64::prelude::{BASE64_STANDARD, Engine};
use contract::{
    ApplicationList, ApplicationStatus, ApplicationsLeft, DetailsPatch, File, MissingPart, ProfilePatch, PublicApi,
    WorkAuthorization,
};
use resume::samples::nurse;
use serde_json::json;
use store::testing::heard;

use super::*;
use crate::service::CandidateLinks;
use crate::service::twin::invented_form;
use crate::testing::{invented_resume, pdf_saying};

fn encoded(bytes: &[u8]) -> Option<String> {
    Some(BASE64_STANDARD.encode(bytes))
}

impl Site {
    /// Uses up their free applications but for so many.
    async fn leave(&self, of: &SignedIn, left: i64) {
        let spent = sqlx::query("UPDATE people SET spent = $2 WHERE id = $1").bind(of.person.id);
        spent.bind(25 - left).execute(&self.server.db).await.unwrap();
    }
}

#[tokio::test]
async fn an_application_says_who_applies_with_what_and_that_the_person_reads_the_form_first() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let may_work = |country: &str, authorized: bool| WorkAuthorization {
        country: country.into(),
        authorized,
        needs_sponsorship: !authorized,
    };
    let details = DetailsPatch {
        street: Some(Some("1200 S Example Ave, Apt 4".into())),
        city: Some(Some("Chicago".into())),
        linkedin: Some(Some("https://linkedin.com/in/jane-doe-example".into())),
        work_authorizations: Some(vec![may_work("DE", false), may_work("US", true)]),
        ..Default::default()
    };
    let patch = ProfilePatch {
        details: Some(details),
        search: None,
    };
    jane.api.update_profile(patch).await.unwrap();
    let result = jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    let [
        Applied::Started {
            listing_id,
            job_url,
            application,
            ..
        },
    ] = &result.results[..]
    else {
        panic!("{result:?}")
    };
    assert_eq!((listing_id, job_url), (&Some("job_austin".into()), &None));
    assert_eq!(
        (
            application.status,
            application.title.as_deref(),
            application.company.as_deref()
        ),
        (
            ApplicationStatus::Sending,
            Some("Backend Engineer"),
            Some("Harborlight")
        )
    );
    assert_eq!((application.review, application.charged), (true, None));
    let left = ApplicationsLeft {
        free: 24,
        paid: 0,
        total: 24,
    };
    assert_eq!(result.applications_left, left);
    let sent = sent_by(&jane);
    let [(body, ids)] = &sent[..] else {
        panic!("one was sent")
    };
    let expected = json!({
        "listingId": "job_austin",
        "reviewBeforeSubmit": true,
        "candidate": {
            "firstName": "Jane",
            "lastName": "Doe",
            "email": "jane@inbox.example.com",
            "phone": "+1 312 555 0123",
            "country": "US",
            "postalCode": "60616",
            "streetAddress": "1200 S Example Ave, Apt 4",
            "city": "Chicago",
            "links": { "linkedin": "https://linkedin.com/in/jane-doe-example" },
            "workAuthorizations": [
                { "country": "US", "authorized": true, "needsSponsorship": false },
                { "country": "DE", "authorized": false, "needsSponsorship": true },
            ],
            "resumeBase64": encoded(&invented_resume().bytes),
        },
    });
    assert_eq!(serde_json::to_value(body).unwrap(), expected);
    assert_eq!(ids.request_id.to_string(), application.application_id.as_str());
    let request: Vec<u8> = test.one("SELECT request FROM applications").await;
    assert!(!request.windows(4).any(|part| part == b"Jane"));
}

#[tokio::test]
async fn the_address_companies_write_to_is_made_once_with_the_first_application() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    assert_eq!(jane.api.profile().await.unwrap().mail.address, None);
    jane.service.next(Call::CreateInbox, [Mishap::LostAfter]);
    let first = jane.api.apply(yes_to(listings(&["job_austin"]))).await;
    assert_eq!(code(first), (503, "unavailable".into()));
    assert_eq!((test.left(&jane).await, test.rows(&jane).await.len()), (25, 0));
    jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    jane.api.apply(yes_to(listings(&["job_berlin"]))).await.unwrap();
    let made = Asked::CreateInbox("Jane".into(), "Doe".into());
    assert_eq!(jane.service.made(Call::CreateInbox), [made.clone(), made]);
    let address = jane.api.profile().await.unwrap().mail.address;
    assert_eq!(address.as_deref(), Some("jane@inbox.example.com"));
}

#[tokio::test]
async fn without_review_the_form_goes_out_as_it_was_filled_in_and_only_when_the_person_asked_for_that() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    for (listing, review, sent) in [
        ("job_austin", Some(false), false),
        ("job_berlin", Some(true), true),
        ("job_remote", None, true),
    ] {
        let input = ApplyInput {
            review,
            ..yes_to(listings(&[listing]))
        };
        let result = jane.api.apply(input).await.unwrap();
        assert_eq!(applications(&result)[0].unwrap().review, sent);
        assert_eq!(sent_by(&jane).pop().unwrap().0.review_before_submit, sent, "{listing}");
    }
}

#[tokio::test]
async fn an_answer_that_was_lost_never_means_a_second_application() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let call = yes_to(listings(&["job_austin", "job_berlin"]));
    jane.service.next(Call::Apply, [Mishap::LostAfter, Mishap::LostBefore]);
    let first = jane.api.apply(call.clone()).await.unwrap();
    let of = |result: &ApplyResult| -> Vec<_> {
        let all = applications(result).into_iter().flatten();
        all.map(|one| (one.application_id.clone(), one.status)).collect()
    };
    assert!(
        of(&first)
            .iter()
            .all(|(_, status)| *status == ApplicationStatus::Sending),
        "{first:?}"
    );
    let again = jane.api.apply(call).await.unwrap();
    assert_eq!((became(&again), of(&again)), (vec!["ok", "ok"], of(&first)));
    assert_eq!(test.column(&jane, "state").await, ["accepted", "accepted"]);
    let ids = test.column(&jane, "sent_id").await;
    assert_ne!(ids[0], ids[1]);
    assert_eq!(test.left(&jane).await, 23);
    // The repeat was the same call: the same key, id and body. The jobs go out at once, so either can be the first.
    let sent = sent_by(&jane);
    let (first, later) = sent.split_first().unwrap();
    let same: Vec<_> = later.iter().filter(|(body, _)| body.job == first.0.job).collect();
    assert_eq!((later.len(), same), (2, vec![first]));
}

#[tokio::test]
async fn a_repeat_that_overtakes_the_first_call_hears_the_same_about_every_job() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.cannot_be_reviewed("job_remote");
    jane.service.cannot_be_reviewed("job_data");
    let call = yes_to(listings(&["job_austin", "job_remote", "job_berlin", "job_data"]));
    let (answers, mishaps): (Vec<_>, Vec<_>) = (0..4).map(|_| slow()).unzip();
    jane.service.next(Call::Apply, mishaps);
    let late = async {
        // The first four are with the service. What the repeat sends meanwhile overtakes them.
        while sent_by(&jane).len() < 5 {
            tokio::task::yield_now().await;
        }
        drop(answers);
    };
    let (one, other, ()) = tokio::join!(jane.api.apply(call.clone()), jane.api.apply(call), late);
    for result in [one.unwrap(), other.unwrap()] {
        assert_eq!(became(&result), ["ok", "not_reviewable", "ok", "not_reviewable"]);
    }
    let states = test.column(&jane, "state").await;
    assert_eq!(states.iter().filter(|state| *state == "accepted").count(), 2);
    assert_eq!(test.left(&jane).await, 23);
}

#[tokio::test]
async fn the_same_call_twice_at_the_same_moment_begins_each_job_once() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.cannot_be_reviewed("job_remote");
    let call = yes_to(listings(&["job_austin", "job_remote", "job_berlin"]));
    test.make_address(&jane).await;
    let calls = (0..3).map(|_| jane.api.apply(call.clone())).collect();
    for result in test.meet(&jane, calls).await {
        assert_eq!(became(&result.unwrap()), ["ok", "not_reviewable", "ok"]);
    }
    assert_eq!(test.left(&jane).await, 23);
}

async fn new_resume(of: &SignedIn) {
    let file = File {
        bytes: pdf_saying(&["Jane Doe, the day after"; 10]),
        file_name: "new.pdf".into(),
    };
    of.api.put_resume(file).await.unwrap();
}

impl Site {
    /// So that nothing but the balance is left to wait for.
    async fn make_address(&self, of: &SignedIn) {
        let profile = of.api.profile().await.unwrap();
        crate::mail::address_for(&self.server, &of.person, &profile)
            .await
            .unwrap();
    }
}

/// The first call writes the job down after the repeat looked, is refused, and clears it away. Nothing was applied to.
#[tokio::test]
async fn what_the_same_call_began_and_lost_is_begun_anew_and_not_called_applied_to() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    test.make_address(&jane).await;
    let call = yes_to(listings(&["job_austin"]));
    let (found, mishap) = slow();
    jane.service.next(Call::Job, [mishap]);
    let mut gate = test.server.db.begin().await.unwrap();
    let lock = sqlx::query("LOCK TABLE rate_limits IN ACCESS EXCLUSIVE MODE");
    lock.execute(&mut gate).await.unwrap();
    let first_call = async {
        test.wait_until(1).await;
        let begins =
            "INSERT INTO applications (person_id, request_id, job_key, listing_id, review, request, resume_file_name)
                      VALUES ($1, $2::uuid, 'listing:job_austin', 'job_austin', true, '', '')";
        let begins = sqlx::query(begins).bind(jane.person.id).bind(call.request_id.as_str());
        begins.execute(&test.server.db).await.unwrap();
        gate.commit().await.unwrap();
        while jane.service.made(Call::Job).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        test.change(&jane, "DELETE FROM applications WHERE person_id = $1")
            .await;
        found.send(()).unwrap();
    };
    let both = async { tokio::join!(jane.api.apply(call.clone()), first_call) };
    let (repeat, ()) = tokio::time::timeout(Duration::from_secs(20), both).await.unwrap();
    assert_eq!((became(&repeat.unwrap()), sent_by(&jane).len()), (vec!["ok"], 1));
}

#[tokio::test]
async fn a_job_refused_only_when_the_call_is_repeated_is_not_called_on_the_way() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.cannot_be_reviewed("job_remote");
    jane.service.next(Call::Apply, [Mishap::LostBefore]);
    let call = yes_to(listings(&["job_remote"]));
    let first = jane.api.apply(call.clone()).await.unwrap();
    assert_eq!(applications(&first)[0].unwrap().status, ApplicationStatus::Sending);
    for _ in 0..2 {
        assert_eq!(became(&jane.api.apply(call.clone()).await.unwrap()), ["not_reviewable"]);
        assert_eq!(test.left(&jane).await, 25);
    }
}

#[tokio::test]
async fn a_call_that_broke_off_is_finished_by_the_schedule() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.next(Call::Apply, [refused(503, "application_busy")]);
    jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    let states = async || (test.column(&jane, "state").await, test.column(&jane, "reads").await);
    assert_eq!(states().await, (vec![json!("accepting")], vec![json!(1)]));
    let minute = async || crate::every_minute(&test.server).await.unwrap();
    assert_eq!((minute().await, states().await.0), (0, vec![json!("accepting")])); // it is not time yet
    test.all_due(&jane).await;
    assert_eq!(minute().await, 1);
    assert_eq!(states().await, (vec![json!("accepted")], vec![json!(0)]));
}

impl Site {
    /// They press the button, and close the page as soon as the application is with the service. Its answer comes when
    /// what is returned here is dropped.
    async fn apply_and_leave(&self, jane: &SignedIn) -> tokio::sync::oneshot::Sender<()> {
        let (answer, mishap) = slow();
        jane.service.next(Call::Apply, [mishap]);
        let asked = jane.api.apply(yes_to(listings(&["job_austin"])));
        let arrived = async {
            while sent_by(jane).is_empty() {
                tokio::task::yield_now().await;
            }
        };
        tokio::select! {
            _ = asked => panic!("there is no answer yet"),
            () = arrived => answer,
        }
    }
}

#[tokio::test]
async fn what_was_begun_goes_on_when_whoever_asked_has_gone() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    drop(test.apply_and_leave(&jane).await);
    test.later.idle().await;
    assert_eq!(test.column(&jane, "state").await, ["accepted"]);
}

#[tokio::test]
async fn what_breaks_when_nobody_waits_for_it_any_more_is_in_the_log() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let answer = test.apply_and_leave(&jane).await;
    test.run("ALTER TABLE applications RENAME TO elsewhere").await;
    heard();
    drop(answer);
    test.later.idle().await;
    let [line] = &heard()[..] else { panic!("one line") };
    is_like(line, json!({ "event": "answer_not_heard", "code": "42P01" }));
}

/// Their yes was given and may have arrived, so it stays counted. Nothing of it comes back once the answer is there.
#[tokio::test]
async fn an_application_on_its_way_does_not_bring_back_what_its_person_erased() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let (answer, mishap) = slow();
    jane.service.next(Call::Apply, [mishap]);
    let erase = async {
        while sent_by(&jane).is_empty() {
            tokio::task::yield_now().await;
        }
        assert!(!jane.api.delete_data().await.unwrap().done);
        answer.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(jane.api.apply(yes_to(listings(&["job_austin"]))), erase);
    assert_eq!(code(result), (409, "profile_incomplete".into()));
    assert_eq!((test.rows(&jane).await.len(), sent_by(&jane).len()), (0, 1));
    assert_eq!(test.left(&jane).await, 24);
    assert_eq!(test.one::<i64>("SELECT count(*) FROM resume_versions").await, 0);
}

#[tokio::test]
async fn one_job_two_devices_at_the_same_moment_one_application() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    test.make_address(&jane).await;
    let there = test.on_another_device(jane.person.id).await;
    let calls = [&jane, &there].map(|device| device.api.apply(yes_to(listings(&["job_austin"]))));
    let results = test.meet(&jane, calls.into()).await;
    let mut results: Vec<_> = results.into_iter().map(Result::unwrap).collect();
    results.sort_by_key(|result| became(result)[0] == "ok");
    let [refused, begun] = &results[..] else { panic!("two") };
    assert_eq!((became(refused), became(begun)), (vec!["already_applied"], vec!["ok"]));
    let id = |result| applications(result)[0].unwrap().application_id.clone();
    assert_eq!(id(refused), id(begun));
    assert_eq!((test.rows(&jane).await.len(), sent_by(&jane).len()), (1, 1));
    assert_eq!(test.left(&jane).await, 24);
}

/// An AI names the same job in both ways, or two devices do at the same moment.
#[tokio::test]
async fn one_job_named_by_listing_and_by_address_is_sent_once() {
    let test = Site::new().await;
    let by_address = || address("https://jobs.example.com/job_austin");
    for address_first in [false, true] {
        let jane = test.ready(JANE).await;
        let mut both = listings(&["job_austin"]);
        both.insert(usize::from(!address_first), by_address());
        let result = jane.api.apply(yes_to(both)).await.unwrap();
        assert_eq!(became(&result), ["ok", "already_applied"]);
        let [Some(begun), Some(standing)] = &applications(&result)[..] else {
            panic!("{result:?}")
        };
        assert_eq!(begun.application_id, standing.application_id);
        assert_eq!((sent_by(&jane).len(), test.left(&jane).await), (1, 24));

        let there = test.ready(JANE).await;
        test.make_address(&there).await;
        let calls = [listings(&["job_austin"]), vec![by_address()]].map(|jobs| there.api.apply(yes_to(jobs)));
        let results = test.meet(&there, calls.into()).await;
        let mut results: Vec<_> = results
            .iter()
            .map(|result| became(result.as_ref().unwrap())[0])
            .collect();
        results.sort_unstable();
        assert_eq!(results, ["already_applied", "ok"]);
        assert_eq!((sent_by(&there).len(), test.left(&there).await), (1, 24));
    }
}

#[tokio::test]
async fn a_job_applied_to_before_is_not_sent_again_by_listing_or_by_address() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let url = "https://jobs.example.com/job_austin";
    let first = jane.api.apply(yes_to(vec![address(url)])).await.unwrap();
    let [
        Applied::Started {
            listing_id,
            job_url,
            application,
            ..
        },
    ] = &first.results[..]
    else {
        panic!("{first:?}")
    };
    assert_eq!((listing_id, job_url.as_deref()), (&None, Some(url)));
    assert_eq!(
        (&application.listing_id, application.title.as_deref()),
        (&Some("job_austin".into()), Some("Backend Engineer"))
    );
    let again = jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    assert_eq!(became(&again), ["already_applied"]);
    assert_eq!(
        applications(&again)[0].unwrap().application_id,
        application.application_id
    );
    jane.api.apply(yes_to(listings(&["job_berlin"]))).await.unwrap();
    let there = address("https://jobs.example.com/job_berlin");
    assert_eq!(
        became(&jane.api.apply(yes_to(vec![there])).await.unwrap()),
        ["already_applied"]
    );
    assert_eq!(sent_by(&jane).len(), 2);
}

#[tokio::test]
async fn each_job_that_cannot_be_applied_to_says_why_and_the_others_go() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.close("job_berlin");
    jane.service.cannot_be_reviewed("job_remote");
    let ids = [
        "job_berlin",
        "job_closed_door",
        "job_remote",
        "job_nowhere",
        "job_austin",
        "job_austin",
    ];
    let result = jane.api.apply(yes_to(listings(&ids))).await.unwrap();
    let why = [
        "job_closed",
        "not_supported",
        "not_reviewable",
        "job_closed",
        "ok",
        "ok",
    ];
    assert_eq!(became(&result), why);
    assert_eq!(test.rows(&jane).await.len(), 1); // what was refused right away is in no list
    assert_eq!(test.left(&jane).await, 24);
    let without = ApplyInput {
        review: Some(false),
        ..yes_to(listings(&["job_remote"]))
    };
    assert_eq!(became(&jane.api.apply(without).await.unwrap()), ["ok"]);
}

#[tokio::test]
async fn a_job_nobody_can_say_anything_about_is_not_begun() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.next(Call::Job, [Mishap::LostBefore]);
    let result = jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    assert_eq!((became(&result), sent_by(&jane)), (vec!["try_later"], vec![]));
    assert_eq!((test.left(&jane).await, test.rows(&jane).await.len()), (25, 0));
}

#[tokio::test]
async fn when_the_applications_run_out_the_first_jobs_go_and_with_none_left_nothing_begins() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    test.leave(&jane, 2).await;
    let ids = ["job_nowhere", "job_austin", "job_berlin", "job_remote", "job_data"];
    let result = jane.api.apply(yes_to(listings(&ids))).await.unwrap();
    let none = "no_applications_left";
    assert_eq!(became(&result), ["job_closed", "ok", "ok", none, none]);
    let left = result.applications_left;
    assert_eq!((left.free, left.paid, left.total), (0, 0, 0));
    assert_eq!(test.rows(&jane).await.len(), 2);
    let last = jane.api.apply(yes_to(listings(&["job_data"]))).await;
    assert_eq!(code(last), (402, none.into()));
    assert_eq!(sent_by(&jane).len(), 2);
}

#[tokio::test]
async fn one_person_applies_to_50_jobs_in_a_minute_and_200_in_a_day_refused_ones_too() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let john = test.ready("john.roe@example.com").await;
    let invented = || {
        (0..25)
            .map(|_| address(&format!("https://example.com/{}", Uuid::new_v4())))
            .collect()
    };
    jane.service
        .next(Call::Apply, (0..50).map(|_| refused(422, "unsupported_ats")));
    for _ in 0..2 {
        assert_eq!(
            became(&jane.api.apply(yes_to(invented())).await.unwrap()),
            ["not_supported"; 25]
        );
    }
    assert_eq!(test.left(&jane).await, 25);
    let austin = || yes_to(listings(&["job_austin"]));
    let over = jane.api.apply(austin()).await.unwrap_err();
    assert_eq!((over.status, over.code.as_str()), (429, "rate_limited"));
    let words = "You applied to many jobs in a short time. Try again in ";
    assert!(
        over.message.starts_with(words) && over.message.ends_with(" seconds."),
        "{}",
        over.message
    );
    assert_eq!(sent_by(&jane).len(), 50);
    assert_eq!(became(&john.api.apply(austin()).await.unwrap()), ["ok"]);
    test.run("DELETE FROM rate_limits WHERE key LIKE 'jobs_sent:%'").await; // a minute later
    let call = austin();
    assert_eq!(became(&jane.api.apply(call.clone()).await.unwrap()), ["ok"]);
    test.run("UPDATE rate_limits SET count = 200 WHERE key LIKE 'jobs_sent_today:%'")
        .await;
    assert_eq!(code(jane.api.apply(yes_to(listings(&["job_data"]))).await).0, 429);
    // The same call again sends nothing.
    assert_eq!(became(&jane.api.apply(call).await.unwrap()), ["ok"]);
}

#[tokio::test]
async fn a_job_that_could_not_be_looked_up_because_everyone_read_too_many_goes_all_the_same() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.next(Call::Job, [refused(429, "rate_limited")]);
    let result = jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    // Read again once it was accepted.
    assert_eq!(
        applications(&result)[0].unwrap().title.as_deref(),
        Some("Backend Engineer")
    );
    test.run("UPDATE rate_limits SET count = 40 WHERE key LIKE 'job:%'")
        .await;
    let result = jane.api.apply(yes_to(listings(&["job_berlin"]))).await.unwrap();
    assert_eq!(
        (became(&result), &applications(&result)[0].unwrap().title),
        (vec!["ok"], &None)
    );
}

#[tokio::test]
async fn calls_at_the_same_moment_with_one_application_left_send_one() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    test.make_address(&jane).await;
    test.leave(&jane, 1).await;
    let calls = ["job_austin", "job_berlin", "job_remote"].map(|job| jane.api.apply(yes_to(listings(&[job]))));
    let results = test.meet(&jane, calls.into()).await;
    let (sent, refused): (Vec<_>, Vec<_>) = results.into_iter().partition(Result::is_ok);
    assert_eq!((sent.len(), refused.len()), (1, 2));
    for none in refused {
        assert_eq!(code(none), (402, "no_applications_left".into()));
    }
    assert_eq!((sent_by(&jane).len(), test.left(&jane).await), (1, 0));
}

#[tokio::test]
async fn a_pack_goes_on_where_the_free_ones_end() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    test.leave(&jane, 1).await;
    test.run(
        "INSERT INTO purchases (person_id, applications, amount_cents, status) SELECT id, 100, 600, 'paid' FROM people",
    )
    .await;
    let jobs = listings(&["job_austin", "job_berlin", "job_remote"]);
    let left = jane.api.apply(yes_to(jobs)).await.unwrap().applications_left;
    assert_eq!((left.free, left.paid, left.total), (0, 98, 98));
}

#[tokio::test]
async fn trouble_with_our_own_account_takes_nothing_signs_nobody_out_and_is_told_as_ours() {
    let test = Site::new().await;
    for (status, code) in [
        (401, "invalid_api_key"),
        (402, "credit_required"),
        (402, "out_of_credits"),
        (403, "forbidden"),
        (429, "jobs_quota_exceeded"),
    ] {
        let jane = test.ready(JANE).await;
        jane.service
            .next(Call::Apply, [refused(status, code), refused(status, code)]);
        let result = jane
            .api
            .apply(yes_to(listings(&["job_austin", "job_berlin"])))
            .await
            .unwrap();
        for one in &result.results {
            let Applied::NotStarted {
                code,
                message,
                application,
                ..
            } = one
            else {
                panic!("{one:?}")
            };
            assert_eq!(
                (code.as_str(), message.as_str(), application),
                ("try_later", "AIHawk cannot do this right now. Try again later.", &None)
            );
        }
        assert_eq!(
            (result.applications_left.total, test.rows(&jane).await.len()),
            (25, 0),
            "{code}"
        );
        assert!(test.server.signed_in(&jane.api_key).await.unwrap().is_some());
    }
}

#[tokio::test]
async fn after_an_answer_that_was_lost_trouble_with_our_account_says_nothing_about_the_application() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service
        .next(Call::Apply, [Mishap::LostAfter, refused(402, "credit_required")]);
    jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    for state in ["accepting", "accepted"] {
        test.all_due(&jane).await;
        test.refresh().await;
        assert_eq!(test.column(&jane, "state").await, [state]);
        assert_eq!(test.left(&jane).await, 24);
    }
}

/// Both hold the same application in their hands. The one that comes second hears that our account is empty, and the
/// first one's answer is still out: it may have been taken, and it was.
#[tokio::test]
async fn while_the_first_is_still_on_its_way_nobody_else_can_give_it_back() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let (answer, first) = slow();
    jane.service.next(Call::Apply, [first, refused(402, "out_of_credits")]);
    let call = yes_to(listings(&["job_austin"]));
    let repeat = async {
        while sent_by(&jane).is_empty() {
            tokio::task::yield_now().await;
        }
        let second = jane.api.apply(call.clone()).await.unwrap();
        assert_eq!((became(&second), test.left(&jane).await), (vec!["ok"], 24));
        answer.send(()).unwrap();
    };
    let (first, ()) = tokio::join!(jane.api.apply(call.clone()), repeat);
    assert_eq!(became(&first.unwrap()), ["ok"]);
    assert_eq!((sent_by(&jane).len(), test.left(&jane).await), (2, 24));
    assert_eq!(test.column(&jane, "state").await, ["accepted"]);
}

/// The first one hears that our account is empty while the second one's answer is still out: that one was taken.
#[tokio::test]
async fn trouble_with_our_account_gives_nothing_back_while_the_same_is_sent_once_more() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let ((told, refused), (taken, second)) = (oneshot::channel(), slow());
    let late = Mishap::RefusedLate(refusal(402, "credit_required"), refused);
    jane.service.next(Call::Apply, [late, second]);
    let call = yes_to(listings(&["job_austin"]));
    let first = async {
        let first = jane.api.apply(call.clone()).await;
        taken.send(()).unwrap();
        first
    };
    let repeat = async {
        until(|| sent_by(&jane).len() == 1).await;
        jane.api.apply(call.clone()).await
    };
    let answers = async {
        until(|| sent_by(&jane).len() == 2).await;
        told.send(()).unwrap();
    };
    let (first, second, ()) = tokio::join!(first, repeat, answers);
    assert_eq!(
        (became(&first.unwrap()), became(&second.unwrap())),
        (vec!["ok"], vec!["ok"])
    );
    assert_eq!(test.column(&jane, "state").await, ["accepted"]);
    assert_eq!(test.left(&jane).await, 24);
}

/// Two sent the same, and both write down what they heard at the same moment. The first word counts, and nothing is taken
/// or given back twice.
#[tokio::test]
async fn of_two_answers_to_the_same_application_the_first_counts() {
    let test = Site::new().await;
    for accepted_first in [true, false] {
        let jane = test.ready(JANE).await;
        jane.service.next(Call::Apply, [Mishap::LostBefore]);
        let call = yes_to(listings(&["job_austin"]));
        jane.api.apply(call.clone()).await.unwrap();
        let mut answers = [slow().1, refused(410, "job_closed")]; // nobody holds up the first
        if !accepted_first {
            answers.reverse();
        }
        jane.service.next(Call::Apply, answers);
        let mut gate = test.server.db.begin().await.unwrap();
        hold_person(&mut gate, jane.person.id).await.unwrap();
        let second = async {
            test.wait_until(1).await;
            let open = async {
                test.wait_until(2).await;
                gate.commit().await.unwrap();
            };
            tokio::join!(jane.api.apply(call.clone()), open).0
        };
        let (first, second) = tokio::join!(jane.api.apply(call.clone()), second);
        let (came, state, left) = match accepted_first {
            true => ("ok", "accepted", 24),
            false => ("job_closed", "refused", 25),
        };
        assert_eq!(
            (became(&first.unwrap()), became(&second.unwrap())),
            (vec![came], vec![came])
        );
        assert_eq!(
            (test.column(&jane, "state").await, test.left(&jane).await),
            (vec![json!(state)], left)
        );
    }
}

/// The first four stop the batch. At that moment the same call, made again, has just begun to send the fifth.
#[tokio::test]
async fn what_somebody_else_is_sending_is_not_cleared_away_with_the_rest_of_the_batch() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let another_sends_it = "CREATE FUNCTION sends_it() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN UPDATE applications SET reads = 1 WHERE listing_id = 'job_old'; RETURN NULL; END $$;
       CREATE TRIGGER sends_it AFTER UPDATE ON applications FOR EACH ROW WHEN (NEW.state = 'refused')
         EXECUTE FUNCTION sends_it()";
    test.run(another_sends_it).await;
    jane.service
        .next(Call::Apply, (0..4).map(|_| refused(403, "forbidden")));
    let ids = ["job_austin", "job_berlin", "job_remote", "job_data", "job_old"];
    let result = jane.api.apply(yes_to(listings(&ids))).await.unwrap();
    let ours = "try_later";
    assert_eq!(became(&result), [ours, ours, ours, ours, "ok"]);
    assert!(
        sent_by(&jane)
            .iter()
            .all(|(body, _)| body.job != listings(&["job_old"])[0])
    );
    assert_eq!((test.rows(&jane).await.len(), test.left(&jane).await), (1, 24));
}

#[tokio::test]
async fn a_key_that_was_used_for_something_else_says_that_the_first_call_arrived() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service
        .next(Call::Apply, [Mishap::LostAfter, refused(409, "idempotency_conflict")]);
    jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    test.all_due(&jane).await;
    test.refresh().await;
    assert_eq!(
        (test.column(&jane, "state").await, test.left(&jane).await),
        (vec![json!("accepting")], 24)
    );
    assert_eq!(
        became(&jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap()),
        ["already_applied"]
    );
}

#[tokio::test]
async fn a_refusal_about_the_person_stops_the_batch_and_gives_back_what_was_never_sent_too() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service
        .next(Call::Apply, (0..4).map(|_| refused(422, "invalid_resume")));
    let ids = ["job_austin", "job_berlin", "job_remote", "job_data", "job_old"];
    let result = jane.api.apply(yes_to(listings(&ids))).await.unwrap();
    assert_eq!(became(&result), ["refused"; 5]);
    // Four go out at once, or fewer when the first is refused before the others are on their way.
    assert!((1..=4).contains(&sent_by(&jane).len()));
    assert_eq!((test.rows(&jane).await.len(), test.left(&jane).await), (0, 25));
}

#[tokio::test]
async fn an_incomplete_profile_is_refused_before_anything_is_sent() {
    let test = Site::new().await;
    let nobody = test.signed_in(JANE).await;
    let refusal = nobody.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap_err();
    assert_eq!((refusal.status, refusal.code.as_str()), (409, "profile_incomplete"));
    assert_eq!(refusal.message, "Before you apply, add your resume and your details.");
    assert_eq!(refusal.extra.missing, [MissingPart::Resume, MissingPart::Details]);
    assert_eq!(nobody.service.made(Call::Apply), []);
}

#[tokio::test]
async fn refused_only_after_the_person_left_it_stays_in_the_list_says_why_and_the_job_is_free_again() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service
        .next(Call::Apply, [Mishap::LostBefore, refused(422, "site_paused")]);
    jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    test.all_due(&jane).await;
    heard();
    test.refresh().await;
    let [line] = &heard()[..] else { panic!("one line") };
    is_like(
        line,
        json!({ "event": "application_refused_later", "person": jane.person.id, "code": "try_later" }),
    );
    let listed = jane
        .api
        .applications(ApplicationList::default())
        .await
        .unwrap()
        .applications;
    let [refused] = &listed[..] else { panic!("one") };
    let failure = refused.failure.as_ref().unwrap();
    assert_eq!(
        (refused.status, refused.charged),
        (ApplicationStatus::Failed, Some(false))
    );
    assert_eq!((failure.reason.as_str(), failure.can_retry), ("site_paused", true));
    assert_eq!(test.left(&jane).await, 25);
    assert_eq!(test.refresh().await, 0);
    assert_eq!(
        became(&jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap()),
        ["ok"]
    );
}

#[tokio::test]
async fn the_resume_that_was_sent_is_the_one_of_that_day_and_no_copy_stays_once_it_is_taken() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.next(Call::Apply, [Mishap::LostBefore]);
    jane.api.apply(yes_to(listings(&["job_austin"]))).await.unwrap();
    new_resume(&jane).await;
    let kept = "SELECT string_agg(file_name, ' ' ORDER BY file_name) FROM resume_versions";
    assert_eq!(test.one::<String>(kept).await, "Jane-Doe.pdf new.pdf");
    test.all_due(&jane).await;
    test.refresh().await;
    let sent = sent_by(&jane);
    let [(body, _)] = &sent[..] else { panic!("one arrived") };
    assert_eq!(body.candidate.resume_base64, encoded(&invented_resume().bytes));
    assert_eq!(test.one::<String>(kept).await, "new.pdf");
}

/// They put in another resume at the moment an application begins.
#[tokio::test]
async fn what_a_resume_says_in_fields_never_goes_with_the_file_of_another_one() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let look = json!({ "template": "modern", "paper": "letter", "language": "en" });
    let draft = given(json!({ "document": nurse(), "look": look }));
    jane.api.resumes().save_draft(draft).await.unwrap();
    jane.api.resumes().use_draft().await.unwrap();
    test.make_address(&jane).await;
    let mut gate = test.server.db.begin().await.unwrap();
    hold_person(&mut gate, jane.person.id).await.unwrap();
    let apply = async {
        test.wait_until(1).await; // whoever waits first comes first
        let open = async {
            test.wait_until(2).await;
            gate.commit().await.unwrap();
        };
        tokio::join!(jane.api.apply(yes_to(listings(&["job_austin"]))), open).0
    };
    let ((), applied) = tokio::join!(new_resume(&jane), apply);
    assert_eq!(became(&applied.unwrap()), ["ok"]);
    let (body, _) = sent_by(&jane).pop().unwrap();
    let new = jane.api.get_resume().await.unwrap();
    assert_eq!(new.file_name, "new.pdf");
    assert_eq!(body.candidate.resume_base64, encoded(&new.bytes));
    assert_eq!((body.candidate.work_history, body.candidate.skills), (None, None));
}

/// They erase everything and begin anew while an application from before is still being looked up.
#[tokio::test]
async fn nothing_they_erased_goes_out_once_they_have_begun_anew() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    test.make_address(&jane).await;
    let (answer, held) = slow();
    jane.service.next(Call::Job, [held]);
    let anew = async {
        until(|| !jane.service.made(Call::Job).is_empty()).await;
        assert!(jane.api.delete_data().await.unwrap().done);
        jane.get_ready().await;
        answer.send(()).unwrap();
    };
    let call = yes_to(listings(&["job_austin"]));
    let (applied, ()) = tokio::join!(jane.api.apply(call.clone()), anew);
    assert_eq!(code(applied), (503, "try_later".into()));
    assert_eq!((sent_by(&jane).len(), test.left(&jane).await), (0, 25));
    assert_eq!(became(&jane.api.apply(call).await.unwrap()), ["ok"]);
}

/// It was accepted between the two looks of another one that wanted to send it too.
#[tokio::test]
async fn whoever_comes_too_late_for_the_file_sends_nothing_and_breaks_nothing() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    jane.service.next(Call::Apply, [Mishap::LostBefore]);
    let call = yes_to(listings(&["job_austin"]));
    jane.api.apply(call.clone()).await.unwrap();
    new_resume(&jane).await;
    let mut gate = test.server.db.begin().await.unwrap();
    let lock = sqlx::query("LOCK TABLE resume_versions IN ACCESS EXCLUSIVE MODE");
    lock.execute(&mut gate).await.unwrap();
    let meanwhile = async {
        test.wait_until(1).await;
        for sql in [
            "UPDATE applications SET state = 'accepted', status = 'QUEUED', sent_id = 'app_1', resume_version_id = NULL",
            "DELETE FROM resume_versions WHERE file_name <> 'new.pdf'",
        ] {
            sqlx::query(sql).execute(&mut gate).await.unwrap();
        }
        gate.commit().await.unwrap();
    };
    let (again, ()) = tokio::join!(jane.api.apply(call), meanwhile);
    assert_eq!((became(&again.unwrap()), sent_by(&jane).len()), (vec!["ok"], 0));
}

#[tokio::test]
async fn an_approved_resume_for_the_job_goes_instead_of_the_usual_one_and_the_review_says_so() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let me = jane.api.resumes();
    let look = json!({ "template": "modern", "paper": "letter", "language": "en" });
    let draft = given(json!({ "document": nurse(), "look": look }));
    me.save_draft(draft).await.unwrap();
    me.use_draft().await.unwrap();
    let mut made_for_it = nurse();
    made_for_it.skills.reverse();
    let austin = "job_austin".into();
    me.propose(&austin, made_for_it.clone()).await.unwrap();
    me.approve_tailored(&austin, made_for_it).await.unwrap();
    let made_for_it = me.render_tailored(&austin).await.unwrap();
    let usual = jane.api.get_resume().await.unwrap();
    for (listing, tailored, bytes) in [("job_austin", true, &made_for_it), ("job_berlin", false, &usual.bytes)] {
        let one = test.applied(&jane, listing).await;
        let (body, _) = sent_by(&jane).pop().unwrap();
        assert!(body.candidate.resume_base64 == encoded(bytes), "{listing}");
        assert!(body.candidate.skills.is_some());
        jane.service.ask_review(&one.sent_id, invented_form());
        let sent_with_it = jane.api.review(&one.id).await.unwrap().sent_with_it;
        assert_eq!(
            (sent_with_it.tailored, sent_with_it.resume_file_name),
            (tailored, usual.file_name.clone())
        );
    }
}

#[tokio::test]
async fn what_the_person_says_of_themselves_goes_before_what_their_resume_says() {
    let test = Site::new().await;
    let jane = test.ready(JANE).await;
    let mut profile = jane.api.profile().await.unwrap();
    profile.details.github = Some("https://github.com/jane-doe-example".into());
    profile.details.website = Some(String::new());
    let link = |of: &str| Some(format!("https://{of}.example.com/from-the-resume"));
    let resume = crate::service::Candidate {
        first_name: "J.".into(),
        skills: Some(vec!["Go".into()]),
        links: Some(CandidateLinks {
            github: link("github"),
            website: link("website"),
            portfolio: link("portfolio"),
            ..Default::default()
        }),
        ..Default::default()
    };
    let filled = super::super::start::filled_in(resume, &profile);
    assert_eq!(
        (filled.first_name.as_str(), filled.skills),
        ("Jane", Some(vec!["Go".into()]))
    );
    let links = CandidateLinks {
        linkedin: profile.details.linkedin.clone(), // from the resume they uploaded
        github: Some("https://github.com/jane-doe-example".into()),
        website: link("website"),
        portfolio: link("portfolio"),
    };
    assert_eq!(filled.links, Some(links));
}
