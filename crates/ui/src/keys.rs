//! Single keys for a whole page. All of it works without them.
use crate::device::use_listening;
use crate::over::Dialog;
use crate::press::{Button, Size};
use dioxus::prelude::*;

/// The keys, parted by blanks, and what they do.
pub type Hint = (&'static str, &'static str);

static HINTS: GlobalSignal<&'static [Hint]> = Signal::global(|| &[]);
static SHOWN: GlobalSignal<bool> = Signal::global(|| false);

/// The keys of a page. `press` gets each one by its name, "j", "Enter", "mod+Enter", and says whether it was one of its own.
/// They rest while someone writes, but for those with `mod+`, and while a dialog or a menu is open. `hints` are what the list
/// of keys shows for as long as the page is there.
pub fn use_keys(hints: &'static [Hint], press: impl FnMut(&str) -> bool + 'static) {
    let press = use_callback({
        let mut press = press;
        move |name: String| press(&name)
    });
    use_listening(move |device| {
        *HINTS.write() = hints;
        device.on_key(press)
    });
    use_drop(move || {
        if std::ptr::eq(*HINTS.peek(), hints) {
            *HINTS.write() = &[];
        }
    });
}

pub(crate) fn show_keys() {
    *SHOWN.write() = true;
}

/// The list of keys. `?` opens it anywhere, and so does "Keys" in the menu of the account.
#[component]
pub(crate) fn KeyList() -> Element {
    let asked = use_callback(|name: String| {
        let is_it = name == "?";
        if is_it {
            show_keys();
        }
        is_it
    });
    use_listening(move |device| device.on_key(asked));
    let close = move |()| *SHOWN.write() = false;
    rsx! {
        Dialog { id: "keys", open: SHOWN(), title: "Keys", onclose: close, onsubmit: close,
            foot: rsx! { Button { size: Size::Big, submit: true, "Close" } },
            dl { class: "keys",
                for (keys , does) in HINTS().iter().chain(&[("?", "Show this list")]) {
                    dt {
                        for key in keys.split(' ') {
                            kbd { "{key}" }
                        }
                    }
                    dd { "{does}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;
    use std::cell::RefCell;

    thread_local!(static PRESSED: RefCell<Vec<String>> = const { RefCell::new(vec![]) });

    fn app() -> Element {
        let mut there = use_signal(|| true);
        rsx! {
            if there() {
                Listens {}
            }
            Button { onclick: move |_| there.set(false), "Go on" }
            KeyList {}
        }
    }

    #[component]
    fn Listens() -> Element {
        use_keys(&[("J K", "The next job, and the one before")], |key| {
            PRESSED.with_borrow_mut(|all| all.push(key.to_owned()));
            key == "j"
        });
        rsx! {}
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_has_its_keys_as_long_as_it_is_there() {
        let mut page = Page::open(app).await;
        assert!(page.key("j").await);
        assert!(!page.key("x").await, "it is not one of its own");
        PRESSED.with_borrow(|all| assert_eq!(*all, ["j", "x"]));
        page.press("Go on").await;
        assert!(!page.key("j").await);
    }

    #[tokio::test(start_paused = true)]
    async fn a_question_mark_shows_the_keys_of_the_page() {
        let mut page = Page::open(app).await;
        assert!(!page.has(".keys"));
        page.key("?").await;
        assert_eq!(
            page.says_at(".keys"),
            "JKThe next job, and the one before?Show this list"
        );
        assert!(!page.key("j").await, "they rest while it is open");
        page.press("Close").await;
        page.cancel(".dialog").await;
        assert!(!page.has(".keys"));
        page.press("Go on").await;
        page.key("?").await;
        assert_eq!(page.says_at(".keys"), "?Show this list");
    }
}
