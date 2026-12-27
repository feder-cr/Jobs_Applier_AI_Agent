//! What stands around a page of words. Its links are ordinary ones: there is no program that could follow them.
use crate::data::{Refusal, signed_in};
use dioxus::prelude::*;
use rules::links::{REPOSITORY_URL, SITE_URL, SUPPORT_EMAIL};
use ui::{Hawk, StartStyle};

/// The picture that other sites show beside a link to this one.
const PICTURE: Asset = asset!("/assets/opengraph.png");
const PICTURE_SHOWS: &str = include_str!("../../../assets/opengraph.alt.txt");

/// The head of a page anyone can find: what a search engine and a shared link show of it.
#[component]
pub fn PublicHead(
    /// The start page alone has a title without the name after it.
    title: String,
    path: &'static str,
    about: &'static str,
) -> Element {
    rsx! {
        document::Title { "{title}" }
        document::Link { rel: "canonical", href: "{SITE_URL}{path}" }
        document::Meta { name: "description", content: about }
        document::Meta { property: "og:type", content: "website" }
        document::Meta { property: "og:site_name", content: "AIHawk" }
        document::Meta { property: "og:title", content: "{title}" }
        document::Meta { property: "og:description", content: about }
        document::Meta { property: "og:url", content: "{SITE_URL}{path}" }
        document::Meta { property: "og:image", content: "{SITE_URL}{PICTURE}" }
        document::Meta { property: "og:image:width", content: "1200" }
        document::Meta { property: "og:image:height", content: "630" }
        document::Meta { property: "og:image:alt", content: PICTURE_SHOWS.trim() }
        document::Meta { name: "twitter:card", content: "summary_large_image" }
    }
}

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
        StartStyle {}
        a { class: "skip", href: "#page", "Skip to the page" }
        div { class: "start",
            header { class: "top wrap",
                a { class: "brand", href: "/",
                    Hawk { size: 32 }
                    span { "AIHawk" }
                }
                nav { "aria-label": "This site",
                    a { class: "btn btn-bare", href: "/#how", "How it works" }
                    a { class: "btn btn-bare", href: "/#price", "Price" }
                    a { class: "btn btn-bare", href: "/#questions", "Questions" }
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
