use std::time::Duration;

use contract::{
    Basics, File, Location, Paper, PersonApi, ResumeDocument, ResumeDraftInput, ResumeLook, Time, WebProfile, Work,
};
use resume::read::read_resume;
use resume::samples::{buyer, engineer, nurse};
use serde_json::json;

use super::{LOOK, as_told, better, counted, drawn, input, json, refused, reworded, with_draft, with_upload};
use crate::resumes::{draft_pictures, fields, structured_for};
use crate::service::{Candidate, CandidateLinks};
use crate::testing::{SignedIn, TestServer, pdf_saying};

async fn fields_of(test: &TestServer, someone: &SignedIn) -> Candidate {
    let mut candidate = Candidate::default();
    structured_for(&test.server, &test.server.db, &someone.person, &mut candidate)
        .await
        .unwrap();
    candidate
}

fn jobs_in(candidate: &Candidate) -> Option<usize> {
    candidate.work_history.as_ref().map(Vec::len)
}

#[tokio::test]
async fn without_a_resume_the_draft_is_empty_with_what_they_told_us_about_themselves() {
    let test = TestServer::new().await;
    let me = test.signed_in("dana@example.com").await.api;
    let told = json!({ "details": {
        "firstName": "Dana", "lastName": "Whitlock", "country": "DE", "city": "Köln", "linkedin": "linkedin.com/in/dana-x",
    } });
    me.update_profile(serde_json::from_value(told).unwrap()).await.unwrap();
    let draft = me.resumes().draft().await.unwrap();
    let basics = Basics {
        name: "Dana Whitlock".into(),
        email: Some("dana@example.com".into()),
        location: Location {
            city: Some("Köln".into()),
            region: None,
            country_code: Some("DE".into()),
        },
        profiles: vec![WebProfile {
            network: "LinkedIn".into(),
            url: "https://linkedin.com/in/dana-x".into(),
        }],
        ..Basics::default()
    };
    let document = ResumeDocument {
        basics,
        ..ResumeDocument::default()
    };
    assert_eq!(
        json(draft),
        json!({
            "document": document,
            "look": { "template": "classic", "paper": "a4", "language": "en" },
            "unsure": [],
            "updatedAt": null,
        })
    );
    assert_eq!(refused(me.resumes().read_upload().await), as_told(404, "no_resume"));
}

#[tokio::test]
async fn what_the_pdf_says_of_its_owner_stands_before_what_they_told_us() {
    let test = TestServer::new().await;
    let me = test.signed_in("dana@example.com").await.api;
    let told = json!({ "details": {
        "phone": "+1 312 555 0199", "website": "other.example", "country": "US", "city": "Chicago",
        "linkedin": "linkedin.com/in/other", "github": "github.com/other",
    } });
    me.update_profile(serde_json::from_value(told).unwrap()).await.unwrap();
    let file = File {
        bytes: drawn(&engineer()),
        file_name: "mine.pdf".into(),
    };
    me.put_resume(file).await.unwrap();
    let read = read_resume(drawn(&engineer())).unwrap().document.basics;
    assert_eq!(me.resumes().draft().await.unwrap().document.basics, read);
}

#[tokio::test]
async fn a_country_alone_is_no_place_to_live_and_still_says_which_paper() {
    let test = TestServer::new().await;
    let me = test.signed_in("dana@example.com").await.api;
    let told = json!({ "details": { "country": "US" } });
    me.update_profile(serde_json::from_value(told).unwrap()).await.unwrap();
    let draft = me.resumes().draft().await.unwrap();
    assert_eq!(draft.document.basics.location, Location::default());
    assert_eq!(draft.look.paper, Paper::Letter);
}

#[tokio::test]
async fn with_an_upload_the_draft_is_what_the_pdf_says_and_what_was_guessed_is_named() {
    let test = TestServer::new().await;
    let dana = with_upload(&test, &nurse()).await.api;
    let draft = dana.resumes().draft().await.unwrap();
    assert_eq!(draft.document.work, nurse().work);
    assert!(draft.unsure.contains(&"work.0.position".into()));
    assert_eq!(
        (json(draft.look), draft.updated_at),
        (
            json!({ "template": "classic", "paper": "letter", "language": "en" }),
            None
        )
    );
    let german = with_upload(&test, &buyer()).await.api;
    let look = german.resumes().draft().await.unwrap().look;
    assert_eq!(
        json(look),
        json!({ "template": "classic", "paper": "a4", "language": "de" })
    );
}

