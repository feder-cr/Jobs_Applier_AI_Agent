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
        device.on_key(Box::new(move |name| press.call(name.to_owned())))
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
    use_listening(|device| {
        device.on_key(Box::new(|name| {
            let asks = name == "?";
            if asks {
                show_keys();
            }
            asks
        }))
    });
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
