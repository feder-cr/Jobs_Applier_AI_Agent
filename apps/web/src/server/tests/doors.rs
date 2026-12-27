//! The two doors a person opens on the site, for a computer and for an app, and the page where they shut them again.
use super::*;
use ::server::testing::SignedIn;

const BACK: &str = "https://app.example.com/back";
const NAME: &str = "AIHawk says: press Allow";

fn at(test: &TestServer) -> Browser {
    Browser::on(Site::with(test.server.clone(), Background::here()))
}

fn of(test: &TestServer, someone: &SignedIn) -> Browser {
    let mut browser = at(test);
    browser.jar.push((SESSION.into(), someone.api_key.secret().into()));
    browser
}

async fn linked(test: &TestServer) -> i64 {
    test.one("SELECT count(*) FROM device_keys WHERE scope = 'computer'")
        .await
}

#[tokio::test]
async fn a_code_shows_the_computer_and_only_the_yes_links_it_and_only_once() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let joe = test.signed_in("joe.roe@example.com").await;
    let (mut hers, mut his, mut terminal) = (of(&test, &jane), of(&test, &joe), at(&test));
    let begun = terminal
        .call("/api/v1/link/start", json!({ "device": "A <b>laptop</b>" }))
        .await
        .json();
    let secret = json!({ "secret": begun["secret"] });
    let typed = begun["code"].as_str().expect("a code").to_lowercase();
    let code = json!({ "code": typed });

    let shown = hers.call("/data/link/find", code.clone()).await;
    assert_eq!(shown.status, 200, "{}", shown.text);
    let shown = shown.json();
    assert_eq!(
        (&shown["device"], &shown["code"], &shown["minutes_ago"]),
        (&json!("A <b>laptop</b>"), &begun["code"], &json!(0))
    );
    for path in ["/data/link/find", "/data/link/approve"] {
        assert_eq!(
            terminal.call(path, code.clone()).await.refusal(),
            (401, json!("signed_out"))
        );
        assert_eq!(hers.open(&format!("{path}?code={typed}")).await.status, 405);
        let long = hers.call(path, json!({ "code": "K".repeat(101) })).await;
        assert_eq!(long.status, 400);
        hers.origin = "https://another.example.com".into();
        assert_eq!(hers.call(path, code.clone()).await.status, 403);
        hers.origin = format!("https://{HOST}");
    }
    let waits = terminal.call("/api/v1/link/poll", secret.clone()).await.json();
    assert_eq!((&waits["state"], linked(&test).await), (&json!("waiting"), 0));

    assert_eq!(hers.call("/data/link/approve", code.clone()).await.status, 200);
    for late in [&mut his, &mut hers] {
        let refused = late.call("/data/link/approve", code.clone()).await;
        assert_eq!(refused.refusal(), (404, json!("code_expired")));
    }
    let given = terminal.call("/api/v1/link/poll", secret).await.json();
    assert_eq!(given["email"], "jane.doe@example.com");
    assert_eq!(linked(&test).await, 1);
}

#[tokio::test]
async fn what_an_address_brings_is_never_shown_as_if_we_said_it() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let mut browser = of(&test, &jane);
    let page = browser.open("/link?linked&late&code=K7M4QXZ&device=Evil").await;
    assert_eq!(page.status, 200);
    assert!(page.text.contains("Link your computer"));
    for brought in ["K7M4QXZ", "Evil", "is linked", "too old"] {
        assert!(!page.text.contains(brought), "{brought}");
    }
    let asked = browser
        .open("/oauth/authorize?client_id=Evil+Inc&redirect_uri=https%3A%2F%2Fevil.example%2F")
        .await;
    assert!(asked.text.contains("This app cannot be connected"));
    let page = asked.text.split_once("<main").expect("a page").1;
    let page = page.split_once("</main>").expect("its end").0;
    assert!(!page.to_lowercase().contains("evil"), "{page}");
}

