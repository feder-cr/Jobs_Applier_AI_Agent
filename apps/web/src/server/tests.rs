//! The whole site as a visitor meets it, without a browser: what each address answers, and with which headers.
mod apps;
mod doors;
mod person;
mod resume;
mod visitor;

use super::*;
use ::server::testing::TestServer;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use dioxus::server::ServerFunction;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const HOST: &str = "aihawk.example.com";

/// A browser: it keeps its cookies.
struct Browser {
    site: Router,
    jar: Vec<(String, String)>,
    origin: String,
}

struct Page {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

impl Page {
    fn header(&self, name: impl header::AsHeaderName) -> &str {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or_else(|_| panic!("this is no JSON: {}", self.text))
    }

    /// The refusal in the answer of a server function.
    fn refusal(&self) -> (u16, Value) {
        (self.status.as_u16(), self.json()["data"]["code"].clone())
    }

    fn policy(&self) -> &str {
        self.header(header::CONTENT_SECURITY_POLICY)
    }

    fn nonce(&self) -> &str {
        let after = self.policy().split_once("'nonce-").expect("a nonce").1;
        after.split_once('\'').expect("its end").0
    }
}

impl Browser {
    fn on(site: Site) -> Self {
        Self {
            site: router(site),
            jar: Vec::new(),
            origin: format!("https://{HOST}"),
        }
    }

    /// On the site where all is invented.
    fn new() -> Self {
        Self::on(Site::invented(Background::here()))
    }

    async fn send(&mut self, method: Method, path: &str, kind: &str, body: String) -> Page {
        let mut request = Request::builder()
            .method(method.clone())
            .uri(path)
            .header(header::HOST, HOST)
            .header("x-vercel-ip-country", "DE");
        if !self.jar.is_empty() {
            let pairs: Vec<String> = self.jar.iter().map(|(name, value)| format!("{name}={value}")).collect();
            request = request.header(header::COOKIE, pairs.join("; "));
        }
        if method != Method::GET {
            request = request
                .header(header::ORIGIN, &self.origin)
                .header(header::CONTENT_TYPE, kind);
        }
        let request = request.body(Body::from(body)).expect("a request");
        let answer = self.site.clone().oneshot(request).await.expect("it always answers");
        let (parts, body) = answer.into_parts();
        for cookie in parts.headers.get_all(header::SET_COOKIE) {
            let cookie = cookie.to_str().expect("letters");
            let (name, value) = cookie
                .split_once(';')
                .expect("options")
                .0
                .split_once('=')
                .expect("a pair");
            self.jar.retain(|(kept, _)| kept != name);
            if !cookie.contains("Max-Age=0") {
                self.jar.push((name.into(), value.into()));
            }
        }
        let text = body.collect().await.expect("a whole body").to_bytes();
        Page {
            status: parts.status,
            headers: parts.headers,
            text: String::from_utf8_lossy(&text).into_owned(),
        }
    }

    async fn open(&mut self, path: &str) -> Page {
        self.send(Method::GET, path, "", String::new()).await
    }

    async fn call(&mut self, path: &str, input: Value) -> Page {
        self.send(Method::POST, path, "application/json", input.to_string())
            .await
    }

    async fn sign_in(&mut self, email: &str) -> Page {
        let started = self.call("/data/sign-in/start", json!({ "email": email })).await;
        assert_eq!(started.status, 200, "{}", started.text);
        let proof = json!({ "sign_in_id": started.json()["signInId"], "code": "12345678" });
        self.call("/data/sign-in/verify", proof).await
    }

