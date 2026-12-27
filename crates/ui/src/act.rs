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

impl Act {
    pub fn is_busy(self) -> bool {
        (self.0)() > 0
    }

    /// The answer, or a refusal in words to be shown where the press was. Someone who was signed out goes to sign in, and
    /// comes back.
    pub async fn run<T>(mut self, work: impl Future<Output = Result<T, ApiError>>) -> Result<T, ApiError> {
        self.0 += 1;
        let answer = work.await;
        self.0 -= 1;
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
}
