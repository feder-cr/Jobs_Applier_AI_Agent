//! Said once at the foot of the page, and gone after five seconds. For what went well, away from where the person looks:
//! "Saved", "Copied". What went wrong stands where it happened, and stays there: [`Trouble`].
use crate::device::device;
use dioxus::prelude::*;
use std::time::Duration;

const STAYS: Duration = Duration::from_secs(5);

/// The words, and which ones they are, so that older ones do not take newer ones away.
static SAID: GlobalSignal<(u32, Option<String>)> = Signal::global(Default::default);

pub fn say(words: impl Into<String>) {
    let turn = SAID.peek().0 + 1;
    *SAID.write() = (turn, Some(words.into()));
    dioxus::core::spawn_forever(async move {
        dioxus_timers::sleep(STAYS).await;
        if SAID.peek().0 == turn {
            SAID.write().1 = None;
        }
    });
}

/// Where it is said. It is there from the start, or a screen reader would not hear the first words.
#[component]
pub(crate) fn Said() -> Element {
    rsx! {
        div {
            role: "status",
            // Before anything is drawn again, which would write over what was typed.
            onmounted: move |_| device().catch_up(),
            if let Some(words) = &SAID.read().1 {
                p { class: "toast", "{words}" }
            }
        }
    }
}

/// What went wrong, in the place where it did. Read out at once.
#[component]
pub fn Trouble(words: Option<String>) -> Element {
    rsx! {
        div { role: "alert",
            if let Some(words) = words {
                p { class: "wrong", "{words}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[tokio::test(start_paused = true)]
    async fn it_is_gone_after_five_seconds_and_takes_no_newer_words_with_it() {
        fn app() -> Element {
            rsx! { Said {} }
        }
        let mut page = Page::open(app).await;
        assert!(page.hands.caught_up.get());
        page.inside(|| say("Saved"));
        page.wait(3_000).await;
        assert_eq!(page.says_at(".toast"), "Saved");
        page.inside(|| say("Copied"));
        page.wait(4_000).await;
        assert_eq!(page.says_at(".toast"), "Copied");
        page.wait(2_000).await;
        assert!(!page.has(".toast"));
    }
}
