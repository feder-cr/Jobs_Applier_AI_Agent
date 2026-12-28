//! Where the checkout leads back to, for the website and for the terminal alike. It adds how it went as `status`. Coming
//! back is no proof of a payment: the bank confirms it, which can take a moment, and until then this page says so.
use crate::address::Said;
use crate::answer::{Head, here};
use crate::data::person::{Bought, purchase as read};
use crate::frame::Person;
use contract::{Purchase, PurchaseId, PurchaseStatus};
use dioxus::prelude::*;
use rules::next::sign_in_path;
use rules::words::{number, plural};
use std::time::Duration;
use ui::device::Moment;
use ui::{Alone, ButtonLink, Does, Empty, Look, News, Size, tell_hawk, use_listening};

/// How long it may take before the page says that nobody has to wait for it.
const LONG: Duration = Duration::from_secs(90);
const FIRST_LOOK: Duration = Duration::from_secs(3);
const SELDOM: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// There is none, or it is somebody else's.
    Unknown,
    /// The bank has not said anything yet.
    Waiting,
    Failed,
    Paid,
    Refunded,
}

/// `status` is what the checkout wrote into the address. Everybody can write there, so it never says that something was
/// paid, and it counts for nothing once we know better.
fn outcome(purchase: Option<&Purchase>, status: Option<&str>) -> Outcome {
    match purchase.map(|purchase| purchase.status) {
        None => Outcome::Unknown,
        Some(PurchaseStatus::Refunded) => Outcome::Refunded,
        Some(PurchaseStatus::Paid) => Outcome::Paid,
        Some(PurchaseStatus::Pending) if matches!(status, Some("failed" | "cancelled")) => Outcome::Failed,
        Some(PurchaseStatus::Pending) => Outcome::Waiting,
    }
}

/// The title and the words for a purchase whose money went back.
fn refunded(purchase: &Purchase) -> (&'static str, String) {
    let &Purchase {
        applications,
        taken_back,
        ..
    } = purchase;
    let title = if taken_back == applications {
        "This pack was refunded"
    } else {
        "This pack had a refund"
    };
    let what = match taken_back {
        0 => "Its applications were used already, so none are taken off your account.".to_owned(),
        all if all == applications => "Its applications are taken off your account.".to_owned(),
        some => format!(
            "{} of its {} applications are taken off your account.",
            number(some),
            number(applications)
        ),
    };
    (title, format!("The money goes back the way it came. {what}"))
}

#[component]
pub fn PackDone(purchase: Option<Said>, status: Option<Said>) -> Element {
    let is_known = try_use_context::<Person>().is_some();
    let id = purchase.map(|id| PurchaseId::new(id.0));
    rsx! {
        Head { title: "Your pack" }
        if is_known {
            Bill { key: "{id:?}", id, status: status.map(|status| status.0) }
        } else {
            // Paid from the terminal, in a browser that never signed in here. Nothing more can be said without knowing who
            // it is.
            Alone {
                h1 { "Back from the checkout" }
                SignedOut { has_purchase: id.is_some() }
            }
        }
    }
}

#[component]
fn SignedOut(has_purchase: bool) -> Element {
    let back = use_hook(here);
    let back = if has_purchase { back } else { "/packs".to_owned() };
    rsx! {
        p { class: "lead",
            "If you started in the terminal, go back there. It notices the payment by itself, within a minute, and shows what you have left. You can close this page."
        }
        div { class: "btns",
            ButtonLink { to: sign_in_path(Some(&back)), size: Size::Big, "Sign in to see it here" }
        }
    }
}

