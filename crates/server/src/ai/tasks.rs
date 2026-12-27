//! Work for the person's own AI, which is their ChatGPT or Claude plan on a computer of theirs. A row says what to do and
//! which computer has it in hand, and nothing of the resume or the forms: what an AI reads is put together when its turn
//! comes, and its answer is checked and kept where it belongs.

use contract::{
    AiPlan, AiProviderId, AiTask, AiTaskInput, AiTaskState, ApiError, LinkTask, PlanState, TaskData, TaskId,
    TaskProblem, TaskResult,
};
use rules::ai_tasks::{Drafts, Fitted, Output, Scores};
use rules::ai_work::plan_name;
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use std::collections::HashSet;
use store::db::Named;
use store::later::later;
use store::log::log_failure;
use store::{PersonId, Tx};
use uuid::Uuid;

use super::computers::{offered_plans, online, provider_of, status};
use super::{answer, no_answer, score, tailor};
use crate::people::Person;
use crate::{Error, Result, Server};

const AT_ONCE: i64 = 2;
const MOST_WAITING: usize = 50;
const TRIES: i32 = 3;
/// How long whoever took a task has it to themselves. After that it is taken for lost and handed out again.
const SECONDS_TO_ANSWER: u32 = 240;

#[derive(sqlx::FromRow)]
struct Task {
    id: Uuid,
    input: Json<AiTaskInput>,
    provider: Named<AiProviderId>,
    state: Named<AiTaskState>,
    /// Which try this is, so that one that was taken for lost no longer speaks for the task.
    tries: i32,
    message: Option<String>,
}

impl Task {
    fn shown(self) -> AiTask {
        AiTask {
            task_id: self.id.to_string().into(),
            kind: self.input.kind(),
            state: self.state.0,
            message: self.message,
        }
    }

    fn plan_name(&self) -> &'static str {
        plan_name(match self.provider.0 {
            AiProviderId::ChatgptPlan => AiPlan::Chatgpt,
            AiProviderId::ClaudePlan => AiPlan::Claude,
        })
    }
}

/// One person's tasks are counted and handed out by one request at a time.
async fn alone(tx: &mut Tx, person: PersonId) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ai_tasks' || $1::text, 0))")
        .bind(person)
        .execute(tx)
        .await
        .map(drop)
}

pub async fn start(server: &Server, person: &Person, mut input: AiTaskInput) -> Result<AiTask> {
    let now = status(server, person).await?;
    let Some(active) = now.active else {
        let offered = offered_plans(server);
        let words = if (offered.chatgpt || offered.claude) && !now.computers.is_empty() {
            "Your computer cannot take this right now. Your AI says why."
        } else {
            "Connect your AI first."
        };
        return Err(ApiError::new(409, "no_ai", words).into());
    };
    if let AiTaskInput::ScoreJobs { listing_ids } = &mut input {
        let mut seen = HashSet::new();
        listing_ids.retain(|listing| seen.insert(listing.clone()));
    }
    let mut tx = server.db.begin().await?;
    alone(&mut tx, person.id).await?;
    let open: Vec<Task> = sqlx::query_as(
        "SELECT id, input, provider, state, tries, message FROM ai_tasks
         WHERE person_id = $1 AND state IN ('waiting', 'working')",
    )
    .bind(person.id)
    .fetch_all(&mut tx)
    .await?;
    let count = open.len();
    let task = if let Some(same) = open.into_iter().find(|task| *task.input == input) {
        // Asked of another plan, and nobody has it in hand: it goes to the plan in use now. One in hand ends by itself.
        sqlx::query("UPDATE ai_tasks SET provider = $2 WHERE id = $1 AND state = 'waiting'")
            .bind(same.id)
            .bind(active.as_str())
            .execute(&mut tx)
            .await?;
        same
    } else if count >= MOST_WAITING {
        let words = "Your AI has a lot to do already. Try again when some of it is done.";
        return Err(ApiError::new(429, "too_many_tasks", words).into());
    } else {
        sqlx::query_as(
            "INSERT INTO ai_tasks (person_id, input, provider) VALUES ($1, $2, $3)
             RETURNING id, input, provider, state, tries, message",
        )
        .bind(person.id)
        .bind(Json(input))
        .bind(active.as_str())
        .fetch_one(&mut tx)
        .await?
    };
    tx.commit().await?;
    Ok(task.shown())
}

/// Whoever waits for a task also ends it when its computer went away.
pub async fn task(server: &Server, person: &Person, id: &TaskId) -> Result<AiTask> {
    give_up(server, Some(person.id)).await?;
    let task: Option<Task> = sqlx::query_as(
        "SELECT id, input, provider, state, tries, message FROM ai_tasks WHERE person_id = $1 AND id::text = $2",
    )
    .bind(person.id)
    .bind(id.as_str())
    .fetch_optional(&server.db)
    .await?;
    let over = || {
        ApiError::new(
            404,
            "task_not_found",
            "This task is over. Start it again if you still need it.",
        )
    };
    Ok(task.ok_or_else(over)?.shown())
}

