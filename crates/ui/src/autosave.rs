//! Keeps on the server what a person writes: half a second after the last key, and at once when they leave the page or the
//! tab. One save waits for the other, and one that got no answer is tried again. It outlives the page it was written on.
use crate::device::{Later, Moment, use_listening};
use contract::ApiError;
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use futures_util::future::{FutureExt, Shared, join_all};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

const PAUSE: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(5);
/// Refusals that pass by themselves.
const PASSING: [&str; 2] = ["rate_limited", "unavailable"];

/// How far it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Saved {
    /// Nothing was written yet.
    #[default]
    Untouched,
    Saving,
    Saved,
    /// Why, and what happens next.
    NotSaved(String),
}

impl Saved {
    /// For the line beside the title.
    pub fn words(&self) -> &'static str {
        match self {
            Saved::Untouched => "",
            Saved::Saving => "Saving",
            Saved::Saved => "Saved",
            Saved::NotSaved(_) => "Not saved",
        }
    }

    pub fn why(&self) -> Option<&str> {
        match self {
            Saved::NotSaved(why) => Some(why),
            _ => None,
        }
    }
}

/// A round of saving. True when everything is saved at its end.
type Round = Shared<Later<bool>>;

static UNDERWAY: GlobalSignal<Vec<Round>> = Signal::global(Vec::new);

/// Waits for what pages that were just left are still saving. What is read before that may be what was there earlier.
pub async fn all_saved() {
    let rounds = UNDERWAY.peek().clone();
    join_all(rounds).await;
}

struct Saver<T> {
    latest: T,
    kept: T,
    on: bool,
    save: Box<dyn FnMut(T) -> Later<Result<(), ApiError>>>,
    said: Signal<Saved>,
    round: Option<Round>,
    is_wanted: bool,
    /// How many saves were sent. A second try is only for the last one.
    sent: u32,
}

impl<T: Clone + PartialEq + 'static> Saver<T> {
    fn is_kept(&self) -> bool {
        !self.on || self.kept == self.latest
    }

    /// Everything is saved, and nothing is on its way.
    fn is_done(&self) -> bool {
        self.round.is_none() && self.is_kept()
    }

    /// Sends the latest text, when it is wanted and not there yet.
    fn send(&mut self) -> Option<(T, Later<Result<(), ApiError>>)> {
        if !self.is_wanted || self.is_kept() {
            return None;
        }
        self.is_wanted = false;
        self.sent += 1;
        self.say(Saved::Saving);
        Some((self.latest.clone(), (self.save)(self.latest.clone())))
    }

    /// The page may be gone by now, and its words with it.
    fn say(&mut self, saved: Saved) {
        if let Ok(mut said) = self.said.try_write() {
            *said = saved;
        }
    }
}

/// Saves now what has not been saved yet.
fn flush<T: Clone + PartialEq + 'static>(saver: &Rc<RefCell<Saver<T>>>) -> Round {
    let mut now = saver.borrow_mut();
    if now.is_done() {
        return (Box::pin(async { true }) as Later<bool>).shared();
    }
    now.is_wanted = true;
    if let Some(round) = &now.round {
        return round.clone();
    }
    let round = (Box::pin(run(saver.clone())) as Later<bool>).shared();
    now.round = Some(round.clone());
    let mut underway = UNDERWAY.write();
    underway.retain(|round| round.peek().is_none());
    underway.push(round.clone());
    spawn_forever(round.clone().map(|_| ()));
    round
}

async fn run<T: Clone + PartialEq + 'static>(saver: Rc<RefCell<Saver<T>>>) -> bool {
    loop {
        let next = saver.borrow_mut().send();
        let Some((written, answer)) = next else { break };
        let answer = answer.await;
        let mut now = saver.borrow_mut();
        let Err(refusal) = answer else {
            now.kept = written;
            continue;
        };
        let is_final = refusal.status != 0 && !PASSING.contains(&refusal.code.as_str());
        // What was refused was changed meanwhile, and may be right now.
        if is_final && now.is_wanted && now.latest != written {
            continue;
        }
        now.round = None;
        if is_final {
            now.say(Saved::NotSaved(refusal.message));
            return false;
        }
        now.say(Saved::NotSaved(format!(
            "{} We try again by ourselves.",
            refusal.message
        )));
        let (sent, saver) = (now.sent, saver.clone());
        spawn_forever(async move {
            dioxus_timers::sleep(RETRY).await;
            if saver.borrow().sent == sent {
                _ = flush(&saver);
            }
        });
        return false;
    }
    let mut now = saver.borrow_mut();
    now.round = None;
    if now.is_kept() {
        now.say(Saved::Saved);
    }
    now.is_kept()
}

