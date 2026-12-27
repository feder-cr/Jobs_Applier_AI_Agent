//! What the client sends, what it tries again and what it never does, and what it makes of a refusal.

mod wire;

use client::{Answer, Call, Door, NotSafe, Person, Refusal, Site, calls, outside};
use contract::*;
use rustls::pki_types::PrivateKeyDer;
use rustls::{ServerConfig, ServerConnection};
use serde_json::{Value, json};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use wire::{Asked, Said, serve};

const KEY: &str = "ahk_test_abcdefgh1234";

/// A site that says one thing after the other and then the last one again, with what it was asked.
struct Scripted {
    base: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

fn scripted(says: Vec<Said>) -> Scripted {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    let base = serve(move |call| {
        let mut kept = kept.lock().unwrap();
        kept.push(call.clone());
        says[(kept.len() - 1).min(says.len() - 1)].clone()
    });
    Scripted {
        base: format!("{base}/api/v1"),
        asked,
    }
}

impl Scripted {
    fn door(&self) -> Door {
        let http = outside().unwrap().build().unwrap();
        Door::new(http, &self.base).unwrap().with_key(ApiKey::new(KEY))
    }

    async fn ask<T>(&self, call: Call<T>) -> Result<Answer<T>, Refusal> {
        self.door().ask(&call).await
    }

    fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

fn account() -> Value {
    json!({ "email": "jane@example.com", "applicationsLeft": { "free": 25, "paid": 0, "total": 25 }, "hasBought": false, "priceCents": 6,
        "packs": [], "packsOnSale": true, "ready": { "resume": true, "details": true, "missing": [] } })
}

fn refusal(status: u16, code: &str) -> Said {
    Said::json(status, &json!({ "code": code, "message": "Some words." }))
}

fn troubles() -> [Said; 3] {
    [Said::Nothing, refusal(503, "unavailable"), refusal(429, "rate_limited")]
}

// What is sent.

#[tokio::test]
async fn the_key_goes_with_every_call_and_signing_in_needs_none() {
    let site = scripted(vec![Said::json(200, &account())]);
    let read = site.door().read(&calls::account()).await.unwrap();
    assert_eq!(read.email, "jane@example.com");
    let http = outside().unwrap().build().unwrap();
    let door = Door::new(http, &site.base).unwrap();
    // Longer than a name can be: it is the site that says so.
    let id = SignInId::new("sgn_1");
    let _ = door.ask(&calls::verify_sign_in(&id, "12345678", "a")).await;
    let asked = site.asked();
    assert_eq!(asked[0].headers["authorization"], format!("Bearer {KEY}"));
    assert_eq!(
        (asked[1].path.as_str(), asked[1].headers.get("authorization")),
        ("/api/v1/sign-in/verify", None)
    );
    let body = json!({ "signInId": "sgn_1", "code": "12345678", "acceptTerms": true, "device": "a" });
    assert_eq!(asked[1].json(), body);
}

#[tokio::test]
async fn a_search_sends_what_it_was_given_and_nothing_it_was_not() {
    let page = json!({ "jobs": [], "nextCursor": null, "unknownPlaces": [] });
    let site = scripted(vec![Said::json(200, &page)]);
    let search = json!({ "title": ["Data Engineer", "Analyst"], "place": ["Berlin"], "exclude": ["senior"], "remote": false, "postedWithinDays": 7, "limit": 10 });
    site.ask(calls::jobs(&serde_json::from_value(search).unwrap()))
        .await
        .unwrap();
    site.ask(calls::jobs(&JobSearch::default())).await.unwrap();
    let asked = site.asked();
    assert_eq!(
        asked[0].query,
        "title=Data+Engineer&title=Analyst&place=Berlin&exclude=senior&remote=false&postedWithinDays=7&limit=10"
    );
    // With nothing to look for it is the saved search, which is the API's to know.
    assert_eq!((asked[1].path.as_str(), asked[1].query.as_str()), ("/api/v1/jobs", ""));
}

#[tokio::test]
async fn a_chatgpt_hello_also_has_the_shape_of_a_site_from_before_there_were_two_plans() {
    let site = scripted(vec![Said::text(204, "")]);
    let hello = |plan, state| LinkHello {
        tasks_version: 1,
        plan,
        state,
    };
    let door = site.door();
    door.read(&calls::greet_link(&hello(AiPlan::Chatgpt, PlanState::Limit)))
        .await
        .unwrap();
    door.read(&calls::greet_link(&hello(AiPlan::Claude, PlanState::Ready)))
        .await
        .unwrap();
    let said: Vec<Value> = site.asked().iter().map(Asked::json).collect();
    assert_eq!(
        said[0],
        json!({ "tasksVersion": 1, "plan": "chatgpt", "state": "limit", "chatgpt": "limit" })
    );
    assert_eq!(
        said[1],
        json!({ "tasksVersion": 1, "plan": "claude", "state": "ready" })
    );
}

#[tokio::test]
async fn a_resumes_name_goes_with_it_whatever_letters_it_has() {
    let site = scripted(vec![Said::text(200, "%PDF-1.4\n\u{0}")]);
    let door = site.door();
    let file = File {
        bytes: b"%PDF-1.4".into(),
        file_name: "Žofie Nováková (1).pdf".into(),
    };
    let _ = door.ask(&calls::put_resume(file)).await;
    let asked = &site.asked()[0];
    assert_eq!(
        asked.headers["x-file-name"],
        "%C5%BDofie%20Nov%C3%A1kov%C3%A1%20%281%29.pdf"
    );
    assert_eq!(
        (asked.headers["content-type"].as_str(), asked.body.as_slice()),
        ("application/pdf", &b"%PDF-1.4"[..])
    );
    // And a file comes back byte for byte.
    assert_eq!(door.file(&calls::resume()).await.unwrap(), b"%PDF-1.4\n\0");
}

#[tokio::test]
async fn an_id_that_somebody_typed_cannot_reach_another_address() {
    let site = scripted(vec![refusal(404, "job_not_found")]);
    for id in ["../account", "..", "a b?c#d"] {
        assert_eq!(
            site.ask(calls::job(&id.into())).await.unwrap_err().code,
            "job_not_found"
        );
    }
    let paths: Vec<String> = site.asked().into_iter().map(|asked| asked.path).collect();
    assert_eq!(
        paths,
        [
            "/api/v1/jobs/..%2Faccount",
            "/api/v1/jobs/%20",
            "/api/v1/jobs/a%20b%3Fc%23d"
        ]
    );
}

// What is tried again.

#[tokio::test]
async fn a_read_is_tried_again_when_the_site_does_not_answer() {
    for trouble in troubles() {
        let mut says = vec![trouble.clone(); 3];
        says.push(Said::json(200, &account()));
        let site = scripted(says);
        site.ask(calls::account()).await.unwrap();
        assert_eq!(site.asked().len(), 4);
    }
    let site = scripted(vec![Said::Nothing]);
    let refused = site.ask(calls::account()).await.unwrap_err();
    assert_eq!(
        (refused.status, refused.code.as_str(), site.asked().len()),
        (0, "unreachable", 4)
    );
    assert_eq!(
        refused.message,
        "Cannot reach AIHawk. Check your internet connection and try again."
    );
}

#[tokio::test]
async fn what_sends_something_is_never_tried_again_by_itself() {
    let (id, review) = (ApplicationId::new("app_1"), ReviewId::new("rev"));
    let draft = ReviewDraftInput {
        review_id: review.clone(),
        edits: vec![],
    };
    let pack = PurchaseInput {
        applications: PackSize::Hundred,
    };
    for trouble in troubles() {
        // Whether it was done is not known only when no answer came or the site failed.
        let is_known = matches!(&trouble, Said::Answer { status: 429, .. });
        let site = scripted(vec![trouble]);
        let refused = [
            site.ask(calls::approve(&id, &draft)).await.map(drop),
            site.ask(calls::reject(&id, &review)).await.map(drop),
            site.ask(calls::answer(&id, &AnswersInput { answers: vec![] }))
                .await
                .map(drop),
            site.ask(calls::start_purchase(&pack)).await.map(drop),
        ];
        for (at, refused) in refused.into_iter().enumerate() {
            assert_eq!(refused.unwrap_err().is_unanswered(), !is_known, "{at}");
        }
        let paths: Vec<String> = site.asked().into_iter().map(|asked| asked.path).collect();
        let review = "/api/v1/applications/app_1/review";
        assert_eq!(
            paths,
            [
                &format!("{review}/approve"),
                &format!("{review}/reject"),
                "/api/v1/applications/app_1/answers",
                "/api/v1/purchases"
            ]
        );
    }
}

fn apply() -> ApplyInput {
    ApplyInput {
        request_id: "11111111-1111-4111-8111-111111111111".into(),
        review: Some(true),
        jobs: vec![WhichJob::Listing {
            listing_id: "lst_0".into(),
        }],
    }
}

#[tokio::test]
async fn applying_is_tried_again_as_the_same_request() {
    let done = json!({ "results": [], "applicationsLeft": { "free": 24, "paid": 0, "total": 24 } });
    let site = scripted(vec![Said::Nothing, Said::json(200, &done)]);
    site.door().read(&calls::apply(&apply())).await.unwrap();
    let said: Vec<Value> = site.asked().iter().map(Asked::json).collect();
    let once = json!({ "requestId": "11111111-1111-4111-8111-111111111111", "review": true, "jobs": [{ "listingId": "lst_0" }] });
    assert_eq!(said, [once.clone(), once]);
}

#[tokio::test]
async fn a_refusal_is_not_tried_again() {
    let site = scripted(vec![refusal(404, "job_not_found")]);
    assert!(!site.ask(calls::job(&"lst_9".into())).await.unwrap_err().is_unanswered());
    assert_eq!(site.asked().len(), 1);
}

#[tokio::test]
async fn the_site_says_how_long_to_wait_and_a_long_wait_is_told_and_not_waited() {
    let limited = |seconds: &str| scripted(vec![refusal(429, "rate_limited").with("Retry-After", seconds)]);
    let (site, begun) = (limited("0.1"), Instant::now());
    assert_eq!(
        site.ask(calls::account()).await.unwrap_err().wait,
        Some(Duration::from_millis(100))
    );
    assert!(begun.elapsed() < Duration::from_secs(2) && begun.elapsed() >= Duration::from_millis(300));
    assert_eq!(site.asked().len(), 4);
    let site = limited("3600");
    assert_eq!(
        site.ask(calls::account()).await.unwrap_err().wait,
        Some(Duration::from_secs(3600))
    );
    assert_eq!(site.asked().len(), 1);
}

// What a refusal says.

/// As a clock that is far off looks, or a company that looks into its connections.
#[tokio::test]
async fn a_certificate_that_is_not_trusted_is_told_from_no_connection() {
    let own = rcgen::generate_simple_self_signed(["localhost".into()]).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let key = PrivateKeyDer::try_from(own.signing_key.serialize_der()).unwrap();
    let rules = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![own.cert.der().clone()], key)
        .unwrap();
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = door.local_addr().unwrap().port();
    let rules = Arc::new(rules);
    thread::spawn(move || {
        for mut caller in door.incoming().flatten() {
            let mut greeting = ServerConnection::new(Arc::clone(&rules)).unwrap();
            let _ = greeting.complete_io(&mut caller);
        }
    });
    let http = outside().unwrap().build().unwrap();
    let site = Door::new(http, &format!("https://localhost:{port}/api/v1")).unwrap();
    let refused = site.ask(&calls::start_sign_in("jane@example.com")).await.unwrap_err();
    assert_eq!((refused.status, refused.code.as_str()), (0, "unreachable"));
    assert!(
        refused.message.contains("Check this computer's date and time."),
        "{refused}"
    );
}

#[tokio::test]
async fn a_refusal_has_the_sites_words_and_what_else_it_said() {
    let said = json!({ "fields": { "details.phone": "Too short." }, "newer": 1, "code": "invalid_details", "message": "Some of this does not fit." });
    let site = scripted(vec![Said::json(422, &said)]);
    let refused = site
        .ask(calls::update_profile(&ProfilePatch::default()))
        .await
        .unwrap_err();
    assert_eq!(
        (refused.status, refused.code.as_str(), refused.to_string().as_str()),
        (422, "invalid_details", "Some of this does not fit.")
    );
    assert_eq!(
        Value::Object(*refused.extra.clone()),
        json!({ "fields": { "details.phone": "Too short." }, "newer": 1 })
    );
    let through_the_traits = ApiError::from(refused);
    assert_eq!(through_the_traits.extra.fields["details.phone"], "Too short.");
    assert_eq!(
        (through_the_traits.status, through_the_traits.code.as_str()),
        (422, "invalid_details")
    );
}

#[tokio::test]
async fn an_answer_that_is_not_the_apis_never_shows_its_text() {
    for (status, text) in [
        (502, "<html>Bad gateway</html>"),
        (500, "[\"?\"]"),
        (404, ""),
        (200, "<html>Welcome</html>"),
    ] {
        let site = scripted(vec![Said::text(status, text).with("Retry-After", "0")]);
        let refused = site.ask(calls::account()).await.unwrap_err();
        assert_eq!((refused.status, refused.code.as_str()), (status, "unavailable"));
        assert_eq!(
            refused.message,
            "AIHawk has a problem on its side. Try again in a few minutes."
        );
    }
    // JSON, and none that this program knows.
    let site = scripted(vec![Said::text(200, "{\"email\": 5}")]);
    let refused = site.door().read(&calls::account()).await.unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.is_unanswered()),
        ("update_needed", false)
    );
}

