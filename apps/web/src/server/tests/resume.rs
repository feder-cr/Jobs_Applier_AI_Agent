//! The resume a person writes, and its versions for one job, as their pages ask for them.
use super::*;

async fn signed_in(email: &str) -> Browser {
    let mut browser = Browser::new();
    browser.sign_in(email).await;
    browser
}

/// What a page sends of the draft it was given, with `name` in it.
fn written(desk: &Value, name: &str, replaces: &Value) -> Value {
    let mut document = desk["draft"]["document"].clone();
    document["basics"]["name"] = json!(name);
    json!({ "draft": { "document": document, "look": desk["draft"]["look"], "unsure": [], "replaces": replaces } })
}

#[tokio::test]
async fn of_two_tabs_the_one_with_the_older_resume_neither_saves_nor_uses_it() {
    let mut ada = signed_in("ada-two-tabs@example.com").await;
    let desk = ada.open("/data/resume/desk").await.json();
    let none = Value::Null;
    let first = ada.call("/data/resume/save", written(&desk, "Ada One", &none)).await;
    assert_eq!(first.status, 200, "{}", first.text);
    let first = first.json();

    // The other tab was opened before that, and knows of no draft.
    let late = ada.call("/data/resume/save", written(&desk, "Ada Two", &none)).await;
    assert_eq!(late.refusal(), (409, json!("draft_changed")));
    let now = ada.open("/data/resume/desk").await.json();
    assert_eq!(now["draft"]["document"]["basics"]["name"], "Ada One");

    // It reads the newer one and writes on. Now the first tab is the older.
    let second = ada.call("/data/resume/save", written(&now, "Ada Three", &first)).await;
    assert_eq!(second.status, 200, "{}", second.text);
    let used = ada.call("/data/resume/use", json!({ "saved": first })).await;
    assert_eq!(
        used.refusal(),
        (409, json!("draft_changed")),
        "only what is on the screen goes along"
    );
    let kept = ada.open("/data/resume/desk").await.json();
    assert_eq!(kept["in_use"], desk["in_use"]);
}

#[tokio::test]
async fn what_is_put_to_use_goes_with_applications_until_something_is_written_again() {
    let mut ada = signed_in("ada-uses@example.com").await;
    let desk = ada.open("/data/resume/desk").await.json();
    assert_eq!(desk["is_used"], false, "a draft was never put to use");
    let saved = ada
        .call("/data/resume/save", written(&desk, "Ada Used", &Value::Null))
        .await
        .json();
    let file = ada.call("/data/resume/use", json!({ "saved": saved })).await;
    assert_eq!(file.status, 200, "{}", file.text);
    assert_eq!(file.json()["fileName"], "Ada-Used.pdf");
    let desk = ada.open("/data/resume/desk").await.json();
    assert_eq!((&desk["is_used"], &desk["in_use"]), (&json!(true), &file.json()));

    let again = ada
        .call("/data/resume/save", written(&desk, "Ada Used Again", &saved))
        .await;
    assert_eq!(again.status, 200, "{}", again.text);
    let desk = ada.open("/data/resume/desk").await.json();
    assert_eq!((&desk["is_used"], &desk["in_use"]), (&json!(false), &file.json()));
}

#[tokio::test]
async fn a_resume_is_drawn_for_its_own_page_and_a_refusal_says_which_characters_no_template_has() {
    let mut ada = signed_in("ada-draws@example.com").await;
    let desk = ada.open("/data/resume/desk").await.json();
    let pages = ada
        .call("/data/resume/pages", written(&desk, "Ada Rossi", &Value::Null))
        .await;
    assert_eq!(pages.status, 200, "{}", pages.text);
    let pages = pages.json();
    let pages = pages.as_array().expect("a list");
    assert!(
        !pages.is_empty()
            && pages
                .iter()
                .all(|page| page.as_str().is_some_and(|page| page.starts_with("<svg")))
    );

    let refused = ada
        .call("/data/resume/pages", written(&desk, "Ada 😀 Rossi", &Value::Null))
        .await;
    assert_eq!(refused.status, 422, "{}", refused.text);
    assert_eq!(refused.json()["data"]["extra"]["characters"], json!(["😀"]));

    ada.origin = "https://example.org".into();
    let elsewhere = ada
        .call("/data/resume/pages", written(&desk, "Ada Rossi", &Value::Null))
        .await;
    assert_eq!(elsewhere.status, 403, "{}", elsewhere.text);
}

