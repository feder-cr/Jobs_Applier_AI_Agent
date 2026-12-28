//! What the invented site promises in its docs, asked for as a page asks.

use chrono::{DateTime, TimeDelta, Utc};
use contract::*;
use invented::{Invented, Outside, Pretend};
use serde_json::json;
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

/// A clock that moves only when a test says so.
#[derive(Clone)]
struct Clock(Arc<Mutex<DateTime<Utc>>>);

impl Clock {
    fn wait(&self, seconds: i64) {
        *self.0.lock().unwrap() += TimeDelta::seconds(seconds);
    }
}

impl Outside for Clock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }

    fn draw(&self, document: &ResumeDocument, look: &ResumeLook) -> Reply<Vec<u8>> {
        Pretend.draw(document, look)
    }

    fn read(&self, pdf: &[u8]) -> Option<(ResumeDocument, Vec<String>)> {
        Pretend.read(pdf)
    }
}

const BOTH: Offered = Offered {
    chatgpt: true,
    claude: true,
};

fn site(offered: Offered) -> (Invented, Clock) {
    let clock = Clock(Arc::new(Mutex::new("2026-12-20T12:00:00Z".parse().unwrap())));
    (Invented::new(clock.clone(), offered), clock)
}

fn visitor() -> Visitor {
    Visitor {
        ip: "192.0.2.1".into(),
        country: Some("DE".into()),
    }
}

async fn verify(site: &Invented, id: &SignInId, code: &str) -> Reply<SignedIn> {
    let input = json!({ "signInId": id, "code": code, "acceptTerms": true, "device": "A test" });
    site.verify_sign_in(read(input).unwrap(), &visitor()).await
}

async fn sign_in(site: &Invented, email: &str) -> Arc<dyn PersonApi> {
    let started = site.start_sign_in(email, &visitor()).await.unwrap();
    let signed_in = verify(site, &started.sign_in_id, "12345678").await.unwrap();
    site.signed_in(&signed_in.api_key).await.unwrap().unwrap()
}

async fn person(email: &str) -> (Arc<dyn PersonApi>, Clock) {
    let (site, clock) = site(BOTH);
    (sign_in(&site, email).await, clock)
}

fn code<T>(reply: Reply<T>) -> String {
    reply.err().map(|refused| refused.code).unwrap_or_default()
}

fn edits(review: &Review, edits: &[(&str, &str)]) -> ReviewDraftInput {
    let edit = |(field, value): &(&str, &str)| Edit {
        field_id: (*field).into(),
        value: Some(FieldValue::Text((*value).into())),
    };
    ReviewDraftInput {
        review_id: review.review_id.clone(),
        edits: edits.iter().map(edit).collect(),
    }
}

fn apply_to(listings: &[&str]) -> ApplyInput {
    let job = |listing: &&str| WhichJob::Listing {
        listing_id: (*listing).into(),
    };
    ApplyInput {
        request_id: "2f0d6f3a-6c55-4d0e-9b0b-0d9a7f6f6a11".into(),
        review: None,
        jobs: listings.iter().map(job).collect(),
    }
}

#[tokio::test]
async fn a_code_works_once_and_a_wrong_one_costs_a_try() {
    let (site, _) = site(BOTH);
    for email in ["ada", "ada@example", "ada rossi@example.com", "@example.com"] {
        let refused = site.start_sign_in(email, &visitor()).await;
        assert_eq!(code(refused), "invalid_email", "{email}");
    }
    assert_eq!(
        code(site.start_sign_in("many@example.com", &visitor()).await),
        "too_many_codes"
    );
    let started = site.start_sign_in("ada@example.com", &visitor()).await.unwrap();
    assert_eq!(started.sent_to, "a***@example.com");
    let id = started.sign_in_id;
    assert_eq!(code(verify(&site, &id, "00000000").await), "code_expired");
    for left in (0..5).rev() {
        let wrong = verify(&site, &id, "11111111").await.unwrap_err();
        assert_eq!(
            (wrong.code.as_str(), wrong.extra.tries_left),
            ("wrong_code", Some(left))
        );
    }
    assert_eq!(code(verify(&site, &id, "12345678").await), "code_expired");

    let id = site
        .start_sign_in("ada@example.com", &visitor())
        .await
        .unwrap()
        .sign_in_id;
    assert!(verify(&site, &id, "12345678").await.unwrap().created);
    assert_eq!(code(verify(&site, &id, "12345678").await), "code_expired");
    let again = site
        .start_sign_in("ada@example.com", &visitor())
        .await
        .unwrap()
        .sign_in_id;
    assert!(!verify(&site, &again, "12345678").await.unwrap().created);
}