    fn cookie(&self, name: &str) -> Option<&str> {
        self.jar
            .iter()
            .find(|(kept, _)| kept == name)
            .map(|(_, value)| value.as_str())
    }
}

const SESSION: &str = "__Host-aihawk";
const DARK: &str = rules::look::DARK_COOKIE;

fn is_dark(page: &Page) -> bool {
    let root = page.text.split_once("<html").expect("a page").1;
    root.split_once('>')
        .expect("the end of its tag")
        .0
        .contains(ui::DARK_ROOT)
}

#[tokio::test]
async fn a_page_takes_nothing_from_another_site_but_logos_and_cannot_be_framed() {
    let page = Browser::new().open("/sign-in").await;
    let nonce = page.nonce();
    let rules: Vec<(&str, &str)> = page
        .policy()
        .split("; ")
        .filter_map(|part| part.split_once(' '))
        .collect();
    let rule = |name| rules.iter().find(|(one, _)| *one == name).map(|(_, value)| *value);
    let hash = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, Sha256::digest("display:none"));
    assert_eq!(rule("default-src"), Some("'self'"));
    let scripts = format!("'self' 'nonce-{nonce}' 'strict-dynamic' 'wasm-unsafe-eval'");
    assert_eq!(rule("script-src"), Some(scripts.as_str()));
    assert_eq!(rule("style-src"), Some(format!("'self' 'nonce-{nonce}'").as_str()));
    assert_eq!(
        rule("style-src-attr"),
        Some(format!("'unsafe-hashes' 'sha256-{hash}'").as_str())
    );
    assert_eq!(rule("img-src"), Some("'self' data: blob: https://logos.context.dev"));
    assert_eq!(rule("connect-src"), Some("'self'"));
    assert_eq!(rule("form-action"), Some("'self'"));
    for nothing in ["object-src", "frame-src", "base-uri", "frame-ancestors"] {
        assert_eq!(rule(nothing), Some("'none'"), "{nothing}");
    }
    let others = rules.iter().filter(|(name, _)| *name != "img-src");
    assert!(
        others
            .clone()
            .all(|(_, value)| !value.contains("http") && !value.contains('*'))
    );
    assert!(
        others
            .clone()
            .all(|(_, value)| !value.contains("unsafe-inline") && !value.contains("'unsafe-eval'"))
    );
}

#[tokio::test]
async fn only_the_consent_page_may_send_its_form_on_to_another_app() {
    let mut browser = Browser::new();
    assert!(
        !browser
            .open("/oauth/authorize?client_id=x")
            .await
            .policy()
            .contains("form-action")
    );
    assert!(
        browser
            .open("/applications/oauth")
            .await
            .policy()
            .contains("form-action 'self'")
    );
}

#[tokio::test]
async fn every_answer_has_the_security_headers_and_only_pages_have_a_policy() {
    let mut browser = Browser::new();
    let pages = [
        "/",
        "/jobs",
        "/applications/app_1/review",
        "/oauth/authorize",
        "/apiary",
        "/sign-in",
    ];
    let others = [
        "/api/v1",
        "/mcp",
        "/.well-known/x",
        "/robots.txt",
        "/sitemap.xml",
        "/data/me",
    ];
    for path in pages.into_iter().chain(others) {
        let answer = browser.open(path).await;
        assert_eq!(answer.header("x-content-type-options"), "nosniff", "{path}");
        assert_eq!(answer.header("x-frame-options"), "DENY", "{path}");
        assert!(
            answer.header("strict-transport-security").contains("max-age=63072000"),
            "{path}"
        );
        assert_eq!(
            !answer.policy().is_empty(),
            pages.contains(&path),
            "{path} {}",
            answer.status
        );
    }
}

#[tokio::test]
async fn each_page_has_a_nonce_of_its_own_and_every_script_and_style_in_it_has_that_one() {
    let mut browser = Browser::new();
    browser.sign_in("ada@example.com").await;
    let mut seen = Vec::new();
    for path in ["/sign-in?next=/jobs", "/jobs", "/nothing/here", "/oauth/authorize"] {
        let page = browser.open(path).await;
        let nonce = page.nonce().to_owned();
        assert_eq!(nonce.len(), 24);
        for tag in ["<script", "<style"] {
            for rest in page.text.split(tag).skip(1) {
                let tag = rest.split_once('>').expect("the end of a tag").0;
                assert!(tag.contains(&format!("nonce=\"{nonce}\"")), "{path}: {tag}");
            }
        }
        assert!(!page.text.contains(" style="), "{path}");
        assert!(!seen.contains(&nonce));
        seen.push(nonce);
    }
}

#[tokio::test]
async fn a_page_of_words_comes_without_a_script() {
    let mut browser = Browser::new();
    for path in ["/about", "/terms", "/privacy"] {
        let page = browser.open(path).await;
        assert_eq!(page.status, 200, "{path}");
        assert!(!page.text.contains("<script"), "{path}");
        assert_eq!(page.header(header::CACHE_CONTROL), "private, no-cache");
    }
    let page = browser.open("/sign-in").await;
    assert!(page.text.contains("<script"));
    assert_eq!(page.header(header::CACHE_CONTROL), "private, no-store");
}

