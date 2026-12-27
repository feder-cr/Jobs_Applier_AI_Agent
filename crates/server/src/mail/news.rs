//! Tells people by email that a company wrote: one email for all that came, and at most one in half an hour. A message
//! waits here until an email about it went out, for a day at most.

use std::sync::LazyLock;

use contract::Message;
use futures_util::{StreamExt, stream};
use regex::Regex;
use serde_json::json;
use store::PersonId;
use store::log::log_failure;
use store::seal::Purpose;

use super::email::{Email, send_email};
use crate::{Result, Server};

const PEOPLE: i64 = 40;
const AT_ONCE: usize = 5;

/// Called every minute.
pub async fn tell_people(server: &Server) -> Result<()> {
    let due: Vec<(PersonId, String)> = sqlx::query_as(
        "WITH due AS (
           SELECT id FROM people WHERE (told_at IS NULL OR told_at < now() - interval '30 minutes')
             AND id IN (SELECT person_id FROM inbox_messages WHERE untold AND received_at > now() - interval '1 day')
           ORDER BY told_at NULLS FIRST LIMIT $1 FOR NO KEY UPDATE SKIP LOCKED
         )
         UPDATE people SET told_at = now() FROM due WHERE people.id = due.id RETURNING people.id, people.email",
    )
    .bind(PEOPLE)
    .fetch_all(&server.db)
    .await?;
    let told = stream::iter(due).for_each_concurrent(AT_ONCE, async |(person, email)| {
        if let Err(error) = tell(server, person, &email).await {
            log_failure("news_not_sent", &error, json!({ "person": person }));
            // Due again the next time, after those who have not had their turn yet.
            let again = sqlx::query("UPDATE people SET told_at = now() - interval '30 minutes' WHERE id = $1")
                .bind(person)
                .execute(&server.db);
            if let Err(error) = again.await {
                log_failure("news_not_sent", &error, json!({ "person": person }));
            }
        }
    });
    told.await;
    Ok(())
}

async fn tell(server: &Server, person: PersonId, email: &str) -> Result<()> {
    let untold: Vec<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT message_id, content FROM inbox_messages
         WHERE person_id = $1 AND untold AND received_at > now() - interval '1 day'
         ORDER BY received_at DESC, message_id DESC",
    )
    .bind(person)
    .fetch_all(&server.db)
    .await?;
    let Some((newest_id, newest)) = untold.first() else {
        return Ok(()); // they deleted their data in the meantime
    };
    let newest = server.settings.secret.open_json(Purpose::Inbox, person, newest)?;
    let (subject, text) = about(server, &newest, untold.len() - 1);
    let news = Email {
        to: email,
        subject: &subject,
        text: &text,
        key: Some(&format!("{newest_id} {}", untold.len())),
    };
    send_email(server, news).await?;
    let told: Vec<&str> = untold.iter().map(|(id, _)| id.as_str()).collect();
    sqlx::query("UPDATE inbox_messages SET untold = false WHERE person_id = $1 AND message_id = ANY($2)")
        .bind(person)
        .bind(told)
        .execute(&server.db)
        .await?;
    Ok(())
}

/// The subject and the text of an email about the newest message and so many more.
fn about(server: &Server, newest: &Message, more: usize) -> (String, String) {
    static OUR_NAME: LazyLock<Regex> = LazyLock::new(|| {
        let letters = ["a", "i", "h", "a", "w", "k"].join("[^A-Za-z0-9_]*");
        Regex::new(&format!("(?i){letters}")).expect("this is a pattern")
    });
    let from = first(&newest.from, 100);
    let unlinked_name = unlinked(newest.from_name.as_deref().unwrap_or_default());
    let name = first(&unlinked_name, 40);
    // Anyone who knows the address can write to it, and must not speak as us.
    let (who, wrote) = if name.is_empty() || OUR_NAME.is_match(name) {
        (from, from.to_owned())
    } else {
        (name, format!("{name} ({from})"))
    };
    let about = unlinked(newest.subject.as_deref().unwrap_or_default());
    let about = match first(&about, 200) {
        "" => "(none)",
        about => about,
    };
    let more = match more {
        0 => String::new(),
        1 => "\nThere is 1 more new message.\n".into(),
        _ => format!("\nThere are {more} more new messages.\n"),
    };
    let inbox = server.settings.site_url.join("/inbox");
    let inbox = inbox.expect("a path of ours fits any web address");
    (
        format!("{who} wrote to you"),
        format!("{wrote} wrote to your AIHawk inbox.\n\nSubject: {about}\n{more}\nRead it here: {inbox}"),
    )
}

/// The beginning of a text, `most` long as JavaScript counts it.
fn first(text: &str, most: usize) -> &str {
    let mut left = most;
    let end = text.char_indices().find(|(_, one)| {
        let fits = one.len_utf16() <= left;
        left = left.saturating_sub(one.len_utf16());
        !fits
    });
    end.map_or(text, |(at, _)| &text[..at])
}

/// Without web addresses, which a mail program would turn into links: the one to the inbox is to be the only one.
fn unlinked(text: &str) -> String {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S*://\S*").expect("this is a pattern"));
    static DOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([\p{L}\p{N}])\.(\p{L})").expect("this is a pattern"));
    let text = ADDRESS.replace_all(text, "");
    // Twice, because in "a.b.c" the b is on both sides.
    let once = DOT.replace_all(&text, "$1 $2");
    let text = DOT.replace_all(&once, "$1 $2");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
