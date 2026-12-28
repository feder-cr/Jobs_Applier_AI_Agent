//! How many applications are left, the packs with their prices, and what was bought.
use crate::answer::Head;
use crate::data::person::{Shop, buy, packs};
use crate::when::use_now;
use contract::{Account, Pack, Purchase, PurchaseStatus};
use dioxus::prelude::*;
use rules::words::{dollars, number, plural};
use ui::device::Moment;
use ui::{Button, Icon, Look, One, Place, Size, Thing, Trouble, use_act, use_device, use_listening};

/// What there is to say of what is left.
fn lead(account: &Account) -> Option<String> {
    let left = &account.applications_left;
    match (left.free, left.paid) {
        (free, paid) if free > 0 && paid > 0 => Some(format!("{} free and {} bought.", number(free), number(paid))),
        (1, _) => Some("It is a free one. It has no end date.".to_owned()),
        (free, _) if free > 0 => Some(format!("All {} are free ones. They have no end date.", number(free))),
        (_, paid) if paid > 0 => None,
        _ => account
            .packs_on_sale
            .then(|| "A pack lets you go on applying.".to_owned()),
    }
}

/// What became of a purchase: "Paid", "Refunded, 60 taken back".
fn became(one: &Purchase) -> String {
    let words = match one.status {
        PurchaseStatus::Pending => "Not paid",
        PurchaseStatus::Paid => "Paid",
        PurchaseStatus::Refunded => "Refunded",
    };
    if one.taken_back > 0 && one.taken_back < one.applications {
        format!("{words}, {} taken back", number(one.taken_back))
    } else {
        words.to_owned()
    }
}

#[component]
pub fn Packs() -> Element {
    let shop = use_loader(packs)?;
    let now = use_now();
    let Shop { account, bought } = shop();
    rsx! {
        Head { title: "Packs" }
        One {
            h1 { "{plural(account.applications_left.total, \"application\")} left" }
            if let Some(lead) = lead(&account) {
                p { class: "lead", "{lead}" }
            }
            section {
                h2 { "Buy a pack" }
                if account.packs_on_sale {
                    Buy { packs: account.packs, price: account.price_cents }
                } else {
                    p { "Packs are not on sale yet." }
                }
                p { class: "soft under-pay",
                    "An application that fails is not charged, and neither is one you decide not to send."
                    if account.packs_on_sale {
                        " You pay on the checkout page that opens, which also shows any tax. AIHawk never sees your card. Nothing renews by itself."
                    }
                }
            }
            if !bought.is_empty() {
                section {
                    h2 { "What you bought" }
                    ul { class: "things",
                        for one in bought {
                            Thing {
                                key: "{one.purchase_id}",
                                mark: rsx! { Icon { sign: Place::Packs.sign() } },
                                name: rsx! { b { {plural(one.applications, "application")} } },
                                says: "{became(&one)}, {now.moment(one.paid_at.as_ref().unwrap_or(&one.created_at))}",
                                end: rsx! { span { {dollars(one.amount_cents)} } },
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Buy(packs: Vec<Pack>, price: i64) -> Element {
    let device = use_device();
    let act = use_act();
    let first = packs.get(1).or(packs.first()).map(|pack| pack.applications);
    let mut size = use_signal(|| first);
    let mut leaves = use_signal(|| false);
    let mut trouble = use_signal(|| None::<String>);
    // Who comes back from the checkout with the button of the browser finds this page as they left it.
    let hear = use_callback(move |moment| {
        if moment == Moment::Seen {
            leaves.set(false);
        }
        true
    });
    use_listening(move |device| device.on_moment(hear));
    let chosen = packs.iter().find(|pack| Some(pack.applications) == size()).cloned();
    let pay = chosen
        .as_ref()
        .map(|pack| format!("Pay {}", dollars(pack.amount_cents)));
    let go = move |event: FormEvent| {
        event.prevent_default();
        let (device, chosen) = (device.clone(), chosen.clone());
        spawn(async move {
            let Some(Pack { applications, .. }) = chosen else {
                return;
            };
            if act.is_busy() || leaves() {
                return;
            }
            trouble.set(None);
            match act.run(async { buy(applications).await.map_err(Into::into) }).await {
                Ok(checkout) => {
                    // It stays pressed while the browser goes there.
                    leaves.set(true);
                    device.open(&checkout);
                }
                Err(refusal) => trouble.set(Some(refusal.message)),
            }
        });
    };
    rsx! {
        form { onsubmit: go,
            fieldset { class: "packs",
                legend { class: "sr", "Pack" }
                for Pack { applications , amount_cents } in packs {
                    label { key: "{applications}", class: "pack",
                        input {
                            class: "box",
                            r#type: "radio",
                            name: "pack",
                            value: "{applications}",
                            checked: size() == Some(applications),
                            onchange: move |_| size.set(Some(applications)),
                        }
                        span { {plural(applications, "application")} }
                        b { {dollars(amount_cents)} }
                    }
                }
            }
            div { class: "save",
                Button {
                    look: Look::Main,
                    size: Size::Big,
                    class: "pay-go",
                    submit: true,
                    busy: (act.is_busy() || leaves()).then_some("Opening"),
                    {pay.unwrap_or_else(|| "Pay".to_owned())}
                }
                p { class: "soft", "{dollars(price)} for each application" }
            }
            Trouble { words: trouble() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{ApplicationsLeft, Ready, Time};

    fn account(free: i64, paid: i64, packs_on_sale: bool) -> Account {
        Account {
            email: "ada@example.com".into(),
            applications_left: ApplicationsLeft {
                free,
                paid,
                total: free + paid,
            },
            has_bought: paid > 0,
            price_cents: 6,
            packs: vec![],
            packs_on_sale,
            ready: Ready {
                resume: true,
                details: true,
                missing: vec![],
                to_check: false,
            },
        }
    }

    #[test]
    fn what_is_free_and_what_was_bought_is_told_apart_only_where_there_are_both() {
        let says = |free, paid| lead(&account(free, paid, true));
        assert_eq!(
            says(15, 0).as_deref(),
            Some("All 15 are free ones. They have no end date.")
        );
        assert_eq!(says(1, 0).as_deref(), Some("It is a free one. It has no end date."));
        assert_eq!(says(15, 1250).as_deref(), Some("15 free and 1,250 bought."));
        assert_eq!(says(0, 212), None);
        assert_eq!(says(0, 0).as_deref(), Some("A pack lets you go on applying."));
        assert_eq!(lead(&account(0, 0, false)), None, "there is none to buy");
    }

    #[test]
    fn a_purchase_says_what_became_of_it() {
        let bought = |status, taken_back| {
            became(&Purchase {
                purchase_id: "pur_1".into(),
                status,
                applications: 100,
                taken_back,
                amount_cents: 600,
                created_at: Time::new(""),
                paid_at: None,
            })
        };
        assert_eq!(bought(PurchaseStatus::Pending, 0), "Not paid");
        assert_eq!(bought(PurchaseStatus::Paid, 0), "Paid");
        assert_eq!(bought(PurchaseStatus::Refunded, 60), "Refunded, 60 taken back");
        assert_eq!(
            bought(PurchaseStatus::Refunded, 100),
            "Refunded",
            "all of it is no part of it"
        );
    }
}
