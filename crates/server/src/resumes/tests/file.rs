use contract::{DetailsPatch, File, MAX_RESUME_BYTES, PersonApi, ProfilePatch};
use serde_json::json;
use uuid::Uuid;

use super::{as_told, counted, json, refused};
use crate::resumes::{drop_unused, keep_resume, resume_version};
use crate::testing::{SignedIn, TestServer, invented_resume, pdf_saying};

fn named(file_name: &str) -> File {
    File {
        file_name: file_name.into(),
        ..invented_resume()
    }
}

fn other_words() -> File {
    let words = "A resume with other words in it. ".repeat(4);
    File {
        bytes: pdf_saying(&["Jane Doe", "jane.doe@example.com", &words]),
        file_name: "three.pdf".into(),
    }
}

async fn versions(test: &TestServer, someone: &SignedIn) -> Vec<String> {
    let names = "SELECT file_name FROM resume_versions WHERE person_id = $1 ORDER BY created_at";
    let names = sqlx::query_scalar(names).bind(someone.person.id);
    names.fetch_all(&test.server.db).await.unwrap()
}

#[tokio::test]
async fn a_resume_goes_in_and_comes_back_byte_for_byte_and_is_sealed_in_between() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let put = me.put_resume(named("C:\\cv\\Jané \"2026\".PDF")).await.unwrap();
    let pdf = invented_resume().bytes;
    assert_eq!(
        (put.resume.file_name.as_str(), put.resume.bytes),
        ("Jané 2026.pdf", i64::try_from(pdf.len()).unwrap())
    );
    let got = me.get_resume().await.unwrap();
    assert_eq!((got.file_name.as_str(), got.bytes == pdf), ("Jané 2026.pdf", true));
    assert_eq!(me.profile().await.unwrap().resume, Some(put.resume));
    let kept: Vec<u8> = test.one("SELECT pdf FROM resume_versions").await;
    assert!(!kept.windows(4).any(|part| part == b"%PDF"));
}

#[tokio::test]
async fn a_file_name_is_the_last_of_its_path_without_signs_that_some_systems_refuse() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let long = "x".repeat(300);
    for (given, kept) in [
        ("../../etc/passwd", "passwd.pdf"),
        ("a.pdf.pdf", "a.pdf.pdf"),
        ("\u{202e}cv\n2026?.pdf", "cv 2026.pdf"),
        (".PDF", "resume.pdf"),
        ("", "resume.pdf"),
        ("Zoë\"<>|", "Zoë.pdf"),
        (&long, &format!("{}.pdf", &long[..100])),
    ] {
        test.run("DELETE FROM rate_limits").await;
        let put = me.put_resume(named(given)).await.unwrap();
        assert_eq!(put.resume.file_name, kept, "{given}");
    }
}

#[tokio::test]
async fn what_the_resume_says_fills_what_was_empty_and_never_what_the_person_typed() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let phone = ProfilePatch {
        details: Some(DetailsPatch {
            phone: Some("+1 312 555 0199".into()),
            ..DetailsPatch::default()
        }),
        search: None,
    };
    me.update_profile(phone).await.unwrap();
    let suggestions = me.put_resume(named("jane.pdf")).await.unwrap().suggestions;
    let titles = ["Backend Engineer", "Software Developer"];
    assert_eq!(
        json(suggestions),
        json!({
            "firstName": "Jane",
            "lastName": "Doe",
            "email": "jane.doe@example.com",
            "phone": "+1 312 555 0123",
            "linkedin": "https://linkedin.com/in/jane-doe-example",
            "titles": titles,
        })
    );
    let profile = me.profile().await.unwrap();
    let known = &profile.details;
    assert_eq!(
        [&known.first_name, &known.last_name, &known.phone],
        ["Jane", "Doe", "+1 312 555 0199"]
    );
    assert_eq!(
        known.linkedin.as_deref(),
        Some("https://linkedin.com/in/jane-doe-example")
    );
    assert_eq!(profile.search.titles, titles);
    assert_eq!(profile.resume.unwrap().file_name, "jane.pdf");
}

/// In one go, so that nothing of them comes back when they erase everything in the middle of an upload.
#[tokio::test]
async fn what_a_resume_says_of_its_owner_is_kept_together_with_it_or_not_at_all() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    me.put_resume(invented_resume()).await.unwrap();
    assert_eq!(me.profile().await.unwrap().details.first_name, "Jane");
    let together = "SELECT (SELECT xmin::text FROM profiles) = (SELECT xmin::text FROM resume_versions)";
    assert!(test.one::<bool>(together).await);
}

#[tokio::test]
async fn another_persons_resume_does_not_mix_two_names() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let janet = json!({ "details": { "firstName": "Janet" }, "search": { "titles": ["Nurse"] } });
    me.update_profile(serde_json::from_value(janet).unwrap()).await.unwrap();
    me.put_resume(named("jane.pdf")).await.unwrap();
    let profile = me.profile().await.unwrap();
    let names = (profile.details.first_name.as_str(), profile.details.last_name.as_str());
    assert_eq!((names, profile.search.titles), (("Janet", ""), vec!["Nurse".into()]));
}