#[derive(Clone, Copy, PartialEq)]
pub struct Autosave {
    said: Signal<Saved>,
    flush: Callback<(), Round>,
}

impl Autosave {
    pub fn saved(self) -> Saved {
        (self.said)()
    }

    /// Saves now what has not been saved yet. True when everything is.
    pub async fn flush(self) -> bool {
        self.flush.call(()).await
    }
}

/// `written` is all that the person can change, as it is now, and `save` sends it. Off, nothing is saved.
///
/// The `save` of the first drawing is the one that stays, and it may be called when the page is gone. So what it needs
/// comes in with it, and is not read from the page.
pub fn use_autosave<T, R, F>(written: T, on: bool, mut save: impl FnMut(T) -> F + 'static) -> Autosave
where
    T: Clone + PartialEq + 'static,
    F: Future<Output = Result<R, ApiError>> + 'static,
{
    let mut said = use_signal(Saved::default);
    let saver = use_hook(|| {
        Rc::new(RefCell::new(Saver {
            latest: written.clone(),
            kept: written.clone(),
            on,
            save: Box::new(move |written| Box::pin(save(written).map(|answer| answer.map(|_| ())))),
            said,
            round: None,
            is_wanted: false,
            sent: 0,
        }))
    });
    {
        let mut now = saver.borrow_mut();
        now.latest = written.clone();
        now.on = on;
    }
    let of_page = saver.clone();
    let flush_now = use_callback(move |()| flush(&of_page));
    let mut wait = dioxus_timers::use_debounce(PAUSE, move |()| _ = flush_now.call(()));
    let at_change = saver.clone();
    use_effect(use_reactive!(|written, on| {
        // Each new text starts the wait again.
        _ = &written;
        let had = said.peek().clone();
        if !on {
            wait.cancel();
        } else if !at_change.borrow().is_done() {
            if had.why().is_none() {
                said.set(Saved::Saving);
            }
            wait.action(());
        } else if had != Saved::Untouched {
            said.set(Saved::Saved);
        }
    }));
    let leaving = saver.clone();
    let heard = use_callback(move |moment| {
        let is_done = leaving.borrow().is_done();
        if moment != Moment::Seen {
            _ = flush(&leaving);
        }
        // A page closed in the middle of saving asks first, and is saved by the time it is answered.
        is_done || moment != Moment::Leaving
    });
    use_listening(move |device| device.on_moment(heard));
    use_drop(move || _ = flush(&saver));
    Autosave { said, flush: flush_now }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;
    use std::collections::VecDeque;
    use tokio::sync::oneshot;

    type Asked = oneshot::Sender<Result<(), ApiError>>;

    /// A server that answers when it is told to.
    #[derive(Clone, Default)]
    struct Desk {
        sent: Rc<RefCell<Vec<String>>>,
        asked: Rc<RefCell<VecDeque<Asked>>>,
    }

    #[component]
    fn Text(on: bool) -> Element {
        let desk = use_context::<Desk>();
        let mut written = use_signal(|| "a".to_owned());
        let saving = use_autosave(written(), on, move |written| {
            desk.sent.borrow_mut().push(written);
            let (answer, asked) = oneshot::channel();
            desk.asked.borrow_mut().push_back(answer);
            async move { asked.await.expect("the desk answers all of them") }
        });
        let saved = saving.saved();
        rsx! {
            input { "aria-label": "Text", value: "{written}", oninput: move |event| written.set(event.value()) }
            p { class: "saved", {saved.words()} }
            p { class: "why", {saved.why().unwrap_or_default()} }
        }
    }

    fn app() -> Element {
        let mut there = use_signal(|| true);
        let mut on = use_signal(|| true);
        rsx! {
            if there() { Text { on: on() } }
            button { onclick: move |_| there.set(false), "Go on" }
            button { onclick: move |_| on.set(false), "Sent" }
        }
    }

    async fn open() -> (Page, Desk) {
        let desk = Desk::default();
        (Page::open_with(app, desk.clone()).await, desk)
    }

    impl Desk {
        fn sent(&self) -> Vec<String> {
            self.sent.borrow().clone()
        }

        async fn answer(&self, page: &mut Page, answer: Result<(), ApiError>) {
            let asked = self.asked.borrow_mut().pop_front().expect("something was asked");
            asked.send(answer).expect("it still waits");
            page.wait(0).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn half_a_second_after_the_last_key_it_is_saved() {
        let (mut page, desk) = open().await;
        page.wait(9_000).await;
        assert_eq!(desk.sent(), [""; 0], "nothing was written");
        assert_eq!(page.says_at(".saved"), "");
        page.write("Text", "ab").await;
        page.wait(400).await;
        page.write("Text", "abc").await;
        page.wait(400).await;
        assert_eq!(desk.sent(), [""; 0]);
        assert_eq!(page.says_at(".saved"), "Saving");
        page.wait(200).await;
        assert_eq!(desk.sent(), ["abc"]);
        desk.answer(&mut page, Ok(())).await;
        assert_eq!(page.says_at(".saved"), "Saved");
    }

    #[tokio::test(start_paused = true)]
    async fn one_save_waits_for_the_other_and_what_was_written_meanwhile_follows() {
        let (mut page, desk) = open().await;
        page.write("Text", "ab").await;
        page.wait(600).await;
        page.write("Text", "abc").await;
        page.wait(600).await;
        assert_eq!(desk.sent(), ["ab"]);
        desk.answer(&mut page, Ok(())).await;
        assert_eq!(desk.sent(), ["ab", "abc"]);
        assert_eq!(page.says_at(".saved"), "Saving");
        desk.answer(&mut page, Ok(())).await;
        assert_eq!(page.says_at(".saved"), "Saved");
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_called_saved_while_newer_words_wait() {
        let (mut page, desk) = open().await;
        page.write("Text", "ab").await;
        page.wait(600).await;
        page.write("Text", "abc").await;
        desk.answer(&mut page, Ok(())).await;
        assert_eq!(desk.sent(), ["ab"]);
        assert_eq!(page.says_at(".saved"), "Saving");
    }

    #[tokio::test(start_paused = true)]
    async fn a_save_without_an_answer_is_tried_again_and_a_refusal_is_not() {
        let (mut page, desk) = open().await;
        page.write("Text", "ab").await;
        page.wait(600).await;
        desk.answer(&mut page, Err(ApiError::new(0, "unreached", "AIHawk did not answer.")))
            .await;
        assert_eq!(page.says_at(".saved"), "Not saved");
        assert_eq!(
            page.says_at(".why"),
            "AIHawk did not answer. We try again by ourselves."
        );
        page.wait(5_100).await;
        assert_eq!(desk.sent(), ["ab", "ab"]);
        desk.answer(&mut page, Err(ApiError::new(400, "resume_too_long", "Shorten it.")))
            .await;
        assert_eq!(page.says_at(".why"), "Shorten it.");
        page.wait(60_000).await;
        assert_eq!(desk.sent().len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn what_was_shortened_while_the_long_one_was_refused_is_saved() {
        let (mut page, desk) = open().await;
        page.write("Text", "too long").await;
        page.wait(600).await;
        page.write("Text", "short").await;
        page.wait(600).await;
        desk.answer(&mut page, Err(ApiError::new(400, "resume_too_long", "Shorten it.")))
            .await;
        assert_eq!(desk.sent(), ["too long", "short"]);
        assert_eq!(page.says_at(".why"), "");
        desk.answer(&mut page, Ok(())).await;
        assert_eq!(page.says_at(".saved"), "Saved");
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_that_is_left_is_saved_at_once_and_the_next_one_can_wait_for_it() {
        let (mut page, desk) = open().await;
        page.write("Text", "ab").await;
        page.press("Go on").await;
        assert_eq!(desk.sent(), ["ab"]);
        let mut all = Box::pin(page.inside(|| async { all_saved().await }));
        assert!(page.inside(|| all.as_mut().now_or_never()).is_none());
        desk.answer(&mut page, Ok(())).await;
        assert!(page.inside(|| all.as_mut().now_or_never()).is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_nobody_sees_any_more_is_saved_at_once_and_one_that_closes_asks_first() {
        let (mut page, desk) = open().await;
        assert!(page.moment(Moment::Leaving).await, "nothing was written");
        page.write("Text", "ab").await;
        page.moment(Moment::Hidden).await;
        assert_eq!(desk.sent(), ["ab"]);
        assert!(!page.moment(Moment::Leaving).await);
        desk.answer(&mut page, Ok(())).await;
        assert!(page.moment(Moment::Leaving).await);
        assert_eq!(desk.sent().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_saved_once_saving_is_off() {
        let (mut page, desk) = open().await;
        page.press("Sent").await;
        page.write("Text", "ab").await;
        page.wait(9_000).await;
        page.press("Go on").await;
        assert_eq!(desk.sent(), [""; 0]);
    }
}
