//! While both versions of the site run on one database, a computer that was linked in one works for the other, and what
//! one keeps of an answer is what the other would. This needs Bun, and the folder `web` with its `node_modules`:
//!
//! ```sh
//! WEB=/path/to/web cargo test -p server both_versions -- --ignored
//! ```

use std::process::Stdio;

use axum::response::{IntoResponse, Json, Response};
use contract::{AiApi, AiPlan, ApiKey, ApplicationId, LinkSecret, PersonApi, PlanState, ProfilePatch, ResumeApi};
use contract::{ProposedAnswer, ResumeDocument, ResumeDraftInput, ReviewField, Words, WorkAuthorization};
use http::StatusCode;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use resume::samples::{buyer, engineer, nurse};
use rules::ai_tasks::{Fitted, Output};
use serde::Serialize;
use serde_json::{Value, json};
use store::seal::Secret;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use super::answers::form;
use super::{BUILT, hello, scored};
use crate::ai::answer::is_askable;
use crate::ai::drafts::check_drafts;
use crate::ai::tailor::fitted;
use crate::ai::{approve_link, find_link, poll_link, start_link};
use crate::people::{Scope, find_key};
use crate::service::{self, Service, ServiceError};
use crate::testing::{Company, Request, SignedIn, TestServer};

const SECRET: &str = "a secret that both versions know";

/// The other version, which answers one call after the other.
struct Other {
    /// Ends with this.
    _program: Child,
    asked: ChildStdin,
    said: Lines<BufReader<ChildStdout>>,
}

impl Other {
    fn starts(test: &TestServer, service: &str) -> Self {
        let web = std::env::var("WEB").expect("WEB is the folder of the other version");
        let mut program = Command::new("bun")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ai/tests/both_versions.ts"))
            .current_dir(&web)
            .env("WEB", &web)
            .env("DATABASE_URL", test.database.address())
            .env("AIHAWK_SECRET", SECRET)
            .env("TSENTA_API_KEY", "sk_test_aihawk")
            .env("TSENTA_API_URL", service)
            .env("SITE_URL", "https://aihawk.example.com")
            .env("CHATGPT_PLAN_LINK", "on")
            .env("CLAUDE_PLAN_LINK", "on")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("Bun is there");
        Self {
            asked: program.stdin.take().unwrap(),
            said: BufReader::new(program.stdout.take().unwrap()).lines(),
            _program: program,
        }
    }

    async fn answers(&mut self, call: &str, mut given: Value) -> Value {
        given["call"] = call.into();
        self.asked.write_all(format!("{given}\n").as_bytes()).await.unwrap();
        let said = self.said.next_line().await.unwrap().expect("it is still there");
        serde_json::from_str(&said).unwrap()
    }

    async fn ask(&mut self, call: &str, given: Value) -> Value {
        let mut answer = self.answers(call, given).await;
        assert!(answer.get("ok").is_some(), "{call}: {answer}");
        answer["ok"].take()
    }
}

/// What the service does for this person, over HTTP: the two calls that the other version makes here.
async fn service_of(someone: &SignedIn) -> Company {
    let service = someone.service.clone();
    let answer = move |Request { uri, .. }| {
        let service = service.clone();
        async move {
            let path: Vec<_> = uri.path().split('/').skip(1).collect();
            match path[..] {
                ["v1", "catalog", "jobs", listing] => over_http(service.job(&listing.into()).await),
                ["v1", "applications", id] => over_http(service.application(id).await),
                _ => panic!("nobody answers {uri}"),
            }
        }
    };
    Company::new(answer).await
}

fn over_http(answer: service::Answered<impl Serialize>) -> Response {
    match answer {
        Ok(answer) => Json(answer).into_response(),
        Err(ServiceError::Refused(refusal)) => {
            let status = StatusCode::from_u16(refusal.status).unwrap();
            (status, Json(json!({ "code": refusal.code, "message": "No." }))).into_response()
        }
        Err(error) => panic!("{error:?}"),
    }
}

/// Someone with all that the three tasks need, and a job whose words are not easy to carry.
struct Everything {
    test: TestServer,
    jane: SignedIn,
    application: ApplicationId,
    other: Other,
    _service: Company,
}

