//! A person's AIHawk inbox: its address, and what companies wrote to it. The headers are kept here to show the newest
//! first. The text of a message is read from the service when someone opens it.

use contract::{ApiError, Message, MessageDetail, MessageId, MessagePage, PageInput, Profile};
use store::limits::{Limit, wait_for};
use store::seal::Purpose;
use store::text::{clean, clean_line, plain_text};

use super::new_mail::{fetch_new, headers_of};
use crate::people::Person;
use crate::{Error, Result, Server};

/// Where companies write to them. It is made with their first application.
pub async fn address_for(server: &Server, person: &Person, profile: &Profile) -> Result<String> {
    if let Some(address) = &profile.mail.address {
        return Ok(address.clone());
    }
    let deleting: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM people WHERE id = $1 AND delete_due_at IS NOT NULL)")
            .bind(person.id)
            .fetch_one(&server.db)
            .await?;
    if deleting {
        // The end of a deletion would take a new inbox away with the old one.
        return Err(still_deleting());
    }
    let service = server.service_for(person.id);
    let made = service.create_inbox(&profile.details.first_name, &profile.details.last_name);
    let address = made.await.map_err(|error| match error.code() {
        Some("member_unavailable") => still_deleting(),
        _ => error.into(),
    })?;
    let kept = sqlx::query("UPDATE profiles SET inbox_address = $2 WHERE person_id = $1")
        .bind(person.id)
        .bind(&address)
        .execute(&server.db)
        .await?;
    if kept.rows_affected() == 0 {
        // They erased everything while it was made, so it has to be erased there as well.
        sqlx::query("UPDATE people SET delete_due_at = now() WHERE id = $1 AND delete_due_at IS NULL")
            .bind(person.id)
            .execute(&server.db)
            .await?;
        return Err(still_deleting());
    }
    Ok(address)
}

pub fn still_deleting() -> Error {
    let words = "Your data is still being deleted. Try again in a few minutes.";
    ApiError::new(503, "try_later", words).into()
}

pub async fn read_inbox(server: &Server, person: &Person, page: PageInput) -> Result<MessagePage> {
    let PageInput { limit, cursor } = page;
    let limit = limit.unwrap_or(50);
    if cursor.is_none() && may_have_mail(server, person).await? {
        fetch_new(server).await;
    }
    let mut rows: Vec<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT message_id, content FROM inbox_messages
         WHERE person_id = $1 AND ($2::text IS NULL OR (received_at, message_id) <
           (SELECT received_at, message_id FROM inbox_messages WHERE person_id = $1 AND message_id = $2))
         ORDER BY received_at DESC, message_id DESC LIMIT $3",
    )
    .bind(person.id)
    .bind(cursor)
    .bind(limit + 1)
    .fetch_all(&server.db)
    .await?;
    let shown = usize::try_from(limit).unwrap_or(0);
    let more = rows.len() > shown;
    rows.truncate(shown);
    let secret = &server.settings.secret;
    let messages: Result<Vec<Message>, _> = rows
        .iter()
        .map(|(_, content)| secret.open_json(Purpose::Inbox, person.id, content))
        .collect();
    Ok(MessagePage {
        messages: messages?,
        next_cursor: rows.pop().filter(|_| more).map(|(id, _)| id),
    })
}

/// The schedule reads the mail once a minute anyway.
async fn may_have_mail(server: &Server, person: &Person) -> Result<bool> {
    let has: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM profiles WHERE person_id = $1 AND inbox_address IS NOT NULL)")
            .bind(person.id)
            .fetch_one(&server.db)
            .await?;
    Ok(has && wait_for(&server.db, Limit::InboxOpened, "everyone").await? == 0)
}

pub async fn read_message(server: &Server, person: &Person, id: &MessageId) -> Result<MessageDetail> {
    let letter = server.service_for(person.id).message(id).await;
    let letter = letter.map_err(|error| match error.status() {
        Some(404) => ApiError::new(404, "message_not_found", "This message is not in your inbox.").into(),
        _ => Error::from(error),
    })?;
    let text = letter.text.map(|text| clean(&text)).filter(|text| !text.is_empty());
    Ok(MessageDetail {
        to: clean_line(&letter.message.to),
        text: text.unwrap_or_else(|| plain_text(letter.html.as_deref().unwrap_or_default())),
        message: headers_of(letter.message),
    })
}
