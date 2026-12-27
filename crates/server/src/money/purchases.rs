//! Packs of applications. A purchase is written down here before its checkout opens. What came of it is always read at
//! the payment company, whoever says that something happened: a webhook, or the person who waits for it.

use chrono::{DateTime, Utc};
use contract::{ApiError, Purchase, PurchaseId, PurchaseInput, PurchaseStatus, StartedPurchase};
use futures_util::{StreamExt, stream};
use http::HeaderMap;
use rules::offer::PRICE_CENTS;
use serde::Deserialize;
use serde_json::{Value, json};
use store::PersonId;
use store::db::Named;
use store::limits::{Limit, count_against, wait_for};
use store::log::{log, log_failure};
use uuid::Uuid;

use super::hold_left;
use super::payments::{Metadata, Payment, Payments};
use crate::people::Person;
use crate::{Result, Server};

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    #[sqlx(try_from = "i32")]
    applications: i64,
    #[sqlx(try_from = "i32")]
    amount_cents: i64,
    status: Named<PurchaseStatus>,
    #[sqlx(try_from = "i32")]
    refunded: i64,
    #[sqlx(try_from = "i32")]
    taken_back: i64,
    checkout_id: Option<String>,
    payment_id: Option<String>,
    created_at: DateTime<Utc>,
    paid_at: Option<DateTime<Utc>>,
}

impl From<Row> for Purchase {
    fn from(row: Row) -> Self {
        Self {
            purchase_id: row.id.to_string().into(),
            status: row.status.0,
            applications: row.applications,
            taken_back: row.taken_back,
            amount_cents: row.amount_cents,
            created_at: row.created_at.into(),
            paid_at: row.paid_at.map(Into::into),
        }
    }
}

impl Server {
    fn payments(&self) -> Payments<'_> {
        Payments {
            outside: &self.outside,
            settings: &self.settings,
        }
    }
}

pub async fn start_purchase(server: &Server, person: &Person, input: PurchaseInput) -> Result<StartedPurchase> {
    if !server.settings.payments.on_sale() {
        return Err(ApiError::new(503, "packs_not_on_sale", "Packs are not on sale yet.").into());
    }
    // Everyone shares what the payment company lets us ask in a minute, so one person cannot open checkouts without end.
    count_against(&server.db, Limit::Checkout, person.id).await?;
    let applications = input.applications.applications();
    let row: Row =
        sqlx::query_as("INSERT INTO purchases (person_id, applications, amount_cents) VALUES ($1, $2, $3) RETURNING *")
            .bind(person.id)
            .bind(applications)
            .bind(applications * PRICE_CENTS)
            .fetch_one(&server.db)
            .await?;
    let payments = server.payments();
    let checkout = payments.open_checkout(row.id, &person.email, row.amount_cents);
    let checkout = checkout.await.map_err(|error| {
        log_failure("checkout_did_not_open", &error, json!({ "purchaseId": row.id }));
        let words = "The checkout does not open right now. Try again in a few minutes.";
        ApiError::new(503, "unavailable", words)
    })?;
    sqlx::query("UPDATE purchases SET checkout_id = $2 WHERE id = $1")
        .bind(row.id)
        .bind(checkout.id)
        .execute(&server.db)
        .await?;
    Ok(StartedPurchase {
        purchase: row.into(),
        checkout_url: checkout.url.into(),
    })
}

/// One that is still open is looked up at the payment company, so whoever waits for it needs no webhook.
pub async fn read_purchase(server: &Server, person: &Person, id: &PurchaseId) -> Result<Purchase> {
    let row = find(server, person, id).await?;
    if row.status.0 != PurchaseStatus::Pending {
        return Ok(row.into());
    }
    let Some(checkout) = &row.checkout_id else {
        return Ok(row.into());
    };
    if wait_for(&server.db, Limit::PaymentRead, person.id).await? > 0 {
        return Ok(row.into());
    }
    look_at(server, row.id, checkout).await;
    Ok(find(server, person, id).await?.into())
}

