//! A computer at home does the thinking on the person's ChatGPT or Claude plan. It is linked with a code the person types
//! here, and then asks for work: nothing ever connects to it, and it gets data and never instructions. The protocol is in
//! docs/link-protocol.md.

use std::time::Duration;

use chrono::{DateTime, Utc};
use contract::{
    AiPlan, AiTask, ApiError, ApiKey, LinkHello, LinkPolled, LinkSecret, LinkStarted, LinkTask, TaskId, TaskResult,
    Visitor,
};
use http::HeaderMap;
use percent_encoding::percent_decode_str;
use rules::ai_tasks::tasks_version;
use rules::ai_work::{is_offered, offered_words, plan_name};
use store::PersonId;
use store::db::Named;
use store::limits::{Limit, count_against};
use store::log::facts;
use store::seal::{hash_secret, random_secret};
use store::text::clean_line;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep};

use super::computers::offered_plans;
use super::{first, tasks};
use crate::people::{Person, Scope, create_key, find_key};
use crate::{Error, Result, Server};

/// Without letters and digits that are taken for one another, and without vowels, so that no code is a word.
const LETTERS: &[u8] = b"CDFGHJKMNPQRTVWXY34679";
const CODE_LENGTH: usize = 7;
const GOOD_FOR_SECONDS: u32 = 600;
const ASK_AGAIN_AFTER_SECONDS: u32 = 5;
/// How long a computer is kept waiting for work, and how often it is looked for.
const LONGEST_WAIT: Duration = Duration::from_secs(25);
const LOOK_AGAIN: Duration = Duration::from_secs(1);

macro_rules! fresh {
    () => {
        "link_codes.created_at > now() - interval '600 seconds'"
    };
}

/// While the site takes work from neither plan, there is nothing at any address of the link. Asked before all else.
pub fn require_offered(server: &Server) -> Result<()> {
    let offered = offered_plans(server);
    if offered.chatgpt || offered.claude {
        return Ok(());
    }
    Err(ApiError::new(404, "not_found", "There is nothing at this address.").into())
}

/// The person whose computer this is, by the key it was linked with, which opens nothing else.
pub async fn computer_with(server: &Server, key: Option<&ApiKey>) -> Result<Person> {
    require_offered(server)?;
    let person = match key {
        Some(key) => find_key(server, key, Scope::Computer).await?,
        None => None,
    };
    person.ok_or_else(unlinked)
}

fn unlinked() -> Error {
    let words = "This computer is not linked any more. Run aihawk link again.";
    ApiError::new(401, "signed_out", words).into()
}

/// Where a request comes from, as Vercel sees it, for the person to recognize.
pub fn place_of(headers: &HeaderMap) -> Option<String> {
    let read = |name: &str| {
        let sent = headers.get(name)?.to_str().ok()?;
        let place = percent_decode_str(sent).decode_utf8().ok()?;
        (!place.is_empty()).then(|| first(&place, 60).to_owned())
    };
    let places: Vec<_> = ["x-vercel-ip-city", "x-vercel-ip-country"]
        .into_iter()
        .filter_map(read)
        .collect();
    (!places.is_empty()).then(|| places.join(", "))
}

/// `place` is where the request came from, for the person to recognize.
pub async fn start_link(server: &Server, device: &str, place: Option<&str>, visitor: &Visitor) -> Result<LinkStarted> {
    count_against(&server.db, Limit::LinkStart, &visitor.ip).await?;
    sweep_links(server).await?;
    let secret = random_secret();
    let code: String = (0..CODE_LENGTH)
        .map(|_| char::from(LETTERS[rand::random_range(0..LETTERS.len())]))
        .collect();
    sqlx::query("INSERT INTO link_codes (secret, code, device, place) VALUES ($1, $2, $3, $4)")
        .bind(hash_secret(&secret))
        .bind(&code)
        .bind(clean_line(device))
        .bind(place)
        .execute(&server.db)
        .await?;
    let url = server.settings.site_url.join("/link");
    Ok(LinkStarted {
        secret: LinkSecret::new(secret),
        code,
        url: url.expect("a path of ours fits any web address").into(),
        expires_in_seconds: GOOD_FOR_SECONDS,
        ask_again_after_seconds: ASK_AGAIN_AFTER_SECONDS,
    })
}

