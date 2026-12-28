//! What goes into every application, in one place.
use super::details::DetailsFields;
use super::forms::About;
use super::resume::ResumeCard;
use super::search::SearchFields;
use super::writing::use_writing;
use crate::answer::Head;
use crate::data::person::{Own, profile};
use crate::pages::resume::{Background, use_checking};
use contract::MissingPart;
use dioxus::prelude::*;
use ui::{Button, CopyButton, Icon, Look, Mark, One, Sign, Size, State, Trouble, say};

#[component]
pub fn Profile() -> Element {
    let first = use_loader(profile)?;
    rsx! {
        Head { title: "Profile" }
        Forms { first: first() }
    }
}

fn missing_words(missing: &[MissingPart]) -> Option<&'static str> {
    match (
        missing.contains(&MissingPart::Resume),
        missing.contains(&MissingPart::Details),
    ) {
        (true, true) => Some("your resume and your details"),
        (true, false) => Some("your resume"),
        (false, true) => Some("your details"),
        (false, false) => None,
    }
}

#[component]
fn Forms(first: Own) -> Element {
    let writing = use_writing(first);
    let checking = use_checking();
    let saved = writing.saved.read();
    let missing = &saved.ready.missing;
    let has_resume = saved.resume.is_some();
    // One yellow button: without a resume it is the one that chooses it, until something else was begun.
    let is_worked_on = checking.is_touched(saved.resume.as_ref().map(|file| &file.uploaded_at));
    let is_touched = writing.is_touched() || is_worked_on;
    let saves = has_resume || is_touched;
    let save = {
        let writing = writing.clone();
        move |event: FormEvent| {
            event.prevent_default();
            let mut writing = writing.clone();
            spawn(async move {
                // One button saves all that was changed on the page.
                let is_checked = match is_worked_on {
                    true => checking.save().await.map(|now| writing.learn(now)).is_some(),
                    false => true,
                };
                // Said also when it was not, in the place of a "Saved" from the moment before.
                let is_saved = is_checked && writing.save(About::Changes).await;
                say(if is_saved { "Saved" } else { "Not saved" });
            });
        }
    };
    let learn = {
        let writing = writing.clone();
        move |now| writing.clone().learn(now)
    };
    let needed = |part| {
        rsx! {
            if missing.contains(&part) {
                p { State { mark: Mark::Turn, "Still needed" } }
            }
        }
    };
    rsx! {
        One {
            h1 { "Profile" }
            p { class: "lead", "What goes into every application. Change it whenever you like." }
            if let Some(what) = missing_words(missing) {
                p { class: "gap",
                    "To apply, AIHawk still needs {what}. "
                    Link { class: "link", to: "/start", "Go through it step by step" }
                }
            }
            section { id: "resume",
                h2 { "Resume" }
                {needed(MissingPart::Resume)}
                ResumeCard { resume: saved.resume.clone(), first: !saves, onprofile: learn }
            }
            // Another PDF says something else.
            for file in saved.resume.iter() {
                section { key: "{file.uploaded_at}", id: "background",
                    h2 { "Work and education" }
                    if saved.ready.to_check {
                        p { State { mark: Mark::Turn, "Still to check" } }
                    }
                    Background {
                        checking,
                        file: file.uploaded_at.clone(),
                        is_new: saved.ready.to_check,
                        onchecked: {
                            let writing = writing.clone();
                            move |now: Option<_>| {
                                if let Some(now) = now {
                                    writing.clone().learn(now);
                                }
                            }
                        },
                    }
                }
            }
            form { novalidate: true, onsubmit: save,
                section { id: "details",
                    h2 { "Your details" }
                    {needed(MissingPart::Details)}
                    DetailsFields { details: writing.details, wrong: writing.wrong.cloned() }
                }
                section { id: "search",
                    h2 { "What you look for" }
                    p { class: "soft", "The search that Jobs opens with." }
                    SearchFields { search: writing.search, wrong: writing.wrong.cloned() }
                }
                section { id: "mail",
                    h2 { "Mail" }
                    if let Some(address) = &saved.mail.address {
                        p { class: "soft", "Companies write to you at this address, and you read it in your Inbox." }
                        div { class: "file mail-at",
                            Icon { sign: Sign::Inbox }
                            span {
                                b { "{address}" }
                            }
                            CopyButton { words: address }
                        }
                    } else {
                        p { class: "soft", "AIHawk makes an address for you with your first application." }
                    }
                }
                div { class: "save",
                    Button {
                        look: if saves { Look::Main } else { Look::Plain },
                        size: Size::Big,
                        submit: true,
                        busy: (writing.is_busy() || checking.is_busy()).then_some("Saving"),
                        "Save"
                    }
                    p { class: "soft",
                        if is_touched { "What you changed is not saved yet." } else { "What was sent before stays as it was." }
                    }
                }
                Trouble { words: writing.trouble.cloned() }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_applying_still_needs_is_said_in_one_line() {
        let (resume, details) = (MissingPart::Resume, MissingPart::Details);
        assert_eq!(missing_words(&[resume, details]), Some("your resume and your details"));
        assert_eq!(missing_words(&[details]), Some("your details"));
        assert_eq!(missing_words(&[resume]), Some("your resume"));
        assert_eq!(missing_words(&[]), None);
    }
}