#[tokio::test]
async fn a_redirect_is_not_followed_so_the_key_goes_to_no_other_address() {
    let elsewhere = scripted(vec![Said::json(200, &account())]);
    let site = scripted(vec![Said::text(307, "").with("Location", &elsewhere.base)]);
    assert_eq!(site.ask(calls::account()).await.unwrap_err().status, 307);
    assert!(elsewhere.asked().is_empty());
}

#[tokio::test]
async fn a_companys_words_cannot_move_the_cursor_and_what_is_new_stays() {
    let site = scripted(vec![Said::text(
        200,
        r#"{"title":"Engineer\u001b[2J\ud83d","newer":true}"#,
    )]);
    let answer = site.ask(calls::job(&"lst_0".into())).await.unwrap();
    assert_eq!(answer.json, json!({ "title": "Engineer[2J?", "newer": true }));
}

// Where it goes, and the dry run.

#[test]
fn the_address_can_be_another_but_the_key_never_goes_in_the_clear() {
    let door = |base: &str| Door::new(outside().unwrap().build().unwrap(), base);
    for good in [
        "https://aihawk.app/api/v1",
        "http://127.0.0.1:3012/api/v1/",
        "http://localhost:3012/api/v1",
        "http://[::1]:3012/api/v1",
    ] {
        let site = good.trim_end_matches('/').trim_end_matches("/api/v1");
        assert_eq!(door(good).unwrap().site(), site);
    }
    for wrong in [
        "http://aihawk.example.com/api/v1",
        "aihawk.example.com",
        "ftp://127.0.0.1/",
        "http://127.0.0.1.example.com/",
        "https://",
    ] {
        assert_eq!(door(wrong).err(), Some(NotSafe), "{wrong}");
    }
}

