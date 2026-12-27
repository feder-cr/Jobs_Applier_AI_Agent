//! Doing something that the server has to answer.
use contract::ApiError;
use dioxus::prelude::*;
use std::future::Future;

/// Where someone goes who turns out to be signed out. The app says so once, at its root.
#[derive(Clone, Copy)]
pub(crate) struct SignedOut(pub Callback<()>);

/// Runs what a press starts, and knows while it does.
///
/// ```ignore
/// let act = use_act();
/// let stop = move |_| async move {
///     match act.run(api.stop(id)).await { Ok(_) => .., Err(refusal) => trouble.set(Some(refusal.message)) }
/// };
/// rsx! { Button { busy: act.is_busy().then_some("Stopping"), onclick: stop, "Stop it" } }
/// ```
#[derive(Clone, Copy, PartialEq)]
pub struct Act(Signal<u32>);

pub fn use_act() -> Act {
    Act(use_signal(|| 0))
}

/// One more thing is done, until this is dropped: also when the part of the page that began it is gone before the answer.
struct Doing(Signal<u32>);

impl Doing {
    fn begin(mut count: Signal<u32>) -> Self {
        count += 1;
        Self(count)
    }
}

impl Drop for Doing {
    fn drop(&mut self) {
        if let Ok(mut count) = self.0.try_write() {
            *count -= 1;
        }
    }
}

impl Act {
    pub fn is_busy(self) -> bool {
        (self.0)() > 0
    }

    /// The answer, or a refusal in words to be shown where the press was. Someone who was signed out goes to sign in, and
    /// comes back.
    pub async fn run<T>(self, work: impl Future<Output = Result<T, ApiError>>) -> Result<T, ApiError> {
        let doing = Doing::begin(self.0);
        let answer = work.await;
        drop(doing);
        if answer.as_ref().is_err_and(|refusal| refusal.code == "signed_out")
            && let Some(SignedOut(go)) = try_consume_context()
        {
            go.call(());
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;
    use std::time::Duration;

    #[component]
    fn Asks(code: &'static str) -> Element {
        let act = use_act();
        let press = move |_| async move {
            let work = async {
                dioxus_timers::sleep(Duration::from_secs(1)).await;
                Err::<(), _>(ApiError::new(401, code, "No."))
            };
            _ = act.run(work).await;
        };
        rsx! {
            button { onclick: press, "{code}" }
            if act.is_busy() { p { class: "busy" } }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn only_who_is_signed_out_goes_to_sign_in() {
        fn app() -> Element {
            let mut away = use_signal(|| false);
            let signed_out = use_callback(move |()| away.set(true));
            use_context_provider(|| SignedOut(signed_out));
            rsx! {
                Asks { code: "rate_limited" }
                Asks { code: "signed_out" }
                if away() { p { class: "sign-in" } }
            }
        }
        let mut page = Page::open(app).await;
        for (code, goes) in [("rate_limited", false), ("signed_out", true)] {
            page.press(code).await;
            assert!(page.has(".busy"));
            page.wait(1_000).await;
            assert!(!page.has(".busy"));
            assert_eq!(page.has(".sign-in"), goes, "{code}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_left_in_the_middle_is_no_longer_done() {
        #[component]
        fn Stops(act: Act) -> Element {
            let press = move |_| async move {
                _ = act.run(std::future::pending::<Result<(), ApiError>>()).await;
            };
            rsx! {
                button { onclick: press, "Stop it" }
            }
        }
        fn app() -> Element {
            let act = use_act();
            let mut there = use_signal(|| true);
            rsx! {
                if there() { Stops { act } }
                button { onclick: move |_| there.set(false), "Close" }
                if act.is_busy() { p { class: "busy" } }
            }
        }
        let mut page = Page::open(app).await;
        page.press("Stop it").await;
        assert!(page.has(".busy"));
        page.press("Close").await;
        assert!(!page.has(".busy"));
    }
}
