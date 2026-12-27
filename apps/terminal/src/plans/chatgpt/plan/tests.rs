use super::super::fake::{
    FakeOpenAi, LIMIT as LIMIT_CODE, MODELS, RESPONSES, done, failed as failed_with, refusal, said, stream,
};
use super::*;
use crate::plans::read as task_of;
use crate::wire::Said;
use tempfile::{TempDir, tempdir};

fn jobs(description: &str) -> Value {
    let job = |number: usize| {
        json!({
            "listingId": format!("lst_{number}"), "title": "Engineer", "company": "Northwind Robotics", "locations": [],
            "workplace": null, "employment": null, "salary": null, "description": description,
        })
    };
    json!({ "resume": "I know Python.", "jobs": [job(0), job(1), job(2)] })
}

fn task(input: Value) -> TaskData {
    let task = json!({ "taskId": "t1", "kind": "score_jobs", "input": input, "answerWithinSeconds": 240 });
    task_of(task).unwrap().data
}

async fn ready() -> (TempDir, FakeOpenAi, Plan) {
    let (folder, openai) = (tempdir().unwrap(), FakeOpenAi::new());
    let account = openai.account(&folder);
    openai.sign_in(&account, false).await.1.unwrap();
    (folder, openai, Plan::new(account))
}

async fn ask(plan: &mut Plan) -> Result<Output, PlanError> {
    plan.ask(&task(jobs("Say \u{2028} and é"))).await
}

async fn trouble(plan: &mut Plan) -> Trouble {
    let error = ask(plan).await.unwrap_err();
    assert!(
        !format!("{error} {error:?}").contains("secret") && !error.words.contains("OpenAI"),
        "{error}"
    );
    error.trouble
}

#[tokio::test]
async fn a_task_goes_out_with_this_programs_own_words_and_shape_and_no_tools() {
    let (_folder, openai, mut plan) = ready().await;
    let answer = json!({ "scores": [{ "listingId": "lst_0", "reason": "A line \u{2028} of é.", "value": 4 }] });
    openai.instead(RESPONSES, [stream(&[said(&answer.to_string()), done()])]);
    let given = json!({ "scores": [{ "listingId": "lst_0", "reason": "A line of é.", "value": 4 }] });
    assert_eq!(json!(ask(&mut plan).await.unwrap()), given);
    let request = openai.requests().pop().unwrap();
    let shape = json!({ "type": "json_schema", "name": "score_jobs", "strict": true, "schema": schema_for(contract::AiTaskKind::ScoreJobs) });
    assert_eq!(request["text"], json!({ "format": shape }));
    assert_eq!(
        request["instructions"],
        instructions_for(contract::AiTaskKind::ScoreJobs)
    );
    let data = request["input"][0]["content"].as_str().unwrap();
    assert_eq!(serde_json::from_str::<Value>(data).unwrap(), jobs("Say \u{2028} and é"));
    let mut names: Vec<&String> = request.as_object().unwrap().keys().collect();
    names.sort();
    assert_eq!(names, ["input", "instructions", "model", "store", "stream", "text"]);
}

#[tokio::test]
async fn the_first_model_of_the_plan_is_used_or_the_one_that_was_chosen_while_the_plan_has_it() {
    for (chosen, model) in [
        (None, "gpt-large"),
        (Some("gpt-small"), "gpt-small"),
        (Some("gpt-hidden"), "gpt-large"),
    ] {
        let (folder, openai, mut plan) = ready().await;
        if let Some(chosen) = chosen {
            let file = folder.path().join("chatgpt.json");
            let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            kept["model"] = chosen.into();
            std::fs::write(file, kept.to_string()).unwrap();
        }
        ask(&mut plan).await.unwrap();
        ask(&mut plan).await.unwrap();
        assert!(
            openai.requests().iter().all(|request| request["model"] == model),
            "{chosen:?}"
        );
        assert_eq!(openai.times(MODELS), 1);
    }
    let (_folder, openai, mut plan) = ready().await;
    openai.state().models = json!([]);
    assert_eq!(trouble(&mut plan).await, Trouble::NotAllowed);
}

