//! The words the commands share: what AIHawk is, times, prices, and how an application went.

use chrono::Local;
use client::Refusal;
use contract::{Application, ApplicationDetail, ApplicationStatus, Offer, Pack, Time};
use rules::words::{dollars, number, plural};
use std::borrow::Cow;

pub const KEPT: &str = "Your resume, your details and your applications are kept by AIHawk, which fills in the companies' \
     forms for you. The company gets its own form, as you read it, with the resume you chose.";
/// What a person reads who knows AIHawk as a program that opened a browser on this computer and sent nothing to anyone.
pub const CHANGED: &str = "AIHawk works differently now. It no longer fills in forms from this computer, and applying needs \
     no AI key. Your resume, your details and your applications are now kept by AIHawk's service, which fills in the \
     companies' forms for you. The company gets its own form, as you read it, with the resume you chose. Nothing has been \
     sent yet, and what you sent before is not sent again.";
/// The state that says they have read it.
pub const TOLD: &str = "told_of_the_api";
pub const OLD_KEY: &str = "The key in AIHAWK_KEY is no longer good. Remove or replace it, and start AIHawk again.";
pub const NOT_ON_SALE: &str = "Packs are not on sale yet.";
/// In place of the address companies write to, while there is none.
pub const NO_ADDRESS: &str = "made with your first application";
pub const NO_MAIL: &str = "No mail yet. The address companies write to is made with your first application.";

/// "2026-11-05 10:00", on the person's own clock.
pub fn when(time: &Time) -> String {
    let at = time.utc().map(|at| at.with_timezone(&Local));
    at.map_or_else(String::new, |at| at.format("%Y-%m-%d %H:%M").to_string())
}

/// "Jan 6", on the person's own calendar.
pub fn day(time: &Time) -> String {
    let at = time.utc().map(|at| at.with_timezone(&Local));
    at.map_or_else(String::new, |at| at.format("%b %-d").to_string())
}

pub fn pack_words(applications: i64, cents: i64) -> String {
    format!("{} applications for {}", number(applications), dollars(cents))
}

pub fn price_words(offer: &Offer) -> String {
    let then = match offer.packs.first() {
        Some(Pack {
            applications,
            amount_cents,
        }) if offer.packs_on_sale => {
            format!("After that, {}.", pack_words(*applications, *amount_cents))
        }
        _ => NOT_ON_SALE.into(),
    };
    let free = offer.free_applications;
    format!("Looking at jobs is free, and so are your first {free} applications. {then}")
}

pub fn left_words(left: i64) -> String {
    format!("{} left", plural(left, "application"))
}

/// A refusal of a code, with how many tries are left when its words do not say.
pub fn with_tries(refusal: &Refusal) -> String {
    let said = &refusal.message;
    match refusal.extra.get("triesLeft").and_then(serde_json::Value::as_i64) {
        Some(left) if !said.contains(&left.to_string()) => {
            format!("{said} {left} {} left.", if left == 1 { "try" } else { "tries" })
        }
        _ => said.clone(),
    }
}

/// A status in plain words: the API's, and those of an earlier version. One that this version does not know, because a
/// newer one kept it here, is said as it is.
pub fn sent_word(status: &str) -> Cow<'_, str> {
    let words = match status {
        "sending" => "on its way",
        "needs_review" => "ready to review",
        "needs_answers" => "needs your answers",
        "sent" => "sent",
        "not_confirmed" | "unconfirmed" => "sent, not confirmed",
        "submitted" => "sent and confirmed",
        "refused" => "refused by the form",
        "blocked" | "failed" => "not sent",
        other => return other.replace('_', " ").into(),
    };
    words.into()
}

/// How an application went.
pub fn story(ApplicationDetail { application: item, .. }: &ApplicationDetail) -> Vec<String> {
    let since = when(item.sent_at.as_ref().unwrap_or(&item.updated_at));
    let mut lines = vec![format!("{} · {since}", capitalized(&sent_word(item.status.as_str())))];
    lines.extend(match item {
        Application {
            status: ApplicationStatus::Sending,
            review: true,
            ..
        } => Some("The company's form is being filled in for you to read.".into()),
        Application {
            status: ApplicationStatus::Sending,
            ..
        } => Some("The company's form is being filled in and sent.".into()),
        Application {
            status: ApplicationStatus::NotConfirmed,
            ..
        } => Some(
            "The company's site did not confirm it, so it may have arrived. Check your AIHawk mail, or ask the company: it \
             is not sent again."
                .into(),
        ),
        _ => None,
    });
    lines.extend(item.failure.as_ref().map(|failure| failure.message.clone()));
    if item.charged == Some(false) {
        lines.push("It did not use one of your applications.".into());
    }
    lines
}

fn capitalized(words: &str) -> String {
    let mut rest = words.chars();
    let first = rest.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + rest.as_str()
}
