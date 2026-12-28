use contract::{
    AiApi, AiPlan, AiProviderId, AiStatus, AiTaskState, ApiError, ApiKey, KeyId, LinkPolled, LinkSecret, LinkStarted,
    Offered, PersonApi, PlanState, Visitor,
};
use http::{HeaderMap, HeaderValue};
use rules::ai_tasks::tasks_version;
use serde_json::json;

use super::{has_failed, hello, score_jobs, scored};
use crate::ai::link::next_task_within;
use crate::ai::{
    approve_link, computer_with, find_link, next_task, offered_plans, place_of, poll_link, start_link, sweep_links,
};
use crate::people::{Person, Scope, find_key};
use crate::testing::{SignedIn, TestServer};
use crate::{Error, Result};

const WAITING: LinkPolled = LinkPolled::Waiting;

fn refusal<T: std::fmt::Debug>(answer: Result<T>) -> ApiError {
    match answer {
        Err(Error::Refused(refusal)) => refusal,
        other => panic!("this is no refusal: {other:?}"),
    }
}

fn code_of<T: std::fmt::Debug>(answer: Result<T>) -> (u16, String) {
    let refusal = refusal(answer);
    (refusal.status, refusal.code)
}

fn visitor() -> Visitor {
    Visitor {
        ip: "203.0.113.7".into(),
        country: None,
    }
}

impl TestServer {
    async fn begins(&self) -> LinkStarted {
        let started = start_link(&self.server, " Jane's\nlaptop ", Some("São Paulo, BR"), &visitor()).await;
        started.unwrap()
    }

    async fn polls(&self, secret: &LinkSecret) -> Result<LinkPolled> {
        poll_link(&self.server, secret).await
    }

    async fn says_yes(&self, someone: &SignedIn, typed: &str) -> bool {
        approve_link(&self.server, &someone.person, typed).await.unwrap()
    }

    /// Whether the code is one the person can say yes to.
    async fn finds(&self, someone: &SignedIn, typed: &str) -> bool {
        find_link(&self.server, &someone.person, typed).await.unwrap().is_some()
    }

    async fn asks(&self, computer: &Person) -> Result<()> {
        let waited = next_task_within(&self.server, computer, std::time::Duration::ZERO).await?;
        assert_eq!(waited, None);
        Ok(())
    }
}

#[tokio::test]
async fn while_the_website_offers_neither_plan_there_is_nothing_there() {
    for (chatgpt, claude) in [(true, true), (true, false), (false, true), (false, false)] {
        let test = TestServer::with(|settings| {
            (settings.chatgpt_plan_link, settings.claude_plan_link) = (chatgpt, claude);
        })
        .await;
        assert_eq!(offered_plans(&test.server), Offered { chatgpt, claude });
        let expected = if chatgpt || claude {
            (401, "signed_out")
        } else {
            (404, "not_found")
        };
        let (status, code) = code_of(computer_with(&test.server, None).await);
        assert_eq!((status, code.as_str()), expected);
    }
}

