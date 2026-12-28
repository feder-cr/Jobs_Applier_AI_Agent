//! The mail companies sent to the person's AIHawk address: the list, and beside it one mail. A phone has one or the other.
mod letter;
mod links;

use crate::address::Said;
use crate::answer::Head;
use crate::data::inbox::{Mailbox, mailbox};
use crate::route::Route;
use crate::when::{Now, use_now};
use contract::Message;
use dioxus::prelude::*;
use letter::{Letter, Unread};
use rules::mail::asks_something;
use rules::words::age;
use ui::{ButtonLink, CopyButton, Empty, Hint, Look, Mark, PaneBones, Row, Size, State, open_row, use_keys};

const KEYS: &[Hint] = &[("j k", "next, previous mail")];

fn path_of(message: Option<&Message>, cursor: Option<&Said>) -> Route {
    Route::Inbox {
        message: message.map(|message| Said(message.message_id.to_string())),
        cursor: cursor.cloned(),
    }
}

/// Who wrote it, as they call themselves.
fn sender(message: &Message) -> &str {
    let name = message.from_name.as_deref().filter(|name| !name.is_empty());
    name.unwrap_or(&message.from)
}

fn subject(message: &Message) -> &str {
    let subject = message.subject.as_deref().filter(|subject| !subject.is_empty());
    subject.unwrap_or("No subject")
}

/// What is said of a mail in the list. AIHawk reads a code by itself, so that one waits for nobody.
fn state(message: &Message, now: Now) -> Option<(Mark, &'static str)> {
    if message.is_code {
        return Some((Mark::Sent, "Code"));
    }
    asks_something(message, now.here().to_utc()).then_some((Mark::Turn, "Waits for you"))
}

#[component]
pub fn Inbox(message: Option<Said>, cursor: Option<Said>) -> Element {
    rsx! {
        // Older mail is another list.
        for cursor in [cursor] {
            Mail { key: "{cursor:?}", message: message.clone(), cursor }
        }
    }
}

#[component]
fn Mail(message: Option<Said>, cursor: Option<Said>) -> Element {
    let asked = cursor.clone();
    let read = use_loader(move || mailbox(asked.clone().map(|cursor| cursor.0)))?;
    let now = use_now();
    let Mailbox { page, address, email } = read();
    if page.messages.is_empty() && cursor.is_none() && message.is_none() {
        return rsx! { NoMail { address, email } };
    }
    let picked = message.map(|message| message.0);
    // Beside the list something is always open. A phone shows it only once it is picked.
    let first = page.messages.first().map(|message| message.message_id.to_string());
    let open = picked.clone().or(first);
    let back = path_of(None, cursor.as_ref()).to_string();
    let rows = page.messages.iter().map(|message| {
        let state = state(message, now);
        rsx! {
            Row {
                key: "{message.message_id}",
                to: path_of(Some(message), cursor.as_ref()),
                title: sender(message),
                company: sender(message),
                when: age(&message.received_at, &now.here()),
                says: subject(message).to_owned(),
                end: state.map(|(mark, words)| rsx! { State { mark, "{words}" } }),
                open: open.as_deref() == Some(message.message_id.as_str()),
            }
        }
    });
    rsx! {
        Head { title: "Inbox" }
        main { class: "two", id: "page",
            section { class: "list", "aria-label": "Messages",
                header { class: "list-head",
                    h1 { "Inbox" }
                }
                if let Some(address) = address {
                    p { class: "list-note",
                        span {
                            "Companies write to"
                            br {}
                            b { "{address}" }
                        }
                        CopyButton { words: address, look: Look::Bare, size: Size::Small }
                    }
                }
                Keys { messages: page.messages.clone(), open: open.clone(), cursor: cursor.clone() }
                div { class: "list-body",
                    ul { class: "rows", {rows} }
                    if cursor.is_some() || page.next_cursor.is_some() {
                        nav { class: "btns", "aria-label": "Pages",
                            if cursor.is_some() {
                                ButtonLink { to: "/inbox", "Newest" }
                            }
                            if let Some(older) = page.next_cursor {
                                ButtonLink { to: path_of(None, Some(&Said(older))), "Older" }
                            }
                        }
                    }
                }
            }
            for id in open {
                ErrorBoundary { key: "{id}", handle_error: |error: ErrorContext| rsx! { Unread { error } },
                    SuspenseBoundary { fallback: |_| rsx! { Coming {} },
                        // By this it finds its place again after it has waited, as in `lost.rs`.
                        i { hidden: true }
                        Letter { is_picked: picked.is_some(), back: "{back}", now, id }
                    }
                }
            }
        }
    }
}

