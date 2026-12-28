//! What a resume says that jobs are compared with.

use std::time::Duration;

use contract::{File, JobSearch, MAX_RESUME_BYTES, PersonApi, PublicApi, ResumeFacts, Typed, Visitor};
use resume::samples::nurse;
use serde_json::json;
use store::seal::Purpose;
use store::testing::heard;
use tokio::time::timeout;
use uuid::Uuid;

use super::{better, with_draft, with_upload};
use crate::jobs::place_to_look_in;
use crate::resumes::facts_for;
use crate::testing::{SignedIn, TestServer, invented_resume, pdf_saying};

fn me() -> Visitor {
    Visitor {
        ip: "203.0.113.1".into(),
        country: Some("US".into()),
    }
}

impl TestServer {
    async fn facts_of(&self, someone: &SignedIn) -> Option<ResumeFacts> {
        facts_for(&self.server, &someone.person).await
    }

    async fn facts_kept(&self) -> i64 {
        self.one("SELECT count(*) FROM resume_facts").await
    }

    /// Everything that is stored, one line for each row, except how the database was made.
    async fn all_that_is_stored(&self) -> Vec<String> {
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT table_name::text FROM information_schema.tables
             WHERE table_schema = current_schema() AND table_name NOT LIKE '%migrations'",
        )
        .fetch_all(&self.server.db)
        .await
        .unwrap();
        assert!(tables.len() > 15, "{tables:?}");
        let mut all = Vec::new();
        for table in tables {
            let sql = sqlx::AssertSqlSafe(format!("SELECT '{table}: ' || row_to_json(t)::text FROM {table} t"));
            let rows: Vec<String> = sqlx::query_scalar(sql).fetch_all(&self.server.db).await.unwrap();
            all.extend(rows);
        }
        all
    }
}

#[tokio::test]
async fn a_visitors_resume_is_read_and_leaves_no_trace() {
    let test = TestServer::new().await;
    let before = test.all_that_is_stored().await;
    let facts = test.server.read_resume(invented_resume(), &me()).await.unwrap();
    assert_eq!(facts.titles, ["Backend Engineer", "Software Developer"]);
    assert!(facts.text.contains("booking service"), "{facts:?}");
    let said = serde_json::to_string(&facts).unwrap();
    for private in ["Jane", "Doe", "jane.doe@example.com", "312", "linkedin"] {
        assert!(!said.contains(private), "{private} is in {said}");
    }
    // Nor is there one of a file that cannot be read.
    for bytes in [b"%PDF-1.4 Jane Doe".to_vec(), pdf_saying(&["Jane Doe"])] {
        let file_name = "Jane-Doe.pdf".into();
        test.server
            .read_resume(File { bytes, file_name }, &me())
            .await
            .unwrap_err();
    }
    test.later.idle().await;
    assert_eq!(heard(), Vec::<serde_json::Value>::new());
    let mut stored = test.all_that_is_stored().await;
    stored.retain(|row| !before.contains(row));
    // How often this network asked and with how many files, and how many were read by anyone.
    let tables: Vec<_> = stored.iter().filter_map(|row| row.split(':').next()).collect();
    assert_eq!(
        tables.iter().filter(|table| **table == "rate_limits").count(),
        3,
        "{stored:?}"
    );
    assert_eq!(tables.iter().filter(|table| **table == "daily_counts").count(), 1);
    assert_eq!(stored.len(), 4, "{stored:?}");
    for private in ["Jane", "Doe", "Harborlight", "Engineer"] {
        assert!(!stored.iter().any(|row| row.contains(private)), "{stored:?}");
    }

    // Nor when jobs are compared with what it said.
    let search = JobSearch {
        title: Some(vec![Typed::new("Data Analyst").unwrap()]),
        ..JobSearch::default()
    };
    let facts = ResumeFacts {
        skills: vec!["Falconry".into()],
        ..facts
    };
    let page = test
        .server
        .look_for_jobs(search, Some(facts.clone()), &me())
        .await
        .unwrap();
    let listing = &page.jobs[0].listing_id;
    test.server.look_at_job(listing, Some(facts), &me()).await.unwrap();
    test.later.idle().await;
    assert_eq!(heard(), Vec::<serde_json::Value>::new());
    let stored = test.all_that_is_stored().await;
    assert!(stored.iter().any(|row| row.starts_with("catalog: ")));
    for private in ["Falconry", "booking service", "Software Developer"] {
        assert!(
            !stored.iter().any(|row| row.contains(private)),
            "{private} is in {stored:?}"
        );
    }
}

