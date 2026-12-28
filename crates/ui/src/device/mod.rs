//! What a browser, a phone and a window on a computer each do in a way of their own. Every part and every screen asks
//! here, and none of them asks a browser or a server.
//!
//! The website has [`browser`]. An app for a phone or a computer writes one `impl Device` in its own crate and gives it
//! to everything below with [`use_device_provider`]. There Rust runs beside the web view, so what is about the page goes
//! in with `document::eval`, and the rest is the system's: its safe place for keys, its clipboard, its sheet for sharing.
#[cfg(target_arch = "wasm32")]
mod browser;

use dioxus::html::FileData;
use dioxus::prelude::*;
use std::any::Any;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// Something that comes later. It stays on the thread that draws.
pub type Later<T> = Pin<Box<dyn Future<Output = T>>>;

/// For how long a small value is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeping {
    /// Until the tab or the app is closed.
    Visit,
    Always,
}

/// What happens to a page from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// Nobody can see it now. It may be the last thing the page hears.
    Hidden,
    /// It can be seen again.
    Seen,
    /// The connection is back.
    Online,
    /// It is about to close.
    Leaving,
}

/// What the person has at hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// A keyboard, and something that points exactly.
    Keys,
    Fingers,
}

/// What a company's picture turned out to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// A mark on nothing.
    Mark,
    /// A square of its own, with its own ground.
    Whole,
}

/// A file to give to the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    pub name: String,
    /// `application/pdf`
    pub kind: String,
    pub bytes: Vec<u8>,
}

