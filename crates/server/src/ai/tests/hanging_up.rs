//! A computer that goes away must leave its work to the next one that asks.

use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use contract::{AiApi, AiPlan, AiTaskState, LinkTask, TaskResult};
use serde_json::json;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep, timeout};

use super::{score_jobs, scored, site};
use crate::ai::link::next_task_within;
use crate::ai::{next_task, take_result};
use crate::people::{Scope, create_key};
use crate::service::twin::{Call, Mishap};
use crate::testing::TestServer;

const STANDS: &str = "SELECT concat_ws(' ', state, tries, coalesce(computer_id::text, 'nobody')) FROM ai_tasks";

impl TestServer {
    /// Waits until the task stands like this, but not for long: whoever took it would have it for four minutes.
    async fn soon_stands(&self, expected: &str) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            let stands: String = self.one(STANDS).await;
            if stands.starts_with(expected) {
                return;
            }
            assert!(Instant::now() < until, "it stands {stands} and not {expected}");
            sleep(Duration::from_millis(10)).await;
        }
    }
}

/// Lets go of the call at each of the moments at which it waits for something, until it gets to its end: as soon as it
/// waits, when what it asked for is still under way, and when that has arrived.
#[tokio::test]
async fn wherever_a_computer_hangs_up_its_task_is_given_back_as_if_nobody_had_taken_it() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.hanging@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    // As slow as a busy disk: who hangs up now is gone before it is written that the task is taken.
    test.run(
        "CREATE FUNCTION busy_disk() RETURNS trigger LANGUAGE plpgsql AS
           $$ BEGIN PERFORM pg_sleep(0.03); RETURN NULL; END $$;
         CREATE CONSTRAINT TRIGGER busy_disk AFTER UPDATE ON ai_tasks DEFERRABLE INITIALLY DEFERRED
           FOR EACH ROW EXECUTE FUNCTION busy_disk()",
    )
    .await;
    let (mut moments, mut was_taken) = (0, 0);
    let task = loop {
        moments += 1;
        // A person opens 40 jobs a minute, and each of these that got as far as the job counts as one.
        test.run("DELETE FROM rate_limits").await;
        let (mut left, at_once) = (moments / 2, moments % 2 == 1);
        let mut call = Box::pin(next_task_within(&test.server, &computer, Duration::ZERO));
        let ended = std::future::poll_fn(|context| {
            if left == 0 && !at_once {
                return Poll::Ready(None);
            }
            let ended = call.as_mut().poll(context).map(Some);
            if ended.is_pending() && left == 0 {
                return Poll::Ready(None);
            }
            left -= 1;
            ended
        });
        if let Some(ended) = ended.await {
            break ended.unwrap().expect("nobody else has it");
        }
        let taken: bool = test.one("SELECT state = 'working' FROM ai_tasks").await;
        was_taken += usize::from(taken);
        drop(call);
        test.later.idle().await;
        test.soon_stands("waiting 0 nobody").await;
        assert!(test.one::<bool>("SELECT due_at <= now() FROM ai_tasks").await);
    };
    assert!(was_taken > 0, "in {moments} moments it was never taken");
    test.soon_stands("working 1").await;
    let output = json!({ "output": scored(&[("job_austin", 4, "It fits.")]) });
    assert_eq!(
        test.ends(&computer, &task.task_id, output).await.state,
        AiTaskState::Done
    );
}

#[tokio::test]
async fn a_connection_that_ends_while_the_task_is_put_together_gives_it_back() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.gone@example.com").await;
    test.computer_of(&jane, AiPlan::Chatgpt).await;
    let key = create_key(&test.server.db, jane.person.id, "Her old laptop", Scope::Computer).await;
    let key = key.unwrap().api_key;
    let site = site::open(&test.server).await;
    let asks = |path: &str| {
        test.server
            .outside
            .get(format!("{site}{path}"))
            .bearer_auth(key.secret())
    };
    let hello = json!({ "tasksVersion": rules::ai_tasks::tasks_version(), "plan": "chatgpt", "state": "ready" });
    let greeted = test
        .server
        .outside
        .post(format!("{site}/link/hello"))
        .bearer_auth(key.secret())
        .json(&hello);
    assert_eq!(greeted.send().await.unwrap().status(), 204);

    jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    let (arrives, slow) = oneshot::channel();
    jane.service.next(Call::Job, [Mishap::Slow(slow)]);
    let call = tokio::spawn(asks("/link/next").send());
    test.soon_stands("working 1").await;
    while jane.service.made(Call::Job).is_empty() {
        sleep(Duration::from_millis(10)).await;
    }
    call.abort();
    test.soon_stands("waiting 0 nobody").await;
    assert!(arrives.is_closed(), "nobody waits for the service any more");
    let next = timeout(Duration::from_secs(10), asks("/link/next").send())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next.status(), 200);
    let next: LinkTask = next.json().await.unwrap();
    test.soon_stands("working 1").await;
    let result = test
        .server
        .outside
        .post(format!("{site}/link/tasks/{}/result", next.task_id));
    let result = result
        .bearer_auth(key.secret())
        .json(&json!({ "output": scored(&[("job_austin", 4, "Fits.")]) }));
    assert_eq!(result.send().await.unwrap().status(), 200);
    test.soon_stands("done").await;
}

#[tokio::test]
async fn whoever_hung_up_while_waiting_takes_nothing_that_comes_later() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.waited@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    let waits = timeout(Duration::from_millis(300), next_task(&test.server, &computer)).await;
    assert!(waits.is_err(), "it waits for work");
    jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    sleep(Duration::from_millis(1500)).await;
    test.soon_stands("waiting 0 nobody").await;
    // One that is there is given it soon after it comes.
    test.run("UPDATE ai_tasks SET due_at = now() + interval '1 second'")
        .await;
    let given = timeout(Duration::from_secs(10), next_task(&test.server, &computer)).await;
    assert!(given.unwrap().unwrap().is_some());
}

#[tokio::test]
async fn what_a_computer_says_while_it_is_switched_off_is_kept() {
    let test = TestServer::new().await;
    let jane = test.with_a_resume("jane.goodbye@example.com").await;
    let computer = test.computer_of(&jane, AiPlan::Chatgpt).await;
    jane.api.start(score_jobs(&["job_austin"])).await.unwrap();
    let task = test.next(&computer).await.unwrap();
    let result: TaskResult = contract::read(json!({ "output": scored(&[("job_austin", 5, "Fits.")]) })).unwrap();
    {
        let mut call = pin!(take_result(&test.server, &computer, &task.task_id, result));
        let first = call.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert!(first.is_pending(), "it is not over yet");
    }
    test.later.idle().await;
    test.soon_stands("done").await;
    assert_eq!(jane.api.task(&task.task_id).await.unwrap().state, AiTaskState::Done);
}