/// For the schedule: ends what was left lying, and forgets what is over.
pub async fn sweep_tasks(server: &Server) -> Result<()> {
    give_up(server, None).await?;
    sqlx::query("DELETE FROM ai_tasks WHERE state IN ('done', 'failed') AND created_at < now() - interval '1 day'")
        .execute(&server.db)
        .await?;
    Ok(())
}

/// Ends what was lost too often, what waits for a computer that is not there, and what was left from before.
async fn give_up(server: &Server, person: Option<PersonId>) -> Result<()> {
    sqlx::query(
        "UPDATE ai_tasks SET state = 'failed', message = 'This took too long. Try again.'
         WHERE state IN ('waiting', 'working') AND due_at <= now() AND tries >= $2
           AND ($1::uuid IS NULL OR person_id = $1)",
    )
    .bind(person)
    .bind(TRIES)
    .execute(&server.db)
    .await?;
    sqlx::query(concat!(
        "UPDATE ai_tasks SET state = 'failed',
           message = 'Your computer did not answer. Connect it again under Your AI, then try again.'
         WHERE state IN ('waiting', 'working') AND due_at < now() - interval '2 minutes'
           AND ($1::uuid IS NULL OR person_id = $1)
           AND NOT EXISTS (
             SELECT 1 FROM ai_computers JOIN device_keys ON device_keys.id = key_id
             WHERE device_keys.person_id = ai_tasks.person_id AND ai_tasks.provider = ai_computers.plan || '_plan'
               AND ",
        online!(),
        ")"
    ))
    .bind(person)
    .execute(&server.db)
    .await?;
    Ok(())
}

/// A task that was taken for a computer and is not out yet. Dropped before that, as when the computer hangs up, it goes
/// back as if nobody had taken it.
pub(super) struct Taken {
    server: Server,
    task: Task,
    settled: bool,
}

/// The next task for this computer, of the plan it works with.
pub(super) async fn take(server: &Server, person: &Person, plan: AiPlan) -> Result<Option<Taken>> {
    let mut tx = server.db.begin().await?;
    alone(&mut tx, person.id).await?;
    let task: Option<Task> = sqlx::query_as(
        "UPDATE ai_tasks SET state = 'working', tries = tries + 1, computer_id = $2::uuid,
           due_at = now() + make_interval(secs => $4)
         WHERE id = (
           SELECT id FROM ai_tasks
           WHERE person_id = $1 AND state IN ('waiting', 'working') AND due_at <= now() AND tries < $5
             AND provider = $3
           ORDER BY created_at, id LIMIT 1
         ) AND (
           SELECT count(*) FROM ai_tasks WHERE person_id = $1 AND state = 'working' AND due_at > now()
         ) < $6
         RETURNING id, input, provider, state, tries, message",
    )
    .bind(person.id)
    .bind(person.key_id.as_str())
    .bind(provider_of(plan).as_str())
    .bind(f64::from(SECONDS_TO_ANSWER))
    .bind(TRIES)
    .bind(AT_ONCE)
    .fetch_optional(&mut tx)
    .await?;
    // From here on it may be taken, whatever becomes of the answer to the next line.
    let taken = task.map(|task| Taken {
        server: server.clone(),
        task,
        settled: false,
    });
    tx.commit().await?;
    Ok(taken)
}

impl Taken {
    /// With what the AI gets to read. None when nothing comes of it: then it is over, or waits for another try.
    pub(super) async fn hand_over(mut self, person: &Person) -> Result<Option<LinkTask>> {
        let given = match data_for(&self.server, person, &self.task.input).await {
            Ok(data) => Some(LinkTask {
                task_id: self.task.id.to_string().into(),
                data,
                answer_within_seconds: SECONDS_TO_ANSWER,
            }),
            Err(error) => {
                fail(&self.server, &self.task, error).await?;
                None
            }
        };
        self.settled = true;
        Ok(given)
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        let back = sqlx::query(
            "UPDATE ai_tasks SET state = 'waiting', tries = tries - 1, computer_id = NULL, due_at = now()
             WHERE id = $1 AND tries = $2 AND state = 'working'",
        )
        .bind(self.task.id)
        .bind(self.task.tries);
        let db = self.server.db.clone();
        later(&*self.server.later, "ai_task_not_given_back", async move {
            back.execute(&db).await.map(drop)
        });
    }
}

/// What the AI gets to read: what the person gave and what strangers wrote, and not one instruction.
async fn data_for(server: &Server, person: &Person, asked: &AiTaskInput) -> Result<TaskData> {
    Ok(match asked {
        AiTaskInput::ScoreJobs { listing_ids } => TaskData::ScoreJobs(score::data(server, person, listing_ids).await?),
        AiTaskInput::TailorResume { listing_id } => {
            TaskData::TailorResume(Box::new(tailor::data(server, person, listing_id).await?))
        }
        AiTaskInput::DraftAnswers { application_id } => {
            TaskData::DraftAnswers(answer::data(server, person, application_id).await?)
        }
    })
}

/// Ends a task as the computer that has it says it ended, or says how it stands when it is over already.
pub(super) async fn end(server: &Server, person: &Person, id: &TaskId, result: TaskResult) -> Result<AiTask> {
    sqlx::query("UPDATE ai_computers SET seen_at = now() WHERE key_id = $1::uuid")
        .bind(person.key_id.as_str())
        .execute(&server.db)
        .await?;
    let task = in_hand(server, person, id).await?;
    if task.state.0 != AiTaskState::Working {
        return Ok(task.shown());
    }
    let ended = match result {
        TaskResult::Done { output } => finish(server, person, &task, output).await,
        TaskResult::Undone { problem } => undone(server, person, &task, problem).await,
    };
    if let Err(error) = ended {
        fail(server, &task, error).await?;
    }
    Ok(in_hand(server, person, id).await?.shown())
}

/// A task by its id, when it is this computer's.
async fn in_hand(server: &Server, person: &Person, id: &TaskId) -> Result<Task> {
    let task: Option<Task> = sqlx::query_as(
        "SELECT id, input, provider, state, tries, message FROM ai_tasks
         WHERE person_id = $1 AND computer_id = $2::uuid AND id::text = $3",
    )
    .bind(person.id)
    .bind(person.key_id.as_str())
    .bind(id.as_str())
    .fetch_optional(&server.db)
    .await?;
    task.ok_or_else(|| ApiError::new(404, "task_not_found", "This computer does not have this task.").into())
}

/// Checks an answer, whoever gave it, and keeps what it is worth.
async fn finish(server: &Server, person: &Person, task: &Task, output: Map<String, Value>) -> Result<()> {
    // An AI takes its time. Meanwhile the person can have deleted their data, or another try has taken this over.
    let still: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ai_tasks WHERE id = $1 AND tries = $2 AND state = 'working')")
            .bind(task.id)
            .bind(task.tries)
            .fetch_one(&server.db)
            .await?;
    if !still {
        return Ok(());
    }
    let output = Value::Object(output);
    match &*task.input {
        AiTaskInput::ScoreJobs { listing_ids } => {
            let scores = Scores::read(output).ok_or_else(no_answer)?;
            score::keep(server, person, listing_ids, scores).await?;
        }
        AiTaskInput::TailorResume { listing_id } => {
            let fitted = Fitted::read(output).ok_or_else(no_answer)?;
            tailor::keep(server, person, listing_id, &fitted).await?;
        }
        AiTaskInput::DraftAnswers { application_id } => {
            let drafts = Drafts::read(output).ok_or_else(no_answer)?;
            answer::keep(server, person, application_id, drafts).await?;
        }
    }
    sqlx::query("UPDATE ai_tasks SET state = 'done' WHERE id = $1 AND tries = $2 AND state = 'working'")
        .bind(task.id)
        .bind(task.tries)
        .execute(&server.db)
        .await?;
    Ok(())
}

