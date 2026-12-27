//! The link with a ChatGPT plan: the program's own parts, with a site and an OpenAI on this computer. The tests in
//! `tests/cli/link.rs` run the program itself, with a Claude plan.

use super::*;
use crate::plans::chatgpt::fake::{FakeOpenAi, LIMIT, RESPONSES, refusal};
use crate::site::{KEY, LINK_KEY, Site};
use serde_json::json;
use std::fs;
use tempfile::{TempDir, tempdir};

struct Computer {
    folder: TempDir,
    home: Home,
    site: Site,
    openai: FakeOpenAi,
}

fn task(number: i32) -> Value {
    let job = json!({
        "listingId": "lst_1", "title": "Backend Engineer", "company": "Northwind Robotics", "locations": [],
        "workplace": null, "employment": null, "salary": null, "description": "Python",
    });
    let input = json!({ "resume": "I know Python.", "jobs": [job] });
    json!({ "taskId": format!("t{number}"), "kind": "score_jobs", "input": input, "answerWithinSeconds": 240 })
}

impl Computer {
    /// Linked and signed in on another day, with this much work.
    async fn with(tasks: i32) -> Self {
        let (folder, site, openai) = (tempdir().unwrap(), Site::new(), FakeOpenAi::new());
        let home = Home::at(folder.path().into()).unwrap();
        home.save_link_key(&contract::ApiKey::new(LINK_KEY)).unwrap();
        openai.sign_in(&openai.account(&folder), false).await.1.unwrap();
        site.state().is_linked = true;
        site.state().tasks = (1..=tasks).map(task).collect();
        Self {
            folder: folder,
            home,
            site,
            openai,
        }
    }

    fn link(&self) -> Link<'_> {
        self.link_of(&self.openai.account(&self.folder))
    }

    fn link_of(&self, account: &ChatGpt) -> Link<'_> {
        let door = Door::new(client::outside().unwrap().build().unwrap(), &self.site.base).unwrap();
        Link {
            home: &self.home,
            worker: Worker::ChatGpt(Plan::new(account.clone())),
            door: door.with_key(contract::ApiKey::new(LINK_KEY)),
            told: None,
            in_hand: None,
        }
    }

    /// Works until so many tasks are done and it heard that there is no other. It then waits a second, so no call of it is
    /// under way that could still take the work of a next time.
    async fn works(&self, link: &mut Link<'_>, results: usize) {
        let is_done = || {
            let site = self.site.state();
            site.results.len() == results && site.calls.last().is_some_and(|call| call.path == "/link/next")
        };
        let are_done = async {
            while !is_done() {
                sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::select! {
            ended = link.run() => panic!("it ended: {:?}", ended.map_err(|end| end.told(false, str::to_owned))),
            () = are_done => {}
        }
    }

    /// Works until it ends by itself: the exit and the words of it.
    async fn ends(&self) -> (u8, String) {
        let end = self.link().run().await.unwrap_err();
        let (words, exit) = end.told(false, str::to_owned);
        (exit, words)
    }

    fn came_of(&self, task: &str) -> Value {
        self.site.state().results[task].clone()
    }

    fn greeted(&self) -> Vec<String> {
        let greeted = self.site.state().greeted.clone();
        greeted
            .into_iter()
            .map(|(plan, state)| format!("{plan} {state}"))
            .collect()
    }
}

#[tokio::test]
async fn it_works_with_the_persons_chatgpt_plan_whose_sign_in_the_site_never_sees() {
    let computer = Computer::with(2).await;
    computer.works(&mut computer.link(), 2).await;
    let score = json!({ "listingId": "lst_1", "reason": "Yes.", "value": 5 });
    assert_eq!(computer.came_of("t2"), json!({ "output": { "scores": [score] } }));
    assert!(computer.greeted() == ["chatgpt ready"] && computer.home.plan() == Some(AiPlan::Chatgpt));
    let holds = |body: &[u8], words: &str| String::from_utf8_lossy(body).contains(words);
    assert!(
        !computer
            .site
            .state()
            .calls
            .iter()
            .any(|call| holds(&call.body, "secret"))
    );
    // OpenAI hears of no key of the site's either.
    let to_openai = computer.openai.state().calls.clone();
    assert!(
        !to_openai
            .iter()
            .any(|call| format!("{:?}", call.headers).contains(LINK_KEY) || holds(&call.body, KEY))
    );
}

#[tokio::test]
async fn at_the_limit_the_site_is_told_the_plan_is_left_alone_and_then_it_works_again_by_itself() {
    let computer = Computer::with(2).await;
    computer.openai.instead(RESPONSES, [refusal(429, LIMIT, json!({}))]);
    let mut link = computer.link();
    computer.works(&mut link, 2).await;
    let limit = json!({ "problem": "limit" });
    assert_eq!([computer.came_of("t1"), computer.came_of("t2")], [limit.clone(), limit]);
    assert_eq!(computer.openai.requests().len(), 1);
    assert_eq!(computer.greeted(), ["chatgpt ready", "chatgpt limit"]);
    // A quarter of an hour later.
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(900)).await;
    tokio::time::resume();
    computer.site.state().tasks = [task(3)].into();
    computer.works(&mut link, 3).await;
    assert!(computer.came_of("t3").get("output").is_some());
    assert_eq!(computer.greeted().last().unwrap(), "chatgpt ready");
}

#[tokio::test]
async fn a_sign_in_that_ended_or_a_plan_that_cannot_be_used_ends_the_link_in_words() {
    let computer = Computer::with(2).await;
    computer.openai.state().access.clear();
    computer.openai.state().good.clear();
    let again = "To sign in to ChatGPT again, run: aihawk link chatgpt";
    assert_eq!(computer.ends().await, (3, again.into()));
    assert_eq!(computer.came_of("t1"), json!({ "problem": "signed_out" }));

    let other = Computer::with(2).await;
    other.openai.instead(
        RESPONSES,
        [refusal(403, "subscription_sharing_user_not_eligible", json!({}))],
    );
    let another = "To use another ChatGPT account, run: aihawk link --sign-out, then: aihawk link chatgpt";
    assert_eq!(other.ends().await, (3, another.into()));
    assert_eq!(other.came_of("t1"), json!({ "problem": "failed" }));
    for computer in [computer, other] {
        assert_eq!(computer.greeted(), ["chatgpt ready", "chatgpt signed_out"]);
        assert_eq!(computer.site.state().tasks.len(), 1);
    }
}

#[tokio::test]
async fn told_to_end_while_the_sign_in_is_renewed_it_keeps_the_new_one_first() {
    let computer = Computer::with(1).await;
    let account = computer.openai.account(&computer.folder);
    let kept = || serde_json::from_slice::<Value>(&fs::read(computer.home.chatgpt_file()).unwrap()).unwrap();
    let mut old = kept();
    old["expires_at"] = json!(0);
    fs::write(computer.home.chatgpt_file(), old.to_string()).unwrap();
    computer.openai.state().takes = Duration::from_millis(500);
    let is_renewing = async {
        while computer.openai.grants().last().unwrap() != "refresh_token" {
            sleep(Duration::from_millis(5)).await;
        }
    };
    let link = computer.link_of(&account);
    assert!(works_until(is_renewing, link, &account).await.is_ok());
    let token = kept()["refresh_token"].as_str().unwrap().to_owned();
    assert!(computer.openai.state().good.contains_key(&token));
    assert_eq!(computer.came_of("t1"), json!({ "problem": "failed" }));
}
