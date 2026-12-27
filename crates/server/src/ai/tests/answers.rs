use contract::{
    AiApi, AiPlan, AiTaskInput, AiTaskState, AnswerDraft, ApplicationId, Applied, ApplyInput, ApplyResult, Choice,
    FieldId, FieldValue, PersonApi, Place, ProfilePatch, ProposedAnswer, ReviewField, TaskData, Words,
    WorkAuthorization,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use uuid::Uuid;

use super::{BUILT, has_failed};
use crate::ai::answer::is_askable;
use crate::ai::answer_drafts_for;
use crate::ai::drafts::check_drafts;
use crate::service::twin::invented_form;
use crate::service::{self, FieldOption};
use crate::testing::{SignedIn, TestServer};

fn field() -> ReviewField {
    ReviewField {
        field_id: "q".into(),
        section: None,
        label: "A question".into(),
        kind: "text".into(),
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

fn choices(all: &[(&str, &str)]) -> Option<Vec<Choice>> {
    let choice = |(label, value): &(&str, &str)| Choice {
        label: (*label).into(),
        value: (*value).into(),
    };
    Some(all.iter().map(choice).collect())
}

fn one(text: &str) -> Words {
    Words::One(text.into())
}

fn several(texts: &[&str]) -> Words {
    Words::Several(texts.iter().map(|&text| text.into()).collect())
}

fn proposed(field: &str, value: Words, basis: &str) -> ProposedAnswer {
    ProposedAnswer {
        field_id: field.into(),
        value,
        basis: basis.into(),
    }
}

/// What is kept of this answer, or None when it is refused.
fn kept(field: &ReviewField, value: Words) -> Option<Words> {
    let (good, problems) = check_drafts(std::slice::from_ref(field), vec![proposed("q", value, " The resume. ")]);
    assert_eq!(good.len() + problems.len(), 1);
    good.into_iter().next().map(|good| {
        assert_eq!(good.basis, "The resume.");
        good.value
    })
}

#[test]
fn an_answer_is_kept_in_the_way_the_form_takes_it() {
    let of_kind = |kind: &str| ReviewField {
        kind: kind.into(),
        ..field()
    };
    let with_choices = |kind: &str| ReviewField {
        options: choices(&[("Weekdays", "a"), ("Weekends", "b")]),
        ..of_kind(kind)
    };
    let text = of_kind("text");
    assert_eq!(kept(&text, one("  Three years  ")), Some(one("Three years")));
    assert_eq!(kept(&text, several(&["", "Three years"])), Some(one("Three years")));
    assert_eq!(kept(&text, one("   ")), None);
    assert_eq!(kept(&text, several(&["one", "two"])), None);
    let radio = with_choices("radio");
    assert_eq!(kept(&radio, one("b")), Some(one("b")));
    assert_eq!(kept(&radio, one("weekends")), Some(one("b")));
    assert_eq!(kept(&radio, several(&["a", "b"])), None);
    assert_eq!(kept(&radio, one("Nights")), None);
    let many = with_choices("multi_select");
    assert_eq!(
        kept(&many, several(&["a", "Weekends", "a"])),
        Some(several(&["a", "b"]))
    );
    assert_eq!(kept(&many, several(&["a", "Nights"])), None);
    assert_eq!(kept(&many, several(&[])), None);
    assert_eq!(kept(&with_choices("checkbox"), one("a")), Some(several(&["a"])));
    for kind in ["boolean", "checkbox"] {
        let flag = of_kind(kind);
        assert_eq!(kept(&flag, one("Yes")), Some(one("true")));
        assert_eq!(kept(&flag, one("false")), Some(one("false")));
        assert_eq!(kept(&flag, one("perhaps")), None);
    }
}

#[test]
fn an_upload_a_fixed_answer_and_an_answer_without_a_basis_take_no_draft() {
    for kind in ["file", "display", "cover_letter"] {
        let kind = kind.into();
        assert_eq!(kept(&ReviewField { kind, ..field() }, one("x")), None);
    }
    let editable = false;
    assert_eq!(kept(&ReviewField { editable, ..field() }, one("x")), None);
    let drafts = vec![
        proposed("q", one("x"), "  "),
        proposed("other", one("x"), "The resume."),
    ];
    let (good, problems) = check_drafts(&[field()], drafts);
    assert_eq!(good, []);
    let named: Vec<_> = problems
        .into_iter()
        .map(|problem| (problem.at, problem.message))
        .collect();
    let expected = [
        ("q", "Say what this answer is based on."),
        ("other", "There is no question with this id that takes an answer."),
    ];
    assert_eq!(
        named,
        expected.map(|(at, words)| (Place::FieldId(at.into()), words.into()))
    );
}

fn in_the_us() -> [WorkAuthorization; 1] {
    [WorkAuthorization {
        country: "US".into(),
        authorized: true,
        needs_sponsorship: false,
    }]
}

#[test]
fn which_questions_an_ai_may_be_asked() {
    let asked = |label: &str| ReviewField {
        label: label.into(),
        ..field()
    };
    let asks = |field: ReviewField| is_askable(&field, &in_the_us());
    for label in [
        "Current company",
        "Years with Go",
        "How did you hear about us?",
        "Message to the team",
        "Healthcare experience",
        "Years in lead generation",
    ] {
        assert!(asks(asked(label)), "{label}");
    }
    for label in [
        "What is your sex?",
        "Gehaltsvorstellung",
        "Nationalité",
        "Votre âge",
        "GÉNERO",
        "Combien êtes-vous payé ?",
        "Date of birth",
        "Do you have a disability?",
        "Have you ever been convicted of a felony?",
        "Desired pay",
        "What are your financial expectations?",
        "Do you have any allergies?",
        "Do you smoke?",
        "Do you belong to a trade union?",
        "What is your native language?",
        "Are you authorized to work here?", // which country is not said
        "Do you have the right to work in the UK?",
    ] {
        assert!(!asks(asked(label)), "{label}");
    }
    let in_the_states = asked("Are you allowed to work in the U.S.?");
    assert!(asks(in_the_states.clone()) && !is_askable(&in_the_states, &[]));
    let with = |label: &str, options| ReviewField {
        options,
        ..asked(label)
    };
    let labels = |labels: &[&'static str]| choices(&labels.iter().map(|&label| (label, label)).collect::<Vec<_>>());
    assert!(!asks(with("Please select", labels(&["Male", "Female", "Other"]))));
    assert!(!asks(with("Status", labels(&["US citizen", "Something else"]))));
    assert!(asks(with("Shift", labels(&["Days", "Nights"]))));
    // A long list says nothing of the question, and one that is too long is not for an AI to read.
    let mut countries = vec!["Age"; 13];
    assert!(asks(with("Which team?", labels(&countries))));
    countries.resize(301, "Age");
    assert!(!asks(with("Which team?", labels(&countries))));
    let section = Some("Voluntary self-identification".into());
    assert!(!asks(ReviewField {
        section,
        ..asked("I am")
    }));
    let answered = |needs_answer, value: Option<FieldValue>| ReviewField {
        needs_answer,
        value,
        ..asked("Current company")
    };
    let harborlight = Some(FieldValue::Text("Harborlight".into()));
    assert!(!asks(answered(false, harborlight.clone())) && asks(answered(true, harborlight)));
    assert!(!asks(answered(false, Some(FieldValue::Flag(false)))));
    for nothing in [
        None,
        Some(FieldValue::Text(String::new())),
        Some(FieldValue::List(Vec::new())),
    ] {
        assert!(asks(answered(false, nothing)));
    }
}

/// The usual form and an open question of each kind that matters here.
pub fn form() -> Vec<service::ReviewField> {
    let open = |id: &str, section: Option<&str>, label: &str| service::ReviewField {
        field_id: id.into(),
        section: section.map(Into::into),
        label: label.into(),
        kind: "text".into(),
        required: true,
        editable: true,
        needs_answer: true,
        ..Default::default()
    };
    let yes_no = |id: &str, label: &str| service::ReviewField {
        kind: "radio".into(),
        options: Some(
            [("Yes", "1"), ("No", "0")]
                .map(|(label, value)| FieldOption {
                    label: label.into(),
                    value: value.into(),
                })
                .into(),
        ),
        ..open(id, None, label)
    };
    let mut form = invented_form();
    form.extend([
        open("tool", None, "What did you build at your last job?"),
        open("gender", None, "Gender"),
        open("race", Some("Voluntary self-identification"), "I am"),
        open("pay", None, "What are your salary expectations?"),
        yes_no("us", "Are you legally authorized to work in the United States?"),
        yes_no("canada", "Do you need a visa to work in Canada?"),
    ]);
    form
}

impl TestServer {
    /// An application of hers whose form waits for her.
    pub(super) async fn waits_for(&self, jane: &SignedIn, form: Vec<service::ReviewField>) -> ApplicationId {
        let input = json!({ "requestId": Uuid::new_v4(), "jobs": [{ "listingId": "job_austin" }] });
        let input: ApplyInput = contract::read(input).unwrap();
        let ApplyResult { results, .. } = jane.api.apply(input).await.unwrap();
        let [Applied::Started { application, .. }] = &results[..] else {
            panic!("it is begun: {results:?}")
        };
        let sent = self.one::<String>("SELECT sent_id FROM applications").await;
        jane.service.ask_review(&sent, form);
        application.application_id.clone()
    }

    pub(super) async fn drafts(&self, jane: &SignedIn, application: &ApplicationId) -> HashMap<FieldId, AnswerDraft> {
        answer_drafts_for(&self.server, &jane.person, application)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn answers_are_proposed_only_from_what_the_person_said_and_never_about_who_they_are_or_their_pay() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.drafting@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    let application = test.waits_for(&jane, form()).await;
    let input = AiTaskInput::DraftAnswers {
        application_id: application.clone(),
    };
    let answer = |id: &str, value: &str, quote: &str, from: &str| json!({ "fieldId": id, "from": from, "quote": quote, "value": [value] });
    let allowed = "Allowed to work in United States: yes, needs no sponsorship there";
    let all = json!({ "answers": [
        answer("tool", "I built a booking service that 40 teams use.", "built  the booking service that 40 teams", "resume"),
        answer("weekends", "1", "Always works on weekends.", "resume"), // the resume says no such thing
        answer("gender", "Woman", "Jane Doe", "resume"),
        answer("pay", "$1", BUILT, "resume"),
        answer("us", "1", allowed, "details"),
        answer("canada", "0", allowed, "details"),
        answer("first_name", "Janet", BUILT, "resume"),
    ] });
    let runs = async |output: Value| {
        jane.api.start(input.clone()).await.unwrap();
        let task = test.next(&computer).await.unwrap();
        let TaskData::DraftAnswers(data) = &task.data else {
            panic!("this is another task")
        };
        let asked: Vec<_> = data
            .questions
            .iter()
            .map(|question| question.field_id.to_string())
            .collect();
        (
            asked,
            test.ends(&computer, &task.task_id, json!({ "output": output })).await,
        )
    };
    let (asked, done) = runs(all.clone()).await;
    assert_eq!((done.state, done.message), (AiTaskState::Done, None));
    assert_eq!(asked, ["weekends", "tool"]);
    let drafts = test.drafts(&jane, &application).await;
    let tool = AnswerDraft {
        value: FieldValue::Text("I built a booking service that 40 teams use.".into()),
        basis: "Your resume says: “built the booking service that 40 teams”".into(),
    };
    assert_eq!(drafts, [("tool".into(), tool.clone())].into());
    let review = jane.api.review(&application).await.unwrap();
    let beside: Vec<_> = review.fields.into_iter().filter_map(|field| field.draft).collect();
    assert_eq!(beside, [tool]);

    // Once their details say it, for the country they say it about.
    let patch: ProfilePatch = contract::read(json!({ "details": { "workAuthorizations": in_the_us() } })).unwrap();
    jane.api.update_profile(patch).await.unwrap();
    let (asked, _) = runs(all).await;
    assert_eq!(asked, ["weekends", "tool", "us"]);
    let drafts = test.drafts(&jane, &application).await;
    assert_eq!(drafts.len(), 2);
    let us = &drafts["us"];
    assert_eq!(
        (&us.value, &us.basis),
        (&FieldValue::Text("1".into()), &format!("Your details say: “{allowed}”"))
    );

    // A resume that says so does not count for this one, nor does another line of the details.
    test.run("DELETE FROM answer_drafts").await;
    for (quote, from) in [(BUILT, "resume"), ("United States", "details")] {
        let (_, failed) = runs(json!({ "answers": [answer("us", "1", quote, from)] })).await;
        assert!(has_failed(
            &failed,
            "Your resume and your details do not answer the questions still open here."
        ));
    }
    assert_eq!(test.drafts(&jane, &application).await, HashMap::new());

    // What they said about one country answers for no other.
    let said = json!([in_the_us()[0], { "country": "CA", "authorized": false, "needsSponsorship": true }]);
    let patch: ProfilePatch = contract::read(json!({ "details": { "workAuthorizations": said } })).unwrap();
    jane.api.update_profile(patch).await.unwrap();
    let both = [
        answer("canada", "0", allowed, "details"),
        answer("us", "1", allowed, "details"),
    ];
    let (asked, _) = runs(json!({ "answers": both })).await;
    assert_eq!(asked, ["weekends", "tool", "us", "canada"]);
    let drafts = test.drafts(&jane, &application).await;
    assert!(drafts.len() == 1 && drafts.contains_key("us"), "{drafts:?}");
}

#[tokio::test]
async fn answers_for_someone_elses_application_or_with_one_that_does_not_fit_are_not_kept() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.drafts@example.com").await;
    let application = test.waits_for(&jane, invented_form()).await;
    let good = proposed("weekends", one("1"), "Jane said so.");
    let john = test.with_a_resume("john.drafts@example.com").await;
    let his = john.api.save_answer_drafts(&application, vec![good.clone()]).await;
    assert_eq!(his.unwrap_err().status, 404);
    let wrong = proposed("weekends", one("Perhaps"), "A guess.");
    let first = proposed("first_name", one("Janet"), "A guess.");
    let refused = jane
        .api
        .save_answer_drafts(&application, vec![first, wrong])
        .await
        .unwrap_err();
    assert_eq!((refused.status, refused.code.as_str()), (422, "wrong_drafts"));
    let problem = json!([{ "fieldId": "weekends", "message": "Choose from the options of this question." }]);
    assert_eq!(refused.body()["problems"], problem);
    assert_eq!(test.drafts(&jane, &application).await, HashMap::new());

    let saved = jane
        .api
        .save_answer_drafts(&application, vec![good.clone(), good])
        .await
        .unwrap();
    assert_eq!(saved.saved, 1);
    let kept = &test.drafts(&jane, &application).await["weekends"];
    assert_eq!(
        (&kept.value, kept.basis.as_str()),
        (&FieldValue::Text("1".into()), "Jane said so.")
    );
    assert_eq!(
        answer_drafts_for(&test.server, &john.person, &application)
            .await
            .unwrap(),
        HashMap::new()
    );
    let stored: Vec<u8> = test.one("SELECT content FROM answer_drafts").await;
    assert!(!String::from_utf8_lossy(&stored).contains("Jane said so"));
    jane.api.delete_data().await.unwrap();
    assert_eq!(test.one::<i64>("SELECT count(*) FROM answer_drafts").await, 0);
}