/// Refuses in the words the person reads when their computer could not do it. Its plan stands from now on as it said.
async fn undone(server: &Server, person: &Person, task: &Task, problem: TaskProblem) -> Result<()> {
    let plan = task.plan_name();
    let (stands, words) = match problem {
        TaskProblem::SignedOut => (
            Some(PlanState::SignedOut),
            format!("Your computer is no longer signed in to {plan}. Sign in there, then try again."),
        ),
        TaskProblem::Limit => (
            Some(PlanState::Limit),
            format!("Your {plan} plan is at its limit for now. Try again later."),
        ),
        TaskProblem::Failed => (
            None,
            "Your computer could not finish this. Its terminal says why.".to_owned(),
        ),
    };
    if let Some(state) = stands {
        sqlx::query("UPDATE ai_computers SET chatgpt = $2 WHERE key_id = $1::uuid")
            .bind(person.key_id.as_str())
            .bind(state.as_str())
            .execute(&server.db)
            .await?;
    }
    Err(ApiError::new(409, problem.as_str(), words).into())
}

/// Tried again in a while when that may help, else over.
async fn fail(server: &Server, task: &Task, error: Error) -> Result<()> {
    let (words, again) = match error {
        Error::Refused(refusal) => (refusal.message, refusal.status == 503 || refusal.code == "rate_limited"),
        Error::Service(error) => (error.words().message, true),
        Error::Broken(_) => {
            log_failure("ai_task_failed", &error, json!({}));
            ("AIHawk could not finish this. Try again in a minute.".into(), true)
        }
    };
    let over = !again || task.tries >= TRIES;
    let (state, message) = if over {
        ("failed", Some(words))
    } else {
        ("waiting", None)
    };
    sqlx::query(
        "UPDATE ai_tasks SET state = $3, message = $4, due_at = now() + make_interval(secs => $5)
         WHERE id = $1 AND tries = $2 AND state = 'working'",
    )
    .bind(task.id)
    .bind(task.tries)
    .bind(state)
    .bind(message)
    .bind(f64::from(30 * task.tries))
    .execute(&server.db)
    .await?;
    Ok(())
}