#[tokio::test]
async fn signing_in_keeps_the_key_in_a_cookie_no_script_can_read_and_tells_the_page_nothing_of_it() {
    let mut browser = Browser::new();
    let answer = browser.sign_in("new.person@example.com").await;
    assert_eq!((answer.status.as_u16(), answer.json()), (200, json!(true)));
    let key = browser.cookie(SESSION).expect("the key").to_owned();
    assert!(key.starts_with("ahk_"));
    // What a browser asks of a __Host- cookie: secure, for the whole site, and no domain.
    assert_eq!(
        answer.header(header::SET_COOKIE),
        format!("{SESSION}={key}; Path=/; Max-Age=15552000; HttpOnly; Secure; SameSite=Lax")
    );
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
    let me = browser.open("/data/me").await;
    assert_eq!(me.json()["name"], "new.person@example.com");
    // Whoever is in has no use for the page to sign in.
    let page = browser.open("/sign-in?next=/packs%3Fx=1%26y=%25").await;
    assert_eq!(
        (page.status.as_u16(), page.header(header::LOCATION)),
        (303, "/packs?x=1&y=%")
    );
}

#[tokio::test]
async fn a_wrong_code_leaves_no_cookie_and_says_how_many_tries_are_left() {
    let mut browser = Browser::new();
    let started = browser
        .call("/data/sign-in/start", json!({ "email": "ada@example.com" }))
        .await
        .json();
    let proof = json!({ "sign_in_id": started["signInId"], "code": "11111111" });
    let answer = browser.call("/data/sign-in/verify", proof).await;
    assert_eq!(answer.refusal(), (400, json!("wrong_code")));
    assert_eq!(answer.json()["data"]["extra"]["triesLeft"], 4);
    assert!(browser.jar.is_empty());
    let nobody = browser.call("/data/sign-in/start", json!({ "email": " " })).await;
    assert_eq!(nobody.refusal(), (400, json!("invalid")));
}

#[tokio::test]
async fn someone_without_a_key_or_with_one_that_opens_nothing_is_sent_to_sign_in_and_back() {
    let mut browser = Browser::new();
    for key in [None, Some("ahk_nothing")] {
        browser.jar = key.map(|key| (SESSION.into(), key.into())).into_iter().collect();
        assert_eq!(browser.open("/data/me").await.json(), Value::Null);
        let page = browser.open("/inbox?message=a%20b&cursor=x").await;
        let to = "/sign-in?next=%2Finbox%3Fmessage%3Da%2520b%26cursor%3Dx";
        assert_eq!((page.status.as_u16(), page.header(header::LOCATION)), (303, to));
        // Where it leads comes back to the same page, letter for letter.
        let back = browser.open(to).await;
        assert_eq!(back.status, 200);
        let was = std::mem::take(&mut browser.jar);
        browser.sign_in("ada@example.com").await;
        let on = browser.open(to).await;
        assert_eq!(on.header(header::LOCATION), "/inbox?message=a%20b&cursor=x");
        browser.jar = was;
    }
}

#[tokio::test]
async fn an_address_of_another_site_is_no_way_back() {
    let mut browser = Browser::new();
    browser.sign_in("ada@example.com").await;
    for to in ["https://evil.example", "//evil.example", "/\\evil.example", ""] {
        let address = format!(
            "/sign-in?next={}",
            percent_encoding::utf8_percent_encode(to, percent_encoding::NON_ALPHANUMERIC)
        );
        assert_eq!(
            browser.open(&address).await.header(header::LOCATION),
            rules::next::HOME,
            "{to}"
        );
    }
}

#[tokio::test]
async fn signing_out_forgets_the_cookie_also_when_the_server_cannot_be_told() {
    let mut browser = Browser::new();
    browser.sign_in("ada@example.com").await;
    assert_eq!(browser.call("/data/sign-out", json!({})).await.status, 200);
    assert_eq!(browser.cookie(SESSION), None);

    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let mut browser = Browser::on(Site::with(test.server.clone(), Background::here()));
    browser.jar = vec![(SESSION.into(), jane.api_key.secret().into())];
    assert_eq!(browser.open("/data/signed-in").await.json(), true);
    test.run("ALTER TABLE device_keys RENAME TO away").await;
    let answer = browser.call("/data/sign-out", json!({})).await;
    assert_eq!(answer.status, 503);
    assert_eq!(browser.cookie(SESSION), None);
}