#[tokio::test]
async fn a_browser_stays_signed_in_when_the_program_starts_again() {
    let (before, _) = site(BOTH);
    let id = before
        .start_sign_in("ada@example.com", &visitor())
        .await
        .unwrap()
        .sign_in_id;
    let key = verify(&before, &id, "12345678").await.unwrap().api_key;
    let (after, _) = site(BOTH);
    let ada = after.signed_in(&key).await.unwrap().unwrap();
    assert_eq!(ada.email(), "ada@example.com");
    for other in ["", "ahk_fake_", "ahk_fake_zz", "ahk_fake_ü", "ahk_live_616461"] {
        assert!(after.signed_in(&ApiKey::new(other)).await.unwrap().is_none(), "{other}");
    }
}

#[tokio::test]
async fn everyone_has_what_their_address_says() {
    let (site, clock) = site(BOTH);
    let left = async |email: &str| {
        let account = sign_in(&site, email).await.account().await.unwrap();
        let left = account.applications_left;
        assert_eq!(left.total, left.free + left.paid);
        (left.free, left.paid, account.has_bought, account.packs_on_sale)
    };
    assert_eq!(left("ada@example.com").await, (15, 0, false, true));
    assert_eq!(left("buyer@example.com").await, (0, 212, true, true));
    assert_eq!(left("nopacks@example.com").await, (1, 0, false, false));
    assert_eq!(left("new@example.com").await, (25, 0, false, true));

    let ada = sign_in(&site, "ada@example.com").await;
    let all = ada.applications(ApplicationList::default()).await.unwrap();
    for status in ApplicationStatus::ALL {
        assert!(all.applications.iter().any(|app| app.status == *status), "{status:?}");
    }
    for app in &all.applications {
        let moments = [&app.created_at, &app.updated_at].map(|at| at.utc().unwrap());
        assert!(moments[0] <= moments[1] && moments[1] <= clock.now(), "{app:?}");
        let closes = app.review_expires_at.as_ref().map(|at| at.utc().unwrap() - clock.now());
        assert!(closes.is_none_or(|left| left > TimeDelta::zero() && left <= TimeDelta::days(7)));
    }
    let new = sign_in(&site, "new@example.com").await;
    assert_eq!(
        new.applications(ApplicationList::default()).await.unwrap().applications,
        []
    );
    let refused = new.apply(apply_to(&["lst_001"])).await.unwrap_err();
    assert_eq!(refused.extra.missing, [MissingPart::Resume, MissingPart::Details]);
    assert_eq!(new.ai().status().await.unwrap().computers, []);
}

