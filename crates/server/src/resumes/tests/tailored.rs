use base64::prelude::{BASE64_STANDARD, Engine};
use chrono::Utc;
use contract::{ListingId, PersonApi, Place, ResumeDraftInput, TailoredState, WhichJob};
use resume::read::read_resume;
use resume::samples::{engineer, nurse};
use resume::{change_key, without_changes};
use serde_json::json;
use store::seal::Purpose;
use tokio::sync::oneshot;
use uuid::Uuid;

use super::{LOOK, TRIAGE, as_told, better, drawn, input, json, refused, reworded, with_draft, with_upload};
use crate::resumes::{approved_resume_for, erase_resumes, tailored_pictures, tailored_state_for};
use crate::service::ApplicationBody;
use crate::service::twin::{Asked, Call, Mishap, refusal};
use crate::testing::{SignedIn, TestServer};

fn austin() -> ListingId {
    "job_austin".into()
}

fn berlin() -> ListingId {
    "job_berlin".into()
}

async fn state(test: &TestServer, someone: &SignedIn, listing: &ListingId) -> Option<TailoredState> {
    tailored_state_for(&test.server, &someone.person, listing)
        .await
        .unwrap()
}

async fn approved(test: &TestServer, someone: &SignedIn, listing: &ListingId) -> Option<contract::File> {
    approved_resume_for(&test.server, &someone.person, listing)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_version_for_one_job_is_proposed_read_changed_approved_and_then_goes_with_the_application() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    let proposed = me.propose(&austin(), better()).await.unwrap();
    let change = json!({ "path": "work.0.highlights.0", "before": nurse().work[0].highlights[0], "after": TRIAGE });
    let shown = json(&proposed);
    assert_eq!(
        (
            &shown["listingId"],
            &shown["jobTitle"],
            &shown["company"],
            &shown["state"],
            &shown["look"]
        ),
        (
            &json!("job_austin"),
            &json!("Backend Engineer"),
            &json!("Harborlight"),
            &json!("proposed"),
            &json!(LOOK)
        )
    );
    assert_eq!(shown["changes"], json!([change]));
    assert_eq!(me.tailored().await.unwrap(), [proposed]);
    assert_eq!(state(&test, &dana, &austin()).await, Some(TailoredState::Proposed));
    // Nobody said yes yet.
    assert_eq!(approved(&test, &dana, &austin()).await, None);

    // Their own resume, their own words: nothing they add is checked.
    let mut edited = better();
    edited.work[0]
        .highlights
        .push("Speak Portuguese with 200 patients a year.".into());
    let said = me.approve_tailored(&austin(), edited.clone()).await.unwrap();
    assert_eq!((said.state, &said.document), (TailoredState::Approved, &edited));
    let added = "Speak Portuguese with 200 patients a year.";
    assert_eq!(
        json(said.changes),
        json!([change, { "path": "work.0.highlights.3", "before": null, "after": added }])
    );
    assert_eq!(state(&test, &dana, &austin()).await, Some(TailoredState::Approved));
    let sent = approved(&test, &dana, &austin()).await.unwrap();
    assert_eq!(sent.file_name, "Dana-Whitlock.pdf");
    assert!(me.render_tailored(&austin()).await.unwrap() == sent.bytes);
    assert_eq!(read_resume(sent.bytes).unwrap().document.work, edited.work);
    assert_eq!(approved(&test, &dana, &berlin()).await, None);
}

