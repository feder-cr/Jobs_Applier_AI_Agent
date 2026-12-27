//! Where a resume is worked on: the writing at the left, and at the right the page it makes. A phone shows one at a time.
use crate::answer::sign_in_here;
use dioxus::prelude::*;
use ui::use_device;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Edit,
    Page,
}

impl Side {
    const BOTH: [Self; 2] = [Self::Edit, Self::Page];

    const fn id(self) -> &'static str {
        match self {
            Self::Edit => "resume-edit",
            Self::Page => "resume-page",
        }
    }
}

/// Which of the two a phone shows.
#[derive(Clone, Copy, PartialEq)]
pub struct Sides {
    shown: Signal<Side>,
    /// How far down each was left: someone who looks at the page comes back to the line they were writing.
    tops: Signal<[f64; 2]>,
    /// The tab that was pressed, which gets the focus on the other side.
    pressed: Signal<bool>,
}

pub fn use_sides() -> Sides {
    let device = use_device();
    let sides = Sides {
        shown: use_signal(|| Side::Edit),
        tops: use_signal(|| [0.0; 2]),
        pressed: use_signal(|| false),
    };
    let mut pressed = sides.pressed;
    use_effect(move || {
        if pressed() {
            let now = *sides.shown.peek();
            device.focus(&format!("#{} [aria-selected=true]", now.id()));
            device.go_down_to(sides.tops.peek()[now as usize]);
            pressed.set(false);
        }
    });
    sides
}

impl Sides {
    /// Brings one to the front, for a jump to a place in it.
    pub fn show(mut self, side: Side) {
        if *self.shown.peek() != side {
            self.shown.set(side);
        }
    }

    fn turn(mut self, to: Side, from_top: f64) {
        let now = *self.shown.peek();
        if now != to {
            self.tops.write()[now as usize] = from_top;
            self.shown.set(to);
            self.pressed.set(true);
        }
    }
}

/// The two tabs of a phone. Each side has them in its own head.
#[component]
fn Tabs(sides: Sides, edit: &'static str) -> Element {
    let device = use_device();
    let turn = use_callback(move |to| sides.turn(to, device.how_far_down()));
    rsx! {
        div { class: "tabs-in", role: "tablist", "aria-label": "Resume",
            for (side , other) in Side::BOTH.into_iter().zip([Side::Page, Side::Edit]) {
                button {
                    key: "{side.id()}",
                    class: "tab-in",
                    role: "tab",
                    r#type: "button",
                    "aria-controls": side.id(),
                    "aria-selected": if (sides.shown)() == side { "true" } else { "false" },
                    tabindex: if (sides.shown)() == side { "0" } else { "-1" },
                    onclick: move |_| turn.call(side),
                    onkeydown: move |event| {
                        if matches!(event.key(), Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight)) {
                            event.prevent_default();
                            turn.call(other);
                        }
                    },
                    if side == Side::Edit { "{edit}" } else { "Page" }
                }
            }
        }
    }
}

#[component]
pub fn TwoSides(
    sides: Sides,
    title: String,
    /// The name of the side one writes on.
    #[props(default = "Edit")]
    edit: &'static str,
    /// A version for one job, whose title is longer.
    #[props(default)]
    is_version: bool,
    /// Over the titles: the way back.
    back: Option<Element>,
    /// How saving goes, beside the title.
    #[props(default)]
    says: String,
    /// What keeps it from being saved, on both sides.
    #[props(default)]
    trouble: Option<String>,
    /// They were signed out meanwhile, so the way in is beside the trouble.
    #[props(default)]
    signed_out: bool,
    /// The line over the page, and the page.
    page: Element,
    children: Element,
) -> Element {
    let why = |words: &str| {
        rsx! {
            "{words}"
            if signed_out {
                " "
                Link { class: "link", to: sign_in_here(), "Sign in" }
            }
        }
    };
    rsx! {
        main { class: if is_version { "two resume version" } else { "two resume" }, id: "page",
            section { class: "editor", id: Side::Edit.id(), "aria-label": edit,
                {back.clone()}
                header { class: "list-head",
                    h1 { "{title}" }
                    if !is_version {
                        span { class: "soft", role: "status", "{says}" }
                    }
                    Tabs { sides, edit }
                }
                div { class: "editor-in",
                    div { role: "alert",
                        if let Some(words) = &trouble {
                            p { class: "wrong editor-wrong", {why(words)} }
                        }
                    }
                    {children}
                }
            }
            section {
                class: if (sides.shown)() == Side::Page { "sheet-side is-open" } else { "sheet-side" },
                id: Side::Page.id(),
                "aria-label": "Page",
                {back}
                header { class: "list-head to-phone",
                    h1 { "{title}" }
                    Tabs { sides, edit }
                }
                if let Some(words) = &trouble {
                    p { class: "wrong editor-wrong to-phone", {why(words)} }
                }
                {page}
            }
        }
    }
}
