//! On a phone: the places that do not fit in the bar at its foot.
use super::account::use_leaving;
use crate::answer::Head;
use crate::data::person::places;
use crate::frame::Person;
use contract::{AiPlan, AiProviderId};
use dioxus::prelude::*;
use rules::ai_work::plan_name;
use rules::words::plural;
use ui::{DarkSwitch, Icon, One, Place, Sign, Trouble, use_dark};

#[component]
pub fn You() -> Element {
    let mine = use_loader(places)?;
    let Person(me) = use_context();
    let leaving = use_leaving();
    let left = me()
        .left
        .map(|left| format!("{} left", plural(left.into(), "application")));
    let ai = mine().ai.map(|provider| match provider {
        AiProviderId::ChatgptPlan => plan_name(AiPlan::Chatgpt),
        AiProviderId::ClaudePlan => plan_name(AiPlan::Claude),
    });
    let all = [
        (Place::Packs, left, "Buy a pack"),
        (Place::Profile, None, ""),
        (Place::Ai, None, ai.unwrap_or_default()),
        (Place::Connect, None, ""),
        (Place::Account, None, ""),
    ];
    rsx! {
        Head { title: "You" }
        One { back: false,
            h1 { {me().name} }
            if me().name != mine().email {
                p { class: "lead", {mine().email} }
            }
            ul { class: "places",
                for (place , name , says) in all {
                    li { key: "{place.path()}",
                        Link { class: "part-row", to: place.path(),
                            Icon { sign: place.sign() }
                            b { {name.unwrap_or_else(|| place.name().to_owned())} }
                            span { class: "soft", "{says}" }
                            Icon { sign: Sign::Next, small: true }
                        }
                    }
                }
                li {
                    DarkSwitch { class: "part-row",
                        Icon { sign: Sign::Moon }
                        b { "Dark mode" }
                    }
                }
                li {
                    button {
                        class: "part-row",
                        r#type: "button",
                        "aria-busy": leaving.is_busy().then_some("true"),
                        onclick: move |_| leaving.leave.call(()),
                        Icon { sign: Sign::Exit }
                        b { "Sign out" }
                    }
                }
            }
            Trouble { words: use_dark().trouble().or_else(|| leaving.trouble()) }
        }
    }
}
