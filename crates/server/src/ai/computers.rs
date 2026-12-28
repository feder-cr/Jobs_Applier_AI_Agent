//! Computers a person linked, where their own ChatGPT or Claude plan does the thinking.

use chrono::{DateTime, Utc};
use contract::{AiPlan, AiProviderId, AiStatus, ApiError, Computer, ComputerId, Offered, PlanState};
use rules::ai_work::is_offered;
use store::db::Named;
use uuid::Uuid;

use crate::people::Person;
use crate::{Result, Server};

/// A computer asks for work without a pause. One that has none in hand and has not asked for a minute is not there.
macro_rules! online {
    () => {
        "(ai_computers.seen_at > now() - interval '1 minute' OR EXISTS (
           SELECT 1 FROM ai_tasks WHERE computer_id = ai_computers.key_id AND state = 'working' AND due_at > now()))"
    };
}
pub(super) use online;

/// Which plans this site takes work from. While it is neither, there is nothing at the addresses of the link.
pub fn offered_plans(server: &Server) -> Offered {
    Offered {
        chatgpt: server.settings.chatgpt_plan_link,
        claude: server.settings.claude_plan_link,
    }
}

/// The plan as what does a task.
pub(super) const fn provider_of(plan: AiPlan) -> AiProviderId {
    match plan {
        AiPlan::Chatgpt => AiProviderId::ChatgptPlan,
        AiPlan::Claude => AiProviderId::ClaudePlan,
    }
}

pub async fn status(server: &Server, person: &Person) -> Result<AiStatus> {
    let offered = offered_plans(server);
    let computers = list_computers(server, person).await?;
    let works = |computer: &&Computer| {
        computer.online && computer.state == PlanState::Ready && is_offered(computer.plan, &offered)
    };
    Ok(AiStatus {
        active: computers.iter().find(works).map(|computer| provider_of(computer.plan)),
        computers,
        offered,
    })
}

/// The one linked last comes first. It does the work when it can, so that the plan in use stays put.
async fn list_computers(server: &Server, person: &Person) -> Result<Vec<Computer>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        key_id: Uuid,
        device: String,
        online: bool,
        seen_at: DateTime<Utc>,
        plan: Named<AiPlan>,
        chatgpt: Named<PlanState>,
    }
    let rows: Vec<Row> = sqlx::query_as(concat!(
        "SELECT key_id, device, ",
        online!(),
        " AS online, seen_at, plan, chatgpt
         FROM ai_computers JOIN device_keys ON device_keys.id = key_id
         WHERE person_id = $1 ORDER BY device_keys.created_at DESC, key_id"
    ))
    .bind(person.id)
    .fetch_all(&server.db)
    .await?;
    let shown = |row: Row| Computer {
        computer_id: row.key_id.to_string().into(),
        name: row.device,
        online: row.online,
        last_seen_at: Some(row.seen_at.into()),
        plan: row.plan.0,
        // The column is from when there was one plan.
        state: row.chatgpt.0,
    };
    Ok(rows.into_iter().map(shown).collect())
}

/// Its key ends with it, so the program there has to be linked again.
pub async fn forget_computer(server: &Server, person: &Person, computer: &ComputerId) -> Result<AiStatus> {
    let gone = sqlx::query("DELETE FROM device_keys WHERE person_id = $1 AND scope = 'computer' AND id::text = $2")
        .bind(person.id)
        .bind(computer.as_str())
        .execute(&server.db)
        .await?;
    if gone.rows_affected() == 0 {
        let words = "This computer is not linked any more.";
        return Err(ApiError::new(404, "computer_not_found", words).into());
    }
    status(server, person).await
}