#[tokio::test]
async fn a_dry_run_sends_no_application_no_approval_no_answer_and_no_purchase() {
    let site = scripted(vec![Said::json(200, &account())]);
    let door = site.door().as_a_trial();
    let id = ApplicationId::new("app_1");
    let draft = ReviewDraftInput {
        review_id: "rev".into(),
        edits: vec![],
    };
    let pack = PurchaseInput {
        applications: PackSize::Hundred,
    };
    for refused in [
        door.ask(&calls::apply(&apply())).await.map(drop),
        door.ask(&calls::answer(&id, &AnswersInput { answers: vec![] }))
            .await
            .map(drop),
        door.ask(&calls::approve(&id, &draft)).await.map(drop),
        door.ask(&calls::reject(&id, &"rev".into())).await.map(drop),
        door.ask(&calls::start_purchase(&pack)).await.map(drop),
    ] {
        let refused = refused.unwrap_err();
        assert_eq!((refused.code.as_str(), refused.is_unanswered()), ("dry_run", false));
        assert_eq!(refused.message, "This is a dry run: nothing was sent.");
    }
    assert!(site.asked().is_empty());
    door.ask(&calls::account()).await.unwrap();
}

/// Every call that writes is either one a trial may make, named here, or says that it commits.
#[test]
fn no_call_that_sends_something_goes_around_the_dry_run() {
    const HARMLESS: [&str; 8] = [
        "start_sign_in",
        "verify_sign_in",
        "revoke_key",
        "delete_data",
        "update_profile",
        "put_resume",
        "delete_resume",
        "save_review_draft",
    ];
    // What the person's own AI makes, and their resumes. None of it goes to an employer.
    const THEIR_OWN: [&str; 15] = [
        "read_upload",
        "save_draft",
        "render",
        "use_draft",
        "propose",
        "approve_tailored",
        "delete_tailored",
        "save_scores",
        "save_answer_drafts",
        "forget_computer",
        "start_task",
        "start_link",
        "poll_link",
        "greet_link",
        "finish_task",
    ];
    let source = include_str!("../src/calls.rs");
    let mut committing = Vec::new();
    for call in source.split("\npub fn ").skip(1) {
        let name = call.split('(').next().unwrap();
        let body = call.split("\n}").next().unwrap();
        if body.contains(".committing()") {
            committing.push(name);
        } else {
            let writes = body.contains("Call::post") || body.contains("Method::");
            assert!(
                !writes || HARMLESS.contains(&name) || THEIR_OWN.contains(&name),
                "{name}"
            );
        }
    }
    assert_eq!(committing, ["apply", "answer", "approve", "reject", "start_purchase"]);
}

