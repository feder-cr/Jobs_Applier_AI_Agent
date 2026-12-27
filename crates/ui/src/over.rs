//! What lies over the page: a menu, and a question. Both are the browser's own `popover` and `<dialog>`, which bring
//! Escape, the press outside, the top layer and the focus with them.
use crate::cx;
use crate::device::use_device;
use dioxus::prelude::*;

/// The sheet of a menu. The button that opens it has `popovertarget: id`, and works before this program is there.
#[component]
pub fn Pop(
    id: String,
    /// What it is about.
    name: String,
    #[props(default)] class: String,
    #[props(default)] onopen: EventHandler<()>,
    #[props(default)] onclose: EventHandler<()>,
    children: Element,
) -> Element {
    let device = use_device();
    let own = id.clone();
    rsx! {
        div {
            class: cx(["pop", &class]),
            id: "{id}",
            popover: "auto",
            role: "group",
            "aria-label": "{name}",
            ontoggle: move |event| {
                if device.opens(&event.data()) {
                    device.place_menu(&own);
                    onopen.call(());
                } else {
                    onclose.call(());
                }
            },
            {children}
        }
    }
}

/// A small button that opens a menu under itself. `says` is what is chosen now, and `name` what it is about.
#[component]
pub fn Menu(id: String, name: String, says: String, #[props(default)] class: String, children: Element) -> Element {
    rsx! {
        button { class: cx(["btn btn-bare btn-small", &class]), r#type: "button", popovertarget: "{id}",
            span { class: "sr", "{name}: " }
            span { "{says}" }
            crate::Icon { sign: crate::Sign::Down, small: true }
        }
        Pop { id: "{id}", name, class: "pop-end", {children} }
    }
}

/// A question over the page. The title says what will happen, with the number in it, and the main button says the same.
/// The focus starts at what has `data-start`, or else at the title.
#[component]
pub fn Dialog(
    id: String,
    open: bool,
    title: String,
    /// "Not now", Escape and a press beside it.
    onclose: EventHandler<()>,
    /// The main button, which has `submit`, or Enter in a field.
    onsubmit: EventHandler<()>,
    /// The buttons, the main one first, and a soft line beside them.
    foot: Element,
    children: Element,
) -> Element {
    let device = use_device();
    let own = id.clone();
    // Words that are marked in a field, up to outside of the dialog, end in a click beside it. That is no press beside it.
    let mut is_beside = use_signal(|| false);
    use_effect(use_reactive!(|open| device.show_dialog(&own, open)));
    rsx! {
        dialog {
            class: "dialog",
            id: "{id}",
            "aria-labelledby": "{id}-title",
            oncancel: move |event| {
                event.prevent_default();
                onclose.call(());
            },
            // What is in the dialog keeps its presses to itself, so these are beside it.
            onmousedown: move |_| is_beside.set(true),
            onclick: move |_| {
                if is_beside.take() {
                    onclose.call(());
                }
            },
            if open {
                form {
                    class: "dialog-in",
                    method: "dialog",
                    onmousedown: move |event| event.stop_propagation(),
                    onclick: move |event| event.stop_propagation(),
                    onsubmit: move |event| {
                        event.prevent_default();
                        onsubmit.call(());
                    },
                    h2 { id: "{id}-title", tabindex: "-1", "{title}" }
                    {children}
                    div { class: "dialog-foot", {foot} }
                }
            }
        }
    }
}