#[tokio::test]
async fn at_a_limit_nothing_is_asked_for_a_while_and_then_it_works_again_by_itself() {
    let limit = || failed_with(LIMIT_CODE);
    for limited in [
        stream(&[limit()]),
        stream(&[said(r#"{"scores": ["#), limit()]),
        refusal(429, LIMIT_CODE, json!({})),
    ] {
        let (_folder, openai, mut plan) = ready().await;
        openai.instead(RESPONSES, [limited]);
        let error = ask(&mut plan).await.unwrap_err();
        assert!(error.trouble == Trouble::Limit && error.words.ends_with("at chatgpt.com/settings/usage."));
        assert!(plan.is_resting() && trouble(&mut plan).await == Trouble::Limit && openai.requests().len() == 1);
        tokio::time::pause();
        tokio::time::advance(REST).await;
        tokio::time::resume();
        assert!(!plan.is_resting() && ask(&mut plan).await.is_ok());
    }
}

#[tokio::test]
async fn an_account_whose_plan_cannot_be_used_is_told_and_not_asked_again() {
    let (_folder, openai, mut plan) = ready().await;
    openai.instead(
        RESPONSES,
        [refusal(403, "subscription_sharing_user_not_eligible", json!({}))],
    );
    assert_eq!(trouble(&mut plan).await, Trouble::NotAllowed);
    assert!(openai.requests().len() == 1 && plan.account.is_signed_in());
}

#[tokio::test]
async fn trouble_at_chatgpt_is_tried_again_a_few_times() {
    let mut all = tokio::task::JoinSet::new();
    for passing in [
        refusal(503, "subscription_sharing_usage_unavailable", json!({})),
        Said::text(502, "<html>"),
        Said::Nothing,
        stream(&[failed_with("server_error")]),
        // Cut off.
        stream(&[said(r#"{"scores": ["#)]),
    ] {
        all.spawn(async move {
            let (_folder, openai, mut plan) = ready().await;
            openai.instead(RESPONSES, [passing.clone()]);
            assert_eq!(ask(&mut plan).await.unwrap()["scores"].as_array().unwrap().len(), 3);
            assert_eq!(openai.requests().len(), 2);
            openai.instead(RESPONSES, vec![passing; 5]);
            assert_eq!(trouble(&mut plan).await, Trouble::Busy);
            assert!(openai.requests().len() == 5 && plan.account.is_signed_in());
        });
    }
    all.join_all().await;
}

#[tokio::test]
async fn an_answer_that_is_not_whole_or_not_of_its_shape_is_none() {
    let incomplete = json!({ "type": "response.incomplete", "response": { "status": "incomplete" } });
    for events in [
        vec![said("I would rather not."), done()],
        vec![
            said(r#"{"scores": [{"listingId": "lst_0", "reason": "Yes", "value": 9}]}"#),
            done(),
        ],
        vec![done()],
        vec![said(r#"{"scores": []}"#), incomplete],
        vec![
            said(r#"{"scores": [{"listingId": "lst_0", "reason": ""#),
            said(&"x".repeat(70_000)),
            said(r#"", "value": 4}]}"#),
            done(),
        ],
        vec![failed_with("invalid_prompt")],
    ] {
        let (_folder, openai, mut plan) = ready().await;
        openai.instead(RESPONSES, [stream(&events)]);
        assert_eq!(trouble(&mut plan).await, Trouble::Failed);
        assert_eq!(openai.requests().len(), 1);
    }
}

#[tokio::test]
async fn a_token_that_ended_early_is_renewed_once_and_a_new_one_that_is_refused_too_ends_the_sign_in() {
    let (_folder, openai, mut plan) = ready().await;
    openai.state().access.clear();
    assert!(ask(&mut plan).await.is_ok());
    assert_eq!(openai.grants(), ["authorization_code", "refresh_token"]);
    openai.instead(
        RESPONSES,
        [(); 2].map(|()| refusal(401, "subscription_sharing_invalid_user", json!({}))),
    );
    assert_eq!(trouble(&mut plan).await, Trouble::SignedOut);
    assert!(!plan.account.is_signed_in() && openai.state().revoked.len() == 1 && openai.grants().len() == 3);
}

#[tokio::test]
async fn where_the_shape_is_no_setting_it_is_asked_for_in_words_from_then_on() {
    let (_folder, openai, mut plan) = ready().await;
    let no = |param: &str| {
        refusal(
            400,
            "subscription_sharing_unsupported_capability",
            json!({ "param": param }),
        )
    };
    let framed = "```json\n{\"scores\": [{\"listingId\": \"lst_1\", \"reason\": \"Yes\", \"value\": 3}]}\n```";
    openai.instead(RESPONSES, [no("text.format"), stream(&[said(framed), done()])]);
    assert_eq!(ask(&mut plan).await.unwrap()["scores"][0]["value"], 3);
    assert!(ask(&mut plan).await.is_ok());
    let requests = openai.requests();
    assert!(requests.len() == 3 && requests[0].get("text").is_some());
    let has_it_in_words = |request: &Value| {
        let words = request["instructions"].as_str().unwrap();
        request.get("text").is_none() && words.contains("\"listingId\"")
    };
    assert!(requests[1..].iter().all(has_it_in_words));
    // One that stays the same without the shape is the end of it.
    openai.instead(RESPONSES, [no("text")]);
    assert_eq!(trouble(&mut plan).await, Trouble::Failed);
}

#[tokio::test]
async fn nothing_of_the_sign_in_is_in_an_error() {
    let (_folder, openai, mut plan) = ready().await;
    let token = plan.account.access_token(None).await.unwrap();
    openai.instead(
        RESPONSES,
        [refusal(400, "x", json!({ "message": format!("bad token {token}") }))],
    );
    // `trouble` looks through it.
    assert_eq!(trouble(&mut plan).await, Trouble::Failed);
}
