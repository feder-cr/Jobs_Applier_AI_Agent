//! The hawk: a young sparrowhawk with one yellow eye. It shows what happens and never says it.
//!
//! Each movement is one class on the drawing, and aihawk.css moves the parts. One bird moves at a time. With less motion
//! asked for it keeps still in the pose of its class, and does not fly.
use crate::device::device;
use dioxus::core::spawn_forever;
use dioxus::prelude::*;
use std::rc::Rc;
use std::time::Duration;

/// From 40 px: bars, feathers, toes, the base of the beak.
const LARGE: &str = r#"<g class="hawk-bird"><path class="hawk-legs" d="M26.5 55V60M23 62.3L26.5 60L26.7 62.8M26.5 60L30.4 62.3M38 55V60M34.5 62.3L38 60L38.2 62.8M38 60L41.9 62.3"/><g class="hawk-body"><path class="hawk-dark" d="M15 45L3.2 55.8C1.6 57.6 2.7 60 5 59.7L24 56Z"/><path class="hawk-back" d="M20 28.5C12.5 32.5 8.5 39 9 46C9.6 53.5 17.5 58.3 29.5 58.3C42.5 58.3 50.5 51.5 50.3 42.5C50 37 48 33 45 29Z"/><path class="hawk-breast" d="M47.5 31C50.2 34.5 51.2 38.8 51 43C50.5 52.5 42.3 58.7 30 58.5C25.5 49.5 25.5 38.5 31.5 31Z"/><path class="hawk-bars" d="M36 43Q42 45.6 48.3 42.7M34 48.2Q40.8 50.8 47 47.6M36 53.2Q39.8 54.2 43.3 52.9"/><path class="hawk-dark hawk-wing" d="M15.5 32C24.5 31.5 30.5 37 29.8 44C29 50.8 20.5 54 5.2 57.3C9.2 52.8 8.3 48.5 8.4 44C8.6 37.5 10.5 32.4 15.5 32Z"/><path class="hawk-feathers" d="M13 50.6Q20 49.2 23.8 45.2M13.5 44.6Q19.3 43.4 22.3 40"/></g><g class="hawk-head"><path class="hawk-back" d="M16.9 23.3C16.1 10.2 24.5 2 35.4 2C45.2 2 51.8 8.3 52.3 17.8C52.5 22.7 51.6 27.1 49.1 30.6C45.8 35.3 40.3 37.5 33.3 37.5C23.4 37.5 17.4 32 16.9 23.3Z"/><path class="hawk-breast" d="M51.4 26.3C46.3 33 37.1 34.1 28.9 30C27 32 26.2 34.1 26 36.3C28.1 37.5 30.5 38 33.3 38C40.6 38 46.3 35.8 49.6 31C50.5 29.6 51.1 28.1 51.4 26.3Z"/><circle class="hawk-iris" cx="38" cy="21.2" r="8.5"/><g class="hawk-pupil"><circle class="hawk-ink" cx="39.3" cy="22" r="6"/><circle class="hawk-glint" cx="41.6" cy="19.8" r="1.9"/></g><path class="hawk-back hawk-lid" d="M28.9 10.5H47.2V28.5Q38 33 28.9 28.5Z"/><path class="hawk-shut" d="M31.3 22.5Q38 27.8 44.7 22.5"/><path class="hawk-glad" d="M31.3 25Q38 17.3 44.7 25"/><path class="hawk-dark hawk-brow" d="M26.4 12.7C32.7 9 44.7 10.3 52.2 17.6C51.8 19 50.7 19.3 49.6 18.9C42 14.8 34.3 14 27.6 15.4C25.3 15.9 24.5 13.8 26.4 12.7Z"/><path class="hawk-beak" d="M50.1 17.3C58.3 16.7 63.6 22.2 61.8 32.5C60 29.2 56.1 28.4 51.2 29C48.6 25.2 48.5 21.1 50.1 17.3Z"/><path class="hawk-cere" d="M50.1 17.3C51.4 17.2 52.4 17.3 53.4 17.5C54.2 20 53 20.9 52.5 22.9C52 25.1 52.8 27.4 52.4 28.9L51.2 29C48.6 25.2 48.5 21.1 50.1 17.3Z"/></g></g>"#;
/// Under 40 px: fewer and thicker shapes.
const SMALL: &str = r#"<g class="hawk-bird"><path class="hawk-legs" d="M26 55V61M22.5 61.5H29.5M39 55V61M35.5 61.5H42.5"/><g class="hawk-body"><path class="hawk-back" d="M18 28C10 33 7 40 7.5 47C8.2 54.5 17 58.5 29.5 58.5C43 58.5 51 52 50.8 42.5C50.6 37 49 33 46 29Z"/><path class="hawk-breast" d="M48 30C51 34 51.8 38.8 51.6 43C51 52.7 42.5 59 30 58.7C24.5 49.5 25 38 31.5 30Z"/><path class="hawk-dark hawk-wing" d="M14.5 32C24 31 30.5 36.5 30 43.5C29.2 51.5 18.5 56 1.5 59.5C6 54 6.5 49 6.8 43.5C7.2 37 9.5 32.5 14.5 32Z"/></g><g class="hawk-head"><path class="hawk-back" d="M15 23.5C14.3 9.5 23 1.5 34.5 1.5C45.3 1.5 51.6 8.3 52.3 18C52.7 24.5 51.3 29.5 48.5 32.8C45 37 40 39 33 39C22.5 39 15.6 33.5 15 23.5Z"/><circle class="hawk-iris" cx="35.5" cy="22.5" r="10.3"/><g class="hawk-pupil"><circle class="hawk-ink" cx="37.3" cy="24" r="5.6"/></g><path class="hawk-back hawk-lid" d="M24.5 10H46.5V32Q35.5 37 24.5 32Z"/><path class="hawk-shut" d="M27.5 23.5Q35.5 30 43.5 23.5"/><path class="hawk-glad" d="M27.5 27.5Q35.5 18 43.5 27.5"/><path class="hawk-dark hawk-brow" d="M21.5 8.5L51 14.5L50.5 19.3L24 13.6Z"/><path class="hawk-beak" d="M49 16.5C59 15 65 22 62.8 35C60.3 30.3 55.5 29.7 50 30.8C46.8 26.5 46.8 20.7 49 16.5Z"/></g></g>"#;
/// On the wing, with what it carries. 88 by 92.
const FLYING: &str = r#"<g class="hawk-bird"><g class="hawk-flap hawk-flap-far"><path class="hawk-far" d="M46 34L50 13M49 34L58 16M51 35L62 22"/></g><path class="hawk-tail" d="M22 43L6 45.5"/><path class="hawk-back" d="M56 17.5C67 16.5 76 23.5 76 33.5C76 45 63 53 46 53C30 53 17 49 17 43C17 38 29 36 38 31C44 27.6 46 18.5 56 17.5Z"/><path class="hawk-breast" d="M76.3 34.5C70 42 60.5 41.5 53.5 37.5C46 43.5 34 47.5 21.5 48.3C27.5 51.7 36 53.6 46 53.6C62.5 53.6 75.5 46.5 76.3 34.5Z"/><path class="hawk-legs" d="M41 52.5L42 59.5M39.5 58.5L42 59.5L44.5 58M51 52.5L52 59.5M49.5 58.5L52 59.5L54.5 58"/><g class="hawk-load"><rect class="hawk-paper" x="33.5" y="59" width="27" height="31" rx="3"/><path class="hawk-lines" d="M39 67h9M39 72.5h16M39 78h16"/><path class="hawk-tick" d="M47.5 83.5l2.3 2.3 4.5-4.8"/><path class="hawk-legs" d="M42 58v3.5M52 58v3.5"/></g><g class="hawk-head" transform="translate(23.3 10)"><circle class="hawk-iris" cx="38" cy="21.2" r="8.5"/><g class="hawk-pupil"><circle class="hawk-ink" cx="39.3" cy="22" r="6"/><circle class="hawk-glint" cx="41.6" cy="19.8" r="1.9"/></g><path class="hawk-dark hawk-brow" d="M26.4 12.7C32.7 9 44.7 10.3 52.2 17.6C51.8 19 50.7 19.3 49.6 18.9C42 14.8 34.3 14 27.6 15.4C25.3 15.9 24.5 13.8 26.4 12.7Z"/><path class="hawk-beak" d="M50.1 17.3C58.3 16.7 63.6 22.2 61.8 32.5C60 29.2 56.1 28.4 51.2 29C48.6 25.2 48.5 21.1 50.1 17.3Z"/><path class="hawk-cere" d="M50.1 17.3C51.4 17.2 52.4 17.3 53.4 17.5C54.2 20 53 20.9 52.5 22.9C52 25.1 52.8 27.4 52.4 28.9L51.2 29C48.6 25.2 48.5 21.1 50.1 17.3Z"/></g><g class="hawk-flap"><path class="hawk-tail" d="M41 39L21 9M37 40L14 18M33 41L12 28"/></g></g>"#;

