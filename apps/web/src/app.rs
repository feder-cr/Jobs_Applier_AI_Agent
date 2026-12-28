//! The app itself: what stands around every page, and how the browser takes over what the server drew.
#[cfg(all(feature = "web", not(feature = "server")))]
use crate::address::moved;
use crate::address::twice;
use crate::answer::{nonce, sign_in_here};
use crate::data;
use crate::route::Route;
use contract::ApiError;
use dioxus::prelude::*;
use dioxus::router::{NavigationTarget, RouterConfig};
use ui::device::Later;
use ui::{Root, use_device};

#[component]
pub fn App() -> Element {
    #[cfg(feature = "server")]
    let dark = crate::server::draws_dark();
    #[cfg(not(feature = "server"))]
    let dark = false;
    let dark = use_server_cached(move || dark);
    let keep_dark = use_callback(keep_dark);
    let device = use_device();
    // A whole new page, so that nothing of the person is left.
    let signed_out = use_callback(move |()| device.open(&sign_in_here()));
    let nonce = nonce();
    rsx! {
        Root { dark, keep_dark, signed_out, nonce,
            Router::<Route> { config: || RouterConfig::default().on_update(|_| right()) }
        }
    }
}

fn keep_dark(on: bool) -> Later<Result<(), ApiError>> {
    Box::pin(async move { data::look(on).await.map_err(Into::into) })
}

/// After each step: an address that was written as everyone writes it, as the router reads it. See [`crate::address`].
/// It asks the history and not the router, which would have an effect that takes a step run again after it, for ever.
fn right() -> Option<NavigationTarget<Route>> {
    let right = twice(&history().current_route())?;
    right.parse().ok().map(NavigationTarget::Internal)
}

/// Starts the program on the page that the server drew.
#[cfg(all(feature = "web", not(feature = "server")))]
pub fn take_over() {
    if leaves().is_some() {
        return;
    }
    let address = here();
    #[cfg(not(feature = "split"))]
    {
        _ = address;
        dioxus::launch(App);
    }
    // The code of this page first: what the server drew can only be taken over whole.
    #[cfg(feature = "split")]
    wasm_bindgen_futures::spawn_local(async move {
        if let Some(route) = address.and_then(|address| address.parse().ok()) {
            crate::pages::fetch(&route).await;
        }
        dioxus::launch(App);
    });
}

/// Goes on to where a part of the old start page is now, which is a page without the program.
#[cfg(all(feature = "web", not(feature = "server")))]
fn leaves() -> Option<()> {
    let at = web_sys::window()?.location();
    let now = moved(&at.pathname().ok()?, &at.hash().ok()?)?;
    at.replace(&now).ok()
}

/// The address of the window, put right for the router before it looks at it.
#[cfg(all(feature = "web", not(feature = "server")))]
fn here() -> Option<String> {
    let window = web_sys::window()?;
    let at = window.location();
    let address = at.pathname().ok()? + &at.search().ok()? + &at.hash().ok()?;
    let Some(right) = twice(&address) else {
        return Some(address);
    };
    let history = window.history().ok()?;
    history
        .replace_state_with_url(&history.state().ok()?, "", Some(&right))
        .ok()?;
    Some(right)
}
