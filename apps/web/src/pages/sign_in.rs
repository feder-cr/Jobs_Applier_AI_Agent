//! Signing in: an address, then the code that was sent to it. There is no password, and no other page to make an account.
//! It is asked for on a page of its own, or in a question over the job that someone wants to apply to.
use super::given::{self, Given};
use super::jobs::Named;
use crate::address::Said;
use crate::answer::{GoOn, Head};
use crate::data::jobs::{keep_search, noted};
use crate::data::person::{profile, upload_resume};
use crate::data::{signed_in, start_sign_in, verify_sign_in};
use contract::{ApiError, FromAJob, Job, SignInStarted};
use dioxus::prelude::*;
use rules::next::{HOME, after_sign_in, asks_to_prepare, safe_next, why_sign_in};
use rules::offer::FREE_APPLICATIONS;
use rules::search::Wanted;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use ui::device::Keeping;
use ui::{Alone, Button, Device, Dialog, Does, Field, Hand, Look, Size, use_act, use_device};

const RESEND_AFTER: f64 = 45_000.0;
const DIGITS: usize = 8;
const FOR_ALL: &str = "New here or coming back, it is the same: we send you a code.";
/// A phone may drop this page while the person looks at their mail, so what the code belongs to is kept in the tab.
const KEPT: &str = "aihawk-sign-in";
/// The job that the question over the jobs is open for, kept as long.
pub const FOR_A_JOB: &str = "aihawk-sign-up";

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
    fn kept(device: &dyn Device) -> Option<Self> {
        let kept = device.kept(KEPT, Keeping::Visit)?;
        serde_json::from_str(&kept).ok().filter(Self::works)
    }

    fn keep(&self, device: &dyn Device) {
        device.keep(KEPT, serde_json::to_string(self).ok().as_deref(), Keeping::Visit);
    }

    fn works(&self) -> bool {
        now() - self.at < self.started.expires_in_seconds as f64 * 1000.0
    }

    /// How many seconds until another one can be asked for.
    fn wait(&self) -> u32 {
        ((RESEND_AFTER - (now() - self.at)) / 1000.0).ceil().max(0.0) as u32
    }
}

/// Whether someone who asked for a code can still type it.
pub fn is_code_sent(device: &dyn Device) -> bool {
    Sent::kept(device).is_some()
}

/// Never asked while drawing: the server and the browser would write different pages.
fn now() -> f64 {
    #[cfg(target_arch = "wasm32")]
    return js_sys::Date::now();
    #[cfg(not(target_arch = "wasm32"))]
    0.0
}

/// What someone typed who was faster than the program.
fn given_email() -> String {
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
        Steps { next, at: Where::Alone }
    }
}

/// Where it is asked for.
#[derive(Clone, PartialEq)]
pub enum Where {
    Alone,
    /// Over the job that someone wants to apply to. None while nobody does.
    OverJob {
        job: Option<Box<Job>>,
        onclose: EventHandler<()>,
    },
}

/// What someone brought along goes into their account: the resume they compared jobs with, when there is none, and for
/// someone new the search they made. Says where they go on.
async fn arrive(device: &dyn Device, next: &str, created: bool) -> String {
    let given = Given::kept(device);
    if !created && given.is_none() && !asks_to_prepare(next) {
        return next.to_owned();
    }
    let mut mine = profile().await.ok().map(|own| own.profile);
    let file = given.and_then(|given| given.file(device));
    if let (Some(file), Some(has)) = (file, &mut mine)
        && !has.ready.resume
        && let Ok(with_it) = upload_resume(file).await
    {
        *has = with_it;
    }
    // Refused now, it stays in the tab, and the page to set things up tries once more.
    if mine.as_ref().is_some_and(|mine| mine.ready.resume) {
        given::forget(device);
    }
    let search = next.split_once('?').and_then(|(_, query)| Wanted::read(query));
    if let Some(search) = search.filter(|_| created) {
        // Without it the page opens with what the resume says.
        _ = keep_search(search.write()).await;
    }
    let missing = mine.is_some_and(|mine| !mine.ready.missing.is_empty() || mine.ready.to_check);
    after_sign_in(next, created, missing)
}