/// Questions that differ in their id alone, for one quote each.
fn questions() -> impl Iterator<Item = service::ReviewField> {
    (0..QUOTES.len()).map(|at| service::ReviewField {
        field_id: format!("q{at}"),
        label: format!("Question {at}"),
        kind: "text".into(),
        editable: true,
        needs_answer: true,
        ..Default::default()
    })
}

/// What an AI may say it read, and where.
const QUOTES: [(&str, &str); 14] = [
    ("resume", BUILT),
    ("resume", "  built THE booking\nservice\u{a0}that 40 teams "),
    ("resume", "Built the booking service that 41 teams use"),
    ("resume", "B"),
    ("resume", ""),
    ("resume", "Jane Doe"),
    ("resume", "Allowed to work in United States"),
    (
        "details",
        "Allowed to work in United States: yes, needs no sponsorship there",
    ),
    ("details", "Country: united states"),
    ("details", "Name: Jane O’Neill Doe"),
    ("details", "Name: Jane O'Neill Doe"),
    ("details", "Name: Jane O'Neill Doe Email:"),
    ("details", "City: ﬁve “points”"),
    ("details", "city: five \"Points\""),
];

impl Everything {
    async fn new() -> Self {
        let test = TestServer::with(|settings| settings.secret = Secret::new(SECRET)).await;
        let jane = test.with_a_resume("jane.both@example.com").await;
        let patch: ProfilePatch = contract::read(json!({ "details": {
            "firstName": "Jane O'Neill", "city": "five “Points”", "github": "github.com/jane-doe-example",
            "workAuthorizations": [
                { "country": "CA", "authorized": false, "needsSponsorship": true },
                { "country": "US", "authorized": true, "needsSponsorship": false },
            ],
        } }))
        .unwrap();
        jane.api.update_profile(patch).await.unwrap();
        let look = json!({ "template": "classic", "paper": "letter", "language": "en" });
        let draft: ResumeDraftInput = contract::read(json!({ "document": engineer(), "look": look })).unwrap();
        jane.api.save_draft(draft).await.unwrap();
        jane.service.change_jobs(|jobs| {
            jobs[0].description = Some(format!("Grüße \u{202e}🦅 </script>\u{2028}\n\n{}", "Go. ".repeat(2000)));
            jobs[1].description = None;
        });
        let application = test
            .waits_for(&jane, form().into_iter().chain(questions()).collect())
            .await;
        let service = service_of(&jane).await;
        let other = Other::starts(&test, service.url.join("/v1").unwrap().as_str());
        Self {
            test,
            jane,
            application,
            other,
            _service: service,
        }
    }

    fn key(&self) -> &ApiKey {
        &self.jane.api_key
    }

    /// All that was kept of an AI's answers, as this version reads it. The other one must read the same.
    async fn kept(&mut self) -> Value {
        let Self {
            test,
            jane,
            application,
            ..
        } = self;
        let listings = ["job_austin".into(), "job_berlin".into()];
        let ours = json!({
            "scores": crate::ai::scores_for(&test.server, &jane.person, &listings).await.unwrap(),
            "drafts": test.drafts(jane, application).await,
            "tailored": jane.api.tailored().await.unwrap(),
        });
        let given = json!({ "key": jane.api_key, "application": application, "listings": listings });
        assert_eq!(self.other.ask("kept", given).await, ours);
        ours
    }

