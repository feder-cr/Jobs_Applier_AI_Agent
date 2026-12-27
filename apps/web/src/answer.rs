//! What a page says to the answer it is in: its head, its status, and that it goes on somewhere else.
use crate::address::once;
#[cfg(feature = "server")]
use dioxus::fullstack::{FullstackContext, HeaderValue, http::header::LOCATION};
use dioxus::prelude::*;
use rules::next::sign_in_path;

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
