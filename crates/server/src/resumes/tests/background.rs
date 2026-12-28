//! The work and education in an uploaded PDF, which go out once its owner has looked at them.

use contract::{ApiError, File, PersonApi, ResumeDocument, School, Time};
use resume::background_of;
use resume::samples::{engineer, nurse};

use chrono::{TimeDelta, Utc};

use super::{drawn, input, with_draft, with_upload};
use crate::resumes::{facts_for, structured_for};
use crate::service::Candidate;
use crate::testing::{SignedIn, TestServer, pdf_saying};

async fn sent(test: &TestServer, someone: &SignedIn) -> Candidate {
    let mut candidate = Candidate::default();
    structured_for(&test.server, &test.server.db, &someone.person, &mut candidate)
        .await
        .unwrap();
    candidate
}

fn pdf_of(document: &ResumeDocument) -> File {
    File {
        bytes: drawn(document),
        file_name: "mine.pdf".into(),
    }
}

/// They have looked at them, on a page that shows the PDF in use.
async fn check(someone: &SignedIn, document: ResumeDocument) -> Result<contract::Profile, ApiError> {
    let file = someone.api.profile().await?.resume.expect("they have a resume");
    let resumes = someone.api.resumes();
    resumes.check_background(&file.uploaded_at, document).await
}

#[tokio::test]
async fn what_the_pdf_says_goes_out_once_its_owner_has_looked_at_it_and_as_they_left_it() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await;
    let me = &dana.api;
    let ready = me.profile().await.unwrap().ready;
    assert!(ready.to_check && ready.resume);
    let mut read = me.resumes().background().await.unwrap().unwrap();
    assert_eq!((&read.work, &read.education), (&nurse().work, &nurse().education));
    assert_eq!(
        read.basics,
        ResumeDocument::default().basics,
        "their details have the rest"
    );
    assert_eq!(sent(&test, &dana).await, Candidate::default());

    read.work.truncate(1);
    read.work[0].name = "St. Mary".into();
    let now = check(&dana, read.clone()).await.unwrap();
    assert!(!now.ready.to_check);
    assert_eq!(me.resumes().background().await.unwrap(), Some(read));
    let candidate = sent(&test, &dana).await;
    let work = candidate.work_history.unwrap();
    assert_eq!((work.len(), work[0].employer.as_deref()), (1, Some("St. Mary")));
    assert_eq!(candidate.education.map(|all| all.len()), Some(nurse().education.len()));
    assert!(candidate.skills.is_some_and(|skills| !skills.is_empty()));
    let links = candidate.links.unwrap_or_default();
    assert_eq!(
        (links.linkedin, links.website),
        (None, None),
        "those are in their details, or were taken out there"
    );
}

#[tokio::test]
async fn another_pdf_is_looked_at_again_and_the_same_one_is_not() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await;
    let me = &dana.api;
    let to_check = async || me.profile().await.unwrap().ready.to_check;
    let read = me.resumes().background().await.unwrap().unwrap();
    check(&dana, read).await.unwrap();
    me.put_resume(pdf_of(&nurse())).await.unwrap();
    assert!(!to_check().await);
    me.put_resume(pdf_of(&engineer())).await.unwrap();
    assert!(to_check().await);
    assert_eq!(
        sent(&test, &dana).await,
        Candidate::default(),
        "nothing of the last one"
    );
    let read = me.resumes().background().await.unwrap().unwrap();
    assert_eq!(read.work.len(), engineer().work.len());
    me.delete_resume().await.unwrap();
    assert!(!to_check().await);
    assert_eq!(me.resumes().background().await.unwrap(), None);
}

