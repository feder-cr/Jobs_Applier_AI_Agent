//! Mail for everyone who applied comes in one list, oldest first. One reader at a time goes on where the last one ended,
//! and gives each message to its person.

use std::collections::HashSet;

use contract::{Message, MessageId, Time};
use serde_json::json;
use store::log::log_failure;
use store::seal::Purpose;
use store::text::clean_line;
use store::{PersonId, Tx};

use crate::service::InboxMessage;
use crate::{Error, Result, Server};

const PAGES_AT_ONCE: usize = 5;

/// When the service is out of reach, what came earlier is still an answer, so nothing here fails whoever asked.
pub async fn fetch_new(server: &Server) {
    for _ in 0..PAGES_AT_ONCE {
        match read_page(server).await {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                log_failure("mail_not_read", &error, json!({}));
                if matches!(&error, Error::Service(error) if error.code() == Some("invalid_cursor"))
                    && let Err(error) = start_again(server).await
                {
                    log_failure("mail_not_read", &error, json!({}));
                }
                return;
            }
        }
    }
}

/// What is here already is not kept twice.
async fn start_again(server: &Server) -> Result<(), sqlx::Error> {
    let forget = sqlx::query("UPDATE service_state SET mail_cursor = NULL");
    forget.execute(&server.db).await.map(drop)
}

/// Returns whether there is more.
async fn read_page(server: &Server) -> Result<bool> {
    let mut tx = server.db.begin().await?;
    let cursor: Option<Option<String>> =
        sqlx::query_scalar("SELECT mail_cursor FROM service_state FOR UPDATE SKIP LOCKED")
            .fetch_optional(&mut tx)
            .await?;
    let Some(cursor) = cursor else {
        return Ok(false); // someone else is reading
    };
    let page = server.service.mail(cursor.as_deref()).await?;
    keep(server, &mut tx, page.messages).await?;
    sqlx::query("UPDATE service_state SET mail_cursor = $1")
        .bind(page.next_cursor.or(cursor))
        .execute(&mut tx)
        .await?;
    tx.commit().await?;
    Ok(page.has_more)
}

/// Mail for someone whose data was deleted goes nowhere.
async fn keep(server: &Server, tx: &mut Tx, messages: Vec<(Option<PersonId>, InboxMessage)>) -> Result<()> {
    let people: Vec<PersonId> = messages.iter().filter_map(|(person, _)| *person).collect();
    // Held, so that a deletion that runs at this moment comes after and takes the mail along.
    let known: Vec<PersonId> = sqlx::query_scalar(
        "SELECT person_id FROM profiles WHERE person_id = ANY($1) AND inbox_address IS NOT NULL
         ORDER BY person_id FOR KEY SHARE",
    )
    .bind(people)
    .fetch_all(&mut *tx)
    .await?;
    let known: HashSet<_> = known.into_iter().collect();
    for (person, sent) in messages {
        let Some(person) = person.filter(|person| known.contains(person)) else {
            continue;
        };
        let message = headers_of(sent);
        sqlx::query(
            "INSERT INTO inbox_messages (person_id, message_id, received_at, content, untold)
             VALUES ($1, $2, $3::timestamptz, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(person)
        .bind(message.message_id.as_str())
        .bind(message.received_at.as_str())
        .bind(server.settings.secret.seal_json(Purpose::Inbox, person, &message))
        .bind(!message.is_code)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

pub(super) fn headers_of(message: InboxMessage) -> Message {
    let line = |text: Option<String>| text.map(|text| clean_line(&text)).filter(|line| !line.is_empty());
    Message {
        message_id: MessageId::new(message.message_id),
        from: clean_line(&message.from),
        from_name: line(message.from_name),
        subject: line(message.subject),
        preview: line(message.snippet),
        received_at: Time::new(message.received_at),
        is_code: message.verification,
    }
}
