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
        now.round = None;
        if refusal.status != 0 && !PASSING.contains(&refusal.code.as_str()) {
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
    use crate::device::{Device, Nowhere, use_device_provider};
    use dioxus::core::NoOpMutations;
    use std::collections::VecDeque;

    type Asked = tokio::sync::oneshot::Sender<Result<(), ApiError>>;

    /// A page with one text on it, and a server that answers when it is told to.
    #[derive(Clone, Default)]
    struct Desk {
        written: Rc<RefCell<(String, bool)>>,
        sent: Rc<RefCell<Vec<String>>>,
        asked: Rc<RefCell<VecDeque<Asked>>>,
        autosave: Rc<RefCell<Option<Autosave>>>,
        is_open: Rc<RefCell<bool>>,
    }

    impl PartialEq for Desk {
        fn eq(&self, other: &Self) -> bool {
            Rc::ptr_eq(&self.written, &other.written)
        }
    }

    #[component]
    fn Text(desk: Desk, written: String, on: bool) -> Element {
        let own = desk.clone();
        let autosave = use_autosave(written, on, move |written| {
            own.sent.borrow_mut().push(written);
            let (answer, asked) = tokio::sync::oneshot::channel();
            own.asked.borrow_mut().push_back(answer);
            async move { asked.await.expect("the desk answers all of them") }
        });
        desk.autosave.replace(Some(autosave));
        let saved = autosave.saved();
        rsx! { "{saved.words()} {saved.why().unwrap_or_default()}" }
    }

    fn page(desk: Desk) -> Element {
        use_device_provider(|| Rc::new(Nowhere) as Rc<dyn Device>);
        let (written, on) = desk.written.borrow().clone();
        rsx! {
            if *desk.is_open.borrow() {
                Text { desk: desk.clone(), written, on }
            }
        }
    }

    struct Browser {
        desk: Desk,
        dom: VirtualDom,
    }

    impl Browser {
        async fn open() -> Self {
            let desk = Desk::default();
            desk.written.replace(("a".into(), true));
            desk.is_open.replace(true);
            let mut dom = VirtualDom::new_with_props(page, desk.clone());
            dom.rebuild_in_place();
            let mut browser = Self { desk, dom };
            browser.wait(0).await;
            browser
        }

        /// Lets time pass. It costs none.
        async fn wait(&mut self, ms: u64) {
            let all = async {
                loop {
                    self.dom.wait_for_work().await;
                    self.dom.render_immediate(&mut NoOpMutations);
                }
            };
            _ = tokio::time::timeout(Duration::from_millis(ms + 1), all).await;
        }

        async fn draw(&mut self) {
            self.dom.mark_dirty(ScopeId::APP);
            self.dom.render_immediate(&mut NoOpMutations);
            self.wait(0).await;
        }

        async fn write(&mut self, text: &str) {
            self.desk.written.borrow_mut().0 = text.into();
            self.draw().await;
        }

        async fn answer(&mut self, answer: Result<(), ApiError>) {
            let asked = self.desk.asked.borrow_mut().pop_front().expect("something was asked");
            asked.send(answer).expect("it still waits");
            self.wait(0).await;
        }

        fn sent(&self) -> Vec<String> {
            self.desk.sent.borrow().clone()
        }

        fn says(&self) -> String {
            dioxus::ssr::render(&self.dom).trim().to_owned()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn half_a_second_after_the_last_key_it_is_saved() {
        let mut browser = Browser::open().await;
        browser.wait(9_000).await;
        assert_eq!(browser.sent(), [""; 0], "nothing was written");
        assert_eq!(browser.says(), "");
        browser.write("ab").await;
        browser.wait(400).await;
        browser.write("abc").await;
        browser.wait(400).await;
        assert_eq!(browser.sent(), [""; 0]);
        assert_eq!(browser.says(), "Saving");
        browser.wait(200).await;
        assert_eq!(browser.sent(), ["abc"]);
        browser.answer(Ok(())).await;
        assert_eq!(browser.says(), "Saved");
    }

    #[tokio::test(start_paused = true)]
    async fn one_save_waits_for_the_other_and_what_was_written_meanwhile_follows() {
        let mut browser = Browser::open().await;
        browser.write("ab").await;
        browser.wait(600).await;
        browser.write("abc").await;
        browser.wait(600).await;
        assert_eq!(browser.sent(), ["ab"]);
        browser.answer(Ok(())).await;
        assert_eq!(browser.sent(), ["ab", "abc"]);
        assert_eq!(
            browser.says(),
            "Saving",
            "nothing is called saved while newer words wait"
        );
        browser.answer(Ok(())).await;
        assert_eq!(browser.says(), "Saved");
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_called_saved_while_newer_words_wait() {
        let mut browser = Browser::open().await;
        browser.write("ab").await;
        browser.wait(600).await;
        browser.write("abc").await;
        browser.answer(Ok(())).await;
        assert_eq!(browser.sent(), ["ab"]);
        assert_eq!(browser.says(), "Saving");
    }

    #[tokio::test(start_paused = true)]
    async fn a_save_without_an_answer_is_tried_again_and_a_refusal_is_not() {
        let mut browser = Browser::open().await;
        browser.write("ab").await;
        browser.wait(600).await;
        browser
            .answer(Err(ApiError::new(0, "unreached", "AIHawk did not answer.")))
            .await;
        assert_eq!(
            browser.says(),
            "Not saved AIHawk did not answer. We try again by ourselves."
        );
        browser.wait(5_100).await;
        assert_eq!(browser.sent(), ["ab", "ab"]);
        browser
            .answer(Err(ApiError::new(400, "resume_too_long", "Shorten it.")))
            .await;
        assert_eq!(browser.says(), "Not saved Shorten it.");
        browser.wait(60_000).await;
        assert_eq!(browser.sent().len(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_page_that_is_left_is_saved_at_once() {
        let mut browser = Browser::open().await;
        browser.write("ab").await;
        browser.desk.is_open.replace(false);
        browser.draw().await;
        assert_eq!(browser.sent(), ["ab"]);
        let all = browser.dom.in_scope(ScopeId::ROOT, || UNDERWAY.peek().clone());
        assert!(
            all.iter().any(|round| round.peek().is_none()),
            "the next page can wait for it"
        );
        browser.answer(Ok(())).await;
        assert!(all.iter().all(|round| round.peek() == Some(&true)));
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_saved_once_saving_is_off() {
        let mut browser = Browser::open().await;
        browser.desk.written.borrow_mut().1 = false;
        browser.write("ab").await;
        browser.wait(9_000).await;
        browser.desk.is_open.replace(false);
        browser.draw().await;
        assert_eq!(browser.sent(), [""; 0]);
    }
}
