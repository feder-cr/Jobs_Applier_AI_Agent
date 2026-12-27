//! Several out of a list that is known.
use crate::device::{Hand, use_device};
use crate::signs::Cross;
use dioxus::prelude::*;
use std::rc::Rc;

/// Looks like [`Tags`](crate::Tags): each chosen one has its own way out. In the place of typing, a menu adds one.
#[component]
pub fn Among(
    label: &'static str,
    /// "Add a field"
    add: &'static str,
    offers: Vec<&'static str>,
    /// Of each offer, whether it is chosen.
    chosen: Vec<bool>,
    /// The place of one among the offers, and whether it is chosen now.
    onchange: EventHandler<(usize, bool)>,
) -> Element {
    let device = use_device();
    let mut menu = use_signal(|| None::<Rc<MountedData>>);
    let take_out = move |at: usize| {
        onchange.call((at, false));
        // Its button goes with it.
        if device.hand() == Hand::Keys
            && let Some(menu) = menu.peek().clone()
        {
            spawn(async move { _ = menu.set_focus(true).await });
        }
    };
    let all: Vec<_> = offers.into_iter().zip(chosen).enumerate().collect();
    let which = |is: bool| {
        all.iter()
            .filter(move |(_, (_, chosen))| *chosen == is)
            .map(|(at, (word, _))| (*at, *word))
    };
    rsx! {
        div { class: "tags",
            if which(true).next().is_some() {
                ul { class: "tag-list", "aria-label": label,
                    for (at , word) in which(true) {
                        li { key: "{word}", class: "tag",
                            span { "{word}" }
                            button {
                                class: "x",
                                r#type: "button",
                                "aria-label": "Take out {word}",
                                onclick: {
                                    let take_out = take_out.clone();
                                    move |_| take_out(at)
                                },
                                Cross {}
                            }
                        }
                    }
                }
            }
            select {
                "aria-label": add,
                onmounted: move |at| menu.set(Some(at.data())),
                onchange: move |event| {
                    if let Ok(at) = event.value().parse() {
                        onchange.call((at, true));
                    }
                },
                option { value: "", "{add}" }
                for (at , word) in which(false) {
                    option { key: "{word}", value: "{at}", "{word}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[tokio::test(start_paused = true)]
    async fn what_is_chosen_leaves_the_menu_and_has_its_way_out() {
        fn app() -> Element {
            let mut chosen = use_signal(|| vec![false, true, false]);
            rsx! {
                Among { label: "Field of work", add: "Add a field", offers: vec!["Data", "Sales", "Legal"], chosen: chosen(), onchange: move |(at, on): (usize, bool)| chosen.write()[at] = on }
            }
        }
        let mut page = Page::open(app).await;
        assert_eq!(page.says_at(".tag-list"), "Sales");
        assert_eq!(page.says_at("Add a field"), "Add a fieldDataLegal");
        page.press("Take out Sales").await;
        assert!(!page.has(".tag-list"));
        assert_eq!(page.says_at("Add a field"), "Add a fieldDataSalesLegal");
    }
}
