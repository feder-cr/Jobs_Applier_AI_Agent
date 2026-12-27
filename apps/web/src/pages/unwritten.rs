//! Pages that are not written yet. While one works on the site they say so, and on the real one there is no such page.
use crate::address::{Query, Said};
use crate::answer::{Head, status};
use dioxus::prelude::*;

macro_rules! unwritten {
    ($($page:ident { $($arg:ident: $kind:ty),* })*) => {
        $(
            #[component]
            pub fn $page($($arg: $kind),*) -> Element {
                $(_ = $arg;)*
                rsx! { Unwritten { name: stringify!($page) } }
            }
        )*
    };
}

unwritten! {
    Consent { query: Query }
    LinkComputer { query: Query }
    Setup { step: Option<Said> }
    Jobs { query: Query }
    Applications {}
    AllApplications { status: Option<Said>, cursor: Option<Said> }
    Application { id: String }
    Review { id: String }
    Inbox { message: Option<Said>, cursor: Option<Said> }
    Profile {}
    Resume {}
    ResumeForJob { listing: String }
    Packs {}
    PackDone { purchase: Option<Said>, status: Option<Said> }
    YourAi {}
    Connect {}
    Account {}
    You {}
}

#[component]
fn Unwritten(name: &'static str) -> Element {
    use_hook(|| status(StatusCode::NOT_FOUND));
    // The server says it for both, or a browser's part of another build would draw another page.
    if !use_server_cached(|| cfg!(debug_assertions)) {
        return rsx! { super::NotFound { path: Vec::new() } };
    }
    rsx! {
        Head { title: name }
        main { class: "page", id: "page",
            h1 { class: "title", "{name}" }
            p { class: "soft", "This page is not written yet." }
        }
    }
}