#[tokio::test]
async fn jobs_are_found_by_what_was_asked_and_two_places_are_not_known() {
    let (ada, _) = person("ada@example.com").await;
    let search = JobSearch {
        place: Some(vec![Typed::new("Atlantis").unwrap(), Typed::new("Hamburg").unwrap()]),
        ..JobSearch::default()
    };
    let page = ada.search_jobs(search).await.unwrap();
    assert_eq!(page.unknown_places, ["Atlantis"]);
    assert_eq!(page.jobs.len(), 5);
    assert!(page.jobs.iter().all(|job| job.locations == ["Hamburg, Germany"]));

    // Without a word, it is the search she saved, one part after the other.
    let mut cursor = None;
    let mut found = vec![];
    loop {
        let search = JobSearch {
            limit: Some(4),
            cursor,
            ..JobSearch::default()
        };
        let page = ada.search_jobs(search).await.unwrap();
        found.extend(page.jobs.into_iter().map(|job| job.title));
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert!(found.len() > 12);
    assert!(
        found
            .iter()
            .all(|title| title.contains("Backend") || title.contains("Platform"))
    );
    assert!(!found.iter().any(|title| title.contains("Junior")));
}

#[tokio::test]
async fn whoever_has_not_signed_in_finds_jobs_and_sees_how_they_fit_the_resume_they_bring() {
    let (site, _) = site(BOTH);
    let look = async |search: serde_json::Value, resume| {
        let search = read(search).unwrap();
        site.look_for_jobs(search, resume, &visitor()).await
    };
    let page = look(json!({}), None).await.unwrap();
    assert!(!page.jobs.is_empty());
    for job in &page.jobs {
        assert_eq!((&job.application, &job.score, &job.fit), (&None, &None, &None));
    }
    let pdf = File {
        bytes: b"%PDF-1.4 a resume".to_vec(),
        file_name: "mine.pdf".into(),
    };
    let word = File {
        bytes: b"PK a Word file".to_vec(),
        ..pdf.clone()
    };
    assert_eq!(code(site.read_resume(word, &visitor()).await), "resume_not_pdf");
    let facts = site.read_resume(pdf, &visitor()).await.unwrap();
    let page = look(json!({ "title": ["backend"] }), Some(facts.clone()))
        .await
        .unwrap();
    assert!(page.jobs.iter().all(|job| job.fit.is_some() && job.score.is_none()));
    let first = &page.jobs[0];
    let open = site
        .look_at_job(&first.listing_id, Some(facts), &visitor())
        .await
        .unwrap();
    assert_eq!((&open.job.fit, open.tailored_resume), (&first.fit, None));
    assert_eq!(code(look(json!({ "title": ["many"] }), None).await), "rate_limited");
    site.noted(FromAJob::SignUpAsked, &visitor()).await.unwrap();
}

#[tokio::test]
async fn an_application_is_prepared_read_and_sent_only_after_a_yes() {
    let (ada, clock) = person("ada@example.com").await;
    let result = ada.apply(apply_to(&["lst_003", "lst_003"])).await.unwrap();
    assert_eq!(result.applications_left.total, 14);
    let [
        Applied::Started { application, .. },
        Applied::Started { application: again, .. },
    ] = &result.results[..]
    else {
        panic!("{result:?}");
    };
    assert_eq!(application.application_id, again.application_id);
    let id = &application.application_id;
    assert_eq!(code(ada.review(id).await), "not_waiting");
    clock.wait(3600);
    let review = ada.review(id).await.unwrap();
    assert_eq!(review.application.question_count, 1);
    let refused = ada.approve(id, edits(&review, &[])).await.unwrap_err();
    assert_eq!(refused.code, "fix_answers");
    assert_eq!(refused.extra.problems[0].at, Place::FieldId("q_notice".into()));
    // However long one waits, nothing goes by itself.
    clock.wait(3600);
    assert_eq!(
        ada.application(id).await.unwrap().application.status,
        ApplicationStatus::NeedsReview
    );
    ada.approve(id, edits(&review, &[("q_notice", "3")])).await.unwrap();
    clock.wait(8);
    let sent = ada.application(id).await.unwrap();
    assert_eq!(sent.application.status, ApplicationStatus::Sent);
    let notice = sent
        .answers
        .iter()
        .find(|answer| answer.label == "What is your notice period?");
    assert_eq!(notice.unwrap().value, "Two months");
    assert!(sent.answers.iter().any(|answer| answer.value == "Ada-Rossi.pdf"));
    assert_eq!(code(ada.approve(id, edits(&review, &[])).await), "not_waiting");
}

/// The texts of what is chosen, by the options.
fn chosen(field: &ReviewField) -> String {
    let options = field.options.iter().flatten();
    let is_chosen = |option: &&Choice| match &field.value {
        Some(FieldValue::Text(value)) => option.value == *value,
        Some(FieldValue::List(values)) => values.contains(&option.value),
        _ => false,
    };
    let labels = options.filter(is_chosen).map(|option| option.label.as_str());
    labels.collect::<Vec<_>>().join(", ")
}

#[tokio::test]
async fn every_form_can_be_filled_in_and_together_they_show_every_kind_of_field() {
    let (ada, _) = person("ada@example.com").await;
    let mut kinds = BTreeSet::new();
    for (id, questions, drafts) in [("app_002_1", 2, 1), ("app_005_1", 3, 0), ("app_007_1", 0, 0)] {
        let review = ada.review(&id.into()).await.unwrap();
        let drafted = review.fields.iter().filter(|field| field.draft.is_some());
        assert_eq!(drafted.count(), drafts, "{id}");
        assert_eq!(review.application.question_count, questions, "{id}");
        let open = review.fields.iter().filter(|field| field.needs_answer).count();
        assert_eq!(open as i64, questions, "{id}");
        for field in &review.fields {
            let (kind, name) = (field.kind.as_str(), &field.field_id);
            let has_choices = matches!(kind, "radio" | "single_select" | "multi_select");
            let is_fixed = matches!(kind, "email" | "display" | "file" | "cover_letter");
            assert_eq!(field.options.is_some(), has_choices, "{name}");
            assert_eq!(field.editable, !is_fixed, "{name}");
            assert_eq!(
                field.file_name.is_some(),
                matches!(kind, "file" | "cover_letter"),
                "{name}"
            );
            assert_eq!(field.removable, kind == "cover_letter", "{name}");
            assert_eq!(field.shown.clone().unwrap_or_default(), chosen(field), "{name}");
            let is_empty = field.value.is_none() && field.file_name.is_none();
            assert_eq!(field.needs_answer, field.required && is_empty, "{name}");
            kinds.insert(kind.to_owned());
        }
    }
    let all = "checkbox cover_letter date display email file multi_select phone radio single_select text textarea \
               typeahead url";
    assert_eq!(kinds.into_iter().collect::<Vec<_>>().join(" "), all);
}

#[tokio::test]
async fn the_list_of_one_state_has_all_of_it_and_the_counts_stay() {
    let (ada, _) = person("ada@example.com").await;
    let all = ada.applications(ApplicationList::default()).await.unwrap();
    for status in ApplicationStatus::ALL {
        let list = ApplicationList {
            status: Some(*status),
            ..ApplicationList::default()
        };
        let some = ada.applications(list).await.unwrap();
        assert!(some.applications.iter().all(|app| app.status == *status), "{status:?}");
        let there = all.applications.iter().filter(|app| app.status == *status);
        assert_eq!(some.applications.len(), there.count(), "{status:?}");
        assert_eq!(some.counts, all.counts);
    }
}

#[tokio::test]
async fn each_filter_finds_the_jobs_that_have_it_and_no_others() {
    let (ada, _) = person("ada@example.com").await;
    let find = async |filter: serde_json::Value| {
        let mut asked = json!({ "limit": 50, "title": [] });
        asked
            .as_object_mut()
            .unwrap()
            .extend(filter.as_object().unwrap().clone());
        let mut search: JobSearch = read(asked).unwrap();
        let first = ada.search_jobs(search.clone()).await.unwrap();
        search.cursor = first.next_cursor;
        let rest = match search.cursor {
            Some(_) => ada.search_jobs(search).await.unwrap().jobs,
            None => vec![],
        };
        [first.jobs, rest].concat()
    };
    let all = find(json!({})).await;
    let is_remote = |job: &Job| job.workplace == Some(Workplace::Remote);
    let in_berlin = |job: &Job| job.locations.iter().any(|place| place.contains("Berlin"));
    let pays_a_hundred = |job: &Job| {
        let salary = job.salary.as_deref().unwrap_or_default();
        salary.split(' ').any(|word| {
            let digits: String = word.chars().filter(char::is_ascii_digit).collect();
            word.ends_with('k') && digits.parse::<i64>().unwrap() >= 100
        })
    };
    type HasIt<'a> = &'a dyn Fn(&Job) -> bool;
    let filters: [(_, HasIt); 8] = [
        (json!({ "workplace": ["remote"] }), &is_remote),
        (json!({ "place": ["berlin"] }), &in_berlin),
        (json!({ "place": ["Berlin"], "remote": true }), &|job| {
            in_berlin(job) || is_remote(job)
        }),
        (json!({ "remote": true }), &is_remote),
        (json!({ "company": ["meridian"] }), &|job| job.company == "Meridian"),
        (json!({ "excludeCompany": ["Meridian"] }), &|job| {
            job.company != "Meridian"
        }),
        (json!({ "employment": ["contract"] }), &|job| {
            job.employment.as_deref() == Some("Contract")
        }),
        (json!({ "payFrom": 100_000 }), &pays_a_hundred),
    ];
    for (filter, has_it) in filters {
        let found = find(filter.clone()).await;
        let expected: Vec<_> = all.iter().filter(|job| has_it(job)).cloned().collect();
        assert!(
            !expected.is_empty() && expected.len() < all.len(),
            "{filter} says nothing"
        );
        assert_eq!(found, expected, "{filter}");
    }
    let posted = |job: &Job| job.posted_at.as_ref().unwrap().utc();
    assert!(!all.is_sorted_by_key(|job| Reverse(posted(job))));
    let newest = find(json!({ "sort": "newest" })).await;
    assert!(newest.is_sorted_by_key(|job| Reverse(posted(job))) && newest.len() == all.len());
}

#[tokio::test]
async fn every_job_can_be_read_and_some_are_unlike_the_others() {
    let (ada, clock) = person("ada@example.com").await;
    let everything = JobSearch {
        title: Some(vec![]),
        limit: Some(50),
        ..JobSearch::default()
    };
    let page = ada.search_jobs(everything).await.unwrap();
    let mut without_words = 0;
    for job in &page.jobs {
        let read = ada.job(&job.listing_id).await.unwrap();
        without_words += usize::from(read.description.is_none());
        assert!(read.description.is_none_or(|words| words.contains("What we look for")));
        let name = job.company.split(' ').next().unwrap().to_lowercase();
        assert!(job.url.contains(&format!("careers.{name}")), "{}", job.url);
        assert!(job.posted_at.as_ref().unwrap().utc().unwrap() < clock.now());
    }
    let contracts = page
        .jobs
        .iter()
        .filter(|job| job.employment.as_deref() == Some("Contract"));
    let in_many_places = page.jobs.iter().filter(|job| job.locations.len() == 3);
    assert_eq!((without_words, in_many_places.count()), (1, 1));
    assert!((1..4).contains(&contracts.count()));
}

#[tokio::test]
async fn an_ai_app_prepares_and_proposes_and_never_sends() {
    let (ada, clock) = person("ada@example.com").await;
    let agent = AgentApi::new(ada.clone());
    let search: SearchPatch = read(json!({ "titles": ["Data Engineer"] })).unwrap();
    let before = agent.profile().await.unwrap();
    let after = agent.update_search(search).await.unwrap();
    assert_eq!(
        (after.titles, after.places),
        (vec!["Data Engineer".into()], before.search.places)
    );

    let request = RequestId::new("5b0c7c5e-7a35-4d5b-9b0b-0d9a4f9f1c55");
    let made = agent.prepare(request, vec!["lst_003".into()]).await.unwrap();
    let Applied::Started { application, .. } = &made.results[0] else {
        panic!("{made:?}");
    };
    clock.wait(3600);
    let id = &application.application_id;
    let status = agent.application(id).await.unwrap().application.status;
    assert_eq!(status, ApplicationStatus::NeedsReview);

    let tailored = ListingId::new("lst_005");
    let mut document = agent.resume().await.unwrap();
    document.basics.summary = None;
    let proposed = agent.propose_resume(&tailored, document).await.unwrap();
    assert_eq!(proposed.state, TailoredState::Proposed);
    assert_eq!(
        agent.job(&tailored).await.unwrap().tailored_resume,
        Some(TailoredState::Proposed)
    );
    let first = &agent.messages(PageInput::default()).await.unwrap().messages[0].message_id;
    assert_eq!(&agent.message(first).await.unwrap().message.message_id, first);
}

#[tokio::test]
async fn some_companies_do_not_play_along() {
    let (ada, _) = person("ada@example.com").await;
    let result = ada
        .apply(apply_to(&["lst_009", "lst_018", "lst_016", "lst_002", "none"]))
        .await
        .unwrap();
    let codes = result.results.iter().map(|one| match one {
        Applied::NotStarted { code, .. } => *code,
        Applied::Started { .. } => panic!("{one:?}"),
    });
    assert!(codes.eq([
        ApplyRefusal::NotReviewable,
        ApplyRefusal::JobClosed,
        ApplyRefusal::TryLater,
        ApplyRefusal::AlreadyApplied,
        ApplyRefusal::NotSupported,
    ]));
    assert_eq!(result.applications_left.total, 15);
    // The one whose form cannot be shown takes an application that goes unread.
    let unread = ApplyInput {
        review: Some(false),
        ..apply_to(&["lst_009"])
    };
    let result = ada.apply(unread).await.unwrap();
    assert!(matches!(result.results[..], [Applied::Started { .. }]), "{result:?}");

    let (buyer, _) = person("buyer@example.com").await;
    let left = buyer.apply(apply_to(&["lst_003"])).await.unwrap().applications_left;
    assert_eq!((left.free, left.paid), (0, 211));

    let (last, _) = person("nopacks@example.com").await;
    let result = last.apply(apply_to(&["lst_001", "lst_003"])).await.unwrap();
    assert!(matches!(
        result.results[1],
        Applied::NotStarted {
            code: ApplyRefusal::NoApplicationsLeft,
            ..
        }
    ));
    assert_eq!(code(last.apply(apply_to(&["lst_004"])).await), "no_applications_left");
}

#[tokio::test]
async fn tessera_changes_its_form_once_and_takes_only_a_number_as_a_salary() {
    let (ada, _) = person("ada@example.com").await;
    let id = ApplicationId::new("app_005_1");
    let read_first = ada.review(&id).await.unwrap();
    let answers = [
        ("q_databases", "PostgreSQL"),
        ("q_start", "2027-01-01"),
        ("q_salary", "a lot"),
    ];
    assert_eq!(
        code(ada.approve(&id, edits(&read_first, &answers)).await),
        "form_changed"
    );
    let read_again = ada.review(&id).await.unwrap();
    assert_eq!(read_again.fields.len(), read_first.fields.len() + 1);
    assert_eq!(read_again.edits.len(), 3, "what was written is kept");
    let refused = ada.approve(&id, edits(&read_again, &answers)).await.unwrap_err();
    let problems = refused
        .extra
        .problems
        .into_iter()
        .map(|problem| (problem.at, problem.message));
    let expected = [
        ("q_oncall", "This needs an answer."),
        ("q_salary", "This company’s form takes a number only, like 88000."),
    ];
    assert!(problems.eq(expected.map(|(field, words)| (Place::FieldId(field.into()), words.into()))));
    let answers = [&answers[..2], &[("q_salary", "88,000"), ("q_oncall", "yes")]].concat();
    let sent = ada.approve(&id, edits(&read_again, &answers)).await.unwrap();
    assert_eq!(sent.status, ApplicationStatus::Sending);
}

#[tokio::test]
async fn oakline_does_not_say_whether_it_went() {
    let (ada, clock) = person("ada@example.com").await;
    clock.wait(25);
    let id = ApplicationId::new("app_006_1");
    let review = ada.review(&id).await.unwrap();
    let refused = ada
        .approve(&id, edits(&review, &[("q_notice", "1")]))
        .await
        .unwrap_err();
    assert_eq!((refused.status, refused.code.as_str()), (503, "unknown_outcome"));
}

#[tokio::test]
async fn one_that_is_not_sent_gives_its_application_back() {
    let (ada, _) = person("ada@example.com").await;
    let id = ApplicationId::new("app_007_1");
    let review = ada.review(&id).await.unwrap();
    let app = ada.reject(&id, &review.review_id).await.unwrap();
    assert_eq!(app.failure.unwrap().reason, "review_rejected");
    assert_eq!(ada.account().await.unwrap().applications_left.total, 16);
    // She may try again, which is no second application to the same job.
    assert_eq!(ada.job(&"lst_007".into()).await.unwrap().job.application, None);
}

#[tokio::test]
async fn a_company_that_asks_goes_on_after_every_answer() {
    let (ada, clock) = person("ada@example.com").await;
    let id = ApplicationId::new("app_008_1");
    let answers = |answers: &[(&str, &str)]| {
        let answer = |(question, value): &(&str, &str)| Answer {
            question_id: (*question).into(),
            value: Words::One((*value).into()),
        };
        AnswersInput {
            answers: answers.iter().map(answer).collect(),
        }
    };
    assert_eq!(ada.application(&id).await.unwrap().questions.len(), 3);
    let some = [("weekends", "Yes"), ("german", "basic"), ("project", "")];
    let refused = ada.answer(&id, answers(&some)).await.unwrap_err();
    assert_eq!(refused.extra.question_id, Some("project".into()));
    let all = [&some[..2], &[("project", "A clock")]].concat();
    ada.answer(&id, answers(&all)).await.unwrap();
    clock.wait(6);
    let sent = ada.application(&id).await.unwrap();
    assert_eq!(
        (sent.application.status, sent.questions.len()),
        (ApplicationStatus::Sent, 0)
    );
}

#[tokio::test]
async fn a_pack_is_paid_after_a_few_seconds() {
    let (ada, clock) = person("ada@example.com").await;
    let input = || PurchaseInput {
        applications: PackSize::Hundred,
    };
    let started = ada.start_purchase(input()).await.unwrap();
    let id = started.purchase.purchase_id;
    assert_eq!(started.checkout_url, format!("/packs/done?purchase={id}"));
    assert_eq!(
        started.purchase.amount_cents,
        100 * ada.account().await.unwrap().price_cents
    );
    assert!(!ada.account().await.unwrap().has_bought, "not before it is paid");
    clock.wait(6);
    assert_eq!(ada.purchase(&id).await.unwrap().status, PurchaseStatus::Pending);
    clock.wait(1);
    assert_eq!(ada.purchase(&id).await.unwrap().status, PurchaseStatus::Paid);
    assert_eq!(ada.account().await.unwrap().applications_left.paid, 100);
    assert_eq!(
        ada.account().await.unwrap().applications_left.paid,
        100,
        "and only once"
    );
    assert!(ada.account().await.unwrap().has_bought);
    let (other, _) = person("nopacks@example.com").await;
    assert_eq!(code(other.start_purchase(input()).await), "packs_not_on_sale");
}

#[tokio::test]
async fn one_computer_works_and_each_plan_can_be_switched_off() {
    use AiProviderId::{ChatgptPlan, ClaudePlan};
    let offered = |chatgpt, claude| Offered { chatgpt, claude };
    for (offered, active, online) in [
        (offered(true, true), Some(ChatgptPlan), vec![true, false]),
        (offered(false, true), Some(ClaudePlan), vec![true]),
        (offered(true, false), Some(ChatgptPlan), vec![true]),
        (offered(false, false), None, vec![]),
    ] {
        let (site, _) = site(offered.clone());
        let ada = sign_in(&site, "ada@example.com").await;
        let status = ada.ai().status().await.unwrap();
        assert_eq!(status.active, active, "{offered:?}");
        let computers: Vec<_> = status.computers.iter().map(|one| one.online).collect();
        assert_eq!(computers, online, "{offered:?}");
    }
    let (ada, _) = person("ada@example.com").await;
    let status = ada.ai().forget_computer(&"cmp_1".into()).await.unwrap();
    assert_eq!((status.active, status.computers.len()), (None, 1));
}

#[tokio::test]
async fn the_ai_takes_its_time_and_says_what_it_did() {
    let (site, clock) = site(BOTH);
    let ada = sign_in(&site, "ada@example.com").await;
    let listing = ListingId::new("lst_013");
    let input = || AiTaskInput::ScoreJobs {
        listing_ids: vec![listing.clone()],
    };
    let id = ada.ai().start(input()).await.unwrap().task_id;
    for (seconds, state) in [
        (0, AiTaskState::Waiting),
        (1, AiTaskState::Working),
        (3, AiTaskState::Done),
    ] {
        assert_eq!(ada.job(&listing).await.unwrap().job.score, None);
        clock.wait(seconds);
        assert_eq!(ada.ai().task(&id).await.unwrap().state, state);
    }
    assert_eq!(ada.job(&listing).await.unwrap().job.score.unwrap().value, 4);

    // The questions left here are for her alone.
    let input = |id: &str| AiTaskInput::DraftAnswers {
        application_id: id.into(),
    };
    for (id, state) in [("app_007_1", AiTaskState::Failed), ("app_005_1", AiTaskState::Done)] {
        let task = ada.ai().start(input(id)).await.unwrap().task_id;
        clock.wait(5);
        let task = ada.ai().task(&task).await.unwrap();
        assert_eq!(
            (task.state, task.message.is_some()),
            (state, state == AiTaskState::Failed)
        );
    }

    let new = sign_in(&site, "new@example.com").await;
    assert_eq!(code(new.ai().start(input("app_005_1")).await), "no_ai");
    ada.delete_resume().await.unwrap();
    let task = ada.ai().start(input("app_005_1")).await.unwrap().task_id;
    clock.wait(5);
    let task = ada.ai().task(&task).await.unwrap();
    assert_eq!(task.message.unwrap(), "There is no resume yet. Add yours as a PDF.");
}

#[tokio::test]
async fn the_ai_makes_a_resume_that_the_real_checks_let_through() {
    let (ada, clock) = person("ada@example.com").await;
    let listing = ListingId::new("lst_003");
    let input = AiTaskInput::TailorResume {
        listing_id: listing.clone(),
    };
    let task = ada.ai().start(input).await.unwrap().task_id;
    clock.wait(6);
    assert_eq!(ada.ai().task(&task).await.unwrap().state, AiTaskState::Done);
    assert_eq!(
        ada.job(&listing).await.unwrap().tailored_resume,
        Some(TailoredState::Proposed)
    );
    let made = &ada.resumes().tailored().await.unwrap()[0];
    assert_eq!(made.listing_id, listing);
    assert!(made.changes.len() > 5);
    assert_eq!(
        resume::check_tailored(&ada.resumes().draft().await.unwrap().document, &made.document),
        []
    );
}

#[tokio::test]
async fn the_job_says_what_became_of_the_resume_made_for_it() {
    let (ada, _) = person("ada@example.com").await;
    let listing = ListingId::new("lst_005");
    let state = async || ada.job(&listing).await.unwrap().tailored_resume;
    assert_eq!(state().await, Some(TailoredState::Proposed));
    let made = ada.resumes().tailored().await.unwrap();
    let made = made.into_iter().find(|made| made.listing_id == listing).unwrap();
    ada.resumes().approve_tailored(&listing, made.document).await.unwrap();
    assert_eq!(state().await, Some(TailoredState::Approved));
    // The one for the other job is left alone by all of it.
    let other = ListingId::new("lst_002");
    let all = async || {
        let all = ada.resumes().tailored().await.unwrap().into_iter();
        all.map(|made| made.listing_id).collect::<BTreeSet<_>>()
    };
    assert_eq!(all().await, BTreeSet::from([other.clone(), listing.clone()]));
    ada.resumes().delete_tailored(&listing).await.unwrap();
    assert_eq!(state().await, None);
    assert_eq!(all().await, BTreeSet::from([other]));
    let own = ada.resumes().draft().await.unwrap().document;
    let refused = ada.resumes().approve_tailored(&listing, own.clone()).await;
    assert_eq!(code(refused), "tailored_resume_not_found");
    let mut boast = own;
    boast.work[0].name = "NASA".into();
    let refused = ada.resumes().propose(&listing, boast).await.unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.extra.problems.len()),
        ("not_in_resume", 1)
    );
    ada.delete_data().await.unwrap();
    assert_eq!(ada.resumes().tailored().await.unwrap(), []);
    assert_eq!(ada.resumes().draft().await.unwrap().document.work, []);
}