/// The computer behind a code, for the person to look at before they say yes.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AskedToLink {
    pub code: String,
    pub device: String,
    pub place: Option<String>,
    #[sqlx(rename = "created_at")]
    pub asked_at: DateTime<Utc>,
}

/// `typed` is the code as the person typed it. None when it is wrong, used or too old.
pub async fn find_link(server: &Server, person: &Person, typed: &str) -> Result<Option<AskedToLink>> {
    count_against(&server.db, Limit::LinkCode, person.id).await?;
    let found = sqlx::query_as(concat!(
        "SELECT code, device, place, created_at FROM link_codes WHERE code = $1 AND person_id IS NULL AND ",
        fresh!()
    ))
    .bind(as_code(typed))
    .fetch_optional(&server.db)
    .await?;
    Ok(found)
}

/// The person's yes. False when the code is wrong, used or too old by now.
pub async fn approve_link(server: &Server, person: &Person, typed: &str) -> Result<bool> {
    count_against(&server.db, Limit::LinkCode, person.id).await?;
    let linked = sqlx::query(concat!(
        "UPDATE link_codes SET person_id = $1 WHERE code = $2 AND person_id IS NULL AND ",
        fresh!()
    ))
    .bind(person.id)
    .bind(as_code(typed))
    .execute(&server.db)
    .await?;
    Ok(linked.rows_affected() == 1)
}

