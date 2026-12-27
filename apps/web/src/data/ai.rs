//! The person's own AI: how it stands, the work it does for them, and what is connected.
use super::Refusal;
use contract::{AiStatus, AiTask, AiTaskInput, ComputerId, DeviceKey, KeyId, ListingId, TaskId};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, fit, invalid};
#[cfg(feature = "server")]
use contract::TailoredState;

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

/// All that is on the page of their AI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YourAi {
    pub now: AiNow,
    /// The apps they let in, by the names those gave themselves.
    pub apps: Vec<DeviceKey>,
    /// What their AI made, and what goes nowhere before their yes.
    pub proposals: Vec<Proposal>,
}

/// A version of the resume for one job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub listing_id: ListingId,
    pub job_title: Option<String>,
    pub company: Option<String>,
}

#[get("/data/ai/page")]
pub async fn your_ai() -> Result<YourAi, Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        let (status, keys, made) = tokio::join!(me.ai().status(), me.keys(), me.resumes().tailored());
        let is_app = |key: &DeviceKey| rules::ai_work::apps_in(std::slice::from_ref(key)).next().is_some();
        let waits = made.unwrap_or_default().into_iter();
        let waits = waits.filter(|made| made.state == TailoredState::Proposed);
        Ok(YourAi {
            now: AiNow {
                who: me.key_id().clone(),
                status: status?,
            },
            apps: keys?.into_iter().filter(is_app).collect(),
            proposals: waits
                .map(|made| Proposal {
                    listing_id: made.listing_id,
                    job_title: made.job_title,
                    company: made.company,
                })
                .collect(),
        })
    })
    .await
}

/// It gets no more work, and its key is gone.
#[post("/data/ai/forget")]
pub async fn forget_computer(computer: ComputerId) -> Result<(), Refusal> {
    call(|session| async move {
        let is_one = (1..=200).contains(&computer.as_str().len());
        let me = session.person().await?;
        me.ai()
            .forget_computer(is_one.then_some(&computer).ok_or_else(invalid)?)
            .await?;
        Ok(())
    })
    .await
}

/// Signs out an app they let in.
#[post("/data/ai/disconnect")]
pub async fn disconnect_app(key: KeyId) -> Result<(), Refusal> {
    call(|session| async move {
        let me = session.person().await?;
        // This browser is signed out on the page of the account, and not by mistake here.
        let is_other = key.as_str() != KeyId::CURRENT && key != *me.key_id();
        me.revoke_key(is_other.then_some(&key).ok_or_else(invalid)?).await
    })
    .await
}