/// What it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Does {
    /// Sits. It blinks, and now and then tilts its head.
    #[default]
    Sit,
    /// Looks around: while jobs are looked for, and on a page that is not there.
    LookAround,
    /// Up to the question that is still open.
    LookUp,
    /// Down at what is typed.
    LookDown,
    /// Hops, once, and sits again: jobs were found, the last question has its answer, a step is done.
    Hop,
    /// Comes down, once, and sits: on the page that says where the application went.
    Land,
    /// Sleeps: nothing is here yet, nothing was found.
    Sleep,
}

impl Does {
    fn class(self) -> &'static str {
        match self {
            Does::Sit => "hawk hawk-alive",
            // Up as well, which is all that is seen of it with less motion.
            Does::LookAround => "hawk does-look loops looks-up",
            Does::LookUp => "hawk hawk-alive looks-up",
            Does::LookDown => "hawk hawk-alive looks-down",
            Does::Hop => "hawk does-hop",
            Does::Land => "hawk does-land",
            Does::Sleep => "hawk does-sleep",
        }
    }

    fn is_once(self) -> bool {
        matches!(self, Does::Hop | Does::Land)
    }
}

/// Never over 96. It stands beside words that say the same, so nobody has to see it.
#[component]
pub fn Hawk(size: u32, #[props(default)] does: Does) -> Element {
    let mut done = use_signal(|| false);
    // A new movement begins from the start.
    use_effect(use_reactive!(|does| done.set(!does.is_once())));
    let now = if done() && does.is_once() { Does::Sit } else { does };
    rsx! {
        svg {
            class: now.class(),
            width: "{size}",
            height: "{size}",
            view_box: "0 0 64 64",
            "aria-hidden": "true",
            onanimationend: move |_| done.set(true),
            dangerous_inner_html: if size < 40 { SMALL } else { LARGE },
        }
    }
}

