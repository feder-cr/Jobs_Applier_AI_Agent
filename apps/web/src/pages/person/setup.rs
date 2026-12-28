//! Setting up, once: four steps with one open at a time. Each is kept as it is done, and none has to be: jobs can be
//! looked at without any of it.
use super::details::DetailsFields;
use super::forms::About;
use super::resume::ResumeCard;
use super::search::SearchFields;
use super::writing::use_writing;
use crate::address::Said;
use crate::answer::{GoOn, Head};
use crate::data::person::{Own, profile};
use crate::pages::resume::{Background, use_checking};
use crate::route::Route;
use dioxus::prelude::*;
use rules::next::{HOME, PREPARE, asks_to_prepare, safe_next};
use rules::start_steps::{Step as Which, current_step, steps};
use std::cell::Cell;
use std::rc::Rc;
use ui::{Button, Look, News, One, Progress, Size, Step, Trouble, tell_hawk, use_device};

#[component]
pub fn Setup(step: Option<Said>, next: Option<Said>) -> Element {
    let first = use_loader(profile)?;
    let next = next
        .and_then(|next| safe_next(&next.0))
        .unwrap_or_else(|| HOME.to_owned());
    rsx! {
        Head { title: "Set up" }
        Steps { first: first(), asked: step.map(|step| step.0), next }
    }
}

fn name(step: Which) -> &'static str {
    match step {
        Which::Resume => "Your resume",
        Which::Details => "Your details",
        Which::Background => "Work and education",
        Which::Search => "What you look for",
    }
}

fn address(step: Which, next: &str) -> Route {
    Route::Setup {
        step: Some(Said(step.as_str().to_owned())),
        next: (next != HOME).then(|| Said(next.to_owned())),
    }
}

#[component]
fn Steps(
    first: Own,
    asked: Option<String>,
    /// Where it goes on after the last one.
    next: String,
) -> Element {
    let device = use_device();
    // Those that are done stay on the page, so that one can go back to them.
    let shown = use_hook(|| Rc::new(steps(&first.profile, next != HOME)));
    let writing = use_writing(first);
    let checking = use_checking();
    let saved = writing.saved.read();
    let now = current_step(&saved, &shown, asked.as_deref());

    // The button that was pressed is gone with its step, so the focus goes to the name of the one that is open now.
    let before = use_hook(|| Rc::new(Cell::new(now)));
    use_effect(use_reactive!(|now| {
        if before.replace(now) != now {
            device.focus("[aria-current=step] h2");
        }
    }));

    let saved_now = writing.saved;
    let (steps, after) = (shown.clone(), next.clone());
    let go_on = use_callback(move |()| {
        let step = now.and_then(|now| now.next(&saved_now.peek(), &steps));
        tell_hawk(News::Done);
        // In the place of this step: one step back leads out of here, and neither through all of it again nor to the same
        // question about a job.
        _ = match step {
            Some(step) => navigator().replace(address(step, &after)),
            None => navigator().replace(after.clone()),
        };
    });
    let Some(now) = now else {
        return rsx! { GoOn { to: next } };
    };
    let learn = {
        let writing = writing.clone();
        move |now| {
            writing.clone().learn(now);
            go_on.call(());
        }
    };
    let save = |about| {
        let writing = writing.clone();
        move |event: FormEvent| {
            event.prevent_default();
            let mut writing = writing.clone();
            spawn(async move {
                if writing.save(about).await {
                    go_on.call(());
                }
            });
        }
    };
    let waits = !saved.ready.missing.is_empty();
    let to_a_job = asks_to_prepare(&next);
    let jobs = next.strip_suffix(PREPARE).and_then(|jobs| jobs.strip_suffix('&'));
    let jobs = jobs.unwrap_or(&next).to_owned();
    rsx! {
        One { back: false,
            h1 { "Set this up once" }
            p { class: "lead",
                if to_a_job {
                    "Every application needs this. Then you go on with the job you chose."
                } else {
                    "Every application needs your resume and your details. They are kept as you go, so you can leave and come back."
                }
            }
            ol { class: "steps",
                for (at , step) in shown.iter().copied().enumerate() {
                    Step {
                        key: "{step.as_str()}",
                        number: at + 1,
                        title: name(step),
                        progress: if step == now {
                            Progress::Now
                        } else if step.is_done(&saved) {
                            Progress::Done
                        } else {
                            Progress::Later
                        },
                        says: step.is_done(&saved).then(|| step.summary(&saved)),
                        any_order: true,
                        onchange: {
                            let next = next.clone();
                            move |()| _ = navigator().push(address(step, &next))
                        },
                        match step {
                            _ if step != now => rsx! {},
                            Which::Resume => rsx! {
                                ResumeCard { resume: saved.resume.clone(), goes_on: true, onprofile: learn.clone() }
                                if saved.resume.is_some() {
                                    div { class: "btns",
                                        Button { look: Look::Main, size: Size::Big, onclick: move |_| go_on.call(()), "Go on with this one" }
                                    }
                                }
                            },
                            Which::Details => rsx! {
                                form { novalidate: true, onsubmit: save(About::Details),
                                    if saved.resume.is_some() {
                                        p { class: "soft", "Read from your resume. Check all of it, your country too, and change what is wrong." }
                                    } else {
                                        p { class: "soft", "What every company’s form asks for." }
                                    }
                                    DetailsFields { details: writing.details, wrong: writing.wrong.cloned(), known: saved.details.clone() }
                                    Trouble { words: writing.trouble.cloned() }
                                    div { class: "btns",
                                        Button { look: Look::Main, size: Size::Big, submit: true, busy: writing.is_busy().then_some("Saving"), "Save and go on" }
                                    }
                                }
                            },
                            Which::Background => rsx! {
                                if let Some(file) = &saved.resume {
                                    Background {
                                        checking,
                                        file: file.uploaded_at.clone(),
                                        goes_on: true,
                                        is_new: saved.ready.to_check,
                                        onchecked: {
                                            let writing = writing.clone();
                                            move |now: Option<_>| {
                                                if let Some(now) = now {
                                                    writing.clone().learn(now);
                                                }
                                                go_on.call(());
                                            }
                                        },
                                    }
                                } else {
                                    p { class: "soft", "AIHawk reads these from your resume, so that comes first." }
                                }
                            },
                            Which::Search => rsx! {
                                form { novalidate: true, onsubmit: save(About::Search),
                                    SearchFields { search: writing.search, wrong: writing.wrong.cloned(), short: true }
                                    Trouble { words: writing.trouble.cloned() }
                                    div { class: "btns",
                                        Button { look: Look::Main, size: Size::Big, submit: true, busy: writing.is_busy().then_some("Saving"), "Show jobs" }
                                    }
                                }
                            },
                        }
                    }
                }
            }
            if waits {
                p { class: "aside",
                    Link { class: "link", to: jobs, "Look at jobs first" }
                    ". Looking costs nothing and needs none of this."
                }
            }
        }
    }
}
