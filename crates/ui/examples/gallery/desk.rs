//! What the pages here share: the frame around them, and the invented companies.
use crate::Page;
use dioxus::prelude::*;
use ui::{Place, Shell};

/// The companies that have a logo.
const LOGOS: [(&str, Asset); 10] = [
    ("Northwind", asset!("/examples/gallery/logos/northwind.svg")),
    ("Halcyon Labs", asset!("/examples/gallery/logos/halcyon.svg")),
    ("Meridian", asset!("/examples/gallery/logos/meridian.svg")),
    ("Tessera", asset!("/examples/gallery/logos/tessera.svg")),
    ("Kestrel", asset!("/examples/gallery/logos/kestrel.svg")),
    ("Fennel", asset!("/examples/gallery/logos/fennel.svg")),
    ("Saltmarsh", asset!("/examples/gallery/logos/saltmarsh.svg")),
    ("Juniper9", asset!("/examples/gallery/logos/juniper.svg")),
    ("Vireo", asset!("/examples/gallery/logos/vireo.svg")),
    ("Tidewater", asset!("/examples/gallery/logos/tidewater.svg")),
];

pub fn logo(company: &str) -> Option<String> {
    LOGOS
        .iter()
        .find(|(name, _)| *name == company)
        .map(|(_, logo)| logo.to_string())
}

/// The frame of the app, which stays while one goes from page to page. Signing in and the page of parts have none.
#[component]
pub fn Around() -> Element {
    let route = use_route::<Page>();
    let name = match &route {
        Page::Parts {} => return rsx! { Outlet::<Page> {} },
        Page::Jobs { .. } | Page::Job { .. } => "jobs",
        Page::Other { name } => name.as_str(),
    };
    if name.starts_with("sign-in") {
        return rsx! { Outlet::<Page> {} };
    }
    let here = match name.split('-').next() {
        Some("review" | "sent" | "applications") => Some(Place::Applications),
        Some(name) => Place::of(name),
        None => None,
    };
    let (waiting, mail, left) = match name {
        "sent" => (3, 1, 14),
        "applications-none" | "setup" | "setup-details" | "setup-search" => (0, 0, 25),
        _ => (4, 1, 15),
    };
    rsx! {
        Shell { here, waiting, mail, left, more: "100 more for $6", name: "Ada Rossi", Outlet::<Page> {} }
    }
}
