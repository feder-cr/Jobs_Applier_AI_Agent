//! Signing in: an address, then the code that was sent to it. There is no password, and no other page to make an account.
use crate::address::Said;
use crate::answer::{GoOn, Head};
use crate::data::{signed_in, start_sign_in, verify_sign_in};
use contract::{ApiError, SignInStarted};
use dioxus::prelude::*;
use rules::next::{HOME, after_sign_in, safe_next, why_sign_in};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use ui::device::Keeping;
use ui::{Alone, Button, Does, Field, Look, Size, use_act, use_device};

const RESEND_AFTER: f64 = 45_000.0;
const DIGITS: usize = 8;
/// A phone may drop this page while the person looks at their mail, so what the code belongs to is kept in the tab.
const KEPT: &str = "aihawk-sign-in";

/// A code that is on its way.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Sent {
    #[serde(flatten)]
    started: SignInStarted,
    email: String,
    /// When it was asked for, in milliseconds.
    at: f64,
}

impl Sent {
    fn works(&self) -> bool {
        now() - self.at < self.started.expires_in_seconds as f64 * 1000.0
    }

    /// How many seconds until another one can be asked for.
    fn wait(&self) -> u32 {
        ((RESEND_AFTER - (now() - self.at)) / 1000.0).ceil().max(0.0) as u32
    }
}

/// Never asked while drawing: the server and the browser would write different pages.
fn now() -> f64 {
    #[cfg(target_arch = "wasm32")]
    return js_sys::Date::now();
    #[cfg(not(target_arch = "wasm32"))]
    0.0
}

/// What someone typed on the start page.
fn given() -> String {
    #[cfg(feature = "server")]
    return crate::server::given_email().unwrap_or_default();
    #[cfg(not(feature = "server"))]
    String::new()
}

#[component]
pub fn SignIn(next: Option<Said>) -> Element {
    let next = next
        .and_then(|next| safe_next(&next.0))
        .unwrap_or_else(|| HOME.to_owned());
    if use_loader(signed_in)?() {
        return rsx! { GoOn { to: next } };
    }
    rsx! {
        Head { title: "Sign in" }
        Steps { next }
    }
}

#[component]
fn Steps(next: String) -> Element {
    let device = use_device();
    let given = use_server_cached(given);
    let mut email = use_signal(|| given.clone());
    let mut sent = use_signal(|| None::<Sent>);
    let mut trouble = use_signal(|| None::<ApiError>);
    let act = use_act();

    let tab = device.clone();
    use_effect(move || {
        let kept = tab.kept(KEPT, Keeping::Visit);
        let kept: Option<Sent> = kept.and_then(|kept| serde_json::from_str(&kept).ok());
        match kept.filter(Sent::works) {
            Some(kept) if given.is_empty() || given == kept.email => {
                email.set(kept.email.clone());
                sent.set(Some(kept));
            }
            _ => tab.keep(KEPT, None, Keeping::Visit),
        }
        if !given.is_empty() {
            // The address came with a form, which the browser would send again when this page is loaded again.
            navigator().replace(history().current_route());
        }
    });

    let tab = device.clone();
    let send = use_callback(move |()| {
        let tab = tab.clone();
        spawn(async move {
            if act.is_busy() {
                return;
            }
            let address = email.peek().trim().to_owned();
            let started = act
                .run(async { start_sign_in(address.clone()).await.map_err(Into::into) })
                .await;
            trouble.set(started.as_ref().err().cloned());
            match started {
                Ok(started) => {
                    let now = Sent {
                        started,
                        email: address,
                        at: now(),
                    };
                    let kept = serde_json::to_string(&now).ok();
                    tab.keep(KEPT, kept.as_deref(), Keeping::Visit);
                    sent.set(Some(now));
                }
                Err(_) => tab.focus("#email"),
            }
        });
    });
    let tab = device.clone();
    let back = use_callback(move |()| {
        device.keep(KEPT, None, Keeping::Visit);
        sent.set(None);
        trouble.set(None);
    });

    let was_sent = use_hook(|| Rc::new(Cell::new(false)));
    use_effect(move || {
        let is_sent = sent.read().is_some();
        if was_sent.replace(is_sent) && !is_sent {
            tab.focus("#email");
        }
    });

    if let Some(now) = sent() {
        return rsx! {
            // Another code is another try, with nothing left of the last one.
            for sent in [now] {
                Code { key: "{sent.started.sign_in_id.as_str()}", sent, next: next.clone(), resend: send, refused: trouble().map(|it| it.message), back }
            }
        };
    }
    rsx! {
        Alone {
            h1 { "Sign in with your email" }
            if let Some(why) = why_sign_in(&next) {
                p { class: "lead", "{why}" }
            }
            p { class: "lead", "New here or coming back, it is the same: we send you a code." }
            form {
                // Whoever is faster than the program gets this page again, with the address in it and none in the address bar.
                method: "post",
                novalidate: true,
                onsubmit: move |event| {
                    event.prevent_default();
                    send.call(());
                },
                Field {
                    id: "email",
                    label: "Email",
                    kind: "email",
                    value: email(),
                    wrong: trouble().map(|it| it.message),
                    oninput: move |typed| email.set(typed),
                    name: "email",
                    autocomplete: "email",
                    placeholder: "you@example.com",
                    required: true,
                    "autofocus": true,
                }
                Button { look: Look::Main, size: Size::Big, submit: true, busy: act.is_busy().then_some("Sending it"), "Email me a code" }
            }
            p { class: "fine",
                "Your resume, your details and your applications are kept by AIHawk, which fills in the companies’ forms for you."
            }
            p { class: "fine",
                "By going on you accept the "
                a { class: "link", href: "/terms", target: "_blank", rel: "noopener", "terms" }
                " and the "
                a { class: "link", href: "/privacy", target: "_blank", rel: "noopener", "privacy policy" }
                "."
            }
        }
    }
}