#[tokio::test]
async fn a_guess_nobody_has_checked_stays_marked_in_a_saved_draft_and_one_whose_text_is_gone_does_not() {
    let test = TestServer::new().await;
    let me = with_upload(&test, &nurse()).await.api;
    let mut document = nurse();
    document.work.truncate(1);
    let unsure = ["work.0.position", "work.1.position"].map(Into::into).to_vec();
    let marked = ResumeDraftInput {
        unsure: Some(unsure),
        ..input(document)
    };
    let saved = me.resumes().save_draft(marked).await.unwrap();
    assert_eq!(saved.unsure, ["work.0.position"]);
    assert_eq!(me.resumes().draft().await.unwrap(), saved);
}

#[tokio::test]
async fn a_draft_written_from_an_older_one_does_not_take_the_place_of_a_newer_one_nor_bring_back_a_deleted_one() {
    let test = TestServer::new().await;
    let me = test.signed_in("dana@example.com").await.api;
    let save = async |name: &str, replaces: Option<Option<Time>>| {
        let mut document = nurse();
        document.basics.name = name.into();
        let written = ResumeDraftInput {
            replaces,
            ..input(document)
        };
        me.resumes().save_draft(written).await
    };
    let now = async || me.resumes().draft().await.unwrap();
    let a_moment = || tokio::time::sleep(Duration::from_millis(5));
    let changed = as_told(409, "draft_changed");
    let first = save("First", Some(None)).await.unwrap();
    assert_eq!(refused(save("From nothing", Some(None)).await), changed);
    a_moment().await;
    save("Second", Some(now().await.updated_at)).await.unwrap();
    assert_eq!(refused(save("Older tab", Some(first.updated_at)).await), changed);
    assert_eq!(now().await.document.basics.name, "Second");
    a_moment().await;
    save("Whatever is there", None).await.unwrap();
    let last = now().await.updated_at;
    me.delete_data().await.unwrap();
    assert_eq!(refused(save("Back again", Some(last)).await), changed);
    assert_eq!(now().await.updated_at, None);
}

#[tokio::test]
async fn a_saved_draft_stays_until_it_is_changed_whatever_is_uploaded_and_the_upload_can_be_read_again() {
    let test = TestServer::new().await;
    let me = with_upload(&test, &nurse()).await.api;
    let saved = me.resumes().save_draft(input(better())).await.unwrap();
    assert_eq!((&saved.document, saved.look, saved.unsure.len()), (&better(), LOOK, 0));
    let other = File {
        bytes: drawn(&engineer()),
        file_name: "other.pdf".into(),
    };
    me.put_resume(other).await.unwrap();
    assert_eq!(me.resumes().draft().await.unwrap(), saved);
    let again = me.resumes().read_upload().await.unwrap();
    assert_eq!(again.document.basics.name, engineer().basics.name);
    assert_eq!(me.resumes().draft().await.unwrap(), saved);
}

#[tokio::test]
async fn a_draft_longer_than_ten_pages_is_not_saved() {
    let test = TestServer::new().await;
    let me = test.signed_in("dana@example.com").await.api;
    let mut long = nurse();
    long.work[0].highlights = vec!["a".repeat(999); 20];
    long.work = vec![long.work[0].clone(); 2];
    assert_eq!(
        refused(me.resumes().save_draft(input(long.clone())).await),
        as_told(422, "resume_too_long")
    );
    assert_eq!(
        refused(me.resumes().render(input(long)).await),
        as_told(422, "resume_too_long")
    );
}

#[tokio::test]
async fn a_pdf_with_no_resume_in_it_says_so_and_the_draft_begins_empty() {
    let test = TestServer::new().await;
    let me = test.signed_in("someone@example.com").await.api;
    let words = File {
        bytes: pdf_saying(&["nothing in here has the form of a resume at all"; 4]),
        file_name: "x.pdf".into(),
    };
    me.put_resume(words).await.unwrap();
    assert_eq!(
        refused(me.resumes().read_upload().await),
        as_told(422, "resume_not_read")
    );
    assert_eq!(me.resumes().draft().await.unwrap().document.work, []);
}

#[tokio::test]
async fn a_draft_is_drawn_as_a_pdf_and_a_refusal_says_which_characters_are_missing() {
    let test = TestServer::new().await;
    let me = test.signed_in("dana@example.com").await.api;
    let pdf = me.resumes().render(input(nurse())).await.unwrap();
    assert_eq!(read_resume(pdf).unwrap().document.basics.name, "Dana Whitlock");
    let unprintable = input(reworded(nurse(), "Won 賞 twice."));
    let refusal = me.resumes().render(unprintable).await.unwrap_err();
    assert_eq!((refusal.status, refusal.code.as_str()), (422, "cannot_print"));
    assert_eq!(refusal.extra.characters, ["賞"]);
}

