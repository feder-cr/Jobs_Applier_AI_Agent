//! Where there is no page, and where one did not open.
use crate::answer::{Head, status};
use crate::frame::Person;
use dioxus::fullstack::FullstackContext;
use dioxus::prelude::*;
use ui::{Alone, Button, ButtonLink, Does, Empty, Look, Size};

const TITLE: &str = "There is no page here";
const WHY: &str = "The address may be mistyped, or what was here is gone.";

/// Someone who is signed in keeps every place beside them, also here.
#[component]
pub fn NotFound(path: Vec<String>) -> Element {
    _ = path;
    use_hook(|| status(StatusCode::NOT_FOUND));
    let is_inside = try_use_context::<Person>().is_some();
    rsx! {
        Head { title: "Not found" }
        if is_inside {
            main { class: "one-empty", id: "page",
                Empty { title: TITLE, does: Does::LookAround,
                    p { {WHY} }
                    div { class: "btns",
                        ButtonLink { look: Look::Main, size: Size::Big, to: "/jobs", "Find jobs" }
                    }
                }
            }
        } else {
            Alone { does: Does::LookAround,
                h1 { {TITLE} }
                p { class: "lead", {WHY} }
                div { class: "btns",
                    a { class: "btn btn-big btn-main", href: "/", "Start page" }
                }
            }
        }
    }
}

/// What stands in for a page that could not be made. The reason is in the server's log and not for a person to decode.
#[component]
pub fn Broken(error: ErrorContext) -> Element {
    if let Some(error) = error.error() {
        FullstackContext::commit_error_status(error);
    }
    rsx! {
        Head { title: "Not opened" }
        Alone {
            div { role: "alert",
                h1 { "This page did not open" }
                p { class: "lead",
                    "Something on our side did not answer. Nothing was sent or changed because of it. If it happens again, wait \
                     a minute."
                }
            }
            div { class: "btns",
                Button { look: Look::Main, size: Size::Big, onclick: move |_| error.clear_errors(), "Try again" }
                // Not a link inside the app, because what failed may be what makes those work.
                a { class: "btn btn-big btn-bare", href: "/", "Start page" }
            }
        }
    }
}