/// A page from before stays open in another tab.
#[tokio::test]
async fn a_resume_written_here_has_its_own_and_a_late_yes_does_not_change_it_nor_bring_back_a_deleted_one() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = &dana.api;
    me.resumes().use_draft().await.unwrap();
    assert!(!me.profile().await.unwrap().ready.to_check);
    assert_eq!(me.resumes().background().await.unwrap(), None);
    let written = sent(&test, &dana).await;
    let is_late = |answer: Result<_, ApiError>| assert_eq!(answer.unwrap_err().code, "resume_changed");
    is_late(check(&dana, engineer()).await);
    assert_eq!(sent(&test, &dana).await, written);

    // After an upload that was checked, a resume written here is again no upload.
    me.put_resume(pdf_of(&engineer())).await.unwrap();
    check(&dana, engineer()).await.unwrap();
    me.resumes().save_draft(input(nurse())).await.unwrap();
    me.resumes().use_draft().await.unwrap();
    assert_eq!(me.resumes().background().await.unwrap(), None);
    assert_eq!(sent(&test, &dana).await, written);

    // Nor does it count for another PDF.
    me.put_resume(pdf_of(&engineer())).await.unwrap();
    let before = Time::from(Utc::now() - TimeDelta::seconds(30));
    is_late(me.resumes().check_background(&before, engineer()).await);
    assert!(me.profile().await.unwrap().ready.to_check);

    let now = Time::from(Utc::now());
    me.delete_resume().await.unwrap();
    is_late(me.resumes().check_background(&now, engineer()).await);
    assert_eq!(test.one::<i64>("SELECT count(*) FROM built_resumes").await, 0);
}

#[tokio::test]
async fn a_pdf_that_says_nothing_of_it_is_filled_in_by_hand() {
    let test = TestServer::new().await;
    let dana = test.signed_in("dana@example.com").await;
    let words = File {
        bytes: pdf_saying(&["nothing in here has the form of a resume at all"; 4]),
        file_name: "x.pdf".into(),
    };
    dana.api.put_resume(words).await.unwrap();
    let read = dana.api.resumes().background().await.unwrap();
    assert_eq!(read, Some(background_of(ResumeDocument::default())));
    let by_hand = ResumeDocument {
        work: nurse().work,
        ..ResumeDocument::default()
    };
    check(&dana, by_hand).await.unwrap();
    let work = sent(&test, &dana).await.work_history;
    assert_eq!(work.map(|all| all.len()), Some(nurse().work.len()));
}

/// They are about forms. For what fits someone, all of their resume counts.
#[tokio::test]
async fn jobs_are_still_compared_with_all_that_the_pdf_says() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await;
    let before = facts_for(&test.server, &dana.person).await;
    check(&dana, ResumeDocument::default()).await.unwrap();
    test.run("DELETE FROM resume_facts").await;
    let after = facts_for(&test.server, &dana.person).await;
    assert!(after.is_some());
    assert_eq!(after, before);
}

/// "Go" in a plain list is a skill as much as one in a group, and a longer name than a form takes is cut.
#[tokio::test]
async fn all_skills_go_along_and_what_is_too_long_is_cut() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await;
    let mut document = nurse();
    document.work[0].name = "é".repeat(400);
    // More than one can have who writes a resume here: nobody prints this one.
    document.work[1].highlights = vec!["a".repeat(1000); 20];
    document.work.extend(vec![document.work[1].clone(); 2]);
    document.education = vec![School {
        institution: "S".repeat(400),
        study_type: Some("🎓".repeat(400)),
        ..School::default()
    }];
    document.skills.push(contract::Skill {
        name: "Go".into(),
        keywords: Vec::new(),
    });
    check(&dana, document).await.unwrap();
    let candidate = sent(&test, &dana).await;
    assert_eq!(candidate.skills.unwrap().last().map(String::as_str), Some("Go"));
    assert_eq!(candidate.work_history.unwrap()[0].employer, Some("é".repeat(200)));
    let school = &candidate.education.unwrap()[0];
    assert_eq!((&school.school, &school.degree), (&"S".repeat(300), &"🎓".repeat(150)));
}