#[tokio::test]
async fn aihawk_is_light_until_someone_who_is_signed_in_switches_dark_mode_on_and_again_when_they_sign_out() {
    let mut browser = Browser::new();
    browser.sign_in("ada@example.com").await;
    assert!(!is_dark(&browser.open("/jobs").await));
    let kept = browser.call("/data/look", json!({ "on": true })).await;
    assert_eq!(
        kept.header(header::SET_COOKIE),
        format!("{DARK}=1; Path=/; Max-Age=31536000; HttpOnly; Secure; SameSite=Lax")
    );
    assert!(is_dark(&browser.open("/jobs").await));
    // The switch is for who is signed in, so what anyone can open stays light.
    browser.call("/data/sign-out", json!({})).await;
    assert!(!is_dark(&browser.open("/").await));
    // This browser still knows it when they come back.
    browser.sign_in("ada@example.com").await;
    assert!(is_dark(&browser.open("/").await) && is_dark(&browser.open("/about").await));
    // Signed out from another device: the key is still in this browser, and opens nothing.
    let real = browser.jar.clone();
    browser.jar = vec![(DARK.into(), "1".into()), (SESSION.into(), "ahk_nothing".into())];
    assert!(!is_dark(&browser.open("/").await));
    browser.jar = real;
    let answer = browser.call("/data/look", json!({ "on": "yes" })).await;
    assert_eq!(answer.refusal(), (400, json!("invalid")));
    browser.origin = "https://evil.example".into();
    assert_eq!(
        browser.call("/data/look", json!({ "on": false })).await.refusal(),
        (403, json!("other_site"))
    );
    assert!(is_dark(&browser.open("/jobs").await));
    browser.origin = format!("https://{HOST}");
    browser.call("/data/look", json!({ "on": false })).await;
    assert!(!is_dark(&browser.open("/jobs").await));
    assert_eq!(browser.cookie(DARK), None);
}

#[tokio::test]
async fn nothing_changes_for_a_page_of_another_site() {
    let mut browser = Browser::new();
    browser.origin = "https://evil.example".into();
    let all = ServerFunction::collect();
    // Elsewhere nobody looks where a change comes from.
    assert!(all.iter().all(|one| one.path().starts_with("/data/")));
    let changes: Vec<_> = all.iter().filter(|one| one.method() != Method::GET).collect();
    assert!(changes.iter().any(|one| one.path() == "/data/application/approve"));
    for one in changes {
        assert_eq!(
            browser.call(one.path(), json!({})).await.refusal(),
            (403, json!("other_site")),
            "{}",
            one.path()
        );
    }
}

#[tokio::test]
async fn what_is_nowhere_is_a_404_in_words() {
    let mut browser = Browser::new();
    let page = browser.open("/no/such/page").await;
    assert_eq!(page.status, 404);
    assert!(page.text.contains("There is no page here"));
    browser.sign_in("ada@example.com").await;
    let page = browser.open("/no/such/page").await;
    assert_eq!(page.status, 404);
    assert!(page.text.contains("There is no page here") && page.text.contains("Ada Rossi"));
}

#[tokio::test]
async fn each_page_has_one_address_and_what_is_written_differently_leads_there() {
    let mut browser = Browser::new();
    for (written, right) in [
        ("/terms/", "/terms"),
        ("/jobs/?title=R%26D", "/jobs?title=R%26D"),
        ("//", "/"),
        ("/applications//app_1/", "/applications/app_1"),
        ("/api/v1/keys/", "/api/v1/keys"),
        // Never to the server of someone else: a browser reads both of these as the start of one.
        ("//evil.example/", "/evil.example"),
        ("/\\evil.example/", "/evil.example"),
        ("/%2F%2Fevil.example/", "/%2F%2Fevil.example"),
        // A program sends the letters themselves, where a browser writes a code for each.
        ("/caf\u{e9}/", "/caf%C3%A9"),
    ] {
        let page = browser.open(written).await;
        let to = page.header(header::LOCATION);
        assert_eq!((page.status.as_u16(), to), (308, right), "{written}");
        assert_eq!(page.header("x-content-type-options"), "nosniff");
    }
    for right in ["/", "/terms", "/terms?a=//b/", "/%2F%2Fevil.example"] {
        assert!(!browser.open(right).await.status.is_redirection(), "{right}");
    }
}

#[tokio::test]
async fn more_than_a_page_may_send_is_refused_in_words_the_page_can_show() {
    let more = json!({ "on": "x".repeat(contract::MAX_RESUME_BYTES + 400_000) });
    let answer = Browser::new().call("/data/look", more).await;
    assert_eq!(answer.refusal(), (413, json!("too_large")));
}

#[tokio::test]
async fn a_file_that_is_not_there_is_a_404_and_no_page() {
    let mut browser = Browser::new();
    for path in [
        "/assets/old-dxh1.js",
        "/old.png",
        "/.well-known/nothing",
        "/data/nothing",
    ] {
        let answer = browser.open(path).await;
        assert_eq!(
            (answer.status.as_u16(), answer.text.as_str()),
            (404, "There is nothing here."),
            "{path}"
        );
        assert!(answer.header(header::CONTENT_TYPE).starts_with("text/plain"), "{path}");
    }
}