#[tokio::test]
async fn a_draft_is_saved_used_and_never_written_over_unseen() {
    let (ada, clock) = person("ada@example.com").await;
    let resumes = ada.resumes();
    assert_eq!(code(resumes.use_draft().await), "no_draft");
    let read = resumes.draft().await.unwrap();
    assert!(!read.unsure.is_empty(), "a page has guesses to show");
    let input = |name: &str, replaces: Option<Time>| {
        let mut document = read.document.clone();
        document.basics.name = name.into();
        ResumeDraftInput {
            document,
            look: read.look,
            unsure: None,
            replaces: Some(replaces),
        }
    };
    let saved = resumes.save_draft(input("Ada B. Rossi", None)).await.unwrap();
    clock.wait(1);
    assert_eq!(code(resumes.save_draft(input("Ada", None)).await), "draft_changed");
    let uploaded = resumes.use_draft().await.unwrap();
    let file = ada.get_resume().await.unwrap();
    assert_eq!(
        (uploaded.resume.file_name, uploaded.resume.bytes),
        (file.file_name, file.bytes.len() as i64)
    );
    assert_eq!(
        resumes.read_upload().await.unwrap().document.basics.name,
        "Ada B. Rossi"
    );

    let unnamed = resumes.save_draft(input(" ", saved.updated_at)).await.unwrap();
    assert_eq!(code(resumes.use_draft().await), "resume_unfinished");
    let chinese = resumes.render(input("罗西 Ada", unnamed.updated_at)).await.unwrap_err();
    assert_eq!(
        (chinese.code.as_str(), chinese.extra.characters),
        ("cannot_print", vec!["罗".into(), "西".into()])
    );
}

