//! How many applications a person can still send. The free ones go first, then what they bought.

use contract::ApplicationsLeft;
use sqlx::PgExecutor;
use store::{PersonId, Tx, hold_person};
use uuid::Uuid;

use crate::people::FREE_APPLICATIONS;

pub async fn read_left(on: impl PgExecutor<'_>, person: PersonId) -> Result<ApplicationsLeft, sqlx::Error> {
    let known: Option<(i64, i64)> = sqlx::query_as(
        "SELECT spent::bigint, (SELECT coalesce(sum(applications - taken_back), 0) FROM purchases
           WHERE person_id = people.id AND status <> 'pending')
         FROM people WHERE id = $1",
    )
    .bind(person)
    .fetch_optional(on)
    .await?;
    let (spent, bought) = known.unwrap_or_default();
    let free = (FREE_APPLICATIONS - spent).max(0);
    let paid = (bought - (spent - FREE_APPLICATIONS).max(0)).max(0);
    let total = free + paid;
    Ok(ApplicationsLeft { free, paid, total })
}

/// The same, and it stays so until the transaction ends: whoever takes or takes back asks here first.
pub async fn hold_left(tx: &mut Tx, person: PersonId) -> Result<ApplicationsLeft, sqlx::Error> {
    hold_person(tx, person).await?;
    read_left(tx, person).await
}

/// For applications written down in the same transaction, after [`hold_left`].
pub async fn take(tx: &mut Tx, person: PersonId, applications: usize) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE people SET spent = spent + $2 WHERE id = $1")
        .bind(person)
        .bind(i64::try_from(applications).expect("they were counted in memory"))
        .execute(tx)
        .await?;
    Ok(())
}

/// Once for each application, however often it is called, and after [`hold_left`]. One that was on its way when its
/// money went back is not theirs again: it goes to the refund that could not take it then.
pub async fn give_back(tx: &mut Tx, application: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "WITH given AS (UPDATE applications SET counted = false WHERE id = $1 AND counted RETURNING person_id, created_at),
         owed AS (UPDATE purchases SET taken_back = taken_back + 1 WHERE id = (
           SELECT purchases.id FROM purchases JOIN given USING (person_id)
           WHERE refunded > taken_back AND refunded_at > given.created_at ORDER BY refunded_at LIMIT 1))
         UPDATE people SET spent = spent - 1 FROM given WHERE people.id = given.person_id",
    )
    .bind(application)
    .execute(tx)
    .await?;
    Ok(())
}