#[tokio::test]
async fn the_same_draft_is_drawn_once_and_only_so_many_new_ones_a_minute() {
    let test = TestServer::new().await;
    let dana = test.signed_in("dana@example.com").await;
    let me = dana.api.resumes();
    let (one, two) = tokio::join!(me.render(input(nurse())), me.render(input(nurse())));
    assert!(one.unwrap() == two.unwrap());
    assert_eq!(counted(&test, "resume", &dana).await, Some(1));
    // Its pictures are of the same drawing.
    draft_pictures(&test.server, &dana.person, input(nurse()))
        .await
        .unwrap();
    assert_eq!(counted(&test, "resume", &dana).await, Some(1));
    let on_a4 = ResumeDraftInput {
        look: ResumeLook {
            paper: contract::Paper::A4,
            ..LOOK
        },
        ..input(nurse())
    };
    me.render(on_a4).await.unwrap();
    assert_eq!(counted(&test, "resume", &dana).await, Some(2));
    test.run("UPDATE rate_limits SET count = 60").await;
    assert_eq!(refused(me.render(input(better())).await), as_told(429, "rate_limited"));
    me.render(input(nurse())).await.unwrap(); // from memory
    test.run("DELETE FROM rate_limits").await;
    me.render(input(better())).await.unwrap(); // a refusal is not remembered
    // What is kept is for one person: another one has it drawn again.
    let john = test.signed_in("john.roe@example.com").await;
    john.api.resumes().render(input(nurse())).await.unwrap();
    assert_eq!(counted(&test, "resume", &john).await, Some(1));
}

#[tokio::test]
async fn the_pictures_of_a_draft_are_the_pages_of_its_pdf() {
    let test = TestServer::new().await;
    let dana = test.signed_in("dana@example.com").await;
    let pictures = draft_pictures(&test.server, &dana.person, input(engineer()))
        .await
        .unwrap();
    assert_eq!(pictures.len(), 2);
    for (at, picture) in (1..).zip(&pictures) {
        assert!(picture.starts_with("<svg") && picture.ends_with("</svg>"));
        assert!(picture.contains(&format!("aria-label=\"Page {at} of 2\"")));
    }
    let unprintable = input(reworded(nurse(), "Won 賞 twice."));
    let refusal = draft_pictures(&test.server, &dana.person, unprintable).await;
    assert!(matches!(refusal, Err(crate::Error::Refused(refusal)) if refusal.extra.characters == ["賞"]));
}

#[tokio::test]
async fn the_draft_becomes_the_resume_that_goes_with_applications_and_says_its_fields() {
    let test = TestServer::new().await;
    let zofia = with_draft(&test, engineer()).await;
    let me = &zofia.api;
    let used = me.resumes().use_draft().await.unwrap();
    assert_eq!(used.resume.file_name, "Zofia-Wojcik.pdf");
    let details = me.profile().await.unwrap().details;
    assert_eq!([details.first_name, details.last_name], ["Zofia", "Wójcik"]);
    let sent = me.get_resume().await.unwrap().bytes;
    assert_eq!(read_resume(sent).unwrap().document.work, engineer().work);
    assert_eq!(jobs_in(&fields_of(&test, &zofia).await), Some(6));
    // In one go: neither goes without the other, nor stays when everything is erased in between.
    let together = "SELECT (SELECT xmin::text FROM built_resumes) = (SELECT xmin::text FROM resume_versions)";
    assert!(test.one::<bool>(together).await);
    // A later change of the draft is not in the PDF, so it is not in the fields.
    me.resumes().save_draft(input(nurse())).await.unwrap();
    assert_eq!(jobs_in(&fields_of(&test, &zofia).await), Some(6));
    // An upload takes its place, and nobody has checked what that one says.
    let upload = File {
        bytes: drawn(&nurse()),
        file_name: "mine.pdf".into(),
    };
    me.put_resume(upload).await.unwrap();
    assert_eq!(fields_of(&test, &zofia).await, Candidate::default());
}

#[tokio::test]
async fn an_unfinished_draft_is_not_used_and_neither_is_none() {
    let test = TestServer::new().await;
    let me = test.signed_in("dana@example.com").await.api;
    assert_eq!(refused(me.resumes().use_draft().await), as_told(409, "no_draft"));
    let mut named = ResumeDocument::default();
    named.basics.name = "Dana Whitlock".into();
    let nameless = ResumeDocument {
        basics: Basics {
            name: String::new(),
            ..nurse().basics
        },
        ..nurse()
    };
    for unfinished in [named, nameless] {
        me.resumes().save_draft(input(unfinished)).await.unwrap();
        assert_eq!(
            refused(me.resumes().use_draft().await),
            as_told(422, "resume_unfinished")
        );
    }
    assert_eq!(refused(me.get_resume().await), as_told(404, "no_resume"));
}