#[tokio::test]
async fn the_application_to_that_job_goes_with_it_and_with_what_the_resume_says_in_fields_the_others_as_usual() {
    let test = TestServer::new().await;
    let jane = test.ready("jane.doe@example.com").await;
    let me = jane.api.resumes();
    me.save_draft(input(nurse())).await.unwrap();
    me.use_draft().await.unwrap();
    for listing in [austin(), berlin()] {
        me.propose(&listing, better()).await.unwrap();
    }
    me.approve_tailored(&austin(), better()).await.unwrap();
    for (listing, state) in [(austin(), TailoredState::Approved), (berlin(), TailoredState::Proposed)] {
        assert_eq!(jane.api.job(&listing).await.unwrap().tailored_resume, Some(state));
    }
    let jobs = [austin(), berlin()].map(|listing_id| WhichJob::Listing { listing_id });
    let input = json!({ "requestId": Uuid::new_v4(), "jobs": jobs });
    jane.api.apply(serde_json::from_value(input).unwrap()).await.unwrap();

    let mut sent = jane.service.made(Call::Apply).into_iter().map(|asked| {
        let Asked::Apply(body, _) = asked else {
            panic!("{asked:?}")
        };
        let ApplicationBody { job, candidate, .. } = *body;
        assert!(candidate.skills.unwrap().contains(&"Epic".into()));
        assert_eq!(candidate.work_history.unwrap().len(), 2);
        let pdf = BASE64_STANDARD.decode(candidate.resume_base64.unwrap()).unwrap();
        let read = read_resume(pdf).unwrap().document;
        (json(job)["listingId"].take(), read.work[0].highlights[0].clone())
    });
    let mut sent = [sent.next().unwrap(), sent.next().unwrap()];
    sent.sort_by_key(|(listing, _)| listing.to_string());
    let usual = nurse().work[0].highlights[0].clone();
    assert_eq!(sent, [(json("job_austin"), TRIAGE.into()), (json("job_berlin"), usual)]);
}

#[tokio::test]
async fn only_the_changes_that_were_taken_are_in_what_is_approved() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    let mut both = better();
    both.skills.reverse();
    let proposed = me.propose(&austin(), both).await.unwrap();
    let [taken, left] = &proposed.changes[..] else {
        panic!("{:?}", proposed.changes)
    };
    let dropped = [change_key(left)].into_iter().collect();
    let chosen = without_changes(&nurse(), &proposed.document, &dropped);
    let said = me.approve_tailored(&austin(), chosen).await.unwrap();
    assert_eq!((&said.changes[..], said.document), (&[taken.clone()][..], better()));
    let sent = approved(&test, &dana, &austin()).await.unwrap();
    assert_eq!(read_resume(sent.bytes).unwrap().document.skills, nurse().skills);
}

#[tokio::test]
async fn the_pictures_of_a_version_are_of_what_it_says_now() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, engineer()).await;
    let none = tailored_pictures(&test.server, &dana.person, &austin()).await;
    assert!(matches!(none, Err(crate::Error::Refused(refusal)) if refusal.code == "tailored_resume_not_found"));
    dana.api.resumes().propose(&austin(), engineer()).await.unwrap();
    let proposed = tailored_pictures(&test.server, &dana.person, &austin()).await.unwrap();
    assert_eq!(proposed.len(), 2);
    dana.api.resumes().approve_tailored(&austin(), nurse()).await.unwrap();
    let approved = tailored_pictures(&test.server, &dana.person, &austin()).await.unwrap();
    assert_eq!(approved.len(), 1);
}

#[tokio::test]
async fn what_an_ai_made_up_is_refused_with_its_place_and_nothing_is_kept() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    let invented = reworded(nurse(), "Triage of up to 90 patients per shift in Epic and Cerner.");
    let told = me.propose(&austin(), invented).await.unwrap_err();
    assert_eq!((told.status, told.code.as_str()), (422, "not_in_resume"));
    let places: Vec<_> = told.extra.problems.iter().map(|problem| &problem.at).collect();
    assert_eq!(places, [&Place::Path("work.0.highlights.0".into()); 2]);
    let unprintable = "Triage of up to 40 patients per shift ✅ in the emergency department.";
    let unprintable = me.propose(&austin(), reworded(nurse(), unprintable)).await;
    assert_eq!(refused(unprintable), as_told(422, "cannot_print"));
    assert_eq!(me.tailored().await.unwrap(), []);
}

#[tokio::test]
async fn a_proposal_is_measured_against_the_uploaded_pdf_when_nothing_was_written_here() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await.api;
    let me = dana.resumes();
    let read = me.draft().await.unwrap().document;
    let fitted = me.propose(&austin(), reworded(read, TRIAGE)).await.unwrap();
    assert_eq!(fitted.changes[0].after.as_deref(), Some(TRIAGE));
    assert_eq!(
        refused(me.propose(&austin(), engineer()).await),
        as_told(422, "not_in_resume")
    );
    let nobody = test.signed_in("jane.doe@example.com").await.api;
    let nothing = nobody.resumes().propose(&austin(), better()).await;
    assert_eq!(refused(nothing), as_told(409, "no_resume"));
}

