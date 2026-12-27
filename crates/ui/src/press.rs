//! What can be pressed.
use crate::cx;
use crate::device::use_device;
use crate::say::say;
use dioxus::prelude::*;
use dioxus::router::NavigationTarget;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// The one next step, in yellow. One on a page at most.
    Main,
    /// Every other thing one can do.
    #[default]
    Plain,
    /// Words only: small things beside a title, and the way out, as "Not now".
    Bare,
    /// Deleting.
    Bad,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// In the head of a list.
    Small,
    #[default]
    Medium,
    /// In what is open, and in dialogs.
    Big,
}

fn class(look: Look, size: Size) -> [&'static str; 3] {
    let look = match look {
        Look::Main => "btn-main",
        Look::Plain => "",
        Look::Bare => "btn-bare",
        Look::Bad => "btn-bad",
    };
    let size = match size {
        Size::Small => "btn-small",
        Size::Medium => "",
        Size::Big => "btn-big",
    };
    ["btn", size, look]
}

/// Says what happens: "Prepare 2 applications", never "Continue".
#[component]
pub fn Button(
    #[props(default)] look: Look,
    #[props(default)] size: Size,
    /// It sends the form it is in.
    #[props(default)]
    submit: bool,
    /// What it does right now, as "Preparing". It keeps its width and the focus meanwhile, and a press does nothing.
    busy: Option<&'static str>,
    #[props(default)] class: String,
    onclick: Option<EventHandler<MouseEvent>>,
    #[props(extends = GlobalAttributes, extends = button)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    let [base, big, main] = self::class(look, size);
    rsx! {
        button {
            r#type: if submit { "submit" } else { "button" },
            class: cx([base, big, main, if busy.is_some() { "btn-busy" } else { "" }, &class]),
            "aria-disabled": busy.map(|_| "true"),
            "aria-busy": busy.map(|_| "true"),
            onclick: move |event| {
                if busy.is_some() {
                    // Not `disabled`, which would take the focus away. This holds the form back as well.
                    event.prevent_default();
                } else if let Some(onclick) = onclick {
                    onclick.call(event);
                }
            },
            ..attributes,
            if let Some(busy) = busy {
                span { class: "btn-says",
                    span { "aria-hidden": "true", {children} }
                    span { "{busy}" }
                }
            } else {
                {children}
            }
        }
    }
}

/// A button that goes somewhere.
#[component]
pub fn ButtonLink(
    #[props(into)] to: NavigationTarget,
    #[props(default)] look: Look,
    #[props(default)] size: Size,
    #[props(default)] class: String,
    #[props(default)] new_tab: bool,
    onclick: Option<EventHandler<MouseEvent>>,
    #[props(extends = GlobalAttributes)] attributes: Vec<Attribute>,
    children: Element,
) -> Element {
    let [base, big, main] = self::class(look, size);
    rsx! {
        Link { to, new_tab, onclick, class: cx([base, big, main, &class]), attributes, {children} }
    }
}

/// Copies what stands beside it.
#[component]
pub fn CopyButton(
    words: String,
    #[props(default = "Copy")] name: &'static str,
    #[props(default)] look: Look,
    #[props(default)] size: Size,
) -> Element {
    let device = use_device();
    let mut failed = use_signal(|| false);
    let copy = move |_| {
        let copied = device.copy(words.clone());
        async move {
            let copied = copied.await;
            failed.set(!copied);
            if copied {
                say("Copied");
            }
        }
    };
    rsx! {
        Button { look, size, onclick: copy,
            // Not role="status": Chrome then leaves the words out of the button's name.
            span { "aria-live": "polite", if failed() { "Not copied. Select it instead" } else { "{name}" } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[tokio::test(start_paused = true)]
    async fn a_button_at_work_keeps_the_focus_and_hears_no_second_press() {
        fn app() -> Element {
            let mut pressed = use_signal(|| 0);
            let busy = (pressed() > 0).then_some("Sending");
            rsx! {
                Button { class: "send", busy, onclick: move |_| pressed += 1, "Send" }
                p { class: "pressed", "{pressed}" }
            }
        }
        let mut page = Page::open(app).await;
        page.press("Send").await;
        page.press(".send").await;
        assert_eq!(page.says_at(".pressed"), "1");
        assert_eq!(page.attribute(".send", "aria-disabled"), Some("true"));
        assert_eq!(
            page.attribute(".send", "disabled"),
            None,
            "that would take the focus away"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_copied_is_on_the_clipboard() {
        fn app() -> Element {
            rsx! { CopyButton { words: "ada.rossi@inbox.example.com" } }
        }
        let mut page = Page::open(app).await;
        page.press("Copy").await;
        assert_eq!(
            page.hands.copied.borrow().as_deref(),
            Some("ada.rossi@inbox.example.com")
        );
    }
}