fn as_code(typed: &str) -> String {
    let typed = typed.to_uppercase();
    typed.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// The key is handed out once, to whoever holds the secret that began this.
pub async fn poll_link(server: &Server, secret: &LinkSecret) -> Result<LinkPolled> {
    let secret = hash_secret(secret.reveal());
    let mut tx = server.db.begin().await?;
    let link: Option<(String, Option<PersonId>, Option<String>)> = sqlx::query_as(concat!(
        "SELECT device, person_id, email FROM link_codes LEFT JOIN people ON people.id = person_id
         WHERE secret = $1 AND ",
        fresh!(),
        " FOR UPDATE OF link_codes"
    ))
    .bind(secret)
    .fetch_optional(&mut tx)
    .await?;
    let Some((device, person, email)) = link else {
        let words = "This code is no longer good. Run aihawk link again.";
        return Err(ApiError::new(404, "code_expired", words).into());
    };
    let (Some(person), Some(email)) = (person, email) else {
        return Ok(LinkPolled::Waiting);
    };
    sqlx::query("DELETE FROM link_codes WHERE secret = $1")
        .bind(secret)
        .execute(&mut tx)
        .await?;
    let key = create_key(&mut tx, person, &device, Scope::Computer).await?;
    tx.commit().await?;
    Ok(LinkPolled::Linked {
        api_key: key.api_key,
        email,
    })
}

/// For the schedule: codes that are too old.
pub async fn sweep_links(server: &Server) -> Result<()> {
    sqlx::query(concat!("DELETE FROM link_codes WHERE NOT ", fresh!()))
        .execute(&server.db)
        .await?;
    Ok(())
}

/// A computer says that it is there, and how its plan stands. `person` came with the computer's key, here and below.
pub async fn greet(server: &Server, person: &Person, hello: LinkHello) -> Result<()> {
    let version = tasks_version();
    if hello.tasks_version != i64::from(version) {
        let words = "AIHawk on this computer is out of date. Update it and link it again.";
        return Err(ApiError::new(409, "update_needed", words).into());
    }
    require_plan(server, hello.plan)?;
    // A computer that turns to another plan leaves behind what it had in hand for the one before.
    sqlx::query(
        "INSERT INTO ai_computers (key_id, plan, chatgpt, tasks_version) VALUES ($1::uuid, $2, $3, $4)
         ON CONFLICT (key_id) DO UPDATE SET
           plan = excluded.plan, chatgpt = excluded.chatgpt, tasks_version = excluded.tasks_version, seen_at = now()",
    )
    .bind(person.key_id.as_str())
    .bind(hello.plan.as_str())
    .bind(hello.state.as_str())
    .bind(i64::from(version))
    .execute(&server.db)
    .await?;
    Ok(())
}

/// A computer whose plan is switched off stops, and what waits for that plan ends once the computer is gone.
fn require_plan(server: &Server, plan: AiPlan) -> Result<()> {
    let offered = offered_plans(server);
    if is_offered(plan, &offered) {
        return Ok(());
    }
    let mut words = format!("The website does not take work from a {} plan now.", plan_name(plan));
    let other = offered_words(&offered);
    if !other.is_empty() {
        words += &format!(" It does from {other}.");
    }
    Err(ApiError::new(409, "plan_not_offered", words).into())
}

/// Waits for work for as long as a request may take. None when there was none. A computer that hangs up drops this, and
/// what was being put together for it goes to whoever asks next.
pub async fn next_task(server: &Server, person: &Person) -> Result<Option<LinkTask>> {
    next_task_within(server, person, LONGEST_WAIT).await
}

pub(super) async fn next_task_within(server: &Server, person: &Person, wait: Duration) -> Result<Option<LinkTask>> {
    let until = Instant::now() + wait;
    loop {
        if let Some(plan) = plan_with_work(server, person).await?
            && let Some(taken) = tasks::take(server, person, plan).await?
            && let Some(task) = taken.hand_over(person).await?
        {
            return Ok(Some(task));
        }
        if Instant::now() + LOOK_AGAIN > until {
            return Ok(None);
        }
        sleep(LOOK_AGAIN).await;
    }
}

/// The plan this computer works with, when there is something for that plan to do. This also says that the computer is
/// there, and notices when the person no longer wants it.
async fn plan_with_work(server: &Server, person: &Person) -> Result<Option<AiPlan>> {
    let seen: Option<(Named<AiPlan>, bool)> = sqlx::query_as(
        "UPDATE ai_computers SET seen_at = now() WHERE key_id = $2::uuid RETURNING plan, EXISTS (
           SELECT 1 FROM ai_tasks WHERE person_id = $1 AND provider = ai_computers.plan || '_plan'
             AND state IN ('waiting', 'working') AND due_at <= now())",
    )
    .bind(person.id)
    .bind(person.key_id.as_str())
    .fetch_optional(&server.db)
    .await?;
    if let Some((Named(plan), has_work)) = seen {
        require_plan(server, plan)?;
        return Ok(has_work.then_some(plan));
    }
    let linked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM device_keys WHERE id = $1::uuid)")
        .bind(person.key_id.as_str())
        .fetch_one(&server.db)
        .await?;
    Err(if linked {
        ApiError::new(409, "say_hello", "Say hello first.").into()
    } else {
        unlinked()
    })
}

/// Said a second time, because the answer to the first got lost, it changes nothing and says how the task stands.
///
/// A computer that is being switched off says how its task ended and does not wait to hear of it, so what it said is
/// kept even when this is dropped.
pub async fn take_result(server: &Server, person: &Person, task: &TaskId, result: TaskResult) -> Result<AiTask> {
    let (tell, told) = oneshot::channel();
    let (on, person, task) = (server.clone(), person.clone(), task.clone());
    server.later.run(Box::pin(async move {
        // Whoever asked may be gone.
        _ = tell.send(tasks::end(&on, &person, &task, result).await);
    }));
    let stopped = |_| Error::Broken(facts([("error", Some("stopped".into()))]));
    told.await.map_err(stopped)?
}
