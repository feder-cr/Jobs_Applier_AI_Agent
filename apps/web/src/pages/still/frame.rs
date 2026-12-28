//! What stands around a page of words. Its links are ordinary ones: there is no program that could follow them.
use crate::data::{Refusal, signed_in};
use dioxus::prelude::*;
use rules::links::{REPOSITORY_URL, SUPPORT_EMAIL};
use ui::{Hawk, WordsStyle};

/// Whether someone is signed in. What is on these pages can be read all the same when that cannot be said.
pub fn use_signed_in() -> Result<bool, RenderError> {
    let known = use_loader(|| async { Ok::<_, Refusal>(signed_in().await.unwrap_or(false)) })?;
    Ok(known())
}

#[component]
pub fn Around(children: Element) -> Element {
    let (into, says) = if use_signed_in()? {
        ("/jobs", "Open AIHawk")
    } else {
        ("/sign-in", "Sign in")
    };
    rsx! {
        WordsStyle {}
        a { class: "skip", href: "#page", "Skip to the page" }
        div { class: "words",
            header { class: "top wrap",
                a { class: "brand", href: "/",
                    Hawk { size: 32 }
                    span { "AIHawk" }
                }
                nav { "aria-label": "This site",
                    a { class: "btn btn-bare", href: "/about#how", "How it works" }
                    a { class: "btn btn-bare", href: "/about#price", "Price" }
                    a { class: "btn btn-bare", href: "/about#questions", "Questions" }
                    a { class: "btn btn-bare sign", href: into, {says} }
                }
            }
            {children}
            footer { class: "foot wrap",
                p { "An open source project, started by Federico Elia." }
                p {
                    a { class: "link", href: REPOSITORY_URL, "GitHub" }
                    a { class: "link", href: "/terms", "Terms" }
                    a { class: "link", href: "/privacy", "Privacy" }
                    Write {}
                }
            }
        }
    }
}

/// Where a person answers.
#[component]
pub fn Write() -> Element {
    rsx! {
        a { class: "link", href: "mailto:{SUPPORT_EMAIL}", {SUPPORT_EMAIL} }
    }
}
