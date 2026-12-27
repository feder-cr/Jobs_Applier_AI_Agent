//! Who is signed in, with what, how it looks, and the way to have everything deleted.
use crate::answer::Head;
use crate::data::person::{account, agrees_to_delete, delete_data, sign_out_other};
use crate::data::{me, sign_out};
use crate::frame::Person;
use crate::when::{Now, use_now};
use contract::DeviceKey;
use dioxus::prelude::*;
use rules::ai_work::apps_in;
use rules::links::DELETE_WORDS;
use ui::{
    Act, Button, DarkSwitch, Dialog, Field, Icon, Look, Mark, One, Sign, Size, State, Thing, Trouble, say, use_act,
    use_dark, use_device,
};

/// Signing out of this browser.
#[derive(Clone, Copy, PartialEq)]
pub struct Leaving {
    act: Act,
    trouble: Signal<Option<String>>,
    pub leave: Callback<()>,
}

impl Leaving {
    pub fn is_busy(self) -> bool {
        self.act.is_busy()
    }

    pub fn trouble(self) -> Option<String> {
        (self.trouble)()
    }
}

pub fn use_leaving() -> Leaving {
    let device = use_device();
    let act = use_act();
    let mut trouble = use_signal(|| None);
    let leave = use_callback(move |()| {
        let device = device.clone();
        spawn(async move {
            if act.is_busy() {
                return;
            }
            trouble.set(None);
            match act.run(async { sign_out().await.map_err(Into::into) }).await {
                // Nobody was reached, so this browser still has its key, and must not look as if it had none.
                Err(refusal) if refusal.status == 0 => trouble.set(Some(refusal.message)),
                // A whole new page, so that nothing of theirs stays in the memory of this one, or in the tab.
                _ => {
                    device.forget_visit();
                    device.open("/");
                }
            }
        });
    });
    Leaving { act, trouble, leave }
}

/// What a line about something signed in shows: its picture and its name.
fn named(key: &DeviceKey) -> (Sign, String) {
    if key.current {
        return (Sign::Laptop, "This browser".to_owned());
    }
    if let Some((_, app)) = apps_in(std::slice::from_ref(key)).next() {
        return (Sign::App, app.to_owned());
    }
    let is_terminal = key.device.to_lowercase().contains("terminal");
    (
        if is_terminal { Sign::Terminal } else { Sign::Laptop },
        key.device.clone(),
    )
}

fn used(key: &DeviceKey, now: Now) -> String {
    let used = match &key.last_used_at {
        _ if key.current => "Used now".to_owned(),
        Some(at) => format!("Used {}", now.ago(at)),
        None => "Not used yet".to_owned(),
    };
    format!("{used}, added {}", now.ago(&key.created_at))
}

#[component]
pub fn Account() -> Element {
    let mut mine = use_loader(account)?;
    let now = use_now();
    let act = use_act();
    let leaving = use_leaving();
    let mut asking = use_signal(|| None::<DeviceKey>);
    let mut trouble = use_signal(|| None::<String>);
    let mut keys = mine().keys;
    keys.sort_by_key(|key| !key.current);
    let sign_out = move |()| {
        spawn(async move {
            let Some(key) = asking().filter(|_| !act.is_busy()) else {
                return;
            };
            let (id, (_, name)) = (key.key_id.clone(), named(&key));
            let answer = act
                .run(async { sign_out_other(id.into_string()).await.map_err(Into::into) })
                .await;
            asking.set(None);
            trouble.set(answer.as_ref().err().map(|refusal| refusal.message.clone()));
            if answer.is_ok() {
                mine.write().keys.retain(|one| one.key_id != key.key_id);
                say(format!("{name} is signed out."));
            }
        });
    };
    let asked = asking().map(|key| named(&key).1).unwrap_or_default();
    rsx! {
        Head { title: "Account" }
        One {
            h1 { "Account" }
            p { class: "lead", "You are signed in as {mine().email}." }
            section {
                h2 { "How it looks" }
                div { class: "line-switch plain",
                    span { "Dark mode" }
                    DarkSwitch { class: "switch-btn", aria_label: "Dark mode" }
                }
                Trouble { words: use_dark().trouble() }
            }
            section { id: "devices",
                h2 { "Signed in as you" }
                p { class: "soft", "Everything that can use AIHawk as you. Sign out what you do not know." }
                ul { class: "things",
                    for key in keys {
                        Line { key: "{key.key_id}", device: key.clone(), now, leaving, onsignout: move |()| asking.set(Some(key.clone())) }
                    }
                }
                Trouble { words: trouble().or_else(|| leaving.trouble()) }
            }
            section { id: "data",
                h2 { "Your data" }
                p {
                    "AIHawk keeps your "
                    Link { class: "link", to: "/resume", "resume" }
                    ", your "
                    Link { class: "link", to: "/profile", "details" }
                    ", your "
                    Link { class: "link", to: "/inbox", "inbox" }
                    " and your "
                    Link { class: "link", to: "/applications", "applications" }
                    ". The "
                    a { class: "link", href: "/privacy", "privacy policy" }
                    " says why, and who gets what."
                }
                DeleteData {}
            }
        }
        Dialog {
            id: "sign-out",
            open: asking().is_some(),
            title: "Sign it out?",
            onclose: move |()| asking.set(None),
            onsubmit: sign_out,
            foot: rsx! {
                Button { look: Look::Bad, size: Size::Big, submit: true, busy: act.is_busy().then_some("Signing out"), "Sign out" }
                Button { size: Size::Big, onclick: move |_| asking.set(None), "Keep it" }
            },
            p { "{asked} stops working with AIHawk at once. Applications it started go on. To use it again, sign in there again." }
        }
    }
}