fn someone_from(place: &str) -> File {
    let lines = [
        "Jane Doe",
        &format!("{place} | jane.doe@example.com"),
        "Experience",
        "Baker, Paper Lantern, Jan 2021 - Present",
        "- Baked four hundred loaves of bread before six in the morning, every day of the week, all year.",
    ];
    File {
        bytes: pdf_saying(&lines),
        file_name: "baker.pdf".into(),
    }
}

#[tokio::test]
async fn two_letters_behind_a_city_are_a_country_when_it_is_there_or_the_person_is() {
    let test = TestServer::new().await;
    for (place, network, country) in [
        ("Munich, DE", "US", "DE"),
        ("Bengaluru, IN", "US", "IN"),
        ("Milano, MI", "US", "IT"),
        ("Toronto, CA", "US", "CA"),
        ("Austin, TX", "DE", "US"),
        ("Unterdorf, DE", "DE", "DE"),
        ("Unterdorf, DE", "FR", "US"),
        ("Modena, MO", "IT", "IT"),
        ("Modena, MO, Italy", "DE", "IT"),
        ("Recife, PE, Brazil", "BR", "BR"),
        ("Corner Brook, NL", "CA", "CA"),
        ("Kutaisi, Georgia", "GE", "GE"),
        ("Kutaisi, Georgia", "US", "US"),
    ] {
        test.run("DELETE FROM rate_limits").await;
        let visitor = Visitor {
            country: Some(network.into()),
            ..me()
        };
        let facts = test.server.read_resume(someone_from(place), &visitor).await.unwrap();
        assert_eq!(facts.country.as_deref(), Some(country), "{place} from {network}");
    }

    // Of someone with an account it is known where they are, also when it is read again later.
    let jane = test.signed_in("jane.doe@example.com").await;
    let in_germany = json!({ "details": { "country": "DE" } });
    jane.api
        .update_profile(contract::read(in_germany).unwrap())
        .await
        .unwrap();
    jane.api.put_resume(someone_from("Unterdorf, DE")).await.unwrap();
    for _ in 0..2 {
        assert_eq!(test.facts_of(&jane).await.unwrap().country.as_deref(), Some("DE"));
        test.later.idle().await;
        test.run("DELETE FROM resume_facts").await;
    }
}

/// From a file to the place where jobs are looked for.
#[tokio::test]
async fn a_postal_code_does_not_hide_the_place_to_look_in() {
    let test = TestServer::new().await;
    for (place, network, expected) in [
        ("Dallas, Texas 75201", "US", "Texas"),
        ("Brooklyn, New York 11201", "US", "New York State"),
        ("Toronto, ON M5V 2T6", "US", "Ontario"),
        ("Toronto, ON, M5V 2T6", "CA", "Ontario"),
        ("04107 Leipzig", "US", "Germany"),
        ("London SW1A 1AA", "US", "United Kingdom"),
        ("560001 Bengaluru", "US", "India"),
        ("Tampa Florida", "US", "Florida"),
        ("Woonplaats: Utrecht", "US", "Netherlands"),
    ] {
        test.run("DELETE FROM rate_limits").await;
        let visitor = Visitor {
            country: Some(network.into()),
            ..me()
        };
        let facts = test.server.read_resume(someone_from(place), &visitor).await.unwrap();
        assert_eq!(place_to_look_in(&facts, &visitor), Some(expected), "{place}: {facts:?}");
    }
}