#[component]
pub fn Steps(next: String, at: Where) -> Element {
    let device = use_device();
    let given = use_server_cached(given_email);
    let mut email = use_signal(|| given.clone());
    let mut sent = use_signal(|| None::<Sent>);
    let mut trouble = use_signal(|| None::<ApiError>);
    let mut typed = use_signal(String::new);
    let mut wrong = use_signal(|| None::<String>);
    let mut wait = use_signal(|| 0);
    let mut is_in = use_signal(|| false);
    // The name of the resume in this tab, which goes along.
    let mut brings = use_signal(|| None::<String>);
    let (starting, verifying) = (use_act(), use_act());
    let is_open = match &at {
        Where::Alone => true,
        Where::OverJob { job, .. } => job.is_some(),
    };

    let tab = device.clone();
    use_effect(move || {
        match Sent::kept(&*tab) {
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
    use_effect(use_reactive!(|is_open| {
        if is_open {
            let given = Given::kept(&*tab).filter(|given| given.file(&*tab).is_some());
            brings.set(given.map(|given| given.file_name));
        }
    }));

    // Until when another code cannot be asked for.
    use_effect(move || {
        let Some(now) = sent() else { return };
        wait.set(now.wait());
        spawn(async move {
            while *wait.peek() > 0 {
                dioxus_timers::sleep(Duration::from_secs(1)).await;
                if sent.peek().as_ref() != Some(&now) {
                    return;
                }
                wait.set(now.wait());
            }
        });
    });

    let tab = device.clone();
    let send = use_callback(move |()| {
        let tab = tab.clone();
        spawn(async move {
            if starting.is_busy() {
                return;
            }
            let address = email.peek().trim().to_owned();
            let started = starting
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
                    now.keep(&*tab);
                    // Another code is another try, with nothing left of the last one.
                    typed.set(String::new());
                    wrong.set(None);
                    sent.set(Some(now));
                }
                Err(_) => tab.focus("#email"),
            }
        });
    });
    let tab = device.clone();
    let back = use_callback(move |()| {
        tab.keep(KEPT, None, Keeping::Visit);
        sent.set(None);
        trouble.set(None);
    });

    // The step that was done is gone with what had the focus.
    let tab = device.clone();
    let was_sent = use_hook(|| Rc::new(Cell::new(false)));
    use_effect(move || {
        let is_sent = sent.read().is_some();
        if was_sent.replace(is_sent) != is_sent {
            tab.focus(if is_sent { "#code" } else { "#email" });
        }
    });

    let tab = device.clone();
    let to = next.clone();
    let verify = use_callback(move |()| {
        let digits = typed();
        let id = sent.peek().as_ref().map(|sent| sent.started.sign_in_id.clone());
        let Some(id) = id.filter(|_| digits.len() == DIGITS && !verifying.is_busy() && !*is_in.peek()) else {
            return;
        };
        let (next, device) = (to.clone(), tab.clone());
        spawn(async move {
            match verifying
                .run(async { verify_sign_in(id, digits).await.map_err(Into::into) })
                .await
            {
                Ok(created) => {
                    is_in.set(true);
                    for kept in [KEPT, FOR_A_JOB] {
                        device.keep(kept, None, Keeping::Visit);
                    }
                    if created && asks_to_prepare(&next) {
                        // Before this page is gone, and with it what it still asks.
                        _ = noted(FromAJob::SignedUp).await;
                    }
                    let next = arrive(&*device, &next, created).await;
                    // A whole new page, so that nothing drawn for a visitor is kept for the person.
                    device.open(&next);
                }
                Err(refusal) => {
                    wrong.set(Some(words(&refusal)));
                    typed.set(String::new());
                    device.focus("#code");
                }
            }
        });
    });

    // Asked only when it is open: the server draws this closed, and knows of no hand.
    let is_alone = at == Where::Alone;
    let starts_here = (is_open && !is_alone && device.hand() == Hand::Keys).then_some("true");
    let Some(now) = sent() else {
        return rsx! {
            Asks {
                at,
                title: "Sign in with your email",
                next: next.clone(),
                onsubmit: send,
                button: rsx! {
                    Button { look: Look::Main, size: Size::Big, submit: true, busy: starting.is_busy().then_some("Sending it"), "Email me a code" }
                },
                under: rsx! { Agrees { brings: brings(), is_alone } },
                Field {
                    id: "email",
                    label: "Email",
                    kind: "email",
                    value: email(),
                    hint: (!is_alone).then(|| FOR_ALL.to_owned()),
                    wrong: trouble().map(|it| it.message),
                    oninput: move |typed| email.set(typed),
                    name: "email",
                    autocomplete: "email",
                    placeholder: "you@example.com",
                    required: true,
                    "autofocus": is_alone,
                    "data-start": starts_here,
                }
            }
        };
    };
    let wrong_now = wrong().or(trouble().map(|it| it.message));
    let busy = match (is_in(), brings.read().is_some()) {
        (true, true) => Some("Adding your resume"),
        (true, false) => Some("Signing you in"),
        (false, _) => verifying.is_busy().then_some("Signing you in"),
    };
    rsx! {
        Asks {
            at,
            does: Does::LookDown,
            title: "Enter the code",
            lead: rsx! {
                "We sent it to "
                b { "{now.started.sent_to}" }
                ". It works for {now.started.expires_in_seconds / 60} minutes."
            },
            next,
            onsubmit: verify,
            button: rsx! {
                Button { look: Look::Main, size: Size::Big, submit: true, busy,
                    if brings.read().is_some() { "Sign in and add my resume" } else { "Sign in" }
                }
            },
            under: rsx! {
                div { class: "under",
                    button { class: "link", r#type: "button", onclick: move |_| back.call(()), "Use another email" }
                    if wait() > 0 {
                        span { "Send it again in {wait} s" }
                    } else {
                        button { class: "link", r#type: "button", onclick: move |_| send.call(()), "Send it again" }
                    }
                }
            },
            div {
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
                    "data-start": starts_here,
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
            }
        }
    }
}

/// One step, in its place: the page alone with the hawk, or the job and what becomes of a yes to it.
#[component]
fn Asks(
    at: Where,
    #[props(default)] does: Does,
    title: &'static str,
    lead: Option<Element>,
    next: String,
    onsubmit: EventHandler<()>,
    button: Element,
    under: Element,
    children: Element,
) -> Element {
    match at {
        Where::Alone => rsx! {
            Alone { does,
                h1 { {title} }
                if let Some(lead) = lead {
                    p { class: "lead", {lead} }
                } else {
                    if let Some(why) = why_sign_in(&next) {
                        p { class: "lead", "{why}" }
                    }
                    p { class: "lead", {FOR_ALL} }
                }
                form {
                    // Whoever is faster than the program gets this page again, with the address in it and none in the address bar.
                    method: "post",
                    novalidate: true,
                    onsubmit: move |event| {
                        event.prevent_default();
                        onsubmit.call(());
                    },
                    {children}
                    {button}
                }
                {under}
            }
        },
        Where::OverJob { job, onclose } => {
            let is_first = lead.is_none();
            rsx! {
                Dialog {
                    id: "sign-up",
                    open: job.is_some(),
                    title: if is_first { "Sign up to apply" } else { title },
                    onclose,
                    onsubmit,
                    foot: rsx! {
                        {button}
                        Button { look: Look::Bare, size: Size::Big, onclick: move |_| onclose.call(()), "Not now" }
                        if is_first {
                            p { class: "soft", "{FREE_APPLICATIONS} applications free, no card" }
                        }
                    },
                    if let Some(job) = job {
                        ul { class: "takes",
                            li { Named { job: *job } }
                        }
                    }
                    if let Some(lead) = lead {
                        p { {lead} }
                    } else {
                        p {
                            "AIHawk fills in the company’s form from your resume. You read it, and nothing is sent before your yes."
                        }
                    }
                    {children}
                    {under}
                }
            }
        }
    }
}

/// What someone says yes to with their address, and what is kept from then on.
#[component]
fn Agrees(
    /// The name of the resume that goes along.
    brings: Option<String>,
    /// Over a job it was just said what AIHawk does.
    is_alone: bool,
) -> Element {
    rsx! {
        div { class: "fine",
            if let Some(brings) = brings {
                p { "{brings} goes into your account, unless it has a resume already." }
            }
            p {
                "Your resume, your details and your applications are kept by AIHawk"
                if is_alone {
                    ", which fills in the companies’ forms for you"
                }
                "."
            }
            p {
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
