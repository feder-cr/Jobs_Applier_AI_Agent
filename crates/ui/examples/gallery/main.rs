//! Every part in every state, and pages made of them, to look at and to try. It is an example and never part of the site.
//! All people, companies, jobs and logos in it are invented.
//!
//! `dx build --example gallery --fullstack true @client --web @server --server`, then `/` and the pages in [`Page`].
//! It answers with the same content policy as the site, so what the policy forbids breaks here first.
mod desk;
mod jobs;
mod others;
mod parts;
#[cfg(feature = "server")]
mod server;

use contract::ApiError;
use dioxus::prelude::*;
use ui::device::Later;
use ui::{Root, StartStyle};

pub use route::Page;

/// By itself, because of a warning: a word in an address can always be read, so what the router writes for one that cannot
/// is never reached.
#[allow(unreachable_code)]
mod route {
    use super::*;

    #[derive(Routable, Clone, PartialEq)]
    pub enum Page {
        #[layout(Around)]
        #[route("/")]
        Parts {},
        /// `show`: none, loading, newest, or nothing for the list as it is.
        #[route("/jobs?:show")]
        Jobs { show: String },
        #[route("/jobs/:id?:show")]
        Job { id: usize, show: String },
        #[route("/:name")]
        Other { name: String },
    }
}

use desk::Around;
use jobs::{Job, Jobs};
use others::Other;
use parts::Parts;

fn main() {
    #[cfg(feature = "server")]
    server::run();
    #[cfg(not(feature = "server"))]
    dioxus::launch(App);
}

/// The server keeps the choice in the same cookie as the site.
fn keep_dark(on: bool) -> Later<Result<(), ApiError>> {
    Box::pin(async move {
        look(on)
            .await
            .map_err(|_| ApiError::new(0, "unreached", "This page did not answer."))
    })
}

#[post("/data/look")]
async fn look(on: bool) -> ServerFnResult<()> {
    server::keep_look(on);
    Ok(())
}

#[component]
fn App() -> Element {
    #[cfg(feature = "server")]
    let (dark, nonce) = server::asked();
    #[cfg(not(feature = "server"))]
    let (dark, nonce) = (false, None);
    let dark = use_server_cached(move || dark);
    let keep = use_callback(keep_dark);
    let signed_out = use_callback(|()| {});
    rsx! {
        Root { dark, keep_dark: keep, signed_out, nonce,
            StartStyle {}
            Router::<Page> {}
        }
    }
}