#[tokio::test]
async fn another_proposal_takes_the_place_of_the_last_one_but_never_of_what_the_person_approved() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    me.propose(&austin(), better()).await.unwrap();
    let again = reworded(
        nurse(),
        "Up to 40 patients a shift: triage in a 32-bed emergency department.",
    );
    me.propose(&austin(), again.clone()).await.unwrap();
    let kept = async || {
        let [kept] = &me.tailored().await.unwrap()[..] else {
            panic!("one version")
        };
        (kept.state, kept.document.clone())
    };
    assert_eq!(kept().await, (TailoredState::Proposed, again.clone()));
    me.approve_tailored(&austin(), again.clone()).await.unwrap();
    assert_eq!(
        refused(me.propose(&austin(), better()).await),
        as_told(409, "already_approved")
    );
    assert_eq!(kept().await, (TailoredState::Approved, again));
    me.delete_tailored(&austin()).await.unwrap();
    me.propose(&austin(), better()).await.unwrap();
}

#[tokio::test]
async fn a_version_keeps_the_resume_and_the_look_it_was_made_with() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    me.propose(&austin(), better()).await.unwrap();
    // Their own resume goes on changing.
    let other = ResumeDraftInput {
        look: contract::ResumeLook::default(),
        ..input(engineer())
    };
    me.save_draft(other).await.unwrap();
    let today = || Utc::now().date_naive();
    let before = today();
    let proposed = me.render_tailored(&austin()).await.unwrap();
    let said = me.approve_tailored(&austin(), better()).await.unwrap();
    assert_eq!((said.look, said.changes.len()), (LOOK, 1));
    let approved = me.render_tailored(&austin()).await.unwrap();
    let drawing = paper::Drawing::new(&better(), &LOOK).unwrap();
    // The day is in the file, and it may have become another one.
    let drawn = [before, today()].map(|day| drawing.pdf(day));
    assert!(drawn.contains(&proposed) && drawn.contains(&approved));
    let pictures = tailored_pictures(&test.server, &dana.person, &austin()).await.unwrap();
    assert!(pictures == drawing.pictures());

    // What was approved is what goes, also when it would be drawn otherwise one day.
    let secret = &test.server.settings.secret;
    let earlier = secret.seal(Purpose::TailoredPdf, dana.person.id, "drawn earlier");
    let change = sqlx::query("UPDATE tailored_resumes SET pdf = $1").bind(earlier);
    change.execute(&test.server.db).await.unwrap();
    assert_eq!(me.render_tailored(&austin()).await.unwrap(), b"drawn earlier");
}

#[tokio::test]
async fn newest_first_and_each_person_sees_their_own() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let other = with_draft(&test, nurse()).await;
    let (me, them) = (dana.api.resumes(), other.api.resumes());
    me.propose(&austin(), better()).await.unwrap();
    me.propose(&berlin(), better()).await.unwrap();
    let listed: Vec<_> = me
        .tailored()
        .await
        .unwrap()
        .into_iter()
        .map(|one| one.listing_id)
        .collect();
    assert_eq!(listed, [berlin(), austin()]);
    assert_eq!(them.tailored().await.unwrap(), []);
    let nothing = as_told(404, "tailored_resume_not_found");
    assert_eq!(refused(them.render_tailored(&austin()).await), nothing);
    assert_eq!(refused(them.approve_tailored(&austin(), better()).await), nothing);
    them.delete_tailored(&austin()).await.unwrap();
    assert_eq!(me.tailored().await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_job_that_is_gone_is_refused_and_one_that_the_service_says_nothing_about_has_no_title() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    let gone = me.propose(&"job_nowhere".into(), better()).await;
    assert_eq!(refused(gone), as_told(404, "job_not_found"));
    let mishap = Mishap::Refused(refusal(429, "jobs_quota_exceeded"));
    dana.service.next(Call::Job, [mishap]);
    let kept = me.propose(&austin(), better()).await.unwrap();
    assert_eq!((kept.job_title, kept.company), (None, None));
}

