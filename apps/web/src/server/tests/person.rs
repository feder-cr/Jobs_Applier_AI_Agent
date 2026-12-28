//! The profile, the packs and the account, as the pages ask for them.
use super::*;
use contract::MAX_RESUME_BYTES;

pub(super) const PDF: &[u8] = b"%PDF-1.7\n%an invented resume\n%%EOF";

impl Browser {
    async fn upload(&mut self, name: &str, bytes: Vec<u8>) -> Page {
        self.send_file("/data/resume", name, bytes).await
    }

    pub(super) async fn send_file(&mut self, path: &str, name: &str, bytes: Vec<u8>) -> Page {
        let (session, value) = self.jar.first().cloned().unwrap_or_default();
        let request = Request::post(path)
            .header(header::HOST, HOST)
            .header("x-vercel-ip-country", "DE")
            .header(header::ORIGIN, &self.origin)
            .header(header::COOKIE, format!("{session}={value}"))
            .header(header::CONTENT_TYPE, "application/pdf")
            .header("x-file-name", rules::links::encoded(name))
            .body(Body::from(bytes))
            .expect("a request");
        let answer = self.site.clone().oneshot(request).await.expect("it always answers");
        let (parts, body) = answer.into_parts();
        let text = body.collect().await.expect("a whole body").to_bytes();
        Page {
            status: parts.status,
            headers: parts.headers,
            text: String::from_utf8_lossy(&text).into_owned(),
        }
    }
}

pub(super) async fn signed_in(email: &str) -> Browser {
    let mut browser = Browser::new();
    browser.sign_in(email).await;
    browser
}

#[tokio::test]
async fn a_resume_fills_in_what_is_empty_and_nothing_that_the_person_wrote() {
    let mut new = signed_in("new-resume@example.com").await;
    let patch = json!({ "patch": { "details": { "firstName": "Adelaide" } } });
    assert_eq!(new.call("/data/profile/save", patch).await.status, 200);
    let name = "Ada Rossi & co, naïve 100%.pdf";
    let read = new.upload(name, PDF.to_vec()).await;
    assert_eq!(read.status, 200, "{}", read.text);
    let profile = read.json();
    assert_eq!(profile["resume"]["fileName"], name);
    assert_eq!(profile["details"]["firstName"], "Adelaide");
    assert_ne!(profile["details"]["lastName"], "");
    assert_eq!(new.open("/data/profile").await.json()["profile"], profile, "it is kept");
}

#[tokio::test]
async fn the_work_in_a_resume_is_looked_over_once_on_the_way_to_an_application() {
    let mut new = signed_in("new-background@example.com").await;
    assert!(new.open("/data/resume/background").await.json().is_null());
    assert_eq!(new.open("/data/jobs/around").await.json()["to_check"], false);
    let uploaded = new.upload("ada.pdf", PDF.to_vec()).await.json();
    assert_eq!(uploaded["ready"]["toCheck"], true);
    let file = &uploaded["resume"]["uploadedAt"];
    assert_eq!(new.open("/data/jobs/around").await.json()["to_check"], true);

    let mut read = new.open("/data/resume/background").await.json();
    assert!(read["work"].is_array() && read["basics"]["name"] == "", "{read}");
    read["work"] = json!([{
        "name": "Marlin", "position": "Baker", "location": null, "startDate": "2021-03", "endDate": null, "highlights": []
    }]);
    let checked = new
        .call(
            "/data/resume/background/check",
            json!({ "file": file, "document": read }),
        )
        .await;
    assert_eq!(checked.json()["ready"]["toCheck"], false, "{}", checked.text);
    assert_eq!(new.open("/data/resume/background").await.json()["work"], read["work"]);
    assert_eq!(new.open("/data/jobs/around").await.json()["to_check"], false);
    let late = json!({ "file": "2026-01-01T00:00:00.000Z", "document": read });
    let late = new.call("/data/resume/background/check", late).await;
    assert_eq!(late.refusal(), (409, json!("resume_changed")), "of another PDF");
    read["work"][0]["startDate"] = json!("spring");
    let refused = new
        .call(
            "/data/resume/background/check",
            json!({ "file": file, "document": read }),
        )
        .await;
    assert!(refused.status.is_client_error(), "{}", refused.text);
}