/// Goes on until it is dropped.
pub struct Listening(#[allow(dead_code)] Box<dyn Any>);

impl Listening {
    pub fn new(until_dropped: impl Any) -> Self {
        Self(Box::new(until_dropped))
    }
}

pub trait Device {
    /// Keeps a small value in this browser or app. None takes it away.
    fn keep(&self, name: &str, value: Option<&str>, how_long: Keeping);
    fn kept(&self, name: &str, how_long: Keeping) -> Option<String>;
    /// Takes away all that is kept for this visit: they sign out here, or want nothing of theirs to stay.
    fn forget_visit(&self) {}

    /// Puts words on the clipboard. False when that was not allowed.
    fn copy(&self, words: String) -> Later<bool>;

    /// Asks the person for one file. `kinds` is as in `<input accept>`. None when they changed their mind.
    fn choose_file(&self, kinds: &str) -> Later<Option<FileData>>;
    /// Gives the person a file: a download, or on a phone the sheet that asks where it goes.
    fn save_file(&self, file: Download);

    /// Goes to an address that is not ours, for the checkout and the like. A link in a page needs none of this.
    fn open(&self, address: &str);

    /// The person asked for less motion.
    fn is_calm(&self) -> bool;
    fn hand(&self) -> Hand;

    /// Tells of each [`Moment`]. What it gives back matters for `Leaving` alone: false makes the browser ask first.
    ///
    /// Moments and keys come from outside of Dioxus. A [`Callback`] can be called from there, and a closure cannot: it
    /// would find no signal of the app.
    fn on_moment(&self, hear: Callback<Moment, bool>) -> Listening;
    /// Tells of each key that is pressed on the page, by its name, with `mod+` before it when Control or Command is held.
    /// Keys rest while someone writes, but for those with `mod+`, and all of them while a dialog or a menu is open. True: the
    /// key was one of ours, and does nothing else.
    fn on_key(&self, hear: Callback<String, bool>) -> Listening;

    /// Light or dark, for the page and for the bar that the system draws around it. At once.
    fn paint(&self, dark: bool);
    /// Opens or closes a `<dialog>`. Open, it holds the focus, and closed it gives it back.
    fn show_dialog(&self, id: &str, open: bool);
    /// Whether this is about a menu that opens, or about one that closes.
    fn opens(&self, event: &ToggleData) -> bool;
    /// Puts an open menu under its button, where the style sheet alone cannot do that.
    fn place_menu(&self, id: &str);
    fn close_menu(&self, id: &str);

    /// Tells the page what was typed and ticked in it before its program was there.
    fn catch_up(&self);
    /// Puts the focus on the first thing that `css` finds, also on a title, which nobody can reach with Tab.
    fn focus(&self, css: &str);
    /// From where to where the text field that has the focus is marked, counted as browsers do, in UTF-16. Both are the place
    /// of the caret when nothing is.
    fn marked(&self) -> Option<(usize, usize)> {
        None
    }
    /// How far down the page is, and the way back there, for a page that shows one of its sides at a time.
    fn how_far_down(&self) -> f64 {
        0.0
    }
    fn go_down_to(&self, _: f64) {}
    /// When what has the focus goes away, gives the focus to the title of the part it was in, or else to the title of the
    /// page. Without it a keyboard would start again at the top.
    fn keep_focus(&self) -> Listening;

    /// What a picture is, once it is there.
    fn look_at(&self, picture: &MountedData) -> Option<Picture>;
}

/// Where there is no person: on the server, which draws a page and hears nothing of what happens to it, and in tests.
pub struct Nowhere;

impl Device for Nowhere {
    fn keep(&self, _: &str, _: Option<&str>, _: Keeping) {}
    fn kept(&self, _: &str, _: Keeping) -> Option<String> {
        None
    }
    fn copy(&self, _: String) -> Later<bool> {
        Box::pin(async { false })
    }
    fn choose_file(&self, _: &str) -> Later<Option<FileData>> {
        Box::pin(async { None })
    }
    fn save_file(&self, _: Download) {}
    fn open(&self, _: &str) {}
    fn is_calm(&self) -> bool {
        true
    }
    fn hand(&self) -> Hand {
        Hand::Keys
    }
    fn on_moment(&self, _: Callback<Moment, bool>) -> Listening {
        Listening::new(())
    }
    fn on_key(&self, _: Callback<String, bool>) -> Listening {
        Listening::new(())
    }
    fn paint(&self, _: bool) {}
    fn show_dialog(&self, _: &str, _: bool) {}
    fn opens(&self, _: &ToggleData) -> bool {
        false
    }
    fn place_menu(&self, _: &str) {}
    fn close_menu(&self, _: &str) {}
    fn catch_up(&self) {}
    fn focus(&self, _: &str) {}
    fn keep_focus(&self) -> Listening {
        Listening::new(())
    }
    fn look_at(&self, _: &MountedData) -> Option<Picture> {
        None
    }
}

/// The device of this app. Give it at the root, before anything else is drawn. The website needs none of this.
pub fn use_device_provider(device: impl FnOnce() -> Rc<dyn Device>) {
    use_context_provider(device);
}

pub fn use_device() -> Rc<dyn Device> {
    use_hook(device)
}

/// The same for what is not a hook, as something that happens after a press.
pub(crate) fn device() -> Rc<dyn Device> {
    // With its type, or the compiler looks for a device of the kind below, and finds nobody's.
    try_consume_context::<Rc<dyn Device>>().unwrap_or_else(|| {
        #[cfg(target_arch = "wasm32")]
        return Rc::new(browser::Browser);
        #[cfg(not(target_arch = "wasm32"))]
        Rc::new(Nowhere)
    })
}

/// Starts something once the component is on the page, and ends it with the component.
pub fn use_listening(start: impl FnOnce(&dyn Device) -> Listening + 'static) {
    let device = use_device();
    let kept = use_hook(|| Rc::new(RefCell::new(None)));
    let mut start = Some(start);
    use_effect(move || {
        if let Some(start) = start.take() {
            kept.replace(Some(start(&*device)));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Hands, Page};

    #[component]
    fn Below() -> Element {
        rsx! { {use_device().kept("name", Keeping::Always)} }
    }

    #[tokio::test(start_paused = true)]
    async fn an_app_brings_its_own_device() {
        fn app() -> Element {
            use_device_provider(|| {
                let phone = Hands::default();
                phone.keep("name", Some("of this phone"), Keeping::Always);
                Rc::new(phone)
            });
            rsx! { Below {} }
        }
        assert_eq!(Page::open(app).await.says(), "of this phone");
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_heard_once_its_listener_is_gone() {
        #[component]
        fn Hears() -> Element {
            let heard = use_callback(|_: Moment| false);
            use_listening(move |device| device.on_moment(heard));
            rsx! {}
        }
        fn app() -> Element {
            let mut there = use_signal(|| true);
            rsx! {
                if there() { Hears {} }
                button { onclick: move |_| there.set(false), "Go on" }
            }
        }
        let mut page = Page::open(app).await;
        assert!(!page.moment(Moment::Leaving).await);
        page.press("Go on").await;
        assert!(page.moment(Moment::Leaving).await);
    }
}
