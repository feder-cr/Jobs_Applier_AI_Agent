//! The foot of a form: one yellow button that is never dead, and the hawk beside the words.
use super::decide::Foot;
use dioxus::prelude::*;
use std::time::Duration;
use ui::{Button, Does, Flight, Look, Perch, Size};

/// A press that lands so soon after the last answer was meant for the answer, or for the page before this one.
const GUARD: Duration = Duration::from_millis(700);

/// While true, the yes is not taken. It is, until the form has been ready for a moment. `turn` is another number when
/// something else was put before the person than what they were reading, and then the moment begins again.
pub fn use_guard(is_ready: bool, turn: u32) -> ReadSignal<bool> {
    let mut is_guarded = use_signal(|| true);
    let mut wait = use_signal(|| None::<dioxus::core::Task>);
    use_effect(use_reactive!(|(is_ready, turn)| {
        _ = turn;
        if let Some(wait) = wait.take() {
            wait.cancel();
        }
        is_guarded.set(true);
        if is_ready {
            wait.set(Some(spawn(async move {
                dioxus_timers::sleep(GUARD).await;
                is_guarded.set(false);
            })));
        }
    }));
    is_guarded.into()
}

#[component]
pub fn FormFoot(
    foot: Foot,
    /// Something is still missing.
    is_open: bool,
    /// What the button does: goes to the next question, or sends.
    button: &'static str,
    busy: Option<&'static str>,
    onpress: EventHandler<()>,
    flight: Flight,
    /// Beside it, the way out.
    children: Element,
) -> Element {
    // It hops once for the last answer, and not for a form that came complete.
    let mut was_open = use_signal(|| is_open);
    use_effect(use_reactive!(|is_open| if is_open {
        was_open.set(true)
    }));
    let does = match (is_open, was_open()) {
        (true, _) => Does::LookUp,
        (false, true) => Does::Hop,
        (false, false) => Does::Sit,
    };
    rsx! {
        div { class: "act",
            div { class: "act-in",
                Button { look: Look::Main, size: Size::Big, busy, onclick: move |_| onpress.call(()), "{button}" }
                Perch { flight, does }
                p { class: "act-say", role: "status",
                    b { "{foot.count}" }
                    span { class: foot.is_wrong.then_some("wrong"), "{foot.says}" }
                }
                {children}
            }
        }
    }
}