#[tokio::test]
async fn two_hundred_are_kept_and_then_one_has_to_go_first() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    me.propose(&austin(), better()).await.unwrap();
    test.run(
        "INSERT INTO tailored_resumes (person_id, listing_id, state, content, look)
         SELECT person_id, 'job_' || n, 'proposed', content, look FROM tailored_resumes, generate_series(1, 199) n",
    )
    .await;
    assert_eq!(
        refused(me.propose(&berlin(), better()).await),
        as_told(409, "too_many_resumes")
    );
    me.propose(&austin(), better()).await.unwrap(); // it is there already
    me.delete_tailored(&"job_7".into()).await.unwrap();
    me.propose(&berlin(), better()).await.unwrap();
}

#[tokio::test]
async fn nothing_they_wrote_can_be_read_in_the_database() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    me.propose(&austin(), better()).await.unwrap();
    me.approve_tailored(&austin(), better()).await.unwrap();
    me.use_draft().await.unwrap();
    for bytes in [
        "SELECT document || convert_to(look::text, 'utf8') FROM resume_drafts",
        "SELECT document FROM built_resumes",
        "SELECT content || pdf || convert_to(concat(listing_id, job_title, company, look), 'utf8') FROM tailored_resumes",
    ] {
        let seen: Vec<u8> = test.one(bytes).await;
        assert!(seen.len() > 500);
        for word in ["Whitlock", "Lakeside", "Triage", "%PDF"] {
            assert!(!seen.windows(word.len()).any(|part| part == word.as_bytes()), "{word}");
        }
    }
}

#[tokio::test]
async fn deleting_the_resume_deletes_everything_made_from_it() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let other = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    me.use_draft().await.unwrap();
    me.propose(&austin(), better()).await.unwrap();
    me.approve_tailored(&austin(), better()).await.unwrap();
    dana.api.delete_resume().await.unwrap();
    let left: i64 = test
        .one(
            "SELECT (SELECT count(*) FROM built_resumes) + (SELECT count(*) FROM tailored_resumes)
               + (SELECT count(*) FROM resume_versions)",
        )
        .await;
    assert_eq!(left, 0);
    assert_eq!(approved(&test, &dana, &austin()).await, None);
    assert_eq!(me.draft().await.unwrap().updated_at, None);
    let theirs = async || other.api.resumes().draft().await.unwrap().updated_at;
    assert!(theirs().await.is_some());
    // The other way it is called: with all of the data, in a transaction of its own that may still fail.
    let mut undone = test.server.db.begin().await.unwrap();
    erase_resumes(&mut undone, other.person.id).await.unwrap();
    drop(undone);
    assert!(theirs().await.is_some());
}

/// The whole resume is in a version, so one that comes in the middle of a deletion would bring it back.
#[tokio::test]
async fn a_version_that_was_being_made_when_everything_was_deleted_is_not_kept() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let (answer, until) = oneshot::channel();
    dana.service.next(Call::Job, [Mishap::Slow(until)]);
    let delete = async {
        while dana.service.made(Call::Job).is_empty() {
            tokio::task::yield_now().await;
        }
        assert!(dana.api.delete_data().await.unwrap().done);
        answer.send(()).unwrap();
    };
    let resumes = dana.api.resumes();
    let listing = austin();
    let (proposed, ()) = tokio::join!(resumes.propose(&listing, better()), delete);
    assert_eq!(refused(proposed), as_told(409, "no_resume"));
    assert_eq!(test.one::<i64>("SELECT count(*) FROM tailored_resumes").await, 0);
}

#[tokio::test]
async fn an_unfinished_version_is_not_approved() {
    let test = TestServer::new().await;
    let dana = with_draft(&test, nurse()).await;
    let me = dana.api.resumes();
    me.propose(&austin(), better()).await.unwrap();
    let mut nameless = better();
    nameless.basics.name = " ".into();
    let refusal = me.approve_tailored(&austin(), nameless).await;
    assert_eq!(refused(refusal), as_told(422, "resume_unfinished"));
    assert_eq!(state(&test, &dana, &austin()).await, Some(TailoredState::Proposed));
    // It is read back as it was, so the file of a proposal is drawn from it.
    let pdf = me.render_tailored(&austin()).await.unwrap();
    assert_eq!(
        read_resume(pdf).unwrap().document,
        read_resume(drawn(&better())).unwrap().document
    );
}
