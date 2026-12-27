//! While both versions of the site run on one database, a resume written in one is read, drawn and sent by the other.
//! This needs Bun, and the folder `web` with its `node_modules`:
//!
//! ```sh
//! WEB=/path/to/web cargo test -p server --test resumes_both_versions -- --ignored
//! ```
#![cfg(feature = "testing")]

use std::io::Write;
use std::process::{Command, Stdio};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use contract::{Language, Paper, PersonApi, ResumeDocument, ResumeDraftInput, ResumeLook, Template};
use resume::read::read_text;
use resume::samples::{buyer, engineer, nurse};
use serde::Deserialize;
use serde_json::{Value, json};
use server::resumes::{approved_resume_for, structured_for, tailored_state_for};
use server::service::Candidate;
use server::testing::{SignedIn, TestServer};
use store::seal::Secret;

const SECRET: &str = "a secret that both versions know";

/// Everyone in every template: the resume as they wrote it, and one with a line less for a job.
fn written() -> Vec<(ResumeDraftInput, ResumeDocument)> {
    let people = [
        (nurse(), Paper::Letter, Language::En),
        (engineer(), Paper::A4, Language::En),
        (buyer(), Paper::A4, Language::De),
    ];
    let in_every_template = |(document, paper, language): (ResumeDocument, Paper, Language)| {
        Template::ALL.iter().map(move |&template| {
            let mut better = document.clone();
            better.work[0].highlights.pop();
            better.skills.reverse();
            let draft = ResumeDraftInput {
                document: document.clone(),
                look: ResumeLook {
                    template,
                    paper,
                    language,
                },
                unsure: Some(vec!["work.0.position".into(), "work.99.position".into()]),
                replaces: Some(None),
            };
            (draft, better)
        })
    };
    people.into_iter().flat_map(in_every_template).collect()
}

/// Files as text, because the other version says all it has to say in JSON.
#[derive(Debug, Deserialize)]
struct Read {
    #[serde(flatten)]
    said: Value,
    files: Vec<String>,
    drawn: Vec<String>,
}

fn json(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

/// What this version makes of someone's rows, in the shape the other one says it in.
async fn read(test: &TestServer, someone: &SignedIn) -> Read {
    let SignedIn { api, person, .. } = someone;
    let (server, me) = (&test.server, api.resumes());
    let (austin, berlin) = ("job_austin".into(), "job_berlin".into());
    let draft = me.draft().await.unwrap();
    let usual = api.get_resume().await.unwrap();
    let approved = approved_resume_for(server, person, &austin).await.unwrap().unwrap();
    let mut fields = Candidate::default();
    structured_for(server, &server.db, person, &mut fields).await.unwrap();
    let mut fields = json(fields);
    // What every application has, and is not from the resume.
    for field in ["firstName", "lastName", "email", "phone"] {
        fields.as_object_mut().unwrap().remove(field);
    }
    let again = ResumeDraftInput {
        document: draft.document.clone(),
        look: draft.look,
        unsure: None,
        replaces: None,
    };
    let drawn = [
        me.render(again).await.unwrap(),
        me.render_tailored(&berlin).await.unwrap(),
    ];
    Read {
        said: json!({
            "draft": draft,
            "upload": me.read_upload().await.unwrap(),
            "tailored": me.tailored().await.unwrap(),
            "profile": api.profile().await.unwrap(),
            "fields": fields,
            "states": [
                tailored_state_for(server, person, &austin).await.unwrap(),
                tailored_state_for(server, person, &berlin).await.unwrap(),
            ],
            "names": [usual.file_name, approved.file_name],
        }),
        files: [usual.bytes, approved.bytes].map(|pdf| STANDARD.encode(pdf)).into(),
        drawn: drawn.map(|pdf| STANDARD.encode(pdf)).into(),
    }
}

/// The words of a PDF in their order. Where a line ends is up to whoever draws it.
fn words(pdf: &str) -> String {
    let text = read_text(STANDARD.decode(pdf).unwrap()).unwrap().text;
    text.split_whitespace().collect()
}

fn other_version(test: &TestServer, given: &Value) -> Vec<Read> {
    let web = std::env::var("WEB").expect("WEB is the folder of the other version");
    let mut bun = Command::new("bun")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/resumes_both_versions.ts"))
        .current_dir(&web)
        .env("WEB", &web)
        .env("DATABASE_URL", test.database.address())
        .env("AIHAWK_SECRET", SECRET)
        .env("TSENTA_API_KEY", "sk_test_aihawk")
        // Nobody is there: what both know of the jobs is in the database.
        .env("TSENTA_API_URL", "http://127.0.0.1:1/v1")
        .env("SITE_URL", "https://aihawk.example.com")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("Bun is there");
    bun.stdin
        .take()
        .unwrap()
        .write_all(given.to_string().as_bytes())
        .unwrap();
    let ran = bun.wait_with_output().unwrap();
    let said = String::from_utf8(ran.stdout).unwrap();
    assert!(ran.status.success(), "{said}");
    serde_json::from_str(said.lines().last().unwrap()).unwrap()
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn each_version_reads_draws_and_sends_the_resumes_of_the_other() {
    let test = TestServer::with(|settings| settings.secret = Secret::new(SECRET)).await;
    let (mut here, mut there, mut write) = (Vec::new(), Vec::new(), Vec::new());
    for (draft, better) in written() {
        let someone = test.signed_in("someone@example.com").await;
        let me = someone.api.resumes();
        me.save_draft(draft.clone()).await.unwrap();
        me.use_draft().await.unwrap();
        for listing in ["job_austin", "job_berlin"] {
            me.propose(&listing.into(), better.clone()).await.unwrap();
        }
        me.approve_tailored(&"job_austin".into(), better.clone()).await.unwrap();
        here.push(someone);
        let other = test.signed_in("someone@example.com").await;
        write.push(json!({ "apiKey": other.api_key, "draft": draft, "better": better }));
        there.push(other);
    }
    let everyone: Vec<_> = here.iter().chain(&there).collect();
    let keys: Vec<_> = everyone.iter().map(|someone| &someone.api_key).collect();
    let theirs = other_version(&test, &json!({ "write": write, "read": keys }));

    assert_eq!(theirs.len(), 2 * here.len());
    let mut ours = Vec::new();
    for (someone, theirs) in everyone.into_iter().zip(&theirs) {
        let read = read(&test, someone).await;
        assert_eq!(read.said, theirs.said);
        assert!(read.files == theirs.files, "the same bytes");
        for (ours, theirs) in read.drawn.iter().zip(&theirs.drawn) {
            assert_eq!(words(ours), words(theirs));
        }
        ours.push(read);
    }
    // The same was written here and there, so that all but the times is the same.
    for (here, there) in ours.iter().zip(&ours[here.len()..]) {
        for part in ["fields", "names", "states"] {
            assert_eq!(here.said[part], there.said[part]);
        }
        for part in ["document", "look", "unsure"] {
            assert_eq!(here.said["draft"][part], there.said["draft"][part]);
            assert_eq!(here.said["upload"][part], there.said["upload"][part]);
        }
        for (here, there) in here.files.iter().zip(&there.files) {
            assert_eq!(words(here), words(there));
        }
    }
}