async fn look_at(server: &Server, purchase: Uuid, checkout: &str) {
    let look = async {
        if let Some(payment) = server.payments().paid_in(checkout).await? {
            settle(server, &payment).await?;
        }
        Result::<_>::Ok(())
    };
    if let Err(error) = look.await {
        log_failure("payment_not_read", &error, json!({ "purchaseId": purchase }));
    }
}

/// For the schedule: someone who paid and closed the page has their pack even when no webhook comes. The first look is
/// after two minutes, and each next one when the purchase is five times as old, until it is older than a day.
pub async fn settle_open(server: &Server) -> Result<()> {
    let due: Vec<(Uuid, String)> = sqlx::query_as(
        "WITH due AS (
           SELECT id FROM purchases WHERE status = 'pending' AND check_at <= now() AND checkout_id IS NOT NULL
           ORDER BY check_at LIMIT 10 FOR UPDATE SKIP LOCKED
         )
         UPDATE purchases SET check_at =
           CASE WHEN created_at > now() - interval '1 day' THEN now() + 4 * (now() - created_at) END
         FROM due WHERE purchases.id = due.id RETURNING purchases.id, checkout_id",
    )
    .fetch_all(&server.db)
    .await?;
    stream::iter(due)
        .for_each_concurrent(5, async |(purchase, checkout)| {
            look_at(server, purchase, &checkout).await
        })
        .await;
    Ok(())
}

async fn find(server: &Server, person: &Person, id: &PurchaseId) -> Result<Row> {
    // Compared as text, because what arrives in an address need not be a UUID.
    let found = sqlx::query_as("SELECT * FROM purchases WHERE person_id = $1 AND id::text = $2")
        .bind(person.id)
        .bind(id.as_str())
        .fetch_optional(&server.db)
        .await?;
    found.ok_or_else(|| ApiError::new(404, "purchase_not_found", "This purchase is not in your list.").into())
}

pub async fn list_purchases(server: &Server, person: &Person) -> Result<Vec<Purchase>> {
    let rows: Vec<Row> = sqlx::query_as("SELECT * FROM purchases WHERE person_id = $1 ORDER BY created_at DESC, id")
        .bind(person.id)
        .fetch_all(&server.db)
        .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Something happened at the payment company. The account behind it may sell other things too, and those are events
/// like ours: what names none of our purchases is let go without a trace.
pub async fn hear(server: &Server, headers: &HeaderMap, body: &[u8]) -> Result<()> {
    /// A payment names its purchase. A refund or a dispute names only its payment.
    #[derive(Deserialize)]
    struct Event {
        data: About,
    }
    #[derive(Deserialize)]
    struct About {
        payment_id: String,
        metadata: Option<Metadata>,
    }
    if !server.payments().is_signed(headers, body) {
        return Err(ApiError::new(401, "wrong_signature", "This was not signed with our secret.").into());
    }
    let event: Value = serde_json::from_slice(body)?;
    let Ok(Event { data: about }) = Event::deserialize(event) else {
        return Ok(());
    };
    let ours: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM purchases WHERE payment_id = $1 OR id = $2)")
        .bind(&about.payment_id)
        .bind(about.metadata.unwrap_or_default().purchase_id)
        .fetch_one(&server.db)
        .await?;
    if ours {
        settle(server, &about.payment_id).await?;
    }
    Ok(())
}