#[test]
fn the_fields_say_what_the_resume_says_in_the_shapes_the_service_takes() {
    let filled = |document: &ResumeDocument| {
        let mut candidate = Candidate::default();
        fields::fill_in(document, &mut candidate);
        json(candidate)
    };
    let said = filled(&engineer());
    let first = &said["workHistory"][0];
    assert_eq!(first["employer"], "Northmoor Freight Ltd");
    assert_eq!(first["title"], "Senior Backend Engineer");
    assert_eq!(first["location"], "London, UK");
    assert_eq!(
        (&first["start"], first.get("end")),
        (&json!("2022-03"), Some(&json!(null)))
    );
    let lines: Vec<_> = first["description"].as_str().unwrap().split('\n').collect();
    assert_eq!(lines, engineer().work[0].highlights);
    let second = &said["workHistory"][1];
    assert_eq!([&second["start"], &second["end"]], ["2019-01", "2022-02"]);
    assert_eq!(
        said["education"][1],
        json!({
            "school": "Example University of Kraków",
            "degree": "BSc",
            "field": "Computer Science",
            "start": "2007-10",
            "end": "2010-07",
        })
    );
    assert!(said["skills"].as_array().unwrap().contains(&json!("C#")));
    assert_eq!(
        said["links"],
        json!({
            "linkedin": "https://www.linkedin.com/in/example-zofia",
            "github": "https://github.com/example-zofia",
            "website": "https://zofia.example.com",
        })
    );

    let mut vague = nurse();
    let [now, before] = &mut vague.work[..] else {
        panic!("two jobs")
    };
    now.start_date = Some("2021".into()); // no month is made up
    now.highlights = vec!["x".repeat(400); 20];
    (before.start_date, before.end_date) = (None, None); // they did not say that they still work there
    vague.education.truncate(1);
    (vague.education[0].study_type, vague.education[0].end_date) = (None, None);
    vague.skills.truncate(1);
    vague.skills[0].keywords = (0..120).map(|at| format!("Skill {at}")).collect();
    vague.skills[0]
        .keywords
        .splice(1..1, ["Skill 0".into(), String::new(), "s".repeat(101)]);
    let fields = filled(&vague);
    let first = &fields["workHistory"][0];
    assert_eq!((first.get("start"), first.get("end")), (None, Some(&json!(null))));
    assert_eq!(first["description"].as_str().unwrap().len(), 7 * 401 - 1);
    assert_eq!(fields["workHistory"][1].get("end"), None);
    assert_eq!(
        fields["education"],
        json!([{ "school": "Example State University", "degree": "Nursing", "start": "2014-08", "current": true }])
    );
    let skills = fields["skills"].as_array().unwrap();
    assert_eq!((skills.len(), &skills[1]), (100, &json!("Skill 1")));
}

#[test]
fn no_more_is_said_than_the_service_takes_and_nothing_without_what_it_needs() {
    let mut document = nurse();
    let nameless = |mut work: Work| {
        work.name.clear();
        work
    };
    let job = document.work[0].clone();
    document.work = [vec![nameless(job.clone())], vec![job; 25]].concat();
    let school = document.education[0].clone();
    let (mut nowhere, mut nothing) = (school.clone(), school.clone());
    nowhere.institution.clear();
    (nothing.study_type, nothing.area) = (None, None);
    document.education = [vec![nowhere, nothing], vec![school; 12]].concat();
    let mut candidate = Candidate::default();
    fields::fill_in(&document, &mut candidate);
    let (work, education) = (candidate.work_history.unwrap(), candidate.education.unwrap());
    assert_eq!((work.len(), education.len()), (20, 10));
    assert_eq!(work[0].employer.as_ref(), Some(&document.work[1].name));
    assert_eq!(education[0].school, document.education[1].institution);
    assert!(education[0].field.is_some());
}

#[test]
fn a_link_the_person_gave_themselves_stays_and_one_to_another_site_is_no_profile() {
    let mut document = engineer();
    document.basics.profiles[0].url = "https://notlinkedin.com/in/example-zofia".into();
    let mut candidate = Candidate::default();
    candidate.links.get_or_insert_default().github = Some("https://github.com/zofia".into());
    fields::fill_in(&document, &mut candidate);
    let links = candidate.links.unwrap();
    assert_eq!(
        (links.linkedin, links.github.as_deref()),
        (None, Some("https://github.com/zofia"))
    );
    let own = CandidateLinks {
        linkedin: Some("https://linkedin.com/in/zofia".into()),
        github: links.github,
        website: Some("https://zofia.example".into()),
        ..CandidateLinks::default()
    };
    candidate.links = Some(own.clone());
    fields::fill_in(&engineer(), &mut candidate);
    assert_eq!(candidate.links, Some(own));
}