#[tokio::test]
async fn a_computer_is_linked_with_a_code_the_person_types_once() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.link@example.com").await;
    let LinkStarted {
        secret,
        code,
        url,
        expires_in_seconds,
        ..
    } = test.begins().await;
    assert_eq!(
        (url.as_str(), expires_in_seconds),
        ("https://aihawk.example.com/link", 600)
    );
    assert!(
        code.len() == 7 && code.chars().all(|one| "CDFGHJKMNPQRTVWXY34679".contains(one)),
        "{code}"
    );
    assert_eq!(test.polls(&secret).await.unwrap(), WAITING);
    let typed = format!(" {}-{} ", &code[..3], &code[3..]).to_lowercase();
    let found = find_link(&test.server, &jane.person, &typed).await.unwrap().unwrap();
    assert_eq!(
        (found.device.as_str(), found.place.as_deref()),
        ("Jane's laptop", Some("São Paulo, BR"))
    );
    assert_eq!(test.polls(&secret).await.unwrap(), WAITING, "looking is no yes");
    assert!(test.says_yes(&jane, &typed).await);

    // Nobody else can take it over, and the key is told once.
    let john = test.signed_in("john.link@example.com").await;
    assert!(!test.says_yes(&john, &code).await && !test.finds(&john, &code).await);
    let LinkPolled::Linked { api_key, email } = test.polls(&secret).await.unwrap() else {
        panic!("she said yes")
    };
    assert_eq!(email, "jane.link@example.com");
    assert_eq!(code_of(test.polls(&secret).await), (404, "code_expired".into()));

    // It opens these addresses and nothing else, and a person's key does not open them.
    let opens = async |key: &ApiKey, scope| find_key(&test.server, key, scope).await.unwrap();
    assert_eq!(opens(&api_key, Scope::Person).await, None);
    let computer = computer_with(&test.server, Some(&api_key)).await.unwrap();
    assert_eq!(computer.id, jane.person.id);
    let persons = computer_with(&test.server, Some(&jane.api_key)).await;
    assert_eq!(code_of(persons), (401, "signed_out".into()));
    let devices = jane.api.keys().await.unwrap();
    assert!(devices.iter().any(|key| key.device == "Jane's laptop"));
}

#[tokio::test]
async fn codes_are_for_ten_minutes_and_guessing_them_ends_after_a_few() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.codes@example.com").await;
    let old = test.begins().await;
    test.run("UPDATE link_codes SET created_at = now() - interval '11 minutes'")
        .await;
    assert!(!test.finds(&jane, &old.code).await && !test.says_yes(&jane, &old.code).await);
    assert_eq!(code_of(test.polls(&old.secret).await), (404, "code_expired".into()));
    sweep_links(&test.server).await.unwrap();
    assert_eq!(test.one::<i64>("SELECT count(*) FROM link_codes").await, 0);

    let fresh = test.begins().await;
    test.run("UPDATE link_codes SET created_at = now() - interval '9 minutes'")
        .await;
    sweep_links(&test.server).await.unwrap();
    assert!(test.finds(&jane, &fresh.code).await);
    for _ in 3..10 {
        assert!(!test.finds(&jane, "CCCCCCC").await);
    }
    // Not even the right one now.
    let late = approve_link(&test.server, &jane.person, &fresh.code).await;
    assert_eq!(code_of(late), (429, "rate_limited".into()));

    // Nor are links begun without end from one place.
    for _ in 2..20 {
        test.begins().await;
    }
    let one_more = start_link(&test.server, "A laptop", None, &visitor()).await;
    assert_eq!(code_of(one_more), (429, "rate_limited".into()));
}

#[test]
fn a_person_reads_where_the_computer_is() {
    let place = |city: &'static str, country: &'static str| {
        let mut headers = HeaderMap::new();
        for (name, value) in [("x-vercel-ip-city", city), ("x-vercel-ip-country", country)] {
            if !value.is_empty() {
                headers.insert(name, HeaderValue::from_static(value));
            }
        }
        place_of(&headers)
    };
    assert_eq!(place("S%C3%A3o%20Paulo", "BR").as_deref(), Some("São Paulo, BR"));
    assert_eq!(place("", "DE").as_deref(), Some("DE"));
    assert_eq!(place("%FF", "").as_deref(), None);
    assert_eq!(place("", ""), None);
}

