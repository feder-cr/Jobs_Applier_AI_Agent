//! What the program knows of the pages of words: that they are not in it. Whoever goes to one loads it.
use crate::route::Route;
use dioxus::prelude::*;

/// The router has already made this address a step inside of the page that is open. A browser that is asked to load the
/// address it is at takes the new page for the same step, and from there "back" would change the address and nothing
/// else. So the step is called something else first.
fn load() -> Element {
    let here = use_route::<Route>().to_string();
    use_effect(move || {
        history().replace(format!("{here}?"));
        if let Some(window) = web_sys::window() {
            // It is only refused for an address that is none.
            _ = window.location().replace(&here);
        }
    });
    rsx! {}
}

#[component]
pub fn Start() -> Element {
    load()
}

#[component]
pub fn Terms() -> Element {
    load()
}

#[component]
pub fn Privacy() -> Element {
    load()
}