// The traits.

#[tokio::test]
async fn the_traits_ask_the_addresses_the_site_has() {
    let site = scripted(vec![
        Said::json(200, &account()),
        Said::json(
            200,
            &json!({ "keys": [
            { "keyId": "key_1", "device": "This one", "createdAt": "2026-12-24T09:30:00.000Z", "lastUsedAt": null, "current": true },
            { "keyId": "key_0", "device": "Phone", "createdAt": "2026-12-24T09:30:00.000Z", "lastUsedAt": null, "current": false },
        ] }),
        ),
        refusal(404, "not_found"),
    ]);
    let http = outside().unwrap().build().unwrap();
    let anyone = Site::new(Door::new(http, &site.base).unwrap());
    let me = anyone.signed_in(&ApiKey::new(KEY)).await.unwrap().unwrap();
    assert_eq!((me.email(), me.key_id().as_str()), ("jane@example.com", "key_1"));

    let (listing, id, review) = (
        ListingId::new("lst_1"),
        ApplicationId::new("app_1"),
        ReviewId::new("rev"),
    );
    let draft = || ReviewDraftInput {
        review_id: review.clone(),
        edits: vec![],
    };
    let document = ResumeDocument::default();
    let resume = || ResumeDraftInput {
        document: document.clone(),
        look: ResumeLook::default(),
        unsure: None,
        replaces: None,
    };
    let _ = me.account().await;
    let _ = me.keys().await;
    let _ = me.revoke_key(&KeyId::new("key_0")).await;
    let _ = me.delete_data().await;
    let _ = me.profile().await;
    let _ = me.update_profile(ProfilePatch::default()).await;
    let _ = me
        .put_resume(File {
            bytes: vec![],
            file_name: "a.pdf".into(),
        })
        .await;
    let _ = me.get_resume().await;
    let _ = me.delete_resume().await;
    let _ = me.search_jobs(JobSearch::default()).await;
    let _ = me.job(&listing).await;
    let _ = me.apply(apply()).await;
    let _ = me.applications(ApplicationList::default()).await;
    let _ = me.application(&id).await;
    let _ = me.answer(&id, AnswersInput { answers: vec![] }).await;
    let _ = me.review(&id).await;
    let _ = me.save_review_draft(&id, draft()).await;
    let _ = me.approve(&id, draft()).await;
    let _ = me.reject(&id, &review).await;
    let _ = me
        .inbox(PageInput {
            limit: Some(5),
            cursor: None,
        })
        .await;
    let _ = me.message(&"msg_1".into()).await;
    let _ = me
        .start_purchase(PurchaseInput {
            applications: PackSize::Thousand,
        })
        .await;
    let _ = me.purchase(&"pur_1".into()).await;
    let _ = me.purchases().await;
    let _ = me.resumes().draft().await;
    let _ = me.resumes().read_upload().await;
    let _ = me.resumes().save_draft(resume()).await;
    let _ = me.resumes().render(resume()).await;
    let _ = me.resumes().use_draft().await;
    let _ = me.resumes().tailored().await;
    let _ = me.resumes().propose(&listing, document.clone()).await;
    let _ = me.resumes().approve_tailored(&listing, document.clone()).await;
    let _ = me.resumes().delete_tailored(&listing).await;
    let _ = me.resumes().render_tailored(&listing).await;
    let _ = me.ai().status().await;
    let _ = me.ai().forget_computer(&"pc_1".into()).await;
    let _ = me
        .ai()
        .start(AiTaskInput::TailorResume {
            listing_id: listing.clone(),
        })
        .await;
    let _ = me.ai().task(&"task_1".into()).await;
    let _ = me.ai().save_scores(vec![]).await;
    let _ = me.ai().save_answer_drafts(&id, vec![]).await;

    let asked: Vec<String> = site.asked()[2..]
        .iter()
        .map(|asked| format!("{} {}", asked.method, asked.path.trim_start_matches("/api/v1")))
        .collect();
    assert_eq!(
        asked,
        [
            "GET /account",
            "GET /keys",
            "DELETE /keys/key_0",
            "DELETE /data",
            "GET /profile",
            "PATCH /profile",
            "PUT /resume",
            "GET /resume",
            "DELETE /resume",
            "GET /jobs",
            "GET /jobs/lst_1",
            "POST /applications",
            "GET /applications",
            "GET /applications/app_1",
            "POST /applications/app_1/answers",
            "GET /applications/app_1/review",
            "PUT /applications/app_1/review/draft",
            "POST /applications/app_1/review/approve",
            "POST /applications/app_1/review/reject",
            "GET /inbox",
            "GET /inbox/msg_1",
            "POST /purchases",
            "GET /purchases/pur_1",
            "GET /purchases",
            "GET /resume/draft",
            "POST /resume/draft/read-upload",
            "PUT /resume/draft",
            "POST /resume/render",
            "POST /resume/draft/use",
            "GET /resume/tailored",
            "PUT /resume/tailored/lst_1",
            "POST /resume/tailored/lst_1/approve",
            "DELETE /resume/tailored/lst_1",
            "GET /resume/tailored/lst_1/pdf",
            "GET /ai",
            "DELETE /ai/computers/pc_1",
            "POST /ai/tasks",
            "GET /ai/tasks/task_1",
            "PUT /scores",
            "PUT /applications/app_1/drafts",
        ]
    );
}

#[tokio::test]
async fn an_unknown_key_is_nobody_and_deleted_data_says_so() {
    let http = || outside().unwrap().build().unwrap();
    let site = scripted(vec![refusal(401, "signed_out")]);
    let anyone = Site::new(Door::new(http(), &site.base).unwrap());
    assert!(anyone.signed_in(&ApiKey::new("ahk_old")).await.unwrap().is_none());

    let keys = json!({ "keys": [] });
    let deleting = |last: Said| scripted(vec![Said::json(200, &account()), Said::json(200, &keys), last]);
    for (last, done) in [
        (Said::text(204, ""), true),
        (Said::json(202, &json!({ "done": false })), false),
    ] {
        let site = deleting(last);
        let me = Person::new(Door::new(http(), &site.base).unwrap(), &ApiKey::new(KEY))
            .await
            .unwrap();
        assert_eq!(me.delete_data().await, Ok(Deleted { done }));
    }
}