#[component]
fn Coming() -> Element {
    rsx! {
        p { class: "sr", role: "status", "Opening the message" }
        PaneBones {}
    }
}

/// The mail a step before or after the open one. The first when none of the list is open.
fn beside<'a>(messages: &'a [Message], open: Option<&str>, step: isize) -> Option<&'a Message> {
    let at = messages.iter().position(|one| Some(one.message_id.as_str()) == open);
    let to = at.map_or(0, |at| at.saturating_add_signed(step));
    messages.get(to.min(messages.len().saturating_sub(1)))
}

#[component]
fn Keys(messages: Vec<Message>, open: Option<String>, cursor: Option<Said>) -> Element {
    use_keys(KEYS, move |key| {
        let step = match key {
            "j" => 1,
            "k" => -1,
            _ => return false,
        };
        if let Some(to) = beside(&messages, open.as_deref(), step) {
            open_row(path_of(Some(to), cursor.as_ref()));
        }
        true
    });
    rsx! {}
}

/// `address` is where companies write to, once there is such a place. `email` is the person's own.
#[component]
fn NoMail(address: Option<String>, email: String) -> Element {
    rsx! {
        Head { title: "Inbox" }
        main { class: "one-empty", id: "page",
            Empty { title: "No mail yet", name: "Inbox",
                if let Some(address) = &address {
                    p {
                        "Companies write to "
                        b { "{address}" }
                    }
                    CopyButton { words: address.clone(), look: Look::Bare, size: Size::Small }
                } else {
                    p { "AIHawk makes an address for you with your first application. That is where companies write to you." }
                }
                p {
                    "When one does, you read it here, and AIHawk emails you at "
                    b { "{email}" }
                    "."
                }
                if address.is_none() {
                    div { class: "btns",
                        ButtonLink { to: "/jobs", look: Look::Main, size: Size::Big, "Find jobs" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use contract::Time;

    pub(crate) fn mail(id: &str, subject: Option<&str>) -> Message {
        Message {
            message_id: id.into(),
            from: "jobs@crust.example".into(),
            from_name: None,
            subject: subject.map(str::to_owned),
            preview: None,
            received_at: Time::new("2026-12-23T08:00:00.000Z"),
            is_code: false,
        }
    }

    #[test]
    fn one_without_a_name_or_a_subject_is_called_something() {
        let plain = mail("msg_1", None);
        assert_eq!((sender(&plain), subject(&plain)), ("jobs@crust.example", "No subject"));
        let named = Message {
            from_name: Some("Crust".into()),
            ..mail("msg_1", Some("A first call"))
        };
        assert_eq!((sender(&named), subject(&named)), ("Crust", "A first call"));
    }

    #[test]
    fn the_address_of_a_mail_leads_back_to_the_same_page_of_the_list() {
        let one = mail("msg_1", None);
        assert_eq!(path_of(Some(&one), None).to_string(), "/inbox?message=msg_1");
        let older = Said("a+b".into());
        let route = path_of(Some(&one), Some(&older));
        assert_eq!(route.to_string().parse::<Route>().ok(), Some(route));
    }

    #[test]
    fn the_keys_go_through_the_mail_and_stop_at_its_ends() {
        let all = ["a", "b"].map(|id| mail(id, None));
        let to = |open, step| beside(&all, open, step).map(|one| one.message_id.to_string());
        assert_eq!(to(Some("a"), 1).as_deref(), Some("b"));
        assert_eq!(to(Some("b"), 1).as_deref(), Some("b"));
        assert_eq!(to(Some("elsewhere"), 1).as_deref(), Some("a"));
        assert!(beside(&[], None, 1).is_none());
    }
}
