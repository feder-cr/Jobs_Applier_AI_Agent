//! Packs of applications.

use super::show_link;
use crate::args;
use crate::ending::{End, Failure};
use crate::screen::{note, out, out_json};
use crate::session::Session;
use crate::wording::{NOT_ON_SALE, left_words, pack_words};
use client::calls;
use contract::{Pack, PackSize, PurchaseId, PurchaseInput, PurchaseStatus};
use serde_json::Value;
use std::time::Duration;
use tokio::time::sleep;

/// Between two looks at something the person does in their browser.
const EVERY: Duration = Duration::from_secs(3);

pub async fn run(session: &Session, given: args::Buy) -> Result<(), End> {
    match given.applications {
        Some(applications) => buy(session, applications, given.wait, given.print.json).await,
        None => prices(session, given.print.json).await,
    }
}

async fn prices(session: &Session, as_json: bool) -> Result<(), End> {
    let answer = session.ask(&calls::account()).await?;
    let account = answer.read()?;
    if !account.packs_on_sale {
        return Err(Failure::new(NOT_ON_SALE).named("not_on_sale").into());
    }
    if as_json {
        return out_json(&answer.json["packs"]);
    }
    let words = |pack: &Pack| pack_words(pack.applications, pack.amount_cents);
    out(&account.packs.iter().map(words).collect::<Vec<_>>().join("\n"))
}

async fn buy(session: &Session, applications: PackSize, wait: bool, as_json: bool) -> Result<(), End> {
    let answer = session
        .ask(&calls::start_purchase(&PurchaseInput { applications }))
        .await?;
    let started = answer.read()?;
    let purchase = &started.purchase;
    let words = pack_words(purchase.applications, purchase.amount_cents);
    note(&format!("{words}. Pay here:"));
    if as_json && !wait {
        return out_json(&answer.json);
    }
    if as_json {
        note(&started.checkout_url);
    } else {
        show_link(&started.checkout_url)?;
    }
    if wait {
        let paid = until_paid(session, &purchase.purchase_id).await?;
        if as_json {
            out_json(&paid)?;
        }
        let left = session.read(&calls::account()).await?.applications_left.total;
        note(&format!("Paid. {}.", left_words(left)));
    }
    Ok(())
}

/// Ctrl+C stops the wait, and nothing else.
async fn until_paid(session: &Session, id: &PurchaseId) -> Result<Value, End> {
    loop {
        sleep(EVERY).await;
        match session.ask(&calls::purchase(id)).await {
            Ok(answer) if answer.read()?.status == PurchaseStatus::Paid => return Ok(answer.json),
            Err(refusal) if !refusal.is_unanswered() => return Err(refusal.into()),
            _ => {}
        }
    }
}