#[tokio::test]
async fn a_file_that_is_no_resume_is_refused_in_words_and_the_old_one_stays() {
    let mut ada = signed_in("ada-files@example.com").await;
    let had = ada.open("/data/profile").await.json()["profile"]["resume"].clone();
    assert!(had.is_object());
    let too_large = ada.upload("ada.pdf", vec![b'%'; MAX_RESUME_BYTES + 1]).await;
    assert_eq!(too_large.refusal(), (413, json!("resume_too_large")));
    // So much that nobody reads it to its end.
    let far_too_large = ada.upload("ada.pdf", vec![b'%'; MAX_RESUME_BYTES + 500_000]).await;
    assert_eq!(far_too_large.status, 413);
    let no_pdf = ada.upload("ada.pdf", b"<html>".to_vec()).await;
    assert_eq!(no_pdf.status, 422, "{}", no_pdf.text);
    assert_eq!(ada.open("/data/profile").await.json()["profile"]["resume"], had);
}

#[tokio::test]
async fn nothing_of_a_person_is_given_or_changed_without_their_key() {
    let mut nobody = Browser::new();
    for path in ["profile", "packs", "packs/purchase?id=pur_1", "account", "you"] {
        let read = nobody.open(&format!("/data/{path}")).await;
        assert_eq!(read.refusal(), (401, json!("signed_out")), "{path}");
    }
    for (path, input) in [
        ("profile/save", json!({ "patch": {} })),
        ("resume/delete", json!({})),
        ("packs/buy", json!({ "applications": 100 })),
        ("account/sign-out", json!({ "key": "key_claude" })),
        ("account/delete", json!({ "typed": "delete my data" })),
    ] {
        let changed = nobody.call(&format!("/data/{path}"), input).await;
        assert_eq!(changed.refusal(), (401, json!("signed_out")), "{path}");
    }
    assert_eq!(nobody.upload("ada.pdf", PDF.to_vec()).await.status, 401);
}

#[tokio::test]
async fn everything_is_deleted_only_with_the_typed_words() {
    let mut ada = signed_in("ada-deletes@example.com").await;
    for typed in ["", "delete", "yes"] {
        let refused = ada.call("/data/account/delete", json!({ "typed": typed })).await;
        assert_eq!(refused.status, 400, "{typed}");
    }
    assert!(ada.open("/data/profile").await.json()["profile"]["resume"].is_object());
    let deleted = ada
        .call("/data/account/delete", json!({ "typed": " Delete my data" }))
        .await;
    assert_eq!(deleted.status, 200, "{}", deleted.text);
    assert!(ada.open("/data/profile").await.json()["profile"]["resume"].is_null());
}

#[tokio::test]
async fn a_checkout_opens_for_the_packs_there_are_and_only_who_started_it_sees_the_purchase() {
    let mut ada = signed_in("ada-buys@example.com").await;
    for size in [0, 3, 101, -100] {
        let refused = ada.call("/data/packs/buy", json!({ "applications": size })).await;
        assert_eq!(refused.status, 400, "{size}");
    }
    let started = ada.call("/data/packs/buy", json!({ "applications": 100 })).await;
    assert_eq!(started.status, 200, "{}", started.text);
    let checkout = started.json();
    let id = checkout
        .as_str()
        .and_then(|address| address.split_once("purchase="))
        .expect("an address")
        .1;
    let read = format!("/data/packs/purchase?id={id}");
    let mine = ada.open(&read).await.json();
    assert_eq!(
        (&mine["purchase"]["status"], &mine["left"]),
        (&json!("pending"), &json!(15))
    );
    let page = ada.open(&format!("/packs/done?purchase={id}&status=succeeded")).await;
    assert!(page.text.contains("Waiting for the payment"), "an address is no proof");

    // The same site, and another person.
    let mut other = Browser {
        site: ada.site.clone(),
        jar: vec![],
        origin: ada.origin.clone(),
    };
    let page = other.open(&format!("/packs/done?purchase={id}")).await;
    assert!(page.status.is_success() && page.text.contains("Back from the checkout"));
    other.sign_in("bea@example.com").await;
    assert!(other.open(&read).await.json().is_null());
    let page = other.open(&format!("/packs/done?purchase={id}")).await;
    assert!(page.text.contains("We do not know this purchase"));
}

#[tokio::test]
async fn each_page_about_the_person_is_there_without_scripts() {
    let mut ada = signed_in("ada-reads@example.com").await;
    for (path, words) in [
        ("/start?step=details", "Save and go on"),
        ("/profile", "What was sent before stays as it was."),
        ("/packs", "Pay $15"),
        ("/account", "Everything that can use AIHawk as you."),
        ("/you", "ada-reads@example.com"),
    ] {
        let page = ada.open(path).await;
        assert_eq!(page.status, 200, "{path}");
        assert!(page.text.contains(words), "{path} says {words}");
        assert!(!page.text.contains(" style="), "{path} has a style the policy refuses");
    }
}
