//! A computer of the person's own does the thinking, on the plan they pay for. It is linked with a code they type here,
//! and then asks for work: nothing ever connects to it, and it gets data and never instructions. The protocol is in
//! docs/link-protocol.md.
#![expect(unused_variables, reason = "what is `todo!()` is still to be written")]

use chrono::{DateTime, Utc};
use contract::{AiPlan, AiTask, AiTaskKind, ApiKey, Offered, PlanState, TaskId, Visitor};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::people::Person;
use crate::{Result, Server};

/// Which plans this site takes work from. While it is neither, there is nothing at the addresses of the link.
pub fn offered_plans(server: &Server) -> Offered {
    Offered {
        chatgpt: server.settings.chatgpt_plan_link,
        claude: server.settings.claude_plan_link,
    }
}

/// What a computer that wants to be linked is told. The person types the code at `url`; the secret stays there.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkStarted {
    pub secret: String,
    pub code: String,
    pub url: String,
    pub expires_in_seconds: u32,
    pub ask_again_after_seconds: u32,
}

/// `place` is where the request came from, for the person to recognize.
pub async fn start_link(server: &Server, device: &str, place: Option<&str>, visitor: &Visitor) -> Result<LinkStarted> {
    todo!()
}

/// The computer behind a code, for the person to look at before they say yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedToLink {
    pub code: String,
    pub device: String,
    pub place: Option<String>,
    pub asked_at: DateTime<Utc>,
}

/// `typed` is the code as the person typed it. None when it is wrong or too old.
pub async fn find_link(server: &Server, person: &Person, typed: &str) -> Result<Option<AskedToLink>> {
    todo!()
}

/// The person's yes. False when the code is wrong or too old by now.
pub async fn approve_link(server: &Server, person: &Person, typed: &str) -> Result<bool> {
    todo!()
}

/// The key is handed out once, with the address of the account the computer now works for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    pub api_key: ApiKey,
    pub email: String,
}

/// None while the person has not said yes.
pub async fn poll_link(server: &Server, secret: &str) -> Result<Option<Linked>> {
    todo!()
}

/// A computer says that it is there, and how its plan stands. `person` came with the computer's key, here and below.
pub async fn greet(server: &Server, person: &Person, tasks_version: u32, plan: AiPlan, state: PlanState) -> Result<()> {
    todo!()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandedOut {
    pub task_id: TaskId,
    pub kind: AiTaskKind,
    pub input: Value,
    pub answer_within_seconds: u32,
}

/// Waits for work for as long as a request may take. None when there was none. A computer that hangs up drops this.
pub async fn next_task(server: &Server, person: &Person) -> Result<Option<HandedOut>> {
    todo!()
}

/// How a task ended on the computer.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskResult {
    Output(Map<String, Value>),
    SignedOut,
    Limit,
    Failed,
}

pub async fn take_result(server: &Server, person: &Person, task: &TaskId, result: TaskResult) -> Result<AiTask> {
    todo!()
}

/// For the schedule: codes that are too old.
pub async fn sweep_links(server: &Server) -> Result<()> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestServer;

    #[tokio::test]
    async fn each_plan_has_a_switch_of_its_own() {
        for (chatgpt, claude) in [(true, true), (true, false), (false, true), (false, false)] {
            let test = TestServer::with(|settings| {
                (settings.chatgpt_plan_link, settings.claude_plan_link) = (chatgpt, claude);
            })
            .await;
            assert_eq!(offered_plans(&test.server), Offered { chatgpt, claude });
        }
    }
}
