use contract::Deleted;
use futures_util::{StreamExt, stream};
use serde_json::json;
use store::log::{log, log_failure};
use store::{PersonId, hold_person};

use crate::people::Person;
use crate::{Result, Server, ai, resumes};

const AT_ONCE: usize = 10;

/// Erases what the person gave and what came of it: here at once, and at the service behind us as soon as nothing of
/// theirs is being sent any more. The account, its keys, what was used and what was bought stay.
pub async fn delete_data(server: &Server, person: &Person) -> Result<Deleted> {
    let mut tx = server.db.begin().await?;
    hold_person(&mut tx, person.id).await?;
    // Two minutes are longer than one call to the service takes, so that two never run at the same time.
    let first = sqlx::query(
        "UPDATE people SET delete_due_at = now() + interval '2 minutes' WHERE id = $1 AND delete_due_at IS NULL",
    )
    .bind(person.id)
    .execute(&mut tx)
    .await?;
    resumes::erase_resumes(&mut tx, person.id).await?;
    ai::erase_ai(&mut tx, person.id).await?;
    let states: Vec<String> = sqlx::query_scalar("DELETE FROM applications WHERE person_id = $1 RETURNING state")
        .bind(person.id)
        .fetch_all(&mut tx)
        .await?;
    for erase in [
        "DELETE FROM profiles WHERE person_id = $1",
        "DELETE FROM inbox_messages WHERE person_id = $1",
        "DELETE FROM resume_versions WHERE person_id = $1",
    ] {
        sqlx::query(erase).bind(person.id).execute(&mut tx).await?;
    }
    tx.commit().await?;
    log("data_deleted", json!({ "person": person.id }));
    if first.rows_affected() == 0 {
        return Ok(Deleted { done: false });
    }
    let erased = erase_there(server, person.id).await;
    // One that is leaving at this moment can arrive there after this, so it is asked once more later.
    let leaving = states.iter().any(|state| state == "accepting");
    let done = erased && !leaving;
    if done {
        finished(server, person.id).await?;
    }
    Ok(Deleted { done })
}

/// Asks again for what could not be erased there before. Called every minute.
pub async fn finish_deletions(server: &Server) -> Result<()> {
    let due: Vec<PersonId> = sqlx::query_scalar(
        "WITH due AS (
           SELECT id FROM people WHERE delete_due_at <= now()
           ORDER BY delete_due_at LIMIT $1 FOR UPDATE SKIP LOCKED
         )
         UPDATE people SET delete_due_at = now() + interval '2 minutes' FROM due WHERE people.id = due.id
         RETURNING people.id",
    )
    .bind(i64::try_from(AT_ONCE).expect("ten fit"))
    .fetch_all(&server.db)
    .await?;
    let finishing = stream::iter(due).for_each_concurrent(AT_ONCE, async |person| {
        if erase_there(server, person).await
            && let Err(error) = finished(server, person).await
        {
            log_failure("deletion_not_finished", &error, json!({ "person": person }));
        }
    });
    finishing.await;
    Ok(())
}

async fn erase_there(server: &Server, person: PersonId) -> bool {
    let erased = server.service_for(person).delete_member().await;
    if let Err(error) = &erased {
        log_failure("deletion_not_finished", error, json!({ "person": person }));
    }
    erased.is_ok()
}

async fn finished(server: &Server, person: PersonId) -> Result<(), sqlx::Error> {
    let done = sqlx::query("UPDATE people SET delete_due_at = NULL WHERE id = $1").bind(person);
    done.execute(&server.db).await.map(drop)
}