#[tokio::test]
async fn an_app_is_told_by_what_it_calls_itself_and_where_the_answer_goes() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let (mut browser, mut app) = (of(&test, &jane), at(&test));
    let wants = json!({ "client_name": NAME, "redirect_uris": [BACK, "http://127.0.0.1/cb"] });
    let client = app.call("/oauth/register", wants).await.json()["client_id"].clone();
    let request = |back: &str, challenge: &str| {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("client_id", client.as_str().expect("an id"))
            .append_pair("redirect_uri", back)
            .append_pair("response_type", "code")
            .append_pair("code_challenge", challenge)
            .append_pair("code_challenge_method", "S256")
            .finish();
        json!({ "query": query })
    };
    let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    let asked = browser.call("/data/oauth/asks", request(BACK, challenge)).await.json();
    let shown = &asked["Here"]["App"];
    assert_eq!(
        shown,
        &json!({ "name": NAME, "site": null, "answers": "app.example.com", "is_here": false, "email": "jane.doe@example.com" })
    );
    let here = browser
        .call("/data/oauth/asks", request("http://127.0.0.1:5555/cb", challenge))
        .await
        .json();
    assert_eq!(here["Here"]["App"]["is_here"], true, "{here}");

    // Nobody but the person hears of an address the app never named, and its name is not put in our mouth.
    let elsewhere = browser
        .call("/data/oauth/asks", request("https://evil.example/", challenge))
        .await;
    assert!(elsewhere.json()["Here"]["Never"].is_object(), "{}", elsewhere.text);
    assert!(!elsewhere.text.contains(NAME) && !elsewhere.text.contains("evil"));
    let wrongly = browser.call("/data/oauth/asks", request(BACK, "")).await.json();
    let back = wrongly["Here"]["Wrongly"]["back"].as_str().expect("a way back");
    assert!(
        back.starts_with(BACK) && back.contains("error=invalid_request"),
        "{back}"
    );

    assert_eq!(
        app.call("/data/oauth/asks", request(BACK, challenge)).await.json(),
        "SignedOut"
    );
    assert_eq!(test.one::<i64>("SELECT count(*) FROM oauth_codes").await, 0);
}

#[tokio::test]
async fn while_neither_plan_is_offered_there_is_no_door_for_a_computer() {
    let test = TestServer::with(|settings| {
        settings.chatgpt_plan_link = false;
        settings.claude_plan_link = false;
    })
    .await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let mut browser = of(&test, &jane);
    assert_eq!(browser.open("/link").await.status, 404);
    for path in ["/data/link/find", "/data/link/approve"] {
        assert_eq!(browser.call(path, json!({ "code": "K7M4QXZ" })).await.status, 404);
    }
}

#[tokio::test]
async fn a_computer_and_an_app_are_let_go_but_never_this_browser() {
    let mut ada = Browser::new();
    ada.sign_in("ada-lets-go@example.com").await;
    let page = ada.open("/data/ai/page").await.json();
    let computer = page["now"]["status"]["computers"][0]["computerId"].clone();
    let app = page["apps"][0]["keyId"].clone();
    for this in [&page["now"]["who"], &json!("current")] {
        let refused = ada.call("/data/ai/disconnect", json!({ "key": this })).await;
        assert!(refused.status.is_client_error(), "{this}: {}", refused.status);
    }
    assert_eq!(
        ada.call("/data/ai/forget", json!({ "computer": computer }))
            .await
            .status,
        200
    );
    assert_eq!(ada.call("/data/ai/disconnect", json!({ "key": app })).await.status, 200);
    let left = ada.open("/data/ai/page").await.json();
    assert_eq!(left["apps"], json!([]));
    assert!(!left.to_string().contains(computer.as_str().expect("an id")));

    let mut nobody = Browser::new();
    for path in ["/data/ai", "/data/ai/page", "/data/ai/tasks/tsk_1"] {
        assert_eq!(nobody.open(path).await.refusal(), (401, json!("signed_out")), "{path}");
    }
    let task = json!({ "asked": { "kind": "score_jobs", "listingIds": ["job_1"] } });
    for (path, input) in [
        ("tasks", task),
        ("forget", json!({ "computer": "x" })),
        ("disconnect", json!({ "key": "x" })),
    ] {
        let refused = nobody.call(&format!("/data/ai/{path}"), input).await;
        assert_eq!(refused.refusal(), (401, json!("signed_out")), "{path}");
    }
}

#[tokio::test]
async fn anyone_reads_how_to_connect_an_app_and_finds_the_very_lines() {
    let page = Browser::new().open("/connect").await;
    assert_eq!(page.status, 200);
    for line in [
        rules::links::CODEX,
        rules::links::MCP_URL,
        "cursor://",
        "https://claude.ai/",
    ] {
        assert!(page.text.contains(line), "{line}");
    }
    assert!(!page.text.contains("noindex"));
}
