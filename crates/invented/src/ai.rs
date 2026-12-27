//! The invented person's own AI: a computer with their plan. It answers after a few seconds, and only when somebody
//! looks, like everything here.

use crate::jobs::invented_score;
use crate::person::{Person, State};
use crate::refuse;
use async_trait::async_trait;
use chrono::{DateTime, TimeDelta, Utc};
use contract::{
    AiApi, AiPlan, AiProviderId, AiStatus, AiTask, AiTaskInput, AiTaskState, ApplicationId, Computer, ComputerId,
    JobScore, ListingId, PlanState, ProposedAnswer, Reply, Saved, Score, TaskId,
};

#[derive(Default)]
pub(crate) struct Ai {
    computers: Vec<Computer>,
    tasks: Vec<Doing>,
}

struct Doing {
    task: AiTask,
    input: AiTaskInput,
    begun: DateTime<Utc>,
}

impl State {
    /// The computers of someone who set this up a while ago.
    pub(crate) fn seed_computers(&mut self) {
        let offered = &self.world.offered;
        let computer = |number: u8, name: &str, plan, hours_away| Computer {
            computer_id: format!("cmp_{number}").into(),
            name: name.into(),
            online: hours_away == 0,
            last_seen_at: Some((self.now - TimeDelta::hours(hours_away)).into()),
            plan,
            state: PlanState::Ready,
        };
        let laptop = offered.chatgpt.then(|| computer(1, "ada-laptop", AiPlan::Chatgpt, 0));
        // One computer works, and the other is away.
        let hours_away = if offered.chatgpt { 52 } else { 0 };
        let desktop = offered
            .claude
            .then(|| computer(2, "ada-desktop", AiPlan::Claude, hours_away));
        self.ai.computers = laptop.into_iter().chain(desktop).collect();
    }

    fn ai_status(&self) -> AiStatus {
        let offered = &self.world.offered;
        let is_offered = |plan| match plan {
            AiPlan::Chatgpt => offered.chatgpt,
            AiPlan::Claude => offered.claude,
        };
        let works = |one: &&Computer| one.online && one.state == PlanState::Ready && is_offered(one.plan);
        let active = self.ai.computers.iter().find(works).map(|one| match one.plan {
            AiPlan::Chatgpt => AiProviderId::ChatgptPlan,
            AiPlan::Claude => AiProviderId::ClaudePlan,
        });
        AiStatus {
            active,
            computers: self.ai.computers.clone(),
            offered: offered.clone(),
        }
    }

    fn start(&mut self, input: AiTaskInput) -> Reply<AiTask> {
        if self.ai_status().active.is_none() {
            return Err(refuse(409, "no_ai", "Connect your AI first."));
        }
        let task = AiTask {
            task_id: format!("tsk_{}", self.ai.tasks.len() + 1).into(),
            kind: input.kind(),
            state: AiTaskState::Waiting,
            message: None,
        };
        self.ai.tasks.push(Doing {
            task: task.clone(),
            input,
            begun: self.now,
        });
        Ok(task)
    }

    fn task(&self, id: &TaskId) -> Reply<AiTask> {
        let found = self.ai.tasks.iter().find(|doing| doing.task.task_id == *id);
        let words = "This task is over. Start it again if you still need it.";
        let found = found.ok_or_else(|| refuse(404, "task_not_found", words))?;
        Ok(found.task.clone())
    }

    /// Moves on what is due.
    pub(crate) fn settle_ai(&mut self) {
        for at in 0..self.ai.tasks.len() {
            let doing = &mut self.ai.tasks[at];
            if matches!(doing.task.state, AiTaskState::Done | AiTaskState::Failed) {
                continue;
            }
            let seconds = match doing.input {
                AiTaskInput::TailorResume { .. } => 6,
                AiTaskInput::ScoreJobs { .. } | AiTaskInput::DraftAnswers { .. } => 4,
            };
            let taken = self.now - doing.begun;
            if taken < TimeDelta::seconds(seconds) {
                let is_waiting = taken < TimeDelta::milliseconds(800);
                doing.task.state = if is_waiting {
                    AiTaskState::Waiting
                } else {
                    AiTaskState::Working
                };
                continue;
            }
            let input = doing.input.clone();
            let result = self.finish(&input);
            let task = &mut self.ai.tasks[at].task;
            task.state = if result.is_ok() {
                AiTaskState::Done
            } else {
                AiTaskState::Failed
            };
            task.message = result.err();
        }
    }

    /// An error is what the person reads.
    fn finish(&mut self, input: &AiTaskInput) -> Result<(), String> {
        if self.profile.resume.is_none() {
            return Err("There is no resume yet. Add yours as a PDF.".into());
        }
        match input {
            AiTaskInput::ScoreJobs { listing_ids } => {
                listing_ids.iter().for_each(|listing| self.score(listing, None));
                Ok(())
            }
            AiTaskInput::TailorResume { listing_id } => self.tailor(listing_id).map_err(|refused| refused.message),
            AiTaskInput::DraftAnswers { application_id } => {
                let has_drafted = self.draft_answers(application_id);
                has_drafted
                    .then_some(())
                    .ok_or_else(|| "The questions still open here are for you to answer.".into())
            }
        }
    }

    /// Without a score, the one Ada's AI gives.
    fn score(&mut self, listing: &ListingId, score: Option<Score>) {
        if let Some(job) = self.jobs.iter_mut().find(|job| job.job.listing_id == *listing) {
            job.job.score = score.or_else(|| Some(invented_score(&job.job.title)));
        }
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl AiApi for Person {
    async fn status(&self) -> Reply<AiStatus> {
        Ok(self.state().ai_status())
    }

    async fn forget_computer(&self, id: &ComputerId) -> Reply<AiStatus> {
        let mut state = self.state();
        state.ai.computers.retain(|one| one.computer_id != *id);
        Ok(state.ai_status())
    }

    async fn start(&self, input: AiTaskInput) -> Reply<AiTask> {
        self.state().start(input)
    }

    async fn task(&self, id: &TaskId) -> Reply<AiTask> {
        self.state().task(id)
    }

    async fn save_scores(&self, scores: Vec<JobScore>) -> Reply<Saved> {
        let saved = i64::try_from(scores.len()).unwrap_or(i64::MAX);
        let mut state = self.state();
        for JobScore { listing_id, score } in scores {
            state.score(&listing_id, Some(score));
        }
        Ok(Saved { saved })
    }

    async fn save_answer_drafts(&self, _: &ApplicationId, _: Vec<ProposedAnswer>) -> Reply<Saved> {
        let words = "No app is connected to the invented people.";
        Err(refuse(503, "not_yet", words))
    }
}