#[component]
fn Bill(id: Option<PurchaseId>, status: Option<String>) -> Element {
    let Person(mut me) = use_context();
    let asked = id.clone();
    let first = use_loader(move || {
        let id = asked.clone();
        async move {
            match id {
                Some(id) => read(id).await,
                None => Ok(None),
            }
        }
    })?;
    let mut bought = use_signal(|| first.cloned());
    let mut is_signed_out = use_signal(|| false);
    let mut is_late = use_signal(|| false);
    let mut asks = use_signal(|| false);
    let mut is_hidden = use_signal(|| false);

    let now = {
        let bought = bought.read();
        outcome(bought.as_ref().map(|bought| &bought.purchase), status.as_deref())
    };
    let look = use_callback(move |()| {
        let id = id.clone();
        async move {
            // The bank can also take a payment that failed at first.
            let is_open = matches!(now, Outcome::Waiting | Outcome::Failed);
            let Some(id) = id.filter(|_| is_open && !is_signed_out() && !asks()) else {
                return;
            };
            asks.set(true);
            match read(id).await {
                Ok(Some(now)) => bought.set(Some(now)),
                Err(refusal) if refusal.0.code == "signed_out" => is_signed_out.set(true),
                // Not an answer to this question, so the question stays.
                Ok(None) | Err(_) => {}
            }
            asks.set(false);
        }
    });
    use_effect(move || {
        spawn(async move {
            dioxus_timers::sleep(LONG).await;
            is_late.set(true);
        });
        spawn(async move {
            let mut pause = FIRST_LOOK;
            loop {
                dioxus_timers::sleep(pause).await;
                if !is_hidden() {
                    look.call(()).await;
                    pause = pause.mul_f64(1.4).min(SELDOM);
                }
            }
        });
    });
    // Someone who paid in another tab comes back and wants to know.
    let hear = use_callback(move |moment| {
        match moment {
            Moment::Hidden => is_hidden.set(true),
            Moment::Seen | Moment::Online => {
                is_hidden.set(false);
                spawn(look.call(()));
            }
            Moment::Leaving => {}
        }
        true
    });
    use_listening(move |device| device.on_moment(hear));
    use_effect(use_reactive!(|now| {
        if now == Outcome::Paid {
            tell_hawk(News::Done);
            let left = bought.peek().as_ref().and_then(|bought| bought.left);
            if let Some(left) = left.and_then(|left| u32::try_from(left).ok()) {
                me.write().left = Some(left);
            }
        }
    }));

    let bought = bought();
    let title = match (now, &bought) {
        _ if is_signed_out() => "Back from the checkout".to_owned(),
        (Outcome::Paid, Some(Bought { purchase, .. })) => {
            format!("{} added", plural(purchase.applications, "application"))
        }
        (Outcome::Refunded, Some(Bought { purchase, .. })) => refunded(purchase).0.to_owned(),
        (Outcome::Failed, _) => "The payment did not go through".to_owned(),
        (Outcome::Waiting, _) if is_late() => "Not confirmed yet".to_owned(),
        (Outcome::Waiting, _) => "Waiting for the payment".to_owned(),
        _ => "We do not know this purchase".to_owned(),
    };
    let does = match now {
        Outcome::Paid => Does::Hop,
        Outcome::Waiting => Does::LookAround,
        _ => Does::Sit,
    };
    let packs = |look| rsx! { ButtonLink { to: "/packs", look, size: Size::Big, "Your packs" } };
    rsx! {
        main { class: "one-empty", id: "page", "aria-live": "polite",
            Empty { title, does,
                if is_signed_out() {
                    SignedOut { has_purchase: true }
                } else {
                    match (now, bought) {
                        (Outcome::Paid, Some(Bought { left, .. })) => rsx! {
                            p {
                                if let Some(left) = left {
                                    "You have {number(left)} left. "
                                }
                                "If you bought it from the terminal, it is there too."
                            }
                            div { class: "btns",
                                ButtonLink { to: "/jobs", look: Look::Main, size: Size::Big, "Find jobs" }
                                {packs(Look::Plain)}
                            }
                        },
                        (Outcome::Refunded, Some(Bought { purchase, .. })) => rsx! {
                            p { {refunded(&purchase).1} }
                            div { class: "btns", {packs(Look::Plain)} }
                        },
                        (Outcome::Failed, _) => rsx! {
                            p { "Nothing was added and nothing was charged. Another card may work, or your bank can tell you why." }
                            div { class: "btns",
                                ButtonLink { to: "/packs", look: Look::Main, size: Size::Big, "Try again" }
                            }
                        },
                        (Outcome::Waiting, _) if is_late() => rsx! {
                            p { "If you paid, the applications are added as soon as the payment is confirmed. You do not need to wait here, and you do not need to pay again. If you left the checkout, nothing was charged." }
                            div { class: "btns", {packs(Look::Plain)} }
                        },
                        (Outcome::Waiting, _) => rsx! {
                            p { "This takes a few seconds, sometimes a minute." }
                        },
                        _ => rsx! {
                            Unknown {}
                            div { class: "btns", {packs(Look::Plain)} }
                        },
                    }
                }
            }
        }
    }
}

#[component]
fn Unknown() -> Element {
    let mine = use_loader(crate::data::person::places)?;
    rsx! {
        p { "It may belong to another account than {mine().email}. Sign in with the email you bought it with." }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Time;

    fn purchase(status: PurchaseStatus, taken_back: i64) -> Purchase {
        Purchase {
            purchase_id: "pur_1".into(),
            status,
            applications: 1000,
            taken_back,
            amount_cents: 6000,
            created_at: Time::new(""),
            paid_at: None,
        }
    }

    #[test]
    fn only_the_server_says_that_something_was_paid() {
        let (pending, paid) = (purchase(PurchaseStatus::Pending, 0), purchase(PurchaseStatus::Paid, 0));
        for said in [None, Some("succeeded"), Some("paid"), Some("processing")] {
            assert_eq!(outcome(Some(&pending), said), Outcome::Waiting, "{said:?}");
        }
        for said in ["failed", "cancelled"] {
            assert_eq!(outcome(Some(&pending), Some(said)), Outcome::Failed);
            assert_eq!(
                outcome(Some(&paid), Some(said)),
                Outcome::Paid,
                "a second try went through"
            );
        }
        assert_eq!(outcome(None, Some("succeeded")), Outcome::Unknown);
        let refunded = purchase(PurchaseStatus::Refunded, 0);
        assert_eq!(outcome(Some(&refunded), Some("succeeded")), Outcome::Refunded);
    }

    #[test]
    fn a_refund_says_what_is_taken_off() {
        let says = |taken_back| refunded(&purchase(PurchaseStatus::Refunded, taken_back));
        assert_eq!(says(1000).0, "This pack was refunded");
        assert!(says(1000).1.ends_with("Its applications are taken off your account."));
        assert_eq!(says(60).0, "This pack had a refund");
        assert!(
            says(60)
                .1
                .ends_with("60 of its 1,000 applications are taken off your account.")
        );
        assert!(says(0).1.contains("none are taken off"));
    }
}