#[tokio::test]
async fn a_plan_at_its_limit_is_said_in_its_own_name_and_a_computer_can_turn_to_the_other_plan() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.limit@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Claude).await;
    let started = jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    test.next(&computer).await.unwrap();
    let ended = test
        .ends(&computer, &started.task_id, json!({ "problem": "limit" }))
        .await;
    assert!(has_failed(
        &ended,
        "Your Claude plan is at its limit for now. Try again later."
    ));
    let AiStatus { active, computers, .. } = jane.api.status().await.unwrap();
    assert_eq!(
        (active, computers[0].plan, computers[0].state),
        (None, AiPlan::Claude, PlanState::Limit)
    );

    test.greets(&computer, hello(AiPlan::Chatgpt, PlanState::Ready))
        .await
        .unwrap();
    let AiStatus { active, computers, .. } = jane.api.status().await.unwrap();
    assert_eq!((active, computers.len()), (Some(AiProviderId::ChatgptPlan), 1));
    for (problem, words) in [
        ("signed_out", "Your computer is no longer signed in to ChatGPT."),
        ("failed", "Your computer could not finish this. Its terminal says why."),
    ] {
        test.greets(&computer, hello(AiPlan::Chatgpt, PlanState::Ready))
            .await
            .unwrap();
        jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
        let task = test.next(&computer).await.unwrap();
        let ended = test.ends(&computer, &task.task_id, json!({ "problem": problem })).await;
        assert!(has_failed(&ended, words), "{ended:?}");
    }
    // What failed once is no word on the plan.
    assert_eq!(jane.api.status().await.unwrap().active, Some(AiProviderId::ChatgptPlan));
}

#[tokio::test]
async fn with_a_computer_on_each_plan_the_one_linked_last_does_the_work_however_often_the_other_asks() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.both@example.com").await;
    let desktop = test.computer_of(&jane, AiPlan::Chatgpt).await;
    test.run("UPDATE device_keys SET created_at = created_at - interval '1 day'")
        .await;
    let laptop = test.computer_of(&jane, AiPlan::Claude).await;
    let active = async || jane.api.status().await.unwrap().active;
    for _ in 0..3 {
        test.asks(&desktop).await.unwrap(); // seen just now
        assert_eq!(active().await, Some(AiProviderId::ClaudePlan));
    }
    // Once the newer one is gone, the other one does it.
    test.minutes_go_by(2).await;
    assert_eq!(active().await, None);
    test.asks(&desktop).await.unwrap();
    assert_eq!(active().await, Some(AiProviderId::ChatgptPlan));
    test.asks(&laptop).await.unwrap();
    assert_eq!(active().await, Some(AiProviderId::ClaudePlan));
}

const NO_CLAUDE: &str = "The website does not take work from a Claude plan now. It does from ChatGPT.";

