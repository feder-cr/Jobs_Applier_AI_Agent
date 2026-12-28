//! Signing in: eight digits go to an email address, and whoever types them here owns it. There is no password, and no
//! difference between coming back and being new until the code was right.

use std::sync::LazyLock;

use contract::{
    ApiError, DetailsPatch, Extra, ProfilePatch, SignInStarted, SignInVerifyInput, SignedIn, Visitor, trimmed,
};
use regex::Regex;
use rules::offer::TERMS_VERSION;
use serde_json::json;
use store::PersonId;
use store::limits::{Limit, count_against, nearby, uncount};
use store::log::{log, log_failure};
use uuid::Uuid;

use super::keys::{Person, Scope, create_key};
use super::mailbox::{mailbox_of, own_domain_of};
use super::profile::fill_in_profile;
use crate::jobs::country_name;
use crate::mail::{Email, send_email};
use crate::{Error, Result, Server};

const MINUTES: i32 = 10;
const TRIES: i32 = 5;
/// Free applications cost us money, so a flood of new people stops here.
const NEW_PEOPLE_A_DAY: i64 = 500;
/// From here on each one is in the log, for someone to look who they are.
const MANY_A_DAY: i64 = 200;

pub async fn start_sign_in(server: &Server, typed: &str, visitor: &Visitor) -> Result<SignInStarted> {
    count_against(&server.db, Limit::SignInStart, &visitor.ip).await?;
    count_against(&server.db, Limit::SignInStartNearby, nearby(visitor)).await?;
    let Some(email) = address_in(typed) else {
        let words = "This does not look like an email address. Check it and try again.";
        return Err(ApiError::new(400, "invalid_email", words).into());
    };
    let mailbox = mailbox_of(&email);
    let codes = [
        (Limit::Code, format!("{mailbox} {}", nearby(visitor))),
        (Limit::CodeToMailbox, mailbox),
        (Limit::CodeToAnyone, "everyone".into()),
    ];
    for (limit, who) in &codes {
        count_against(&server.db, *limit, who).await?;
    }
    let id = Uuid::new_v4().to_string();
    // Eight, because ten codes an hour with five tries each would find one of six digits within months.
    let code = format!("{:08}", rand::random_range(0..100_000_000));
    sqlx::query(
        "INSERT INTO sign_ins (id, email, code, expires_at)
         VALUES ($1::uuid, $2, $3, now() + make_interval(mins => $4))",
    )
    .bind(&id)
    .bind(&email)
    .bind(hash_of(server, &id, &code))
    .bind(MINUTES)
    .execute(&server.db)
    .await?;
    let with_code = Email {
        to: &email,
        subject: &format!("{code} is your AIHawk code"),
        text: &format!(
            "{code} is your code to sign in to AIHawk. It works for {MINUTES} minutes.\n\n\
             If you did not ask for it, ignore this email."
        ),
        key: None,
    };
    if let Err(error) = send_email(server, with_code).await {
        log_failure("sign_in_email_not_sent", &error, json!({}));
        for (limit, who) in &codes {
            uncount(&server.db, *limit, who).await?;
        }
        let words = "The email with your code did not go out. Try again in a minute.";
        return Err(ApiError::new(503, "send_failed", words).into());
    }
    Ok(SignInStarted {
        sign_in_id: id.into(),
        sent_to: email,
        expires_in_seconds: i64::from(MINUTES) * 60,
    })
}

/// Strict on purpose: "x<jane@example.com>" would reach Jane too, and count as someone else.
fn address_in(typed: &str) -> Option<String> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        let name = r"(?:[a-z0-9_'+\-]+\.)*[a-z0-9_'+\-]*[a-z0-9_+\-]";
        Regex::new(&format!(r"^{name}@(?:[a-z0-9][a-z0-9\-]*\.)+[a-z]{{2,}}$")).expect("this is a pattern")
    });
    let email = trimmed(typed).to_lowercase();
    (email.len() <= 254 && ADDRESS.is_match(&email)).then_some(email)
}

fn hash_of(server: &Server, id: &str, code: &str) -> [u8; 32] {
    server.settings.secret.sign_in_hash(&format!("{id}:{code}"))
}

