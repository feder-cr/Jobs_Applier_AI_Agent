//! A link that is told whether it is where one is. The router's own link marks itself only when it leads to exactly this
//! address, and lets nobody else say it: the place "Jobs" would not be marked while a job is open.
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use dioxus::router::{NavigationTarget, router};

#[component]
pub(crate) fn Anchor(
    #[props(into)] to: NavigationTarget,
    class: &'static str,
    /// `aria-current`
    current: Option<&'static str>,
    /// Before it goes there.
    onclick: Option<EventHandler<()>>,
    children: Element,
) -> Element {
    let router = router();
    let href = match &to {
        NavigationTarget::Internal(address) => router.prefix().unwrap_or_default() + address,
        NavigationTarget::External(address) => address.clone(),
    };
    let go = move |event: MouseEvent| {
        // With a key held, or with another button, the browser opens it in a new tab as ever.
        if !event.modifiers().is_empty() || event.trigger_button() != Some(MouseButton::Primary) {
            return;
        }
        event.prevent_default();
        if let Some(onclick) = onclick {
            onclick.call(());
        }
        router.push(to.clone());
    };
    rsx! {
        a { class, href, "aria-current": current, onclick: go, {children} }
    }
}
