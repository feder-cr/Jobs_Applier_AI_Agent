//! The jobs for someone without an account: what they see, what their resume is used for, and where an account begins.
use super::person::{PDF, signed_in};
use super::*;
use contract::MAX_RESUME_BYTES;

const READ: &str = "/data/jobs/resume";

fn fits(page: &Page) -> Vec<bool> {
    let page = page.json();
    let jobs = page["jobs"].as_array().expect("jobs");
    jobs.iter().map(|job| !job["fit"].is_null()).collect()
}

/// The job that a list begins with.
async fn first_job(browser: &mut Browser) -> String {
    let page = browser.open("/data/jobs").await.json();
    page["jobs"][0]["listingId"].as_str().expect("a job").to_owned()
}

#[tokio::test]
async fn the_site_opens_on_jobs_for_everyone_and_a_search_engine_lists_that_and_no_search() {
    let mut browser = Browser::new();
    for path in ["/", "/jobs"] {
        let page = browser.open(path).await;
        assert_eq!(page.status, 200, "{path}");
        for words in [
            "New jobs in Germany",
            "<title>AIHawk: open jobs, and which ones fit your resume</title>",
            "rel=\"canonical\" href=\"https://aihawk.app/\"",
            "name=\"description\"",
            "property=\"og:image\"",
        ] {
            assert!(page.text.contains(words), "{path} has {words}");
        }
        assert!(!page.text.contains("noindex"), "{path}");
    }
    // What a link brings along to say where it was found makes it no other page.
    for path in ["/?utm_source=a", "/jobs?ref=b&prepare=1"] {
        let page = browser.open(path).await.text;
        assert!(
            page.contains("property=\"og:image\"") && !page.contains("noindex"),
            "{path}"
        );
        assert!(
            page.contains("rel=\"canonical\" href=\"https://aihawk.app/\""),
            "{path}"
        );
    }
    let job = first_job(&mut browser).await;
    for path in [
        "/?title=Nurse".into(),
        "/jobs?title=Nurse".into(),
        format!("/?job={job}"),
    ] {
        let page = browser.open(&path).await;
        assert_eq!(page.status, 200, "{path}");
        assert!(
            page.text.contains("noindex") && !page.text.contains("canonical"),
            "{path}"
        );
    }
    // It is the page of whoever is signed in, too, and theirs is nobody else's to find.
    let mut ada = signed_in("ada-opens@example.com").await;
    let page = ada.open("/").await.text;
    assert!(page.contains("Ada Rossi") && page.contains("noindex"));
}

#[tokio::test]
async fn a_visitor_sees_the_jobs_and_nothing_that_needs_an_account() {
    let mut browser = Browser::new();
    let page = browser.open("/").await.text;
    for there in [
        "Add resume",
        "Prepare application",
        ">How it works<",
        ">Sign in<",
        "Workplace",
        // Who gets the resume is a press away, where it is asked for.
        "href=\"/privacy\"",
        "href=\"/terms\"",
        rules::links::REPOSITORY_URL,
    ] {
        assert!(page.contains(there), "{there}");
    }
    let search = browser.open("/jobs?title=Backend+Engineer").await.text;
    let own = signed_in("ada-sees@example.com")
        .await
        .open("/jobs?title=Backend+Engineer")
        .await
        .text;
    for (kept, page) in [
        (">Pick<", &page),
        ("Keep this search", &search),
        ("Tailor resume", &search),
    ] {
        assert!(own.contains(kept), "{kept} is there for whoever is signed in");
        assert!(!page.contains(kept), "{kept}");
    }
    assert!(!search.contains("your AI") && !search.contains("Your AI"));
}

#[tokio::test]
async fn what_stands_around_the_jobs_says_nothing_of_anyone_to_a_visitor() {
    let around = Browser::new().open("/data/jobs/around").await.json();
    assert_eq!(around["country"], "Germany");
    assert_eq!((&around["account"], &around["missing"]), (&Value::Null, &json!([])));
    assert_eq!(around["saved"]["titles"], json!([]));
}

#[tokio::test]
async fn a_page_that_was_drawn_for_someone_is_not_answered_as_a_visitors() {
    let mut ada = signed_in("ada-elsewhere@example.com").await;
    let job = first_job(&mut ada).await;
    let calls = [
        "/data/jobs?mine=true".to_owned(),
        format!("/data/jobs/one?listing={job}&mine=true"),
    ];
    for call in &calls {
        assert_eq!(ada.open(call).await.status, 200, "{call}");
    }
    // Signed out in another tab.
    ada.call("/data/sign-out", json!({})).await;
    for call in &calls {
        assert_eq!(ada.open(call).await.refusal(), (401, json!("signed_out")), "{call}");
        assert_eq!(ada.open(&call.replace("mine=true", "")).await.status, 200, "{call}");
    }
}

