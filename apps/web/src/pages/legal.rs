use dioxus::prelude::*;
#[component]
pub fn Terms() -> Element {
    rsx! { main { id: "page", h1 { "Terms" } } }
}
#[component]
pub fn Privacy() -> Element {
    rsx! { main { id: "page", h1 { "Privacy" } } }
}
