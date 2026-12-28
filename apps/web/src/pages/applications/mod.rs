//! The applications: the list, and beside it what is open. A phone has one or the other.
mod after;
mod all;
mod control;
mod decide;
mod desk;
mod first;
mod follow;
mod foot;
mod kept;
mod list;
mod one;
mod pen;
mod questions;
mod retry;
mod review;
mod said;
mod sheet;
mod story;

pub use all::AllApplications;
pub use first::Applications;
pub use follow::Pace;
pub use list::Beside;
pub use one::Application;
pub use review::Review;
pub use said::{is_going, set_said, use_said};

use dioxus::prelude::*;
use ui::{Back, Place, use_device};

/// Beside the list, something that is said and is no application itself. Its title gets the focus with `focus`, when it
/// takes the place of what the person had in hand.
#[component]
fn Aside(title: String, #[props(default)] focus: bool, hawk: Option<Element>, children: Element) -> Element {
    let device = use_device();
    use_effect(move || {
        if focus {
            device.focus("#aside-title");
        }
    });
    rsx! {
        section { class: "pane is-open", "aria-labelledby": "aside-title",
            Back { to: Place::Applications.path(), "Applications" }
            div { class: "pane-in sent",
                {hawk}
                h2 { id: "aside-title", tabindex: "-1", "{title}" }
                {children}
            }
        }
    }
}

/// There is no such application, or it is another person's.
#[component]
fn Gone() -> Element {
    use crate::answer::{Head, status};
    use ui::{ButtonLink, Look, Size};
    use_hook(|| status(StatusCode::NOT_FOUND));
    rsx! {
        Head { title: "Not found" }
        Aside { title: "There is nothing here",
            p { class: "lead",
                "What was at this address is gone, or it belongs to another account than the one you are signed in to."
            }
            div { class: "btns",
                ButtonLink { to: Place::Applications.path(), look: Look::Main, size: Size::Big, "Your applications" }
            }
        }
    }
}