    fn answers(&self) -> [(Value, Value); 3] {
        let score = json!({ "kind": "score_jobs", "listingIds": ["job_berlin", "job_austin", "job_gone"] });
        let scores = scored(&[
            ("job_austin", 4, " Grüße\n🦅 “Go” "),
            ("job_berlin", 1, &"long ".repeat(200)),
        ]);
        let tailor = json!({ "kind": "tailor_resume", "listingId": "job_austin" });
        let line = &engineer().work[0].highlights[1];
        let fits = json!({
            "headline": "", "summary": "", "skills": [], "projects": [],
            "work": [{ "job": 1, "lines": [{ "line": 2, "text": line }, { "line": 1, "text": "Invented the wheel." }] }],
        });
        let draft = json!({ "kind": "draft_answers", "applicationId": self.application });
        let quoted = QUOTES
            .iter()
            .enumerate()
            .map(|(at, (from, quote))| (format!("q{at}"), *from, *quote));
        let us = [
            ("us".to_owned(), "details", QUOTES[7].1),
            ("canada".to_owned(), "details", QUOTES[7].1),
        ];
        let drafts = quoted.chain(us).map(|(field, from, quote)| {
            let value = if field.starts_with('q') {
                " An  answer\n🦅 "
            } else {
                "yes"
            };
            json!({ "fieldId": field, "from": from, "quote": quote, "value": [value] })
        });
        let drafts = json!({ "answers": drafts.collect::<Vec<_>>() });
        [(score, scores), (tailor, fits), (draft, drafts)]
    }