#[tokio::test]
async fn a_plan_the_website_does_not_take_work_from_is_refused_at_hello_in_words() {
    let test = TestServer::with(|settings| settings.claude_plan_link = false).await;
    let jane = test.signed_in("jane.offered@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    let said = refusal(test.greets(&computer, hello(AiPlan::Claude, PlanState::Ready)).await);
    assert_eq!(
        (said.status, said.code.as_str(), said.message.as_str()),
        (409, "plan_not_offered", NO_CLAUDE)
    );
    assert_eq!(jane.api.status().await.unwrap().active, Some(AiProviderId::ChatgptPlan));
}

#[tokio::test]
async fn a_plan_switched_off_while_its_computer_runs_stops_that_computer_and_its_task_ends() {
    let mut test = TestServer::new().await;
    let jane = test.signed_in("jane.switched@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Claude).await;
    let started = jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    let mut settings = (*test.server.settings).clone();
    settings.claude_plan_link = false;
    test.server.settings = settings.clone().into();
    let said = refusal(next_task(&test.server, &computer).await);
    assert_eq!(
        (said.code.as_str(), said.message.as_str()),
        ("plan_not_offered", NO_CLAUDE)
    );
    let jane = test.server.api_for(jane.person);
    let status = jane.status().await.unwrap();
    assert_eq!(
        (status.active, status.offered.claude, status.computers.len()),
        (None, false, 1)
    );
    assert_eq!(jane.start(score_jobs(&["job_berlin"])).await.unwrap_err().code, "no_ai");

    // It stops, so it is no longer seen, and what waited for its plan ends.
    test.minutes_go_by(10).await;
    let ended = jane.task(&started.task_id).await.unwrap();
    assert!(has_failed(
        &ended,
        "Your computer did not answer. Connect it again under Your AI, then try again."
    ));
    // With neither plan on, the message names none.
    settings.chatgpt_plan_link = false;
    test.server.settings = settings.into();
    let said = refusal(next_task(&test.server, &computer).await);
    assert_eq!(said.message, "The website does not take work from a Claude plan now.");
}

#[tokio::test]
async fn a_task_for_a_computer_that_went_away_ends_in_words() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.away@example.com").await;
    test.computer_of(&jane, AiPlan::Chatgpt).await;
    let started = jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    test.minutes_go_by(1).await;
    assert_eq!(
        jane.api.task(&started.task_id).await.unwrap().state,
        AiTaskState::Waiting
    );
    test.minutes_go_by(2).await;
    let ended = jane.api.task(&started.task_id).await.unwrap();
    assert!(has_failed(
        &ended,
        "Your computer did not answer. Connect it again under Your AI, then try again."
    ));
    let status = jane.api.status().await.unwrap();
    assert_eq!((status.active, status.computers[0].online), (None, false));
    let refused = jane.api.start(score_jobs(&["job_austin"])).await.unwrap_err();
    let words = "Your computer cannot take this right now. Your AI says why.";
    assert_eq!((refused.code.as_str(), refused.message.as_str()), ("no_ai", words));
}

#[tokio::test]
async fn a_computer_with_a_task_in_hand_is_there_although_it_does_not_ask() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.busy@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    let task = test.next(&computer).await.unwrap();
    test.minutes_go_by(3).await;
    assert!(jane.api.status().await.unwrap().computers[0].online);
    let done = test
        .ends(
            &computer,
            &task.task_id,
            json!({ "output": scored(&[("job_austin", 4, "Yes.")]) }),
        )
        .await;
    assert_eq!(done.state, AiTaskState::Done);
}

#[tokio::test]
async fn an_old_program_is_told_to_update_and_a_forgotten_computer_to_link_again() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.forget@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    let mut old = hello(AiPlan::Chatgpt, PlanState::Ready);
    for version in [
        i64::from(tasks_version()) - 1,
        i64::from(tasks_version()) + 1,
        -1,
        i64::MAX,
    ] {
        old.tasks_version = version;
        let said = refusal(test.greets(&computer, old).await);
        let words = "AIHawk on this computer is out of date. Update it and link it again.";
        assert_eq!(
            (said.status, said.code.as_str(), said.message.as_str()),
            (409, "update_needed", words)
        );
    }
    test.asks(&computer).await.unwrap();
    let id = jane.api.status().await.unwrap().computers.remove(0).computer_id;
    // Only a computer can be forgotten this way, not the browser one is in, and only one's own.
    let browser = jane.api.forget_computer(&jane.person.key_id.as_str().into()).await;
    assert_eq!(browser.unwrap_err().status, 404);
    let john = test.signed_in("john.forget@example.com").await;
    assert_eq!(
        john.api.forget_computer(&id).await.unwrap_err().code,
        "computer_not_found"
    );
    assert_eq!(jane.api.forget_computer(&id).await.unwrap().computers, []);
    let gone = test.asks(&computer).await; // while it waited
    assert_eq!(code_of(gone), (401, "signed_out".into()));
}

#[tokio::test]
async fn a_computer_says_hello_before_it_asks_for_work() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.hello@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    test.run("DELETE FROM ai_computers").await;
    assert_eq!(code_of(test.asks(&computer).await), (409, "say_hello".into()));
    let unknown = Person {
        key_id: KeyId::new("00000000-0000-0000-0000-000000000000"),
        ..computer
    };
    assert_eq!(code_of(test.asks(&unknown).await), (401, "signed_out".into()));
}
