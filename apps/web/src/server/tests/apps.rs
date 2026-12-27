//! What programs, AI apps and linked computers ask by themselves, and the files a person opens.
use super::*;
use ::server::testing::SignedIn;
use futures_util::FutureExt;
use std::time::Duration;

const JSON: &str = "application/json";
const FORM: &str = "application/x-www-form-urlencoded";
const BACK: &str = "https://app.example.com/back";
/// The two halves of the example in RFC 7636.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

impl Browser {
    fn with(test: &TestServer) -> Self {
        Self::on(Site::with(test.server.clone(), Background::here()))
    }

    fn of(test: &TestServer, someone: &SignedIn) -> Self {
        let mut browser = Self::with(test);
        browser.jar.push((SESSION.into(), someone.api_key.secret().into()));
        browser
    }

    async fn submit(&mut self, path: &str, form: &[(&str, &str)]) -> Page {
        self.send(Method::POST, path, FORM, encoded(form)).await
    }
}

fn encoded(form: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form)
        .finish()
}

/// A program, which has a key and no cookies.
async fn asks(site: &Router, method: &str, path: &str, key: Option<&str>, body: String) -> Page {
    let mut request = Request::builder().method(method).uri(path).header(header::HOST, HOST);
    if let Some(key) = key {
        request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
    }
    let request = request
        .header(header::CONTENT_TYPE, JSON)
        .header(header::ACCEPT, "application/json, text/event-stream");
    let request = request.body(Body::from(body)).expect("a request");
    let (parts, body) = site
        .clone()
        .oneshot(request)
        .await
        .expect("it always answers")
        .into_parts();
    let text = body.collect().await.expect("a whole body").to_bytes();
    Page {
        status: parts.status,
        headers: parts.headers,
        text: String::from_utf8_lossy(&text).into_owned(),
    }
}

#[tokio::test]
async fn an_app_is_let_in_only_by_the_person_on_our_own_page() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let (mut browser, mut nobody) = (Browser::of(&test, &jane), Browser::with(&test));
    let site = nobody.site.clone();
    let wants = json!({ "client_name": "An app", "redirect_uris": [BACK] }).to_string();
    let registered = asks(&site, "POST", "/oauth/register", None, wants).await;
    assert_eq!(registered.status, 201, "{}", registered.text);
    let client = registered.json()["client_id"].as_str().expect("an id").to_owned();
    let request = encoded(&[
        ("client_id", &client),
        ("redirect_uri", BACK),
        ("response_type", "code"),
        ("code_challenge", CHALLENGE),
        ("code_challenge_method", "S256"),
        ("state", "a b&c"),
        ("scope", "jobs:prepare"),
    ]);
    let yes = [("request", request.as_str()), ("answer", "allow")];

    browser.origin = "https://another.example.com".into();
    let forged = browser.submit("/oauth/decision", &yes).await;
    assert_eq!(forged.status, 403);
    browser.origin = format!("https://{HOST}");
    let signed_out = nobody.submit("/oauth/decision", &yes).await;
    assert_eq!(signed_out.status, 303);
    let page = format!("/oauth/authorize?{request}");
    assert_eq!(signed_out.header(header::LOCATION), page);
    assert_eq!(test.one::<i64>("SELECT count(*) FROM oauth_codes").await, 0);

    for no in ["deny", ""] {
        let turned_away = browser
            .submit("/oauth/decision", &[("request", &request), ("answer", no)])
            .await;
        let to = turned_away.header(header::LOCATION);
        assert!(to.starts_with(BACK) && to.contains("error=access_denied"), "{to}");
    }
    assert_eq!(test.one::<i64>("SELECT count(*) FROM oauth_codes").await, 0);

    let let_in = browser.submit("/oauth/decision", &yes).await;
    assert_eq!(
        (let_in.status.as_u16(), let_in.header(header::CACHE_CONTROL)),
        (303, "no-store")
    );
    let to = url::Url::parse(let_in.header(header::LOCATION)).expect("an address");
    let given = |name: &str| to.query_pairs().find(|(one, _)| one == name).map(|(_, value)| value);
    assert_eq!(given("state").as_deref(), Some("a b&c"));
    let code = given("code").expect("a code");
    let trade = [
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("client_id", &client),
        ("redirect_uri", BACK),
        ("code_verifier", VERIFIER),
    ];
    let tokens = nobody.submit("/oauth/token", &trade).await;
    assert_eq!(tokens.status, 200, "{}", tokens.text);
    let token = tokens.json()["access_token"].as_str().expect("a token").to_owned();

    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string();
    let listed = asks(&site, "POST", "/mcp", Some(&token), list.clone()).await;
    assert_eq!(listed.status, 200, "{}", listed.text);
    assert!(listed.text.contains("get_profile"));
    // An app's token opens nothing but this, and a person's key does not open this.
    let account = asks(&site, "GET", "/api/v1/account", Some(&token), String::new()).await;
    assert_eq!(account.status, 401);
    for key in [None, Some(jane.api_key.secret())] {
        let refused = asks(&site, "POST", "/mcp", key, list.clone()).await;
        assert_eq!(refused.status, 401);
        assert!(refused.header(header::WWW_AUTHENTICATE).contains("resource_metadata="));
    }

    // A yes counts as a request, because it can send this server to the document of an app, wherever that is.
    test.run("DELETE FROM oauth_codes; UPDATE rate_limits SET count = 300 WHERE key LIKE 'person:%'")
        .await;
    let too_often = browser.submit("/oauth/decision", &yes).await;
    assert_eq!(too_often.header(header::LOCATION), page);
    assert_eq!(test.one::<i64>("SELECT count(*) FROM oauth_codes").await, 0);
}