    async fn forget_answers(&self) {
        self.test
            .run("DELETE FROM job_scores; DELETE FROM answer_drafts; DELETE FROM tailored_resumes")
            .await;
    }
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn a_computer_linked_in_one_version_works_for_the_other() {
    let mut all = Everything::new().await;
    let (server, me) = (all.test.server.clone(), all.jane.person.clone());
    let visitor = contract::Visitor {
        ip: "203.0.113.7".into(),
    };

    // One link begins here and is agreed to there, and the other the other way round. Each ends where it did not begin.
    let here = start_link(&server, " Jane's\nlaptop", Some("Köln, DE"), &visitor)
        .await
        .unwrap();
    let asked = find_link(&server, &me, &here.code).await.unwrap().unwrap();
    let there = all
        .other
        .ask("find", json!({ "key": all.key(), "code": here.code }))
        .await;
    assert_eq!(
        there["askedAt"].as_str().unwrap()[..19],
        json!(asked.asked_at).as_str().unwrap()[..19]
    );
    assert_eq!(
        (&there["device"], &there["place"]),
        (&json!("Jane's laptop"), &json!("Köln, DE"))
    );
    assert_eq!(
        (asked.device, asked.place),
        ("Jane's laptop".into(), Some("Köln, DE".into()))
    );
    let typed = format!("{}-{}", &here.code[..3], here.code[3..].to_lowercase());
    assert_eq!(
        all.other
            .ask("approve", json!({ "key": all.key(), "code": typed }))
            .await,
        json!(true)
    );
    let first = all.other.ask("poll", json!({ "secret": here.secret })).await;

    let there = all
        .other
        .ask("begin", json!({ "device": " Jane's\nother one", "place": null }))
        .await;
    assert_eq!(there["url"], here.url);
    for same in ["expiresInSeconds", "askAgainAfterSeconds"] {
        assert_eq!(there[same], json!(here)[same]);
    }
    assert!(
        approve_link(&server, &me, there["code"].as_str().unwrap())
            .await
            .unwrap()
    );
    let secret = LinkSecret::new(there["secret"].as_str().unwrap());
    let second = json!(poll_link(&server, &secret).await.unwrap());
    let ours = first.as_object().unwrap().keys();
    assert!(ours.eq(second.as_object().unwrap().keys()), "{first} {second}");

    // The first says hello there, in the words of before there were two plans, and the second here.
    let old = json!({ "tasksVersion": rules::ai_tasks::tasks_version(), "chatgpt": "ready" });
    all.other
        .ask("greet", json!({ "key": first["apiKey"], "hello": old }))
        .await;
    let of = async |key: &Value| {
        let key = ApiKey::new(key.as_str().unwrap());
        find_key(&server, &key, Scope::Computer).await.unwrap().unwrap()
    };
    let (chatgpt, claude) = (of(&first["apiKey"]).await, of(&second["apiKey"]).await);
    all.test
        .greets(&claude, hello(AiPlan::Claude, PlanState::Limit))
        .await
        .unwrap();
    let mut ours = json!(all.jane.api.status().await.unwrap());
    let mut theirs = all.other.ask("status", json!({ "key": all.key() })).await;
    for status in [&mut ours, &mut theirs] {
        for computer in status["computers"].as_array_mut().unwrap() {
            // To the thousandth of a second there, and more exact here.
            let seen = computer["lastSeenAt"].as_str().unwrap()[..19].to_owned();
            computer["lastSeenAt"] = seen.into();
        }
    }
    assert_eq!(ours, theirs);
    assert_eq!(
        (&ours["active"], ours["computers"].as_array().unwrap().len()),
        (&json!("chatgpt_plan"), 2)
    );

    for (input, output) in all.answers() {
        let result = json!({ "output": output });
        // Asked there, done here, by the computer that is linked with either.
        let started = all
            .other
            .ask("start", json!({ "key": all.key(), "input": input }))
            .await;
        let task = all
            .test
            .next(&chatgpt)
            .await
            .unwrap_or_else(|| panic!("{input} is due"));
        assert_eq!(started["taskId"], json!(task.task_id));
        let ended = all.test.ends(&chatgpt, &task.task_id, result.clone()).await;
        let stands = json!({ "key": all.key(), "task": task.task_id });
        assert_eq!(all.other.ask("task", stands).await, json!(ended));
        assert_eq!(ended.message, None);
        let ours = all.kept().await;
        all.forget_answers().await;

        // And asked here, done there: the same is handed out, and the same is kept of it.
        let started = all
            .jane
            .api
            .start(contract::read(input.clone()).unwrap())
            .await
            .unwrap();
        let theirs = all.other.ask("next", json!({ "key": first["apiKey"] })).await;
        assert_eq!(theirs["taskId"], json!(started.task_id));
        let mut task = json!(task);
        task["taskId"] = theirs["taskId"].clone();
        assert_eq!(theirs, task);
        let end = json!({ "key": first["apiKey"], "task": started.task_id, "result": result });
        let ended = all.other.ask("end", end).await;
        assert_eq!(ended, json!(all.jane.api.task(&started.task_id).await.unwrap()));
        assert_eq!(ended["state"], "done");
        let mut theirs = all.kept().await;
        for (ours, theirs) in ours["tailored"]
            .as_array()
            .unwrap()
            .iter()
            .zip(theirs["tailored"].as_array_mut().unwrap())
        {
            theirs["createdAt"] = ours["createdAt"].clone();
        }
        assert_eq!(ours, theirs);
        assert!(!ours.to_string().contains("wheel"));
        let kept = |part: &str| ours[part].as_object().map_or(0, serde_json::Map::len);
        let expected = match input["kind"].as_str() {
            Some("score_jobs") => (2, 0),
            Some("tailor_resume") => (0, 0),
            // Those whose quotes are there: nine of the questions, and the one about the United States.
            _ => (0, 10),
        };
        assert_eq!((kept("scores"), kept("drafts")), expected);
        all.forget_answers().await;
    }

    // A task that one of them handed out is not handed out by the other, and is ended by it.
    for (problem, words) in [
        ("failed", "Your computer could not finish this. Its terminal says why."),
        ("limit", "Your ChatGPT plan is at its limit for now. Try again later."),
    ] {
        let (input, _) = &all.answers()[0];
        let started = all
            .jane
            .api
            .start(contract::read(input.clone()).unwrap())
            .await
            .unwrap();
        let task = all.test.next(&chatgpt).await.unwrap();
        assert_eq!(
            all.other.ask("next", json!({ "key": first["apiKey"] })).await,
            Value::Null
        );
        let result = json!({ "problem": problem });
        let end = json!({ "key": first["apiKey"], "task": task.task_id, "result": result });
        assert_eq!(all.other.ask("end", end).await["message"], words);
        assert_eq!(
            all.jane.api.task(&started.task_id).await.unwrap().message.as_deref(),
            Some(words)
        );
    }
    let status = all.jane.api.status().await.unwrap();
    assert!(
        status.active.is_none()
            && status
                .computers
                .iter()
                .all(|computer| computer.state == PlanState::Limit)
    );

    // What one forgets is gone for the other, and both refuse in the same words.
    all.jane
        .api
        .forget_computer(&status.computers[1].computer_id)
        .await
        .unwrap();
    let hello = json!({ "tasksVersion": 1, "plan": "claude", "state": "ready" });
    all.other
        .ask("greet", json!({ "key": second["apiKey"], "hello": hello }))
        .await;
    let gone = find_key(
        &server,
        &ApiKey::new(first["apiKey"].as_str().unwrap()),
        Scope::Computer,
    )
    .await;
    assert!(gone.unwrap().is_none());
    let mut wrong = vec![
        (
            json!({ "kind": "tailor_resume", "listingId": "job_gone" }),
            "job_not_found",
        ),
        (
            json!({ "kind": "draft_answers", "applicationId": uuid::Uuid::new_v4() }),
            "application_not_found",
        ),
    ];
    for (input, code) in wrong.drain(..) {
        let started = all
            .jane
            .api
            .start(contract::read(input.clone()).unwrap())
            .await
            .unwrap();
        assert_eq!(all.test.next(&claude).await, None, "{code}");
        let ours = all.jane.api.task(&started.task_id).await.unwrap();
        let started = all
            .other
            .ask("start", json!({ "key": all.key(), "input": input }))
            .await;
        assert_eq!(
            all.other.ask("next", json!({ "key": second["apiKey"] })).await,
            Value::Null
        );
        let theirs = all
            .other
            .ask("task", json!({ "key": all.key(), "task": started["taskId"] }))
            .await;
        assert!(ours.message.is_some());
        assert_eq!(
            (json!(ours.state), json!(ours.message)),
            (theirs["state"].clone(), theirs["message"].clone())
        );
    }
}

/// Words of a resume in another order, without some of them, or with others among them.
fn reworded(random: &mut StdRng, own: &str) -> String {
    const OTHERS: [&str; 14] = [
        "Kubernetes",
        "90",
        "3",
        "surgeon",
        "Harvard",
        "and",
        "the",
        "led",
        "20%",
        "€5M",
        "teams",
        "🦅",
        "Berlin",
        "2026",
    ];
    let mut words: Vec<_> = own.split(' ').collect();
    for _ in 0..random.random_range(0..3) {
        words.remove(random.random_range(0..words.len()));
        if words.is_empty() || random.random_bool(0.3) {
            words.insert(random.random_range(0..=words.len()), OTHERS.choose(random).unwrap());
        }
    }
    match random.random_range(0..20) {
        0 => String::new(),
        1 => own.repeat(1001 / own.len() + 1),
        2 => words.join("\n"),
        3 => words.join(" ").to_uppercase(),
        _ => words.join(" "),
    }
}

fn answer_for(random: &mut StdRng, resume: &ResumeDocument) -> Value {
    let any_line = |random: &mut StdRng| {
        let job = resume.work.choose(random).unwrap();
        job.highlights.choose(random).cloned().unwrap_or_default()
    };
    let work: Vec<_> = (0..random.random_range(0..4))
        .map(|_| {
            let job = random.random_range(0..=resume.work.len() + 1);
            let own = job.checked_sub(1).and_then(|at| resume.work.get(at));
            let lines = (0..random.random_range(0..5)).map(|_| {
                let line = random.random_range(-1..6);
                let own = own.and_then(|own| own.highlights.get(usize::try_from(line - 1).ok()?));
                let own = match own {
                    Some(own) if random.random_bool(0.8) => own.clone(),
                    _ => any_line(random),
                };
                json!({ "line": line, "text": reworded(random, &own) })
            });
            json!({ "job": job, "lines": lines.collect::<Vec<_>>() })
        })
        .collect();
    let skills = (0..random.random_range(0..4)).map(|_| {
        let group = random.random_range(0..=resume.skills.len() + 1);
        let keywords = (0..random.random_range(0..5)).map(|_| {
            let keyword = resume
                .skills
                .choose(random)
                .and_then(|group| group.keywords.choose(random));
            let keyword = keyword.map_or("COBOL", String::as_str);
            match random.random_range(0..4) {
                0 => keyword.to_uppercase(),
                1 => format!(" {} ", keyword.to_lowercase()),
                _ => keyword.to_owned(),
            }
        });
        json!({ "group": group, "keywords": keywords.collect::<Vec<_>>() })
    });
    let skills: Vec<_> = skills.collect();
    let projects: Vec<_> = (0..random.random_range(0..4))
        .map(|_| random.random_range(-1..4))
        .collect();
    let positions = resume.work.iter().map(|job| job.position.as_str());
    let headlines: Vec<_> = positions.chain(["", "Chief Physician"]).collect();
    let summary = resume.basics.summary.clone().unwrap_or_else(|| any_line(random));
    json!({
        "headline": headlines.choose(random),
        "summary": reworded(random, &summary),
        "work": work,
        "skills": skills,
        "projects": projects,
    })
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn both_versions_make_the_same_of_an_answer() {
    let test = TestServer::new().await;
    let mut other = Other::starts(&test, "http://127.0.0.1:1/v1");
    let random = &mut StdRng::seed_from_u64(20_261_224);
    let mut changed = 0;
    for resume in [nurse(), engineer(), buyer()] {
        let outputs: Vec<_> = (0..500).map(|_| answer_for(random, &resume)).collect();
        let theirs = other
            .ask("fitted", json!({ "resume": resume, "outputs": outputs }))
            .await;
        for (output, theirs) in outputs.into_iter().zip(theirs.as_array().unwrap()) {
            let ours = fitted(&resume, &Fitted::read(output.clone()).expect("this is an answer"));
            assert_eq!(json!(ours), *theirs, "{output:#}");
            changed += usize::from(ours != resume);
        }
    }
    assert!(changed > 700, "{changed} changed anything");
}

fn field(kind: &str, label: &str) -> ReviewField {
    ReviewField {
        field_id: "q".into(),
        section: None,
        label: label.into(),
        kind: kind.into(),
        value: None,
        shown: None,
        options: None,
        required: true,
        editable: true,
        needs_answer: true,
        file_name: None,
        removable: false,
        links: Vec::new(),
        draft: None,
    }
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn both_versions_take_the_same_drafts() {
    let test = TestServer::new().await;
    let mut other = Other::starts(&test, "http://127.0.0.1:1/v1");
    let options = json!([
        { "label": "Weekdays", "value": "1" }, { "label": "1", "value": "Weekends" }, { "label": "Straße", "value": "b" },
        { "label": "İstanbul", "value": "c" }, { "label": "weekdays", "value": "d" },
    ]);
    let values = [
        "",
        " ",
        "1",
        "yes",
        "TRUE",
        "No",
        "false",
        "perhaps",
        "Weekdays",
        " weekdays",
        "STRASSE",
        "straße",
        "i̇stanbul",
        "b",
        "Two\r\n lines\u{200b}",
    ];
    let one = values.iter().map(|&value| Words::One(value.into()));
    let several = values
        .iter()
        .flat_map(|&first| values.iter().map(move |&second| [first, second]));
    let several = several.map(|both| Words::Several(both.map(Into::into).into()));
    let values: Vec<_> = one.chain(several).chain([Words::Several(Vec::new())]).collect();
    let mut kept = 0;
    for kind in [
        "text",
        "textarea",
        "radio",
        "select",
        "multi_select",
        "checkbox",
        "boolean",
        "date",
        "file",
        "display",
    ] {
        for options in [Value::Null, json!([]), options.clone()] {
            let field = ReviewField {
                options: serde_json::from_value(options).unwrap(),
                ..field(kind, "A question")
            };
            let draft = |value: &Words| ProposedAnswer {
                field_id: "q".into(),
                value: value.clone(),
                basis: " The\nresume ".into(),
            };
            let drafts: Vec<_> = values.iter().map(draft).collect();
            let theirs = other
                .ask("checked", json!({ "fields": [field], "drafts": drafts }))
                .await;
            for (draft, theirs) in drafts.into_iter().zip(theirs.as_array().unwrap()) {
                let (good, problems) = check_drafts(std::slice::from_ref(&field), vec![draft.clone()]);
                kept += good.len();
                assert_eq!(
                    json!({ "good": good, "problems": problems }),
                    *theirs,
                    "{draft:?} for {field:?}"
                );
            }
        }
    }
    assert!(kept > 500, "{kept} were kept");
}

#[tokio::test]
#[ignore = "needs Bun and the folder of the other version in WEB"]
async fn both_versions_ask_an_ai_the_same_questions() {
    const WORDS: &str = "gender sex Sussex sexual Pronouns geschlecht género genero genre genres gemäß male female males race racer \
        embrace ethnicity latinx nationality Nationalité nacionalidad caste broadcast tribal religion veteran army disability \
        disabled handicap health healthcare Medical_condition pregnant vaccine drug drugs drugstore allergies illness smoke \
        smoking tobacco age âge Âge Votre_âge page stage edad Edad ciudad alter Alter alternate how_old birthday birth_date \
        naissance married children parent carer career caregiver trade_union labor_union labour_union criminal convicted \
        felony arrested background_check salary compensation pay Pay payment wage wages gehalt Gehaltsvorstellung salaire ctc \
        ctcs financial_expectation annual_figure expected_income self_identify self-identification equal_opportunity \
        equal_employment_opportunity eeo demographics diversity authorized authorised visa televisao sponsorship work_permit \
        right_to_work right_to_live eligible_to_work entitled_to_live legally citizen immigration green_card aufenthalt \
        permis_de_travail tool company Kubernetes SEX GENDER ÉTAT İ ı K";
    const COUNTRIES: &str = "UK United_Kingdom Germany Deutschland US U.S. us USA United_States America Canada Québec CA France EU here \
        Austria Australia Texas Berlin";
    let test = TestServer::new().await;
    let mut other = Other::starts(&test, "http://127.0.0.1:1/v1");
    let words = |all: &'static str| all.split_whitespace().map(|word| word.replace('_', " "));
    let mut labels: Vec<String> = Vec::new();
    for word in words(WORDS) {
        labels.extend([
            word.clone(),
            format!("What is your {word}?"),
            format!("É{word}é"),
            format!("{word}s_{word}"),
            word.to_uppercase(),
        ]);
    }
    for right in [
        "Are you authorized to work in",
        "Do you need a visa for",
        "Citizen of",
        "Can you travel to",
    ] {
        labels.extend(words(COUNTRIES).map(|country| format!("{right} {country}?")));
    }
    let mut fields: Vec<_> = labels.iter().map(|label| field("text", label)).collect();
    for label in &labels {
        let section = Some(label.clone());
        fields.push(ReviewField {
            section,
            ..field("text", "Please select")
        });
        for length in [1, 12, 13, 300, 301] {
            let options = vec![json!({ "label": label, "value": "1" }); length];
            let options = serde_json::from_value(options.into()).unwrap();
            fields.push(ReviewField {
                options,
                ..field("select", "Which one?")
            });
        }
    }
    for value in [
        json!(null),
        json!(""),
        json!([]),
        json!([""]),
        json!("x"),
        json!(0),
        json!(false),
    ] {
        for needs_answer in [true, false] {
            let value = serde_json::from_value(value.clone()).unwrap();
            fields.push(ReviewField {
                value,
                needs_answer,
                ..field("text", "Current company")
            });
        }
    }
    for (at, field) in fields.iter_mut().enumerate() {
        field.field_id = format!("q{at}").into();
    }
    for countries in [&[][..], &["US"], &["GB", "CA"], &["DE", "FR", "AT"]] {
        let right = |country: &&str| WorkAuthorization {
            country: (*country).into(),
            authorized: false,
            needs_sponsorship: true,
        };
        let rights: Vec<_> = countries.iter().map(right).collect();
        let theirs = other
            .ask("askable", json!({ "fields": fields, "workAuthorizations": rights }))
            .await;
        let ours: Vec<_> = fields.iter().filter(|field| is_askable(field, &rights)).collect();
        assert!(ours.len() > 500 && ours.len() < fields.len() - 500);
        for field in &fields {
            let is_asked = |asked: bool| assert_eq!(asked, is_askable(field, &rights), "{field:?} with {countries:?}");
            is_asked(theirs.as_array().unwrap().contains(&json!(field.field_id)));
        }
    }
}