pub async fn verify_sign_in(server: &Server, input: SignInVerifyInput, visitor: &Visitor) -> Result<SignedIn> {
    count_against(&server.db, Limit::SignInVerify, &visitor.ip).await?;
    let email = email_behind(server, &input).await?;
    let mailbox = mailbox_of(&email);
    let_in(server, &mailbox, visitor).await?;
    let mut tx = server.db.begin().await?;
    // Of two devices with the right code, one gets here first.
    let used = sqlx::query("DELETE FROM sign_ins WHERE id = $1::uuid")
        .bind(input.sign_in_id.as_str())
        .execute(&mut tx)
        .await?;
    if used.rows_affected() == 0 {
        return Err(code_expired());
    }
    let (person, created): (PersonId, bool) = sqlx::query_as(
        "INSERT INTO people (email, mailbox, terms_version) VALUES ($1, $2, $3)
         ON CONFLICT (mailbox) DO UPDATE
           SET email = excluded.email, terms_version = excluded.terms_version, terms_accepted_at = now()
         RETURNING id, xmax = 0",
    )
    .bind(&email)
    .bind(&mailbox)
    .bind(TERMS_VERSION)
    .fetch_one(&mut tx)
    .await?;
    let key = create_key(&mut tx, person, &input.device, Scope::Person).await?;
    let country = visitor.country.clone().filter(|code| country_name(code).is_some());
    if created && country.is_some() {
        // The form of their details then has where they are, for them to change, or for their resume.
        let person = Person {
            id: person,
            email: email.clone(),
            key_id: key.key_id.clone(),
        };
        let details = DetailsPatch {
            country,
            ..DetailsPatch::default()
        };
        let patch = ProfilePatch {
            details: Some(details),
            search: None,
        };
        fill_in_profile(server, &mut tx, &person, |_| patch).await?;
    }
    tx.commit().await?;
    log("signed_in", json!({ "person": person, "created": created }));
    Ok(SignedIn {
        api_key: key.api_key,
        key_id: key.key_id,
        email,
        created,
    })
}

/// The address the code was sent to. A try is counted before it is looked at, so guesses at once are not more guesses.
async fn email_behind(server: &Server, input: &SignInVerifyInput) -> Result<String> {
    let id = input.sign_in_id.as_str();
    let code: String = input.code.chars().filter(char::is_ascii_digit).collect();
    let tried: Option<(String, bool, i32)> = sqlx::query_as(
        "UPDATE sign_ins SET tries = tries + 1 WHERE id::text = $1 AND tries < $3 AND expires_at > now()
         RETURNING email, code = $2, tries",
    )
    .bind(id)
    .bind(hash_of(server, id, &code))
    .bind(TRIES)
    .fetch_optional(&server.db)
    .await?;
    match tried {
        Some((email, true, _)) => Ok(email),
        Some((_, false, tries)) if tries < TRIES => {
            let words = "This is not the code we sent. Check it and try again.";
            let refusal = ApiError::new(400, "wrong_code", words).with(Extra {
                tries_left: Some((TRIES - tries).into()),
                ..Extra::default()
            });
            Err(refusal.into())
        }
        _ => Err(code_expired()),
    }
}

fn code_expired() -> Error {
    ApiError::new(
        410,
        "code_expired",
        "This code does not work any more. Ask for a new one.",
    )
    .into()
}

/// Refuses someone new when too many came. Whoever has been here before signs in whatever the day is like.
async fn let_in(server: &Server, mailbox: &str, visitor: &Visitor) -> Result<()> {
    let known: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM people WHERE mailbox = $1)")
        .bind(mailbox)
        .fetch_one(&server.db)
        .await?;
    if known {
        return Ok(());
    }
    count_against(&server.db, Limit::NewPerson, &visitor.ip).await?;
    count_against(&server.db, Limit::NewPersonNearby, nearby(visitor)).await?;
    if let Some(domain) = own_domain_of(mailbox) {
        count_against(&server.db, Limit::NewPersonOfDomain, domain).await?;
    }
    let today: i64 = sqlx::query_scalar("SELECT count(*) FROM people WHERE created_at > now() - interval '1 day'")
        .fetch_one(&server.db)
        .await?;
    if today >= MANY_A_DAY {
        log("MANY_NEW_PEOPLE", json!({ "today": today }));
    }
    if today < NEW_PEOPLE_A_DAY {
        return Ok(());
    }
    let words = "Too many people signed up today. Try again tomorrow.";
    Err(ApiError::new(429, "sign_up_limit", words).into())
}