#[tokio::test]
async fn a_page_that_cannot_be_made_says_so_in_words() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let mut browser = Browser::on(Site::with(test.server.clone(), Background::here()));
    browser.jar = vec![(SESSION.into(), jane.api_key.secret().into())];
    test.run("ALTER TABLE device_keys RENAME TO away").await;
    let page = browser.open("/jobs").await;
    assert_eq!(page.status, 500);
    assert!(page.header(header::CONTENT_TYPE).starts_with("text/html"));
    assert!(page.text.contains("This page did not open"), "{}", page.text);
    assert!(!page.text.contains("device_keys"));
}

#[tokio::test]
async fn an_address_typed_before_the_program_was_there_is_filled_in_and_is_in_no_address() {
    let mut browser = Browser::new();
    let form = "email=jane%2Bjobs%40example.com".to_owned();
    let page = browser
        .send(Method::POST, "/sign-in", "application/x-www-form-urlencoded", form)
        .await;
    assert_eq!(page.status, 200);
    assert!(page.text.contains("value=\"jane+jobs@example.com\""));
    let page = browser.open("/sign-in").await.text;
    assert!(!page.contains("jane"));
    // This is the form that sends it.
    assert!(page.contains("<form method=\"post\""));
    // Someone who is in goes on with a GET, so that nothing is sent again.
    browser.sign_in("ada@example.com").await;
    let form = "email=ada%40example.com".to_owned();
    let page = browser
        .send(Method::POST, "/sign-in", "application/x-www-form-urlencoded", form)
        .await;
    assert_eq!(
        (page.status.as_u16(), page.header(header::LOCATION)),
        (303, rules::next::HOME)
    );
}

#[tokio::test]
async fn search_engines_find_the_pages_that_are_for_everyone() {
    let mut browser = Browser::new();
    let robots = browser.open("/robots.txt").await;
    assert_eq!(robots.header(header::CONTENT_TYPE), "text/plain; charset=utf-8");
    assert!(robots.text.contains("Disallow: /api/") && robots.text.contains("/sitemap.xml"));
    let map = browser.open("/sitemap.xml").await;
    assert_eq!(map.header(header::CONTENT_TYPE), "application/xml");
    for path in [
        "app/</loc>",
        "/about</loc>",
        "/connect</loc>",
        "/terms</loc>",
        "/privacy</loc>",
    ] {
        assert!(map.text.contains(path), "{path}");
    }
}

#[tokio::test]
async fn what_one_agrees_to_before_a_code_is_sent_is_said_in_full_with_both_links() {
    let page = Browser::new().open("/sign-in").await.text;
    let says = "Your resume, your details and your applications are kept by AIHawk, which fills in the companies’ forms \
                for you.";
    assert!(page.contains(says));
    assert!(page.contains("href=\"/terms\"") && page.contains("href=\"/privacy\""));
}

#[tokio::test]
async fn the_two_legal_pages_carry_the_date_that_is_stored_with_everyone_who_accepts_them() {
    let mut browser = Browser::new();
    for path in ["/terms", "/privacy"] {
        let page = browser.open(path).await.text;
        let date = format!("datetime=\"{}\"", rules::offer::TERMS_VERSION);
        assert!(page.contains(&date), "{path}");
        assert_eq!(page.matches("Inc.").count(), 1, "{path} says who runs this, once");
    }
}

#[tokio::test]
async fn how_it_works_says_what_it_costs_and_leads_to_the_jobs() {
    let mut browser = Browser::new();
    let page = browser.open("/about").await.text;
    for words in [
        "In packs: $6 for 100, $15 for 250 or $60 for 1,000.",
        "Your first 25 applications are free.",
        "each one is 6 cents",
        "href=\"/\">Look at the jobs<",
        "property=\"og:image\"",
        "rel=\"canonical\" href=\"https://aihawk.app/about\"",
    ] {
        assert!(page.contains(words), "{words}");
    }
    // The app in the picture says of a job what the real one says, and nothing of an AI.
    for words in [
        "The same work and level as in your resume.",
        "Not in your resume",
        "Compared by plain rules, no AI.",
    ] {
        assert!(page.contains(words), "{words}");
    }
    assert!(!page.contains("Judged by"));
    browser.sign_in("ada@example.com").await;
    let page = browser.open("/about").await.text;
    assert!(page.contains("Open AIHawk") && !page.contains("Sign in<"));
}