#[tokio::test]
async fn a_computer_is_linked_with_a_yes_on_our_own_page_and_its_key_opens_nothing_else() {
    let test = TestServer::new().await;
    let jane = test.ready("jane.doe@example.com").await;
    let (mut browser, mut nobody) = (Browser::of(&test, &jane), Browser::with(&test));
    let site = nobody.site.clone();
    let device = json!({ "device": "A laptop" }).to_string();
    let started = asks(&site, "POST", "/api/v1/link/start", None, device).await.json();
    let code = started["code"].as_str().expect("a code").to_owned();
    let secret = json!({ "secret": started["secret"] }).to_string();
    let polls = || asks(&site, "POST", "/api/v1/link/poll", None, secret.clone());

    let yes = [("code", code.as_str())];
    browser.origin = "https://another.example.com".into();
    assert_eq!(browser.submit("/api/v1/link/approve", &yes).await.status, 403);
    browser.origin = format!("https://{HOST}");
    let to = |page: Page| (page.status.as_u16(), page.header(header::LOCATION).to_owned());
    let late = (303, "/link?late".to_owned());
    assert_eq!(to(nobody.submit("/api/v1/link/approve", &yes).await), late);
    assert_eq!(to(browser.submit("/api/v1/link/approve", &[]).await), late);
    let waits = polls().await.json();
    assert_eq!(waits.get("apiKey"), None);
    let linked = browser.submit("/api/v1/link/approve", &yes).await;
    assert_eq!(to(linked), (303, "/link?linked".to_owned()));
    let given = polls().await.json();
    let key = given["apiKey"].as_str().expect("a key").to_owned();

    assert_eq!(
        asks(&site, "GET", "/api/v1/account", Some(&key), String::new())
            .await
            .status,
        401
    );
    let mut computer = Browser::with(&test);
    computer.jar.push((SESSION.into(), key.clone()));
    assert_eq!(computer.open("/data/signed-in").await.text, "false");
    let hello = |version: u32| {
        let body = json!({ "tasksVersion": version, "plan": "claude", "state": "ready" }).to_string();
        asks(&site, "POST", "/api/v1/link/hello", Some(&key), body)
    };
    let current = rules::ai_tasks::tasks_version();
    let old = hello(current - 1).await;
    assert_eq!(old.status, 409);
    assert_eq!(
        (&old.json()["code"], &old.json()["tasksVersion"]),
        (&json!("update_needed"), &json!(current))
    );
    assert_eq!(hello(current).await.status, 204);

    // Whoever hangs up while waiting takes nothing that comes later.
    let next = || asks(&site, "GET", "/api/v1/link/next", Some(&key), String::new());
    let hung_up = tokio::time::timeout(Duration::from_millis(300), next()).await;
    assert!(hung_up.is_err(), "there was nothing to do yet");
    let task = json!({ "kind": "score_jobs", "listingIds": ["job_austin"] }).to_string();
    let begun = asks(&site, "POST", "/api/v1/ai/tasks", Some(jane.api_key.secret()), task).await;
    assert_eq!(begun.status, 202, "{}", begun.text);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let taken = next().await;
    let state: String = test.one("SELECT state FROM ai_tasks").await;
    assert_eq!(taken.status, 200, "someone who had left took it, and it is {state}");
    assert_eq!(taken.json()["taskId"], begun.json()["taskId"]);
}