/// What the hawk beside the name hears about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// The app looks for jobs.
    Looking,
    /// Jobs were found.
    Found,
    /// A step is done.
    Done,
    /// It was nothing, or it did not work. The hawk makes nothing of it.
    Nothing,
}

/// How many news there were, and what the hawk does since the last one.
static HEARD: GlobalSignal<(u32, Does)> = Signal::global(Default::default);

/// Tells the hawk beside the name.
pub fn tell_hawk(news: News) {
    let does = match news {
        News::Looking => Does::LookAround,
        News::Found | News::Done => Does::Hop,
        News::Nothing => Does::Sit,
    };
    let count = HEARD.peek().0 + 1;
    *HEARD.write() = (count, does);
}

/// The hawk beside the name.
#[component]
pub(crate) fn HearingHawk() -> Element {
    let (count, does) = HEARD();
    // News from before it was there is told, but only once.
    use_drop(|| {
        if HEARD.peek().1.is_once() {
            HEARD.write().1 = Does::Sit;
        }
    });
    rsx! {
        // Another one for each news, so that two hops in a row are two.
        for _ in [()] {
            Hawk { key: "{count}", size: 28, does }
        }
    }
}

const GONE_AFTER: Duration = Duration::from_millis(1450);

/// Where the bird in flight starts, and how large it is.
static FLIES: GlobalSignal<Option<(f64, f64, u32)>> = Signal::global(|| None);

/// The hawk that carries an application away, once, from the place where it sat.
#[derive(Clone, Copy, PartialEq)]
pub struct Flight {
    perch: Signal<Option<Rc<MountedData>>>,
    away: Signal<bool>,
}

pub fn use_flight() -> Flight {
    Flight {
        perch: use_signal(|| None),
        away: use_signal(|| false),
    }
}

