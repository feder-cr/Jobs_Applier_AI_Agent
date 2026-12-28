//! What lies over the page: a menu, and a question. Both are the browser's own `popover` and `<dialog>`, which bring
//! Escape, the press outside, the top layer and the focus with them.
use crate::cx;
use crate::device::use_device;
use dioxus::prelude::*;
use std::time::Duration;

/// A press that lands so soon in a question was meant for what opened it.
const SETTLES: Duration = Duration::from_millis(400);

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
/// The focus starts at what has `data-start`, or else at the title. The second press of a double click neither closes it nor
/// says yes to it, because nobody has read it by then.
#[component]
pub fn Dialog(
    id: String,
    open: bool,
    title: String,
    /// "Not now", Escape and a press beside it. Close it then, whatever is under way: at a second Escape the browser does.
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
    let mut is_new = use_signal(|| true);
    use_effect(use_reactive!(|open| {
        device.show_dialog(&own, open);
        is_new.set(true);
        if open {
            spawn(async move {
                dioxus_timers::sleep(SETTLES).await;
                is_new.set(false);
            });
        }
    }));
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
            onmousedown: move |_| is_beside.set(!is_new()),
            onclick: move |_| {
                if is_beside.take() {
                    onclose.call(());
                }
            },
            if open {
                form {
                    class: "dialog-in",
                    method: "dialog",
                    // What is wrong is said at the field, and not in the words of the browser.
                    novalidate: true,
                    onmousedown: move |event| event.stop_propagation(),
                    onclick: move |event| event.stop_propagation(),
                    onsubmit: move |event| {
                        event.prevent_default();
                        if !is_new() {
                            onsubmit.call(());
                        }
                    },
                    h2 { id: "{id}-title", tabindex: "-1", "{title}" }
                    {children}
                    div { class: "dialog-foot", {foot} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Button;
    use crate::testing::Page;

    fn app() -> Element {
        let mut open = use_signal(|| false);
        let mut done = use_signal(|| 0);
        rsx! {
            Button { onclick: move |_| open.set(true), "Delete my data" }
            p { class: "done", "{done}" }
            Dialog {
                id: "delete",
                open: open(),
                title: "Delete all of it?",
                onclose: move |()| open.set(false),
                onsubmit: move |()| done += 1,
                foot: rsx! {
                    Button { submit: true, "Delete it" }
                    Button { onclick: move |_| open.set(false), "Keep it" }
                },
                label { class: "words", input { value: "typed" } "Type the words" }
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn each_way_out_of_a_dialog_closes_it() {
        let mut page = Page::open(app).await;
        assert!(!page.has("Keep it"), "nobody reads what is closed");
        page.press("Delete my data").await;
        page.press("Keep it").await;
        assert!(!page.has("Keep it"));
        page.press("Delete my data").await;
        page.cancel(".dialog").await;
        assert!(!page.has("Keep it"), "Escape");
        page.press("Delete my data").await;
        page.wait(500).await;
        page.press(".dialog").await;
        assert!(!page.has("Keep it"), "a press beside it");
    }

    #[tokio::test(start_paused = true)]
    async fn the_second_press_of_a_double_click_does_nothing_to_it() {
        let mut page = Page::open(app).await;
        page.press("Delete my data").await;
        page.press(".dialog").await;
        assert!(page.has("Keep it"), "beside it");
        page.press("Delete it").await;
        assert_eq!(page.says_at(".done"), "0");
        page.wait(500).await;
        page.press("Delete it").await;
        assert_eq!(page.says_at(".done"), "1");
        // And so each time it is opened.
        page.press("Keep it").await;
        page.press("Delete my data").await;
        page.press("Delete it").await;
        assert_eq!(page.says_at(".done"), "1");
    }

    #[tokio::test(start_paused = true)]
    async fn the_main_button_answers_it_once() {
        let mut page = Page::open(app).await;
        page.press("Delete my data").await;
        page.wait(500).await;
        page.press("Delete it").await;
        assert_eq!(page.says_at(".done"), "1");
        assert!(page.has("Keep it"), "whoever asked closes it");
    }

    #[tokio::test(start_paused = true)]
    async fn words_marked_out_of_a_dialog_do_not_close_it() {
        let mut page = Page::open(app).await;
        page.press("Delete my data").await;
        page.press(".words").await;
        page.drag("Type the words", ".dialog").await;
        assert!(page.has("Keep it"));
    }
}
