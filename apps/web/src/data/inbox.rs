//! The mail that companies sent to the person's AIHawk address.
use super::Refusal;
use contract::{MessageDetail, MessageId, MessagePage};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::server::{call, fit, invalid};
#[cfg(feature = "server")]
use contract::PageInput;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mailbox {
    pub page: MessagePage,
    /// Where companies write to. None until there is one, or when it cannot be read.
    pub address: Option<String>,
    /// The person's own address, where they are told of new mail.
    pub email: String,
}

#[get("/data/mail?cursor")]
pub async fn mailbox(cursor: Option<String>) -> Result<Mailbox, Refusal> {
    call(move |session| async move {
        let me = session.person().await?;
        let page = fit(PageInput {
            limit: Some(30),
            cursor,
        })?;
        let (page, profile) = tokio::join!(me.inbox(page), me.profile());
        Ok(Mailbox {
            page: page?,
            address: profile.ok().and_then(|profile| profile.mail.address),
            email: me.email().to_owned(),
        })
    })
    .await
}

#[get("/data/mail/letter?id")]
pub async fn letter(id: MessageId) -> Result<MessageDetail, Refusal> {
    call(move |session| async move {
        let is_short = (1..=200).contains(&id.as_str().chars().count());
        let id = is_short.then_some(id).ok_or_else(invalid)?;
        session.person().await?.message(&id).await
    })
    .await
}