#[component]
fn Line(device: DeviceKey, now: Now, leaving: Leaving, onsignout: EventHandler<()>) -> Element {
    let (sign, name) = named(&device);
    let is_current = device.current;
    let leave = move |_| {
        if is_current {
            leaving.leave.call(())
        } else {
            onsignout.call(())
        }
    };
    let busy = (is_current && leaving.is_busy()).then_some("Signing out");
    rsx! {
        Thing {
            mark: rsx! { Icon { sign } },
            name: rsx! { b { "{name}" } },
            says: used(&device, now),
            end: rsx! {
                Button { busy, onclick: leave,
                    "Sign out"
                    span { class: "sr", " {name}" }
                }
            },
        }
    }
}

#[component]
fn DeleteData() -> Element {
    let Person(mut person) = use_context();
    let device = use_device();
    let act = use_act();
    let mut open = use_signal(|| false);
    let mut typed = use_signal(String::new);
    let mut trouble = use_signal(|| None::<String>);
    let mut goes_on = use_signal(|| false);
    let close = use_callback(move |()| {
        open.set(false);
        typed.set(String::new());
        trouble.set(None);
    });
    let erase = move |()| {
        let device = device.clone();
        spawn(async move {
            if !agrees_to_delete(&typed()) || act.is_busy() {
                return;
            }
            trouble.set(None);
            match act.run(async { delete_data(typed()).await.map_err(Into::into) }).await {
                Ok(deleted) => {
                    // What was typed on other pages and not saved is theirs, too, and would be saved again.
                    device.forget_visit();
                    close.call(());
                    goes_on.set(!deleted.done);
                    if deleted.done {
                        say("Your data is deleted.");
                    }
                    // Their name is gone as well.
                    if let Ok(Some(now)) = me().await {
                        person.set(now);
                    }
                }
                Err(refusal) => {
                    trouble.set(Some(refusal.message));
                    device.focus("#typed");
                }
            }
        });
    };
    rsx! {
        p { class: "gap", "Deleting erases all of it. Your account stays, with the applications you bought. Companies keep what they already received." }
        Button { look: Look::Bad, onclick: move |_| open.set(true), "Delete my data" }
        div { role: "status",
            if goes_on() {
                p { class: "gap",
                    State { mark: Mark::Work, "What was here is deleted." }
                }
                p { class: "soft", "The rest is deleted as soon as nothing of yours is being sent any more. That happens by itself, so there is nothing left for you to do." }
            }
        }
        Dialog {
            id: "delete",
            open: open(),
            title: "Delete everything about you?",
            onclose: close,
            onsubmit: erase,
            foot: rsx! {
                Button { look: Look::Bad, size: Size::Big, submit: true, disabled: !agrees_to_delete(&typed()), busy: act.is_busy().then_some("Deleting it"), "Delete my data" }
                Button { size: Size::Big, onclick: move |_| close.call(()), "Keep it" }
            },
            p { "This cannot be undone. Applications that have not been sent yet are stopped, and stay used. One that is being sent right now may still reach the company. Your AIHawk address goes too, so companies can no longer write to you there." }
            Field { id: "typed", label: "Type “{DELETE_WORDS}” to go on", value: typed(), wrong: trouble(), oninput: move |to| typed.set(to), autocomplete: "off", autocapitalize: "none", "data-start": "true" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Time;

    #[test]
    fn everything_that_is_signed_in_has_a_name_that_people_know() {
        let key = |device: &str, current| DeviceKey {
            key_id: "key_1".into(),
            device: device.into(),
            created_at: Time::new(""),
            last_used_at: None,
            current,
        };
        let named = |device, current| named(&key(device, current));
        assert_eq!(named("AIHawk website", true), (Sign::Laptop, "This browser".into()));
        assert_eq!(named("AIHawk website", false), (Sign::Laptop, "AIHawk website".into()));
        assert_eq!(named("Claude (MCP)", false), (Sign::App, "Claude".into()));
        let terminal = "AIHawk terminal on ada-laptop";
        assert_eq!(named(terminal, false), (Sign::Terminal, terminal.into()));
    }
}