#[tokio::test]
async fn the_resume_of_a_visitor_is_compared_with_the_jobs_and_nothing_remembers_it() {
    let mut browser = Browser::new();
    let read = browser.send_file(READ, "Ada Rossi.pdf", PDF.to_vec()).await;
    assert_eq!(read.status, 200, "{}", read.text);
    assert_eq!(read.header(header::CACHE_CONTROL), "no-store");
    assert!(read.headers.get(header::SET_COOKIE).is_none());
    let read = read.json();
    let search = read["search"].as_str().expect("a search");
    assert!(search.contains("title=") && search.contains("place="), "{search}");

    let asked = json!({ "search": search, "cursor": null, "resume": read["facts"] });
    let compared = browser.call("/data/jobs/compared", asked).await;
    assert_eq!(compared.status, 200, "{}", compared.text);
    let all = fits(&compared);
    assert!(!all.is_empty() && all.iter().all(|fits| *fits));
    // The next request comes without it, and nothing here knows of it any more.
    let plain = browser
        .open(&format!("/data/jobs?search={}", rules::links::encoded(search)))
        .await;
    assert!(fits(&plain).iter().all(|fits| !fits));

    let job = first_job(&mut browser).await;
    let asked = json!({ "listing": job, "resume": read["facts"] });
    let compared = browser.call("/data/jobs/compared/one", asked).await.json();
    assert!(compared["fit"]["value"].is_number(), "{compared}");
    let plain = browser.open(&format!("/data/jobs/one?listing={job}")).await.json();
    assert!(plain["fit"].is_null() && plain["title"].is_string());
}

#[tokio::test]
async fn a_file_that_is_no_resume_is_refused_to_a_visitor_as_to_anyone() {
    let mut browser = Browser::new();
    let too_large = browser
        .send_file(READ, "ada.pdf", vec![b'%'; MAX_RESUME_BYTES + 1])
        .await;
    assert_eq!(too_large.refusal(), (413, json!("resume_too_large")));
    let no_pdf = browser.send_file(READ, "ada.pdf", b"<html>".to_vec()).await;
    assert_eq!(no_pdf.status, 422, "{}", no_pdf.text);
    // What was read comes back from a browser, where anyone can write into it.
    let much = json!({ "titles": [], "skills": [], "text": "a".repeat(20_001) }).to_string();
    for resume in [much.as_str(), "{}", "no facts"] {
        let asked = json!({ "search": null, "cursor": null, "resume": resume });
        let refused = browser.call("/data/jobs/compared", asked).await;
        assert_eq!(refused.refusal(), (400, json!("invalid")), "{}", &resume[..2]);
    }
}

#[tokio::test]
async fn a_page_of_ones_own_still_begins_with_signing_in() {
    let mut browser = Browser::new();
    for path in [
        "/applications",
        "/inbox",
        "/resume",
        "/profile",
        "/packs",
        "/account",
        "/ai",
        "/start",
    ] {
        let page = browser.open(path).await;
        let to = format!("/sign-in?next={}", rules::links::encoded(path));
        assert_eq!(
            (page.status.as_u16(), page.header(header::LOCATION)),
            (303, to.as_str())
        );
    }
    for (path, input) in [
        ("keep", json!({ "search": "title=Nurse" })),
        (
            "apply",
            json!({ "asked": { "listings": ["job_1"], "requestId": "one" } }),
        ),
    ] {
        let refused = browser.call(&format!("/data/jobs/{path}"), input).await;
        assert!(
            [400, 401, 422].contains(&refused.status.as_u16()),
            "{path}: {}",
            refused.text
        );
    }
}

#[tokio::test]
async fn on_the_way_to_a_job_only_what_is_missing_is_asked_for() {
    let to_a_job = "/jobs?title=Baker&job=job_1&prepare=1";
    let start = format!("/start?next={}", rules::links::encoded(to_a_job));
    let mut new = signed_in("new-on-the-way@example.com").await;
    let page = new.open(&start).await.text;
    assert!(page.contains("Then you go on with the job you chose."));
    assert!(page.contains("Your resume") && page.contains("Your details"));
    assert!(!page.contains("What you look for"), "the job says that");
    // The way back without setting up leads to the job, and asks nothing.
    assert!(page.contains("/jobs?title=Baker&amp;job=job_1\"") || page.contains("/jobs?title=Baker&#38;job=job_1\""));
    assert!(new.open("/start").await.text.contains("What you look for"));

    let has_all = signed_in("ada-on-the-way@example.com").await.open(&start).await;
    assert_eq!(
        (has_all.status.as_u16(), has_all.header(header::LOCATION)),
        (303, to_a_job)
    );
}
