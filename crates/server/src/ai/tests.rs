//! A linked computer whose plan answers what the test tells it to. It asks for work and sends its answers as the program
//! on a person's computer does, without HTTP. What speaks HTTP is in [`site`].

mod answers;
mod both_versions;
mod computers;
mod hanging_up;
mod installed;
mod scores;
mod site;
mod tailor;
mod tasks;

use std::time::Duration;

use contract::{
    AiApi, AiPlan, AiTask, AiTaskInput, AiTaskState, File, LinkHello, LinkTask, PersonApi, PlanState, ProfilePatch,
    ResumeDocument, ResumeLook, TaskData, TaskId, TaskResult,
};
use paper::Drawing;
use resume::samples::nurse;
use rules::ai_tasks::tasks_version;
use serde_json::{Value, json};

use super::link::next_task_within;
use super::{greet, take_result};
use crate::Result;
use crate::people::{Person, Scope, create_key, find_key};
use crate::testing::{SignedIn, TestServer};

pub const BUILT: &str = "Built the booking service that 40 teams use every day.";

pub fn hello(plan: AiPlan, state: PlanState) -> LinkHello {
    LinkHello {
        tasks_version: tasks_version().into(),
        plan,
        state,
    }
}

pub fn score_jobs(listings: &[&str]) -> AiTaskInput {
    AiTaskInput::ScoreJobs {
        listing_ids: listings.iter().map(|&listing| listing.into()).collect(),
    }
}

pub fn scored(scores: &[(&str, u8, &str)]) -> Value {
    let one =
        |(listing, value, reason): &(&str, u8, &str)| json!({ "listingId": listing, "reason": reason, "value": value });
    json!({ "scores": scores.iter().map(one).collect::<Vec<_>>() })
}

/// The jobs a computer was asked to score.
pub fn jobs_of(task: &LinkTask) -> Vec<&str> {
    let TaskData::ScoreJobs(data) = &task.data else {
        panic!("this is no task to score jobs")
    };
    data.jobs.iter().map(|job| job.listing_id.as_str()).collect()
}

pub fn has_failed(task: &AiTask, words: &str) -> bool {
    task.state == AiTaskState::Failed && task.message.as_deref().is_some_and(|message| message.contains(words))
}

impl TestServer {
    /// Someone with all that an application needs, whose resume is not one of the builder.
    pub(super) async fn with_a_resume(&self, email: &str) -> SignedIn {
        let jane = self.signed_in(email).await;
        let details = json!({ "details": {
            "firstName": "Jane", "lastName": "Doe", "phone": "+1 312 555 0123", "country": "US", "postalCode": "60616",
        } });
        let patch: ProfilePatch = contract::read(details).unwrap();
        jane.api.update_profile(patch).await.unwrap();
        let mut document: ResumeDocument = nurse();
        document.basics.name = "Jane Doe".into();
        document.work[0].highlights = vec![BUILT.into()];
        let day = "2026-12-24".parse().unwrap();
        let file = File {
            bytes: Drawing::new(&document, &ResumeLook::default()).unwrap().pdf(day),
            file_name: "Jane-Doe.pdf".into(),
        };
        jane.api.put_resume(file).await.unwrap();
        jane
    }

    /// Links a computer to the person, and says that its plan is ready.
    pub(super) async fn computer_of(&self, someone: &SignedIn, plan: AiPlan) -> Person {
        let device = format!("{} laptop", plan.as_str());
        let key = create_key(&self.server.db, someone.person.id, &device, Scope::Computer).await;
        let computer = find_key(&self.server, &key.unwrap().api_key, Scope::Computer).await;
        let computer = computer.unwrap().unwrap();
        self.greets(&computer, hello(plan, PlanState::Ready)).await.unwrap();
        computer
    }

    pub(super) async fn greets(&self, computer: &Person, hello: LinkHello) -> Result<()> {
        greet(&self.server, computer, hello).await
    }

    /// What the computer is given when it does not wait.
    pub(super) async fn next(&self, computer: &Person) -> Option<LinkTask> {
        next_task_within(&self.server, computer, Duration::ZERO).await.unwrap()
    }

    pub(super) async fn ends(&self, computer: &Person, task: &TaskId, result: Value) -> AiTask {
        let result: TaskResult = contract::read(result).unwrap();
        take_result(&self.server, computer, task, result).await.unwrap()
    }

    /// The computer takes the next task and answers it.
    pub(super) async fn works(&self, computer: &Person, output: Value) -> AiTask {
        let task = self.next(computer).await.expect("something is due");
        self.ends(computer, &task.task_id, json!({ "output": output })).await
    }

    /// Starts a task, lets the computer do it, and says how it ended.
    pub(super) async fn runs(&self, jane: &SignedIn, computer: &Person, input: AiTaskInput, output: Value) -> AiTask {
        let started = jane.api.start(input).await.unwrap();
        self.works(computer, output).await;
        jane.api.task(&started.task_id).await.unwrap()
    }

    /// As if so many minutes had gone by for the tasks and the computers.
    pub(super) async fn minutes_go_by(&self, minutes: i32) {
        sqlx::query(
            "WITH tasks AS (UPDATE ai_tasks SET due_at = due_at - make_interval(mins => $1))
             UPDATE ai_computers SET seen_at = seen_at - make_interval(mins => $1)",
        )
        .bind(minutes)
        .execute(&self.server.db)
        .await
        .unwrap();
    }
}
