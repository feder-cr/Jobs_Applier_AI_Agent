//! One mail, as text.
use super::links::{Part, host, parts};
use super::{sender, subject};
use crate::answer::{GoOn, sign_in_here};
use crate::data::Refusal;
use crate::data::inbox::letter;
use crate::when::Now;
use contract::{ApiError, MessageId};
use dioxus::prelude::*;
use rules::mail::asks_something;
use ui::{Back, Button, ButtonLink, Icon, Look, PaneHead, Sign, Size, Trouble};

/// One that cannot be read says why in its place, in the server's words. The list beside it stays.
async fn read(id: String) -> Result<Result<contract::MessageDetail, ApiError>, Refusal> {
    match letter(MessageId::new(id)).await {
        Err(refusal) if refusal.0.code == "signed_out" => Err(refusal),
        read => Ok(read.map_err(ApiError::from)),
    }
}

#[component]
pub fn Letter(id: String, is_picked: bool, back: String, now: Now) -> Element {
    let read = use_loader(move || read(id.clone()))?;
    let class = if is_picked { "pane is-open" } else { "pane" };
    let mail = match read() {
        Ok(mail) => mail,
        Err(refusal) => {
            return rsx! {
                section { class, "aria-label": "Message",
                    Back { to: back, "Inbox" }
                    div { class: "pane-in",
                        Trouble { words: refusal.message }
                    }
                }
            };
        }
    };
    let message = &mail.message;
    let asks = asks_something(message, now.here().to_utc());
    let text = parts(&mail.text);
    let first = text.iter().find_map(|part| match part {
        Part::Link(link) if asks => Some(*link),
        _ => None,
    });
    let from = sender(message);
    rsx! {
        article { class, "aria-labelledby": "mail-title",
            Back { to: back, "Inbox" }
            div { class: "pane-in",
                PaneHead {
                    id: "mail-title",
                    title: subject(message),
                    company: from,
                    facts: vec![
                        (Sign::Inbox, format!("From {} to {}", message.from, mail.to)),
                        (Sign::When, now.moment(&message.received_at)),
                    ],
                }
                if asks {
                    div { class: "mail-do",
                        if let Some(link) = first {
                            ButtonLink { to: link, new_tab: true, look: Look::Main, size: Size::Big,
                                "Open their link"
                                Icon { sign: Sign::Out, small: true }
                            }
                        }
                        p { class: "soft",
                            "It looks like {from} waits for you."
                            if let Some(link) = first {
                                " Opens {host(link)}"
                            }
                        }
                    }
                }
                if message.is_code {
                    div { class: "mail-do",
                        p { class: "soft",
                            "AIHawk reads codes like this one by itself when an application waits for them. You only need it if you \
                             asked for it."
                        }
                    }
                }
                div { class: "prose mail mail-text",
                    for (at , part) in text.into_iter().enumerate() {
                        if let Part::Link(link) = part {
                            a {
                                key: "{at}",
                                class: "link",
                                href: "{link}",
                                target: "_blank",
                                rel: "noopener noreferrer nofollow",
                                "{link}"
                            }
                        } else if let Part::Text(text) = part {
                            "{text}"
                        }
                    }
                }
            }
        }
    }
}

/// Nobody answered at all, or the person was signed out meanwhile.
#[component]
pub fn Unread(error: ErrorContext) -> Element {
    let refusal = error.error();
    let refusal = refusal.as_ref().and_then(|error| error.downcast_ref::<Refusal>());
    if refusal.is_some_and(|refusal| refusal.0.code == "signed_out") {
        return rsx! { GoOn { to: sign_in_here() } };
    }
    rsx! {
        section { class: "pane is-open", "aria-label": "Message",
            div { class: "pane-in",
                Trouble { words: "This mail did not open. Something on our side did not answer." }
                div { class: "btns",
                    Button { size: Size::Big, onclick: move |_| error.clear_errors(), "Try again" }
                }
            }
        }
    }
}
