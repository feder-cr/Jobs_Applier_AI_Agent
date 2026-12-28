use contract::{AiApi, AiPlan, AiTaskInput, AiTaskState, ResumeApi, ResumeDraftInput, TailoredState, TaskData};
use resume::check_tailored;
use resume::samples::nurse;
use rules::ai_tasks::{Fitted, Output};
use serde_json::{Value, json};

use super::has_failed;
use crate::ai::tailor::fitted;
use crate::testing::TestServer;

/// An answer that chooses what is given and nothing else.
fn chooses(given: Value) -> Value {
    let mut answer = json!({ "headline": "", "summary": "", "work": [], "skills": [], "projects": [] });
    answer
        .as_object_mut()
        .unwrap()
        .extend(given.as_object().unwrap().clone());
    answer
}

fn answer(given: Value) -> Fitted {
    Fitted::read(chooses(given)).unwrap()
}

#[test]
fn an_answer_that_chooses_nothing_leaves_the_resume_as_it_is() {
    assert_eq!(fitted(&nurse(), &answer(json!({}))), nurse());
}

#[test]
fn lines_are_chosen_by_number_put_in_order_and_reworded_and_everything_else_stays() {
    let nurse = nurse();
    let first = &nurse.work[0].highlights[0];
    let fits = fitted(
        &nurse,
        &answer(json!({
            "headline": "Staff Nurse",
            "work": [
                { "job": 1, "lines": [
                    { "line": 3, "text": "Train new nurses on sepsis screening. 14 have finished." },
                    { "line": 1, "text": first },
                    { "line": 3, "text": "Once more." },
                    { "line": 9, "text": "Ran the hospital." },
                    { "line": 0, "text": "Ran the city." },
                    { "line": -1, "text": "Ran the state." },
                ] },
                { "job": 7, "lines": [{ "line": 1, "text": "Was the mayor of Austin." }] },
            ],
            "skills": [
                { "group": 2, "keywords": ["epic", "Cobol"] },
                { "group": 1, "keywords": ["Wound care", "Triage"] },
            ],
        })),
    );
    let mut expected = nurse.clone();
    expected.basics.label = Some("Staff Nurse".into());
    expected.work[0].highlights = vec![
        "Train new nurses on sepsis screening. 14 have finished.".into(),
        first.clone(),
    ];
    expected.skills = serde_json::from_value(json!([
        { "name": "Systems", "keywords": ["Epic"] },
        { "name": "Clinical", "keywords": ["Wound care", "Triage"] },
    ]))
    .unwrap();
    assert_eq!(fits, expected);
    assert_eq!(check_tailored(&nurse, &fits), []);
}

#[test]
fn words_that_say_more_than_the_resume_does_give_way_to_the_persons_own() {
    let nurse = nurse();
    let own = &nurse.work[0].highlights;
    let shorter = "Triage up to 40 patients a shift in an emergency department.";
    let fits = fitted(
        &nurse,
        &answer(json!({
            "headline": "Chief Physician",
            "summary": "Award-winning surgeon from Harvard with 20 years in Kubernetes.",
            "work": [{ "job": 1, "lines": [
                { "line": 2, "text": "Cut the median time from door to first medication from 28 to 7 minutes." },
                { "line": 1, "text": shorter },
                { "line": 3, "text": "x".repeat(1001) },
            ] }],
        })),
    );
    assert_eq!(fits.basics, nurse.basics);
    assert_eq!(fits.work[0].highlights, [&own[1], shorter, &own[2]]);
    assert_eq!(check_tailored(&nurse, &fits), []);
}

#[test]
fn a_job_stays_as_it_was_when_two_new_lines_come_from_one_old_one() {
    let nurse = nurse();
    let fits = fitted(
        &nurse,
        &answer(json!({ "work": [{ "job": 1, "lines": [
            { "line": 1, "text": "Train new nurses on sepsis screening." },
            { "line": 3, "text": "Train new nurses at Kubernetes." },
        ] }] })),
    );
    assert_eq!(check_tailored(&nurse, &fits), []);
    assert_eq!(fits.work[0], nurse.work[0]);
}

#[tokio::test]
async fn a_tailored_resume_is_proposed_with_the_persons_own_facts_and_an_approved_one_is_left_alone() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.tailor@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    let draft: ResumeDraftInput = contract::read(json!({
        "document": nurse(), "look": { "template": "classic", "paper": "letter", "language": "en" },
    }))
    .unwrap();
    jane.api.save_draft(draft).await.unwrap();
    let input = AiTaskInput::TailorResume {
        listing_id: "job_austin".into(),
    };
    let work = json!([{ "job": 1, "lines": [
        { "line": 3, "text": "Train new nurses on sepsis screening; 14 have finished the program." },
        { "line": 1, "text": "Triage up to 90 patients a shift in a 32-bed emergency department." },
    ] }]);

    jane.api.start(input.clone()).await.unwrap();
    let task = test.next(&computer).await.unwrap();
    let TaskData::TailorResume(data) = &task.data else {
        panic!("this is another task")
    };
    assert_eq!((data.resume.work[0].job, data.resume.work[0].lines[2].line), (1, 3));
    let sent = json!(task).to_string();
    for who in ["dana.whitlock", "555-0142", "Dana"] {
        assert!(!sent.contains(who), "{who} says who it is");
    }
    let output = chooses(json!({ "headline": "Registered Nurse", "work": work }));
    let done = test.ends(&computer, &task.task_id, json!({ "output": output })).await;
    assert_eq!((done.state, done.message), (AiTaskState::Done, None));
    let proposed = jane.api.tailored().await.unwrap().remove(0);
    assert_eq!(proposed.state, TailoredState::Proposed);
    assert_eq!(proposed.document.basics.name, "Dana Whitlock");
    let never_90 = "Triage up to 40 patients a shift in a 32-bed emergency department.";
    let lines = [
        "Train new nurses on sepsis screening; 14 have finished the program.",
        never_90,
    ];
    assert_eq!(proposed.document.work[0].highlights, lines);

    let same = test.runs(&jane, &computer, input.clone(), chooses(json!({}))).await;
    assert!(has_failed(
        &same,
        "Your AI would send your resume to this job as it is."
    ));

    jane.api.approve_tailored(&"job_austin".into(), nurse()).await.unwrap();
    let approved = jane.api.start(input).await.unwrap();
    assert!(test.next(&computer).await.is_none(), "nothing is spent on it");
    let approved = jane.api.task(&approved.task_id).await.unwrap();
    assert!(has_failed(&approved, "You approved a resume"));
}