/// The code in what was typed, or pasted with the words around it.
fn code_in(typed: &str) -> String {
    typed.chars().filter(char::is_ascii_digit).take(DIGITS).collect()
}

/// What is wrong, with how often one can still try.
fn words(refusal: &ApiError) -> String {
    match refusal.extra.tries_left {
        Some(1) => format!("{} One try left.", refusal.message),
        Some(left) => format!("{} {left} tries left.", refusal.message),
        None => refusal.message.clone(),
    }
}

#[component]
fn Code(sent: Sent, next: String, resend: Callback<()>, refused: Option<String>, back: EventHandler<()>) -> Element {
    let device = use_device();
    let mut typed = use_signal(String::new);
    let mut wrong = use_signal(|| None::<String>);
    let mut is_in = use_signal(|| false);
    let mut wait = use_signal(|| (RESEND_AFTER / 1000.0) as u32);
    let act = use_act();

    let page = device.clone();
    use_effect(move || page.focus("#code"));
    let clock = sent.clone();
    use_future(move || {
        let sent = clock.clone();
        async move {
            while *wait.peek() > 0 {
                wait.set(sent.wait());
                dioxus_timers::sleep(Duration::from_secs(1)).await;
            }
        }
    });

    let id = sent.started.sign_in_id.clone();
    let verify = use_callback(move |()| {
        let digits = typed();
        if digits.len() != DIGITS || act.is_busy() || *is_in.peek() {
            return;
        }
        let (id, next, device) = (id.clone(), next.clone(), device.clone());
        spawn(async move {
            match act
                .run(async { verify_sign_in(id, digits).await.map_err(Into::into) })
                .await
            {
                Ok(created) => {
                    is_in.set(true);
                    device.keep(KEPT, None, Keeping::Visit);
                    // A whole new page, so that nothing drawn for a visitor is kept for the person.
                    device.open(after_sign_in(&next, created));
                }
                Err(refusal) => {
                    wrong.set(Some(words(&refusal)));
                    typed.set(String::new());
                    device.focus("#code");
                }
            }
        });
    });

    let wrong_now = wrong().or(refused);
    let busy = (act.is_busy() || is_in()).then_some("Signing you in");
    rsx! {
        Alone { does: Does::LookDown,
            h1 { "Enter the code" }
            p { class: "lead",
                "We sent it to "
                b { "{sent.started.sent_to}" }
                ". It works for {sent.started.expires_in_seconds / 60} minutes."
            }
            form {
                onsubmit: move |event| {
                    event.prevent_default();
                    verify.call(());
                },
                label { class: "label", r#for: "code", "Code" }
                input {
                    class: "field code",
                    id: "code",
                    name: "code",
                    inputmode: "numeric",
                    autocomplete: "one-time-code",
                    value: "{typed}",
                    readonly: busy.is_some(),
                    "aria-invalid": wrong_now.is_some().then_some("true"),
                    "aria-describedby": wrong_now.is_some().then_some("code-wrong"),
                    oninput: move |event| {
                        typed.set(code_in(&event.value()));
                        wrong.set(None);
                        verify.call(());
                    },
                }
                div { role: "alert",
                    if let Some(wrong) = &wrong_now {
                        p { class: "wrong", id: "code-wrong", "{wrong}" }
                    }
                }
                Button { look: Look::Main, size: Size::Big, submit: true, busy, "Sign in" }
            }
            div { class: "under",
                button { class: "link", r#type: "button", onclick: move |_| back.call(()), "Use another email" }
                if wait() > 0 {
                    span { "Send it again in {wait} s" }
                } else {
                    button { class: "link", r#type: "button", onclick: move |_| resend.call(()), "Send it again" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Extra;

    #[test]
    fn a_code_is_found_in_the_words_it_was_copied_with() {
        assert_eq!(code_in("1234 5678"), "12345678");
        assert_eq!(code_in("12345678 is your code. It works for 10 minutes."), "12345678");
        assert_eq!(code_in("My code"), "");
    }

    #[test]
    fn a_wrong_code_says_how_often_one_can_still_try() {
        let refused = |tries_left| {
            words(
                &ApiError::new(400, "wrong_code", "That is not the code we sent.").with(Extra {
                    tries_left,
                    ..Extra::default()
                }),
            )
        };
        assert_eq!(refused(Some(4)), "That is not the code we sent. 4 tries left.");
        assert_eq!(refused(Some(1)), "That is not the code we sent. One try left.");
        assert_eq!(refused(None), "That is not the code we sent.");
    }
}
