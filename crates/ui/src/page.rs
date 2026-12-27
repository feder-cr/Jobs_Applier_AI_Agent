//! What pages of one column are made of, and the frame for signing in.
use crate::hawk::{Does, Hawk};
use crate::shell::{Back, Place};
use crate::signs::Tick;
use dioxus::prelude::*;

/// Nothing here yet, or nothing found: the hawk, one line that says what will be here, and one button.
#[component]
pub fn Empty(
    title: String,
    #[props(default = Does::Sleep)] does: Does,
    /// What is empty: "Jobs".
    name: Option<&'static str>,
    children: Element,
) -> Element {
    rsx! {
        section { class: "empty", "aria-label": name,
            Hawk { size: 72, does }
            h1 { "{title}" }
            {children}
        }
    }
}

/// A page of one column, for everything that is no list. The way back is for a phone, where these pages lie behind "You".
#[component]
pub fn One(#[props(default = true)] back: bool, children: Element) -> Element {
    rsx! {
        main { class: "one", id: "page",
            div { class: "one-in",
                if back {
                    Back { to: Place::You.path(), "You" }
                }
                {children}
            }
        }
    }
}

/// A line with a thing: an app, a device, a plan. `ul { class: "things" }` holds them.
#[component]
pub fn Thing(
    /// Its mark: an [`Icon`](crate::Icon) or a [`Logo`](crate::Logo).
    mark: Element,
    /// A `b`, or an `h2` where it is a part of the page.
    name: Element,
    says: String,
    /// One button.
    end: Option<Element>,
    /// What comes next, under it.
    children: Element,
) -> Element {
    rsx! {
        li {
            {mark}
            div {
                {name}
                p { "{says}" }
            }
            {end}
            {children}
        }
    }
}

/// How far one step of several is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Done,
    /// The open one.
    Now,
    Later,
}

/// One of several steps: `ol { class: "steps" }` holds them. One is open at a time, and a done one folds to a check and
/// what it says.
#[component]
pub fn Step(
    number: usize,
    title: String,
    progress: Progress,
    /// What it says once it is done.
    says: Option<String>,
    /// "Change", on a done one.
    onchange: EventHandler<()>,
    /// Nobody has to take the steps in their order: a later one has "Open".
    #[props(default)]
    any_order: bool,
    /// Shown while it is the open one.
    children: Element,
) -> Element {
    rsx! {
        li { "aria-current": (progress == Progress::Now).then_some("step"),
            span { class: "step-n",
                if progress == Progress::Done {
                    Tick {}
                } else {
                    "{number}"
                }
            }
            div {
                h2 { class: (progress == Progress::Later).then_some("later"), "{title}" }
                if let Some(says) = says.filter(|_| progress == Progress::Done) {
                    p { class: "soft", "{says}" }
                }
            }
            if progress == Progress::Done || (any_order && progress == Progress::Later) {
                button {
                    class: "btn btn-bare btn-small",
                    r#type: "button",
                    onclick: move |_| onchange.call(()),
                    if progress == Progress::Done { "Change" } else { "Open" }
                    span { class: "sr", " {title}" }
                }
            } else {
                span {}
            }
            if progress == Progress::Now {
                div { class: "step-in", {children} }
            }
        }
    }
}

/// Signing in, by itself: the name above, the hawk, and one question.
#[component]
pub fn Alone(#[props(default)] does: Does, children: Element) -> Element {
    rsx! {
        a { class: "skip", href: "#page", "Skip to the page" }
        div { class: "alone",
            Link { class: "brand", to: "/", "AIHawk" }
            main { class: "alone-in", id: "page",
                Hawk { size: 56, does }
                {children}
            }
        }
    }
}