#[tokio::test]
async fn a_version_goes_only_to_its_job_and_only_as_the_person_read_it() {
    let mut ada = signed_in("ada-approves@example.com").await;
    let read = "/data/resume/for?listing=lst_005";
    let page = ada.open(read).await.json();
    assert_eq!(page["version"]["made"]["state"], "proposed");
    let mut document = page["version"]["made"]["document"].clone();
    document["basics"]["summary"] = json!("In my own words, and nothing that is not so.");
    let input = json!({ "listing": "lst_005", "document": document });
    let approved = ada.call("/data/resume/for/approve", input.clone()).await;
    assert_eq!(approved.status, 200, "{}", approved.text);
    let page = ada.open(read).await.json();
    assert_eq!(page["version"]["made"]["state"], "approved");
    assert_eq!(
        page["version"]["made"]["document"]["basics"]["summary"],
        document["basics"]["summary"]
    );

    // A yes to a version that nobody made is no version.
    let other = json!({ "listing": "lst_001", "document": document });
    assert_eq!(ada.call("/data/resume/for/approve", other).await.status, 404);
    assert!(ada.open("/data/resume/for?listing=lst_001").await.json()["version"].is_null());

    let deleted = ada
        .call("/data/resume/for/delete", json!({ "listing": "lst_005" }))
        .await;
    assert_eq!(deleted.status, 200, "{}", deleted.text);
    assert!(ada.open(read).await.json()["version"].is_null());
    let missing = ada.open("/data/resume/for?listing=lst_404").await.json();
    assert!(missing.is_null(), "{missing}");
}

#[tokio::test]
async fn no_resume_is_read_or_changed_without_the_key_of_its_person() {
    let mut nobody = Browser::new();
    for path in ["desk", "background", "for?listing=lst_005"] {
        let read = nobody.open(&format!("/data/resume/{path}")).await;
        assert_eq!(read.refusal(), (401, json!("signed_out")), "{path}");
    }
    let desk = signed_in("ada-whose@example.com")
        .await
        .open("/data/resume/desk")
        .await
        .json();
    let draft = written(&desk, "Ada", &Value::Null)["draft"].clone();
    for (path, input) in [
        ("save", json!({ "draft": draft })),
        ("use", json!({ "saved": "2026-12-27T00:00:00Z" })),
        ("read", json!({})),
        ("start", json!({ "replaces": null })),
        (
            "background/check",
            json!({ "file": "2026-12-27T00:00:00Z", "document": draft["document"] }),
        ),
        ("pages", json!({ "draft": draft })),
        ("pdf", json!({ "draft": draft })),
        (
            "for/approve",
            json!({ "listing": "lst_005", "document": draft["document"] }),
        ),
        ("for/delete", json!({ "listing": "lst_005" })),
    ] {
        let changed = nobody.call(&format!("/data/resume/{path}"), input).await;
        assert_eq!(
            changed.refusal(),
            (401, json!("signed_out")),
            "{path}: {}",
            changed.text
        );
    }
}

#[tokio::test]
async fn both_pages_are_there_without_scripts() {
    let mut ada = signed_in("ada-plain@example.com").await;
    for (path, words) in [
        ("/resume", "goes with your applications now."),
        ("/resume/for/lst_005", "Your AI made "),
        ("/resume/for/lst_001", "No resume for this job yet"),
    ] {
        let page = ada.open(path).await;
        assert_eq!(page.status, 200, "{path}");
        assert!(page.text.contains(words), "{path} says {words}");
        assert!(!page.text.contains(" style="), "{path} has a style the policy refuses");
    }
    assert_eq!(ada.open("/resume/for/lst_404").await.status, 404);
}
