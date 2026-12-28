//! Where there is no page, where one did not open, and where one is on its way.
use crate::answer::{Head, status};
use crate::frame::Person;
use crate::route::Route;
#[cfg(feature = "server")]
use dioxus::fullstack::FullstackContext;
use dioxus::prelude::*;
use ui::{Alone, Button, ButtonLink, Does, Empty, Look, PaneBones, Size};

const TITLE: &str = "There is no page here";
const WHY: &str = "The address may be mistyped, or what was here is gone.";

/// Whether this is drawn in the frame of someone who is signed in.
fn is_inside() -> bool {
    try_consume_context::<Person>().is_some()
}

/// Someone who is signed in keeps every place beside them, also here.
#[component]
pub fn NotFound(path: Vec<String>) -> Element {
    _ = path;
    use_hook(|| status(StatusCode::NOT_FOUND));
    rsx! {
        Head { title: "Not found" }
        if is_inside() {
            main { class: "one-empty", id: "page",
                Empty { title: TITLE, does: Does::LookAround,
                    p { {WHY} }
                    div { class: "btns",
                        ButtonLink { look: Look::Main, size: Size::Big, to: "/jobs", "Find jobs" }
                    }
                }
            }
        } else {
            Alone { does: Does::LookAround,
                h1 { {TITLE} }
                p { class: "lead", {WHY} }
                div { class: "btns",
                    a { class: "btn btn-big btn-main", href: "/", "Look at the jobs" }
                }
            }
        }
    }
}

/// Around every page: one that could not be made says so in its place, and so does one that takes a while. What stands
/// around it stays.
#[component]
pub fn Whole() -> Element {
    rsx! {
        ErrorBoundary { handle_error: |error: ErrorContext| rsx! { Broken { error } },
            SuspenseBoundary { fallback: |_| rsx! { Coming {} },
                // Dioxus 0.8.0-alpha.4 forgets where a boundary stands once it has waited, and puts the next page that
                // waits below everything. It finds the place again by what is always there.
                i { hidden: true }
                Outlet::<Route> {}
            }
        }
    }
}

/// Gray lines, after a moment. A list or a form that knows what it looks like while it loads shows that instead.
#[component]
fn Coming() -> Element {
    rsx! {
        main { class: "one", id: "page", "aria-busy": "true",
            p { class: "sr", role: "status", "Opening the page" }
            PaneBones {}
        }
    }
}

/// The reason is in the server's log, and not for a person to decode.
#[component]
fn Broken(error: ErrorContext) -> Element {
    #[cfg(feature = "server")]
    if let Some(error) = error.error() {
        FullstackContext::commit_error_status(error);
    }
    let route = use_route::<Route>();
    let broken = use_hook(|| route.clone());
    let elsewhere = error.clone();
    use_effect(use_reactive!(|route| if route != broken {
        elsewhere.clear_errors();
    }));

    let what = rsx! {
        div { role: "alert",
            h1 { "This page did not open" }
            p { class: "lead",
                "Something on our side did not answer. Nothing was sent or changed because of it. If it happens again, wait \
                 a minute."
            }
        }
        div { class: "btns",
            Button { look: Look::Main, size: Size::Big, onclick: move |_| error.clear_errors(), "Try again" }
            // Not a link inside the app, because what failed may be what makes those work.
            a { class: "btn btn-big btn-bare", href: "/", "Look at the jobs" }
        }
    };
    rsx! {
        Head { title: "Not opened" }
        if is_inside() {
            main { class: "one-empty", id: "page",
                section { class: "empty", {what} }
            }
        } else {
            Alone { {what} }
        }
    }
}
