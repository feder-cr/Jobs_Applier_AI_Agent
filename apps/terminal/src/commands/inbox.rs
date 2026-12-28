//! The mail that came to the person's AIHawk address.

use crate::args;
use crate::ending::End;
use crate::screen::{Page, note, out, out_json, out_lines};
use crate::session::Session;
use crate::{show, wording};
use client::calls;
use contract::{MessageId, PageInput};

pub async fn address(session: &Session, as_json: bool) -> Result<(), End> {
    let answer = session.ask(&calls::profile()).await?;
    if as_json {
        return out_json(&answer.json["mail"]);
    }
    match answer.read()?.mail.address {
        Some(address) => out(&address),
        None => {
            note(wording::NO_MAIL);
            Ok(())
        }
    }
}

pub async fn run(session: &Session, given: args::Inbox) -> Result<(), End> {
    let as_json = given.print.json;
    if let Some(id) = given.id {
        let answer = session.ask(&calls::message(&MessageId::new(id))).await?;
        if as_json {
            return out_json(&answer.json);
        }
        return out(&show::message(&answer.read()?));
    }
    let page = PageInput {
        limit: Some(given.part.limit),
        cursor: given.part.cursor,
    };
    let answer = session.ask(&calls::inbox(&page)).await?;
    if as_json {
        return out_json(&answer.json);
    }
    let list = answer.read()?;
    out_lines(&show::messages(Page::of_stdout(), &list))?;
    if list.messages.is_empty() {
        note("No mail yet.");
    }
    Ok(())
}