/// Writes down what the payment company says about a payment now. However often it is called, a pack counts once.
pub async fn settle(server: &Server, payment: &str) -> Result<()> {
    let asked_at: DateTime<Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&server.db)
        .await?;
    // Before the transaction: a payment company that is slow to answer must not keep a connection from everyone else.
    let payment = server.payments().payment(payment).await?;
    if payment.status.as_deref() != Some("succeeded") {
        return Ok(());
    }
    let mut tx = server.db.begin().await?;
    let owner: Option<PersonId> = sqlx::query_scalar("SELECT person_id FROM purchases WHERE id = $1")
        .bind(payment.metadata.purchase_id)
        .fetch_optional(&mut tx)
        .await?;
    let Some(owner) = owner else { return Ok(()) };
    let left = hold_left(&mut tx, owner).await?;
    // An answer from before a refund is not written over the one from after it.
    let row: Option<Row> =
        sqlx::query_as("SELECT * FROM purchases WHERE id = $1 AND (read_at IS NULL OR read_at <= $2)")
            .bind(payment.metadata.purchase_id)
            .bind(asked_at)
            .fetch_optional(&mut tx)
            .await?;
    let Some(mut row) = row else { return Ok(()) };
    let mut unused = left.paid;
    if row.payment_id.is_none() {
        // The page of the checkout lets the buyer ask for a pack twice. Then two are paid for.
        let packs = payment
            .product_cart
            .iter()
            .flatten()
            .next()
            .map_or(1, |bought| bought.quantity.max(1).into());
        row.applications = row.applications.saturating_mul(packs);
        row.amount_cents = row.amount_cents.saturating_mul(packs);
        unused += row.applications;
    }
    if !is_for(server, &row, &payment) {
        let about = json!({ "purchaseId": row.id, "paymentId": payment.payment_id });
        log("payment_does_not_fit", about);
        return Ok(());
    }
    let refunded = refunded_of(row.applications, &payment);
    // Only what is new since the last time. What was used by then stays used, whatever they have bought since.
    let more = refunded - row.refunded;
    let taken_back = if more > 0 {
        row.taken_back + more.min(unused)
    } else {
        row.taken_back.min(refunded)
    };
    let status = if refunded > 0 {
        PurchaseStatus::Refunded
    } else {
        PurchaseStatus::Paid
    };
    sqlx::query(
        "UPDATE purchases SET status = $2, refunded = $3, taken_back = $4, payment_id = $5, applications = $6,
           amount_cents = $7, read_at = $8, paid_at = coalesce(paid_at, now()),
           refunded_at = CASE WHEN $3 > refunded THEN clock_timestamp() ELSE refunded_at END
         WHERE id = $1",
    )
    .bind(row.id)
    .bind(status.as_str())
    .bind(refunded)
    .bind(taken_back)
    .bind(&payment.payment_id)
    .bind(row.applications)
    .bind(row.amount_cents)
    .bind(asked_at)
    .execute(&mut tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Whether this pack was paid with it: in the checkout we opened for it, for our product, at the whole price.
fn is_for(server: &Server, row: &Row, payment: &Payment) -> bool {
    if let Some(known) = &row.payment_id {
        return *known == payment.payment_id;
    }
    let product = server.settings.payments.product.as_deref();
    // No id: the answer with it never came.
    (row.checkout_id.is_none() || row.checkout_id == payment.checkout_session_id)
        && matches!(payment.product_cart.as_deref(), Some([only]) if Some(only.product_id.as_str()) == product)
        && payment.currency == "USD"
        && payment.total_amount >= row.amount_cents.unsigned_abs()
}

/// How many applications of a pack the money that went back had paid for.
fn refunded_of(applications: i64, payment: &Payment) -> i64 {
    let over = |status: &str| matches!(status, "dispute_won" | "dispute_cancelled");
    if payment.refund_status.as_deref() == Some("full")
        || payment.disputes.iter().any(|dispute| !over(&dispute.dispute_status))
    {
        return applications;
    }
    let went_back = payment.refunds.iter().filter(|refund| refund.status == "succeeded");
    let cents = went_back
        .filter_map(|refund| refund.amount)
        .fold(0, u64::saturating_add);
    let paid_for = applications
        .unsigned_abs()
        .saturating_mul(cents)
        .div_ceil(payment.total_amount.max(1));
    i64::try_from(paid_for).map_or(applications, |paid_for| paid_for.min(applications))
}
