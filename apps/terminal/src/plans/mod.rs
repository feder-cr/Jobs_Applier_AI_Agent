//! The person's own AI at work for AIHawk, whichever plan it is on: their ChatGPT plan or their Claude plan. Each does the
//! three fixed tasks of tasks.json and nothing else, and says what went wrong in the same few kinds.

pub mod chatgpt;
pub mod claude;
mod tasks;

pub use tasks::{Output, read};

use chatgpt::plan::Plan;
use claude::Claude;
use contract::{AiPlan, PlanState, TaskData};
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The sign-in is over.
    SignedOut,
    /// The plan is used up for now.
    Limit,
    /// This person cannot use their plan here.
    NotAllowed,
    /// The same may work in a moment.
    Busy,
    /// It will not.
    Failed,
}

/// The plan did not do what was asked. `words` are for the person, and `trouble` is for the program.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{words}")]
pub struct PlanError {
    pub trouble: Trouble,
    pub words: Cow<'static, str>,
}

impl PlanError {
    pub fn new(trouble: Trouble, words: impl Into<Cow<'static, str>>) -> Self {
        Self {
            trouble,
            words: words.into(),
        }
    }
}

/// The plan that this computer works with.
pub enum Worker {
    ChatGpt(Plan),
    Claude(Claude),
}

impl Worker {
    pub const fn plan(&self) -> AiPlan {
        match self {
            Self::ChatGpt(_) => AiPlan::Chatgpt,
            Self::Claude(_) => AiPlan::Claude,
        }
    }

    /// As a person reads it.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::ChatGpt(_) => "ChatGPT",
            Self::Claude(_) => "Claude",
        }
    }

    /// How it stands, as far as this computer knows without asking anyone.
    pub fn state(&self) -> PlanState {
        let (is_ready, is_resting) = match self {
            Self::ChatGpt(plan) => (plan.account.is_signed_in(), plan.is_resting()),
            Self::Claude(claude) => (claude.is_ready(), claude.is_resting()),
        };
        match (is_ready, is_resting) {
            (false, _) => PlanState::SignedOut,
            (true, true) => PlanState::Limit,
            (true, false) => PlanState::Ready,
        }
    }

    /// The answer to one task, checked.
    pub async fn ask(&mut self, task: &TaskData) -> Result<Output, PlanError> {
        match self {
            Self::ChatGpt(plan) => plan.ask(task).await,
            Self::Claude(claude) => claude.ask(task).await,
        }
    }

    /// What to do after it could not work any more.
    pub fn way_on(&self, error: PlanError) -> Cow<'static, str> {
        match (self, error.trouble) {
            (Self::ChatGpt(_), Trouble::SignedOut) => "To sign in to ChatGPT again, run: aihawk link chatgpt".into(),
            (Self::ChatGpt(_), _) => {
                "To use another ChatGPT account, run: aihawk link --sign-out, then: aihawk link chatgpt".into()
            }
            (Self::Claude(_), Trouble::SignedOut) => {
                "To sign in to Claude again, run: claude auth login, then: aihawk link claude".into()
            }
            // One that is too old, or a plan that ended, says what to do in its own words.
            (Self::Claude(_), _) => error.words,
        }
    }
}
