//! What a page says to the answer it is in: its head, its status, and that it goes on somewhere else.
use crate::address::once;
#[cfg(feature = "server")]
use dioxus::fullstack::{FullstackContext, HeaderValue, http::header::LOCATION};
use dioxus::prelude::*;
use rules::links::SITE_URL;
use rules::next::sign_in_path;

/// The picture that other sites show beside a link to this one.
const PICTURE: Asset = asset!("/assets/opengraph.png");
const PICTURE_SHOWS: &str = include_str!("../assets/opengraph.alt.txt");

/// What the content policy asks of a style in this answer. Only the server knows it; what the browser adds later comes
/// from code that was let in.
pub fn nonce() -> Option<String> {
    #[cfg(feature = "server")]
    return FullstackContext::current()?
        .extension::<crate::server::Nonce>()
        .map(|nonce| nonce.0);
    #[cfg(not(feature = "server"))]
    None
}

/// The address of this page, to come back to.
pub fn here() -> String {
    #[cfg(feature = "server")]
    if let Some(context) = FullstackContext::current() {
        let address = context.parts_mut().uri.path_and_query().map(ToString::to_string);
        return once(&address.unwrap_or_default());
    }
    once(&history().current_route())
}

/// The way to sign in, and back here.
pub fn sign_in_here() -> String {
    sign_in_path(Some(&here()))
}

/// Goes on to another page: with a redirect while the server draws, and in place in the browser.
#[component]
pub fn GoOn(to: String) -> Element {
    use_hook(|| {
        #[cfg(feature = "server")]
        if let Some(context) = FullstackContext::current() {
            if let Ok(to) = HeaderValue::from_str(&to) {
                FullstackContext::commit_http_status(StatusCode::SEE_OTHER, None);
                context.add_response_header(LOCATION, to);
            }
            return;
        }
        // Not while this is being drawn.
        spawn(async move { _ = navigator().replace(to) });
    });
    rsx! {}
}

/// The status of a page that is there to say that something is not.
#[cfg_attr(
    not(feature = "server"),
    expect(unused_variables, reason = "a page in the browser has no status")
)]
pub fn status(code: StatusCode) {
    #[cfg(feature = "server")]
    FullstackContext::commit_http_status(code, None);
}

/// The title of a page of the app, which no search engine lists.
#[component]
pub fn Head(title: String) -> Element {
    rsx! {
        document::Title { "{title} · AIHawk" }
        document::Meta { name: "robots", content: "noindex, nofollow" }
    }
}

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