impl Flight {
    /// While it is away its place is empty. The form around it has the class `is-leaving` then, so that the hawk does not
    /// fly through the words.
    pub fn is_away(self) -> bool {
        (self.away)()
    }

    /// Flies off, and comes back to the caller when it is gone. Then the page changes.
    pub async fn carry_off(self, size: u32) {
        let perch = self.perch.peek().clone();
        let Some(perch) = perch.filter(|_| !device().is_calm()) else {
            return;
        };
        let Ok(from) = perch.get_client_rect().await else {
            return;
        };
        self.fly(from.origin.x, from.origin.y - 30.0, size).await;
    }

    async fn fly(mut self, left: f64, top: f64, size: u32) {
        self.away.set(true);
        *FLIES.write() = Some((left, top, size));
        // Also for who leaves the page meanwhile.
        spawn_forever(async {
            dioxus_timers::sleep(GONE_AFTER).await;
            *FLIES.write() = None;
        });
        dioxus_timers::sleep(GONE_AFTER).await;
        self.away.set(false);
    }
}

/// The hawk in its place, from where it can fly off.
#[component]
pub fn Perch(flight: Flight, does: Does, #[props(default = 36)] size: u32) -> Element {
    let mut place = flight.perch;
    rsx! {
        span { class: if flight.is_away() { "perch is-empty" } else { "perch" }, onmounted: move |at| place.set(Some(at.data())),
            Hawk { size, does }
        }
    }
}

/// The bird on the wing, over everything. It has to stand outside of what scrolls.
#[component]
pub(crate) fn InFlight() -> Element {
    let Some((left, top, size)) = FLIES() else {
        return rsx! {};
    };
    rsx! {
        div { class: "flight", "aria-hidden": "true", left: "{left}px", top: "{top}px",
            svg {
                class: "hawk hawk-flying does-carry",
                width: "{size * 88 / 64}",
                height: "{size * 92 / 64}",
                view_box: "0 0 88 92",
                dangerous_inner_html: FLYING,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Page;

    #[test]
    fn what_plays_once_ends_and_the_rest_goes_on() {
        let once = [Does::Hop, Does::Land];
        for does in [Does::Sit, Does::LookAround, Does::LookUp, Does::LookDown, Does::Sleep] {
            assert!(!does.is_once(), "{does:?}");
        }
        assert!(once.into_iter().all(Does::is_once));
    }

    #[tokio::test(start_paused = true)]
    async fn news_is_told_once_also_from_before_the_hawk_was_there() {
        fn app() -> Element {
            let mut there = use_signal(|| false);
            rsx! {
                button { onclick: move |_| there.toggle(), "Go" }
                if there() { HearingHawk {} }
            }
        }
        let mut page = Page::open(app).await;
        page.inside(|| tell_hawk(News::Found));
        page.press("Go").await;
        assert!(page.has(".does-hop"));
        page.press("Go").await;
        page.press("Go").await;
        assert!(page.has(".hawk-alive") && !page.has(".does-hop"));
        page.inside(|| tell_hawk(News::Looking));
        page.wait(0).await;
        assert!(page.has(".does-look"));
        page.inside(|| tell_hawk(News::Nothing));
        page.wait(0).await;
        assert!(!page.has(".does-look"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_hop_ends_and_the_next_one_is_a_hop_again() {
        fn app() -> Element {
            rsx! { HearingHawk {} }
        }
        let mut page = Page::open(app).await;
        for _ in 0..2 {
            page.inside(|| tell_hawk(News::Done));
            page.wait(0).await;
            assert!(page.has(".does-hop"));
            page.animated(".hawk").await;
            assert!(page.has(".hawk-alive") && !page.has(".does-hop"));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn who_leaves_while_it_flies_leaves_no_bird_behind() {
        #[component]
        fn Sends() -> Element {
            let flight = use_flight();
            rsx! {
                button { onclick: move |_| flight.fly(0.0, 0.0, 36), "Send" }
            }
        }
        fn app() -> Element {
            let mut there = use_signal(|| true);
            rsx! {
                button { onclick: move |_| there.set(false), "Go" }
                if there() { Sends {} }
                InFlight {}
            }
        }
        let mut page = Page::open(app).await;
        page.press("Send").await;
        assert!(page.has(".flight"));
        page.press("Go").await;
        page.wait(2_000).await;
        assert!(!page.has(".flight"));
    }
}