#[tokio::test]
async fn an_upload_fills_in_what_is_still_empty() {
    let (new, _) = person("new@example.com").await;
    let file = |bytes: &[u8]| File {
        bytes: bytes.into(),
        file_name: "me.pdf".into(),
    };
    assert_eq!(code(new.put_resume(file(b"PK\x03\x04")).await), "resume_not_pdf");
    let details = json!({ "details": { "firstName": "Grace", "phone": "123" } });
    let refused = new.update_profile(read(details).unwrap()).await.unwrap_err();
    assert!(refused.extra.fields.contains_key("details.phone"));
    let details = json!({ "details": { "firstName": "Grace", "postalCode": "10115" }, "search": { "remote": true } });
    let profile = new.update_profile(read(details).unwrap()).await.unwrap();
    assert_eq!(profile.ready.missing, [MissingPart::Resume, MissingPart::Details]);
    new.put_resume(file(b"%PDF-1.7 of somebody else")).await.unwrap();
    let profile = new.profile().await.unwrap();
    assert_eq!(
        (profile.details.first_name.as_str(), profile.details.last_name.as_str()),
        ("Grace", "Rossi")
    );
    assert!(profile.search.remote && !profile.search.titles.is_empty());
    assert_eq!(profile.ready.missing, []);
    assert_eq!(code(new.resumes().read_upload().await), "resume_not_read");
}

