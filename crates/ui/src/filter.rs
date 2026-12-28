//! What someone looks for: over the list and what is open beside it, and on a phone a sheet over the whole page.
use crate::cx;
use crate::device::use_device;
use crate::over::Pop;
use crate::signs::{Cross, Icon, Sign};
use dioxus::prelude::*;

/// Around all filters. `open` is for a phone alone, where they are not seen until then: its button has the class
/// `to-filters`, and gets the focus back.
#[component]
pub fn Filters(
    open: bool,
    /// The x and Escape.
    onclose: EventHandler<()>,
    /// At the foot of the sheet: "Clear all" and "Show 18 jobs".
    foot: Element,
    children: Element,
) -> Element {
    let device = use_device();
    let mut was_open = use_signal(|| false);
    use_effect(use_reactive!(|open| {
        if open != *was_open.peek() {
            device.focus(if open { "#filters h2" } else { ".to-filters" });
            was_open.set(open);
        }
    }));
    rsx! {
        form {
            class: cx(["filters", if open { "is-open" } else { "" }]),
            id: "filters",
            role: "search",
            "aria-label": "What you look for",
            // The address says what is ticked. A browser that goes back would tick here what was ticked when it left.
            autocomplete: "off",
            onsubmit: move |event| event.prevent_default(),
            onkeydown: move |event| {
                if open && event.key() == Key::Named(NamedKey::Escape) {
                    onclose.call(());
                }
            },
            header { class: "sheet-head",
                h2 { "Filters" }
                button { class: "x", r#type: "button", "aria-label": "Close", onclick: move |_| onclose.call(()), Cross {} }
            }
            div { class: "filters-in", {children} }
            footer { class: "sheet-foot", {foot} }
        }
    }
}

/// "Mid, Senior", and for more than two "Remote and 2 more".
fn in_short(chosen: &[String]) -> String {
    match chosen {
        [first, _, _, ..] => format!("{first} and {} more", chosen.len() - 1),
        _ => chosen.join(", "),
    }
}

/// One menu of choices. At rest it is its name. In use it says what is chosen instead, and has its own way out. Each
/// choice counts at once, and the menu stays open. On a phone all of them stand open in the sheet.
#[component]
pub fn Filter(
    id: &'static str,
    /// "Level"
    name: &'static str,
    /// What is chosen, in words. Empty while it filters nothing.
    chosen: Vec<String>,
    onclear: EventHandler<()>,
    /// `pop-pay` and `pop-more` are wider.
    #[props(default)]
    class: &'static str,
    children: Element,
) -> Element {
    let device = use_device();
    let is_on = !chosen.is_empty();
    rsx! {
        div { class: cx(["filter", if is_on { "is-on" } else { "" }]),
            button { class: "filter-open", r#type: "button", popovertarget: id,
                if is_on {
                    span { class: "sr", "{name}: " }
                    span { {in_short(&chosen)} }
                } else {
                    span { "{name}" }
                }
                Icon { sign: Sign::Down, small: true }
            }
            button {
                class: "x",
                r#type: "button",
                "data-clear": "true",
                "aria-label": "Clear {name}",
                onclick: move |_| {
                    // This x goes away with what it clears.
                    device.focus(&format!("[popovertarget={id}]"));
                    onclear.call(());
                },
                Cross {}
            }
            Pop { id, name, class,
                h3 { class: "pop-title", "{name}" }
                {children}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[test]
    fn two_are_named_and_more_are_counted() {
        let words = |words: &[&str]| in_short(&words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>());
        assert_eq!(words(&[]), "");
        assert_eq!(words(&["Last 7 days"]), "Last 7 days");
        assert_eq!(words(&["Mid", "Senior"]), "Mid, Senior");
        assert_eq!(words(&["Remote", "Hybrid", "On site"]), "Remote and 2 more");
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_chosen_stands_in_the_place_of_the_name_and_has_its_way_out() {
        fn app() -> Element {
            let mut chosen = use_signal(|| vec!["Mid".to_owned(), "Senior".to_owned()]);
            rsx! {
                Filter { id: "f-level", name: "Level", chosen: chosen(), onclear: move |()| chosen.set(vec![]), "Which ones" }
            }
        }
        let mut page = Page::open(app).await;
        assert_eq!(page.says_at(".filter-open"), "Level: Mid, Senior");
        page.press("Clear Level").await;
        assert_eq!(page.says_at(".filter-open"), "Level");
        assert!(!page.has(".is-on"));
        assert_eq!(*page.hands.focused.borrow(), "[popovertarget=f-level]");
    }
}
