//! Light or dark. AIHawk is light, whatever the computer is set to. Dark is for someone who switched it on, in the app,
//! because a page that anyone can open would have no way back.
//!
//! The server draws the page in the right look at once: it reads [`is_dark`] from the cookies and writes [`DARK_ROOT`]
//! into `<html>`. The switch paints the page itself, and then the server keeps the choice.
use crate::act::use_act;
use crate::device::{Later, device};
use contract::ApiError;
use dioxus::prelude::*;

/// Here with the value `1` while someone wants dark in this browser. Only the server writes it.
pub const DARK_COOKIE: &str = "__Host-aihawk-dark";
/// What stands in `<html>` then.
pub const DARK_ROOT: &str = "data-theme=\"dark\"";

/// From the `Cookie` header. The page asks beside that whether someone is signed in: without that there is no switch.
pub fn is_dark(cookies: &str) -> bool {
    let mut pairs = cookies.split(';').filter_map(|pair| pair.trim().split_once('='));
    pairs.any(|pair| pair == (DARK_COOKIE, "1"))
}

/// The color of the page, for the bar that a phone draws around it: `<meta name="theme-color">`.
pub fn ground(dark: bool) -> &'static str {
    if dark { "#14171a" } else { "#ffffff" }
}

/// Sends the choice to be kept.
pub type KeepDark = Callback<bool, Later<Result<(), ApiError>>>;

#[derive(Clone, Copy)]
pub struct Dark {
    on: Signal<bool>,
    trouble: Signal<Option<String>>,
    flip: Callback<()>,
}

/// `on` has to be the same on the server and in the browser that takes the page over.
pub(crate) fn use_dark_provider(on: bool, keep: KeepDark) {
    let act = use_act();
    let mut on = use_signal(|| on);
    let mut trouble = use_signal(|| None);
    let mut set = move |dark| {
        on.set(dark);
        device().paint(dark);
    };
    let flip = use_callback(move |()| {
        if act.is_busy() {
            return;
        }
        let dark = !*on.peek();
        set(dark);
        trouble.set(None);
        // It belongs to the app: the page with the switch may be left before the answer is there.
        spawn(async move {
            if let Err(refusal) = act.run(keep.call(dark)).await {
                set(!dark);
                trouble.set(Some(refusal.message));
            }
        });
    });
    use_context_provider(|| Dark { on, trouble, flip });
}

pub fn use_dark() -> Dark {
    use_context()
}

impl Dark {
    pub fn is_on(self) -> bool {
        (self.on)()
    }

    /// Why the last switch was taken back.
    pub fn trouble(self) -> Option<String> {
        (self.trouble)()
    }

    /// The page changes at once, and changes back when the choice could not be kept.
    pub fn flip(self) {
        self.flip.call(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[test]
    fn dark_is_only_for_who_switched_it_on() {
        assert!(is_dark("__Host-aihawk=ahk_1; __Host-aihawk-dark=1"));
        assert!(!is_dark("__Host-aihawk=ahk_1"));
        assert!(!is_dark("__Host-aihawk-dark=0"));
        assert!(!is_dark("x__Host-aihawk-dark=1; other=__Host-aihawk-dark=1"));
        assert!(!is_dark(""));
    }

    /// Keeps it the first time, and never again.
    fn app() -> Element {
        let mut asked = use_signal(|| 0);
        let keep = use_callback(move |_: bool| {
            asked += 1;
            let answer = if asked() == 1 {
                Ok(())
            } else {
                Err(ApiError::new(0, "unreached", "AIHawk did not answer."))
            };
            Box::pin(async { answer }) as Later<_>
        });
        use_dark_provider(false, keep);
        rsx! { Switch {} }
    }

    #[component]
    fn Switch() -> Element {
        let dark = use_dark();
        rsx! {
            crate::DarkSwitch { class: "nav", "Dark mode" }
            crate::Trouble { words: dark.trouble() }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_page_is_dark_at_once_and_light_again_when_it_was_not_kept() {
        let mut page = Page::open(app).await;
        assert_eq!(page.attribute("Dark mode", "aria-checked"), Some("false"));
        page.press("Dark mode").await;
        assert_eq!(page.attribute("Dark mode", "aria-checked"), Some("true"));
        assert!(page.hands.dark.get());
        page.press("Dark mode").await;
        assert_eq!(page.attribute("Dark mode", "aria-checked"), Some("true"));
        assert!(page.hands.dark.get(), "it is as it was kept");
        assert_eq!(page.says_at(".wrong"), "AIHawk did not answer.");
    }

    #[tokio::test(start_paused = true)]
    async fn who_leaves_the_page_of_the_switch_at_once_still_has_a_switch_and_the_choice_is_kept() {
        static KEPT: GlobalSignal<u32> = Signal::global(|| 0);
        fn app() -> Element {
            let mut there = use_signal(|| true);
            let keep = use_callback(|_: bool| {
                Box::pin(async {
                    dioxus_timers::sleep(std::time::Duration::from_secs(1)).await;
                    *KEPT.write() += 1;
                    Ok(())
                }) as Later<_>
            });
            use_dark_provider(false, keep);
            rsx! {
                button { onclick: move |_| there.toggle(), "Go" }
                if there() { Switch {} }
            }
        }
        let mut page = Page::open(app).await;
        page.press("Dark mode").await;
        page.press("Go").await;
        page.wait(2_000).await;
        assert_eq!(page.inside(|| *KEPT.read()), 1);
        page.press("Go").await;
        page.press("Dark mode").await;
        assert_eq!(page.attribute("Dark mode", "aria-checked"), Some("false"));
    }
}