#[tokio::test]
async fn where_someone_says_that_they_live_goes_before_what_their_resume_says() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let place_and_country = async || {
        let facts = test.facts_of(&jane).await.unwrap();
        (facts.place, facts.country)
    };
    let some = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
    let berlin = (some("Berlin"), some("DE"));
    // The network they signed up from is not what they said.
    jane.api.put_resume(someone_from("Berlin, Germany")).await.unwrap();
    assert_eq!(place_and_country().await, berlin);
    for (resume, details, place, country) in [
        // They moved. Berlin is in no part of the United States.
        ("Berlin, Germany", json!({ "country": "US" }), "", "US"),
        (
            "Berlin, Germany",
            json!({ "country": "US", "city": "Austin", "state": "TX" }),
            "Austin, TX",
            "US",
        ),
        (
            "Berlin, Germany",
            json!({ "country": "US", "city": "Austin", "state": "texas" }),
            "Austin, TX",
            "US",
        ),
        (
            "Berlin, Germany",
            json!({ "country": "US", "city": "Albany", "state": "New York" }),
            "Albany, NY",
            "US",
        ),
        (
            "Berlin, Germany",
            json!({ "country": "FR", "city": "Lyon", "state": null }),
            "Lyon",
            "FR",
        ),
        // What stays right of the resume stays.
        (
            "Berlin, Germany",
            json!({ "country": "DE", "city": null, "state": null }),
            "Berlin",
            "DE",
        ),
        (
            "Austin, TX",
            json!({ "country": "US", "city": null, "state": "Texas" }),
            "Austin, TX",
            "US",
        ),
        (
            "Austin, TX",
            json!({ "country": "US", "city": null, "state": "Ohio" }),
            "OH",
            "US",
        ),
        // And what the resume knows besides is not lost.
        (
            "Austin, TX",
            json!({ "country": "US", "city": "austin", "state": null }),
            "Austin, TX",
            "US",
        ),
        (
            "Munich, Germany",
            json!({ "country": "DE", "city": null, "state": "Bayern" }),
            "Munich",
            "DE",
        ),
        // The country says what the resume means by a town that nobody knows.
        (
            "Unterdorf, DE",
            json!({ "country": "DE", "city": null, "state": null }),
            "Unterdorf, DE",
            "DE",
        ),
        ("Unterdorf", json!({ "country": "CH" }), "Unterdorf", "CH"),
        ("Dallas, TX", json!({ "country": "CH" }), "", "CH"),
    ] {
        test.run("DELETE FROM rate_limits").await;
        jane.api.put_resume(someone_from(resume)).await.unwrap();
        let said = json!({ "details": details });
        jane.api.update_profile(contract::read(said).unwrap()).await.unwrap();
        // Also when the resume has to be read again.
        for _ in 0..2 {
            assert_eq!(
                place_and_country().await,
                (some(place), some(country)),
                "{resume} {details}"
            );
            test.later.idle().await;
            test.run("DELETE FROM resume_facts").await;
        }
    }

    // Details from before it was noted who said them: only a person can have filled in all of them.
    jane.api.put_resume(someone_from("Berlin, Germany")).await.unwrap();
    let mut old = json!({ "country": "US", "firstName": "Jane", "lastName": "Doe", "phone": "+1 312 555 0123" });
    for (postal_code, expected) in [("", berlin), ("60616", (None, some("US")))] {
        old["postalCode"] = postal_code.into();
        let sealed = (test.server.settings.secret).seal_json(Purpose::Details, jane.person.id, &old);
        let puts = sqlx::query("UPDATE profiles SET details = $1").bind(sealed);
        puts.execute(&test.server.db).await.unwrap();
        assert_eq!(place_and_country().await, expected, "{postal_code}");
    }
}

#[tokio::test]
async fn a_visitors_file_is_refused_in_the_same_words_as_an_upload() {
    let test = TestServer::new().await;
    let someone = test.signed_in("jane.doe@example.com").await;
    for (bytes, status, code) in [
        (b"PK a Word file".to_vec(), 422, "resume_not_pdf"),
        (b"%PDF-1.4 broken".to_vec(), 422, "resume_not_pdf"),
        (pdf_saying(&["scan"]), 422, "resume_no_text"),
        (vec![0; MAX_RESUME_BYTES + 1], 413, "resume_too_large"),
    ] {
        let file = File {
            bytes,
            file_name: "x.pdf".into(),
        };
        let theirs = test.server.read_resume(file.clone(), &me()).await.unwrap_err();
        assert_eq!(theirs.message, someone.api.put_resume(file).await.unwrap_err().message);
        assert_eq!((theirs.status, theirs.code.as_str()), (status, code));
    }
    // Three files were read, or tried to be. After the fifth it takes an account.
    for _ in 0..2 {
        test.server.read_resume(invented_resume(), &me()).await.unwrap();
    }
    let sixth = test.server.read_resume(invented_resume(), &me()).await.unwrap_err();
    assert_eq!((sixth.status, sixth.code.as_str()), (429, "rate_limited"));
    assert!(
        sixth.message.ends_with(", or sign in to go on now."),
        "{}",
        sixth.message
    );
}