#[tokio::test]
async fn a_guess_that_does_not_fit_is_left_out_and_the_rest_is_taken() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    let long = format!("J{}", "a".repeat(28));
    let name = format!("{long} {long} {long} {long} Doe");
    let file = File {
        bytes: pdf_saying(&[&name]),
        file_name: "long.pdf".into(),
    };
    me.put_resume(file).await.unwrap();
    let details = me.profile().await.unwrap().details;
    assert_eq!((&*details.first_name, &*details.last_name), ("", "Doe"));
}

#[tokio::test]
async fn the_same_file_again_is_the_same_version_and_a_new_one_replaces_the_old() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let id = "SELECT id FROM resume_versions";
    jane.api.put_resume(named("one.pdf")).await.unwrap();
    let first: Uuid = test.one(id).await;
    jane.api.put_resume(named("two.pdf")).await.unwrap();
    assert_eq!(versions(&test, &jane).await, ["two.pdf"]);
    assert_eq!(test.one::<Uuid>(id).await, first);
    jane.api.put_resume(other_words()).await.unwrap();
    assert_eq!(versions(&test, &jane).await, ["three.pdf"]);
}

#[tokio::test]
async fn an_application_on_its_way_keeps_its_copy_until_it_is_sent() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    let john = test.signed_in("john.roe@example.com").await;
    let (me, id) = (&jane.api, jane.person.id);
    me.put_resume(named("sent.pdf")).await.unwrap();
    let version: Uuid = test.one("SELECT id FROM resume_versions").await;
    test.run(
        "INSERT INTO applications (person_id, request_id, job_key, review, request, resume_version_id)
         SELECT person_id, gen_random_uuid(), 'id:job_austin', true, '', id FROM resume_versions",
    )
    .await;
    me.put_resume(other_words()).await.unwrap();
    assert_eq!(versions(&test, &jane).await, ["sent.pdf", "three.pdf"]);
    assert_eq!(me.get_resume().await.unwrap(), other_words());
    me.delete_resume().await.unwrap();
    assert_eq!(versions(&test, &jane).await, ["sent.pdf"]);
    let pdf = resume_version(&test.server, id, version).await.unwrap();
    assert_eq!(pdf, Some(invented_resume().bytes));
    assert_eq!(
        resume_version(&test.server, john.person.id, version).await.unwrap(),
        None
    );

    test.run("UPDATE applications SET resume_version_id = NULL").await;
    let mut tx = test.server.db.begin().await.unwrap();
    // One made for a single job is kept in the transaction that writes its application down.
    let kept = keep_resume(&test.server, &mut tx, id, &other_words()).await.unwrap();
    let again = keep_resume(&test.server, &mut tx, id, &other_words()).await.unwrap();
    assert_eq!((kept == again, kept == version), (true, false));
    drop_unused(&mut tx, id).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(versions(&test, &jane).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_file_that_cannot_be_used_is_refused_and_the_resume_from_before_stays() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    me.put_resume(named("good.pdf")).await.unwrap();
    let mut late = vec![b' '; 1024];
    late.extend(invented_resume().bytes);
    for (bytes, status, code) in [
        (b"PK a Word file".to_vec(), 422, "resume_not_pdf"),
        (b"%PDF-1.4 broken".to_vec(), 422, "resume_not_pdf"),
        (late, 422, "resume_not_pdf"),
        (Vec::new(), 422, "resume_not_pdf"),
        (pdf_saying(&["scan"]), 422, "resume_no_text"),
        (vec![0; MAX_RESUME_BYTES + 1], 413, "resume_too_large"),
    ] {
        let file = File {
            bytes,
            file_name: "x.pdf".into(),
        };
        assert_eq!(refused(me.put_resume(file).await), as_told(status, code));
    }
    assert_eq!(me.get_resume().await.unwrap().file_name, "good.pdf");
}

#[tokio::test]
async fn files_nobody_has_read_yet_are_few_a_minute_and_reading_the_resume_again_counts_too() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    for _ in 0..10 {
        jane.api.put_resume(invented_resume()).await.unwrap();
    }
    let eleventh = jane.api.put_resume(invented_resume()).await;
    assert_eq!(refused(eleventh), as_told(429, "rate_limited"));
    assert_eq!(counted(&test, "resume", &jane).await, None);
    jane.api.resumes().read_upload().await.unwrap();
    assert_eq!(counted(&test, "resume", &jane).await, Some(1));
}

#[tokio::test]
async fn deleting_it_leaves_no_copy() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    jane.api.put_resume(invented_resume()).await.unwrap();
    jane.api.delete_resume().await.unwrap();
    assert_eq!(versions(&test, &jane).await, Vec::<String>::new());
    assert_eq!(refused(jane.api.get_resume().await), as_told(404, "no_resume"));
}

#[tokio::test]
async fn uploading_and_deleting_at_the_same_moment_never_wait_for_each_other() {
    let test = TestServer::new().await;
    let me = test.signed_in("jane.doe@example.com").await.api;
    for _ in 0..6 {
        test.run("TRUNCATE rate_limits").await;
        me.put_resume(invented_resume()).await.unwrap();
        let upload = || me.put_resume(invented_resume());
        let (one, two, three, four, all, resume, again) = tokio::join!(
            upload(),
            upload(),
            upload(),
            upload(),
            me.delete_data(),
            me.delete_resume(),
            me.delete_data(),
        );
        assert!([one, two, three, four].iter().all(Result::is_ok));
        assert!((all.is_ok(), resume.is_ok(), again.is_ok()) == (true, true, true));
    }
}
