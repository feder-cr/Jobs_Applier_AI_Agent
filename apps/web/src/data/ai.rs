//! The person's own AI: how it stands, the work it does for them, and what is connected.
use super::Refusal;
use contract::{AiStatus, AiTask, AiTaskInput, KeyId, TaskId};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, fit};

/// How the person's AI stands now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiNow {
    /// The sign-in this browser has, for what is kept in it of the AI's work.
    pub who: KeyId,
    pub status: AiStatus,
}

#[get("/data/ai")]
pub async fn ai_now() -> Result<AiNow, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        Ok(AiNow {
            who: me.key_id().clone(),
            status: me.ai().status().await?,
        })
    })
    .await
}

/// The person's computer takes it up from here, and the page asks how it goes.
#[post("/data/ai/tasks")]
pub async fn start_ai_task(asked: AiTaskInput) -> Result<AiTask, Refusal> {
    call(|session| async move { session.person().await?.ai().start(fit(asked)?).await }).await
}

#[get("/data/ai/tasks/{task}")]
pub async fn ai_task(task: TaskId) -> Result<AiTask, Refusal> {
    call(|session| async move { session.person().await?.ai().task(&task).await }).await
}
