use dioxus::prelude::*;
#[component]
pub fn Start() -> Element {
    rsx! { main { id: "page", h1 { "The hawk does the forms. You press send." } } }
}