#[tokio::test]
async fn mail_devices_and_deleting_everything() {
    let (ada, clock) = person("ada@example.com").await;
    let page = |cursor: Option<&str>| PageInput {
        limit: Some(3),
        cursor: cursor.map(Into::into),
    };
    let first = ada.inbox(page(None)).await.unwrap();
    let rest = ada.inbox(page(first.next_cursor.as_deref())).await.unwrap();
    assert_eq!(
        (first.messages.len(), rest.messages.len(), rest.next_cursor),
        (3, 2, None)
    );
    let whole = PageInput {
        limit: Some(5),
        cursor: None,
    };
    assert_eq!(
        ada.inbox(whole).await.unwrap().next_cursor,
        None,
        "nothing comes after the last"
    );
    let message = ada.message(&first.messages[1].message_id).await.unwrap();
    assert!(message.message.is_code && message.text.contains("402 118"));

    ada.revoke_key(&"key_claude".into()).await.unwrap();
    ada.revoke_key(&KeyId::new(KeyId::CURRENT)).await.unwrap();
    let keys = ada.keys().await.unwrap();
    assert_eq!(keys.iter().map(|key| key.current).collect::<Vec<_>>(), [true, false]);

    let (later, hours) = person("ada@example.com").await;
    hours.wait(3600);
    assert!(later.delete_data().await.unwrap().done);
    // Two applications are on their way.
    assert!(!ada.delete_data().await.unwrap().done);
    clock.wait(60);
    assert!(ada.delete_data().await.unwrap().done);
    assert_eq!(ada.inbox(page(None)).await.unwrap().messages, []);
    assert_eq!(code(ada.message(&"msg_1".into()).await), "message_not_found");
}
