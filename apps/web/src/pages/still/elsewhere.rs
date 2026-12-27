//! What the program knows of the pages of words: that they are not in it. Whoever goes to one loads it.
use crate::route::Route;
use dioxus::prelude::*;
use ui::use_device;

fn load() -> Element {
    let device = use_device();
    let here = use_route::<Route>().to_string();
    use_effect(move || device.open(&here));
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