#[tokio::test]
async fn what_the_resume_says_is_sealed_beside_it_and_goes_with_it() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    assert_eq!(test.facts_of(&jane).await, None);
    for someone in [&jane, &john] {
        someone.api.put_resume(invented_resume()).await.unwrap();
    }
    let facts = test.facts_of(&jane).await.unwrap();
    assert_eq!(facts.titles, ["Backend Engineer", "Software Developer"]);
    let together = "SELECT bool_and(resume_facts.xmin::text = resume_versions.xmin::text)
                    FROM resume_facts JOIN resume_versions ON resume_versions.id = resume_version_id";
    assert!(test.one::<bool>(together).await);
    let sealed: Vec<u8> = test.one("SELECT content FROM resume_facts LIMIT 1").await;
    assert!(!sealed.windows(8).any(|part| part == b"Engineer"));

    // Another resume says other things.
    let lines = [
        "Jane Doe",
        "jane.doe@example.com",
        "Experience",
        "Baker, Paper Lantern, Jan 2021 - Present",
    ];
    let words = "- Baked four hundred loaves of bread before six in the morning, every day of the week, all year.";
    let file = File {
        bytes: pdf_saying(&[&lines[..], &[words]].concat()),
        file_name: "baker.pdf".into(),
    };
    jane.api.put_resume(file).await.unwrap();
    assert_eq!(test.facts_of(&jane).await.unwrap().titles, ["Baker"]);
    assert_eq!(test.facts_kept().await, 2);

    jane.api.delete_resume().await.unwrap();
    assert_eq!((test.facts_of(&jane).await, test.facts_kept().await), (None, 1));
    john.api.delete_data().await.unwrap();
    assert_eq!((test.facts_of(&john).await, test.facts_kept().await), (None, 0));
}

#[tokio::test]
async fn a_resume_from_before_is_read_when_a_search_needs_it() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await;
    let facts = test.facts_of(&dana).await;
    assert!(facts.is_some());
    test.run("DELETE FROM resume_facts").await;
    assert_eq!(test.facts_of(&dana).await, facts);
    test.later.idle().await;
    assert_eq!(test.facts_kept().await, 1);
    // From then on it is one question to the database.
    test.run("UPDATE resume_versions SET pdf = ''").await;
    assert_eq!(test.facts_of(&dana).await, facts);

    // One that cannot be opened costs the search nothing, and is tried again a minute later.
    test.run("DELETE FROM resume_facts; DELETE FROM rate_limits").await;
    for _ in 0..3 {
        let facts = timeout(Duration::from_secs(1), test.facts_of(&dana)).await;
        assert_eq!(facts.expect("nobody waits"), None);
    }
    test.later.idle().await;
    let events: Vec<_> = heard().into_iter().map(|line| line["event"].clone()).collect();
    assert_eq!(events, ["facts_not_made"]);
}

/// They can be from another version of the server, which knew other things of a resume.
#[tokio::test]
async fn facts_that_cannot_be_read_are_made_again() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await;
    let facts = test.facts_of(&dana).await;
    assert!(facts.is_some());
    let other_facts =
        (test.server.settings.secret).seal_json(Purpose::ResumeFacts, dana.person.id, &json!({ "titles": "Baker" }));
    for content in [other_facts, b"sealed with another secret".to_vec()] {
        test.later.idle().await;
        test.run("DELETE FROM rate_limits").await;
        let puts = sqlx::query("UPDATE resume_facts SET content = $1").bind(content);
        puts.execute(&test.server.db).await.unwrap();
        for _ in 0..3 {
            assert_eq!(test.facts_of(&dana).await, facts);
            test.later.idle().await;
        }
    }
    // And when the resume itself cannot be read right now either, not every search says so.
    test.run("DELETE FROM rate_limits; UPDATE resume_facts SET content = ''; UPDATE resume_versions SET pdf = ''")
        .await;
    for _ in 0..3 {
        assert_eq!(test.facts_of(&dana).await, None);
        test.later.idle().await;
    }
    let events: Vec<_> = heard().into_iter().map(|line| line["event"].clone()).collect();
    assert_eq!(
        events,
        ["facts_not_read", "facts_not_read", "facts_not_read", "facts_not_made"]
    );
}

#[tokio::test]
async fn a_resume_that_was_written_here_is_not_read_from_its_pdf() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, better()).await;
    dana.api.resumes().use_draft().await.unwrap();
    let facts = test.facts_of(&dana).await;
    // "Registered Nurse, Emergency"
    assert!(
        better().work[0]
            .position
            .starts_with(&facts.as_ref().unwrap().titles[0])
    );
    test.run("DELETE FROM resume_facts; UPDATE resume_versions SET pdf = ''")
        .await;
    assert_eq!(test.facts_of(&dana).await, facts);
}

/// One request reads the old resume while another erases it.
#[tokio::test]
async fn what_is_read_too_late_is_not_kept() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await;
    let version: Uuid = test.one("SELECT id FROM resume_versions").await;
    let late = test.facts_of(&dana).await.unwrap();
    dana.api.delete_data().await.unwrap();
    let mut tx = test.server.db.begin().await.unwrap();
    crate::resumes::facts::keep_facts(&test.server, &mut tx, dana.person.id, version, &late)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(test.facts_kept().await, 0);
}
