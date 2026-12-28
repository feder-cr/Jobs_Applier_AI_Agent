//! The person's own AI. The thinking always happens on their own computer, with the plan they pay for.

use crate::ids::{ApplicationId, ComputerId, FieldId, ListingId, TaskId};
use crate::jobs::Score;
use crate::shape::{names, only_from_an_object, shape};
use crate::time::Time;
use crate::values::Words;
use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

names! {
    AiPlan { Chatgpt = "chatgpt", Claude = "claude" }
    AiProviderId { ChatgptPlan = "chatgpt_plan", ClaudePlan = "claude_plan" }
    /// How a plan stands on a computer.
    PlanState { Ready = "ready", SignedOut = "signed_out", Limit = "limit" }
    AiTaskKind { ScoreJobs = "score_jobs", TailorResume = "tailor_resume", DraftAnswers = "draft_answers" }
    AiTaskState { Waiting = "waiting", Working = "working", Done = "done", Failed = "failed" }
}

shape! {
    Computer {
        computer_id: ComputerId,
        name: String,
        online: bool,
        last_seen_at: Time | null,
        /// Which plan it works with.
        plan: AiPlan,
        state: PlanState,
    }

    /// Which plans this site takes work from, through a linked computer.
    Offered { chatgpt: bool, claude: bool }

    AiStatus {
        /// What a task would use now, or null when no computer can take one.
        active: AiProviderId | null,
        computers: Vec<Computer>,
        offered: Offered,
    }

    AiTask {
        task_id: TaskId,
        kind: AiTaskKind,
        state: AiTaskState,
        /// What went wrong, in words, when it failed.
        message: String | null,
    }

    /// How an AI outside AIHawk scored one job.
    JobScore {
        listing_id: ListingId,
        #[garde(dive)]
        score: Score,
    }

    /// An answer it proposes, and what that rests on.
    ProposedAnswer { field_id: FieldId, value: Words, basis: String }

    Saved { saved: i64 }
}

/// Work for the person's AI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Validate, JsonSchema)]
#[serde(
    remote = "Self",
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[schemars(description = "")]
pub enum AiTaskInput {
    ScoreJobs {
        #[garde(length(min = 1, max = 10), inner(length(chars, min = 1, max = 128)))]
        listing_ids: Vec<ListingId>,
    },
    TailorResume {
        #[garde(length(chars, min = 1, max = 128))]
        listing_id: ListingId,
    },
    DraftAnswers {
        #[garde(length(chars, min = 1, max = 128))]
        application_id: ApplicationId,
    },
}
only_from_an_object!(AiTaskInput);

impl AiTaskInput {
    pub fn kind(&self) -> AiTaskKind {
        match self {
            Self::ScoreJobs { .. } => AiTaskKind::ScoreJobs,
            Self::TailorResume { .. } => AiTaskKind::TailorResume,
            Self::DraftAnswers { .. } => AiTaskKind::DraftAnswers,
        }
    }
}