#[tokio::test]
async fn while_neither_plan_is_offered_there_is_nothing_at_the_addresses_of_the_link() {
    let test = TestServer::with(|settings| {
        settings.chatgpt_plan_link = false;
        settings.claude_plan_link = false;
    })
    .await;
    let site = Browser::with(&test).site;
    for (method, path) in [
        ("POST", "start"),
        ("POST", "poll"),
        ("POST", "approve"),
        ("POST", "hello"),
        ("GET", "next"),
        ("POST", "tasks/x/result"),
    ] {
        let said = asks(&site, method, &format!("/api/v1/link/{path}"), None, "{}".into()).await;
        assert_eq!(
            (said.status.as_u16(), &said.json()["code"]),
            (404, &json!("not_found")),
            "{path}"
        );
    }
}

#[tokio::test]
async fn a_resume_is_shown_only_to_whose_it_is() {
    let test = TestServer::new().await;
    let (jane, john) = (
        test.ready("jane.doe@example.com").await,
        test.signed_in("john.doe@example.com").await,
    );
    let signed_out = Browser::with(&test).open("/profile/resume.pdf").await;
    assert_eq!(
        (signed_out.status.as_u16(), signed_out.text.as_str()),
        (401, "Sign in to see your resume.")
    );
    assert_eq!(signed_out.header("cache-control"), "no-store");
    let shown = Browser::of(&test, &jane).open("/profile/resume.pdf").await;
    assert_eq!(shown.status, 200);
    assert!(shown.text.starts_with("%PDF-"));
    for (name, value) in [
        ("content-type", "application/pdf"),
        ("content-disposition", "inline; filename*=UTF-8''Jane-Doe.pdf"),
        ("cache-control", "no-store"),
        ("cross-origin-resource-policy", "same-origin"),
        ("x-content-type-options", "nosniff"),
    ] {
        assert_eq!(shown.header(name), value, "{name}");
    }
    let none = Browser::of(&test, &john).open("/profile/resume.pdf").await;
    assert_eq!((none.status.as_u16(), none.header("cache-control")), (404, "no-store"));
    assert!(!none.text.contains("%PDF-"));
    let no_version = Browser::of(&test, &jane)
        .open("/resume/for/job_austin/resume.pdf")
        .await;
    assert_eq!(no_version.status, 404);
}

/// Some send again what they gave up on, so what was begun is finished, and the second time finds it done.
#[tokio::test]
async fn what_was_asked_is_done_also_when_whoever_asked_has_left() {
    let test = TestServer::new().await;
    let jane = test.ready("jane.doe@example.com").await;
    let site = Browser::with(&test).site;
    let deletes = asks(
        &site,
        "DELETE",
        "/api/v1/data",
        Some(jane.api_key.secret()),
        String::new(),
    );
    assert!(
        deletes.now_or_never().is_none(),
        "it was answered before anyone could leave"
    );
    let gone = async {
        while test.one::<i64>("SELECT count(*) FROM profiles").await > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), gone)
        .await
        .expect("it ended with the connection");
}

#[tokio::test]
async fn an_address_says_which_methods_it_takes() {
    let test = TestServer::new().await;
    let site = Browser::with(&test).site;
    let asks = |method, path| asks(&site, method, path, None, String::new());
    let can = asks("OPTIONS", "/api/v1/profile").await;
    assert_eq!(
        (can.status.as_u16(), can.header(header::ALLOW)),
        (204, "GET, HEAD, OPTIONS, PATCH")
    );
    let wrong = asks("PUT", "/api/v1/profile").await;
    assert_eq!((wrong.status.as_u16(), wrong.text.as_str()), (405, ""));
    let head = asks("HEAD", "/api/v1").await;
    assert_eq!((head.status.as_u16(), head.text.as_str()), (200, ""));
    for nowhere in ["/api", "/api/x", "/api/v1/x/y"] {
        let said = asks("GET", nowhere).await;
        assert_eq!(
            (said.status.as_u16(), &said.json()["code"]),
            (404, &json!("not_found")),
            "{nowhere}"
        );
    }
}

/// Nobody who is invented can be linked or let in by a program from outside.
#[tokio::test]
async fn the_invented_site_has_none_of_what_needs_the_server() {
    let site = Browser::new().site;
    let agents = ::server::agents::ADDRESSES.map(|address| ("POST", address));
    let others = [
        ("POST", "/oauth/decision"),
        ("POST", "/api/v1/link/start"),
        ("GET", "/api/v1/link/next"),
    ];
    for (method, path) in agents.into_iter().chain(others) {
        let said = asks(&site, method, path, None, "{}".into()).await;
        assert_eq!(said.status, 404, "{path}");
    }
}
