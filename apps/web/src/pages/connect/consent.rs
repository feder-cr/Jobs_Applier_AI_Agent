//! An app asks to be let in. The person sees which one, who vouches for its name, what it can do and what it never can,
//! and says yes or no. Nobody is sent on without a press: anyone can name an app, and with it the site this leads to.
use super::Rules;
use crate::address::Query;
use crate::answer::{GoOn, Head, sign_in_here};
use crate::data::connect::{AsksIn, Door, who_asks};
use crate::pages::NotFound;
use dioxus::prelude::*;
use ui::{Alone, Button, ButtonLink, Look, Size, Trouble};

#[component]
pub fn Consent(query: Query) -> Element {
    let asked = query.0.clone();
    let asks = match use_loader(move || who_asks(asked.clone()))?() {
        Door::Here(asks) => asks,
        Door::SignedOut => return rsx! { GoOn { to: sign_in_here() } },
        Door::Nowhere => return rsx! { NotFound { path: Vec::new() } },
    };
    let cannot = rsx! {
        h1 { "This app cannot be connected" }
    };
    rsx! {
        Head { title: "Connect an app" }
        Alone {
            match asks {
                AsksIn::App { name, site, answers, is_here, email } => rsx! {
                    Asks { name, site, answers, is_here, email, request: query.0 }
                },
                AsksIn::Wrongly { back, answers } => rsx! {
                    {cannot}
                    Trouble { words: "The app asked in a way that AIHawk does not know. Nothing was let in. Its makers can mend it." }
                    div { class: "btns",
                        a { class: "btn btn-big", href: back, rel: "noreferrer", "Go back to {answers}" }
                    }
                },
                AsksIn::Never { words } => rsx! {
                    {cannot}
                    Trouble { words }
                    div { class: "btns",
                        ButtonLink { size: Size::Big, to: "/connect", "How to connect an app" }
                    }
                },
            }
        }
    }
}

const ANSWER: &str = "answer";

/// An ordinary form, so that it works before the program is there. The answer goes to the server, which reads the whole
/// request again and sends the browser on to the address the app gave before.
#[component]
fn Asks(name: String, site: Option<String>, answers: String, is_here: bool, email: String, request: String) -> Element {
    let care = if is_here {
        "The answer goes to a program on this computer. AIHawk cannot check which one, so say yes only if you started this \
         yourself a moment ago."
            .to_owned()
    } else if site.is_some() {
        format!("The answer goes to {answers}.")
    } else {
        format!(
            "The answer goes to {answers}. AIHawk cannot check who runs it, so say yes only if you started this there a \
             moment ago."
        )
    };
    rsx! {
        if let Some(site) = site {
            h1 { "Let {name} use AIHawk for you?" }
            p { class: "lead", "{site} says this app is {name}." }
        } else {
            h1 { "Let an app use AIHawk for you?" }
            p { class: "lead",
                "It calls itself "
                b { "{name}" }
                ". Nobody else says so."
            }
        }
        Rules {
            can: "It can",
            may: &[
                "read your details, your resume and your applications",
                "read the mail in your AIHawk inbox",
                "find jobs, score them and change what you look for",
                "have applications filled in, and propose answers and resumes",
            ],
            never: &["send an application", "approve a form, an answer or a resume for you", "buy anything"],
        }
        p { class: "fine",
            "What it reads goes to the company behind the app. You can sign it out under Account at any time."
        }
        p { class: "fine", b { "{care}" } }
        p { class: "fine", "You are signed in as {email}." }
        form { id: ANSWER, method: "post", action: "/oauth/decision",
            input { r#type: "hidden", name: "request", value: request }
        }
        // Beside the form, because a button that is in one takes the whole width, and a yes is no larger than a no.
        div { class: "btns",
            Button { look: Look::Main, size: Size::Big, submit: true, form: ANSWER, name: "answer", value: "allow", "Allow" }
            Button { size: Size::Big, submit: true, form: ANSWER, name: "answer", value: "deny", "Don’t allow" }
        }
    }
}
