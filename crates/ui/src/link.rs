//! A link that is told whether it is where one is. The router's own link marks itself only when it leads to exactly this
//! address, and lets nobody else say it: the place "Jobs" would not be marked while a job is open. And the server spells
//! that address another way than the browser does, so the two would draw different pages.
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use dioxus::router::{NavigationTarget, router};

#[component]
pub(crate) fn Anchor(
    #[props(into)] to: NavigationTarget,
    class: &'static str,
    /// `aria-current`
    current: Option<&'static str>,
    /// Its name for who rests on it, where its words can be folded away.
    title: Option<String>,
    /// What a press does. Without it, it goes there.
    go: Option<EventHandler<()>>,
    children: Element,
) -> Element {
    let router = router();
    let href = match &to {
        NavigationTarget::Internal(address) => router.prefix().unwrap_or_default() + address,
        NavigationTarget::External(address) => address.clone(),
    };
    let press = move |event: MouseEvent| {
        // With a key held, or with another button, the browser opens it in a new tab as ever.
        if !event.modifiers().is_empty() || event.trigger_button() != Some(MouseButton::Primary) {
            return;
        }
        event.prevent_default();
        match go {
            Some(go) => go.call(()),
            None => _ = router.push(to.clone()),
        }
    };
    rsx! {
        a { class, href, title, "aria-current": current, onclick: press, {children} }
    }
}
