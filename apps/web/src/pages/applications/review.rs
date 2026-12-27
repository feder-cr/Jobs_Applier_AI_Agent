//! The form as the company has it, filled in, for the person to read before anything is sent.
use super::after::{After, Phase};
use super::decide::foot;
use super::desk::{Desk, use_desk};
use super::follow::{Told, name_of, use_moves};
use super::foot::{FormFoot, use_guard};
use super::kept::{let_go_of, use_kept};
use super::pen::WALK;
use super::sheet::{Reading, Sheet};
use crate::answer::{GoOn, Head};
use crate::data::applications::{Form, form, save_edits};
use crate::frame::Person;
use crate::load::waited;
use crate::pages::ai::work::{Ai, AiTrouble, Going, use_ai_work, use_when_done};
use crate::when::{Now, use_now};
use contract::{AiTaskInput, AiTaskKind, ApiError, ApplicationId, Review as Filled};
use dioxus::prelude::*;
use rules::answer::patiently;
use rules::review_form::{edits_from, is_open};
use rules::words::{day, plural};
use std::time::Duration;
use ui::{
    Back, Button, ButtonLink, Dialog, Go, Hint, Look, PaneHead, Place, Saved, Sign, Size, Trouble, use_autosave,
    use_device, use_keys,
};

const KEYS: &[Hint] = &[
    WALK[0],
    WALK[1],
    ("Enter", "edit"),
    ("Esc", "undo"),
    ("Ctrl Enter", "send"),
];

#[component]
pub fn Review(id: String) -> Element {
    let asked = id.clone();
    let read = use_loader(move || form(asked.clone().into()));
    let ai = use_ai_work();
    let (read, ai) = (waited(read)?, waited(ai)?);
    match read() {
        None => rsx! { super::Gone {} },
        // It no longer waits, and its own page says what became of it.
        Some(Form { review: None, .. }) => rsx! { GoOn { to: "/applications/{id}" } },
        Some(Form {
            review: Some(first),
            resume_opens,
        }) => rsx! { OnDesk { first, resume_opens, ai } },
    }
}

/// Whether the last day of a form is over.
fn is_over(form: &Filled, now: &Now) -> bool {
    form.expires_at.utc().is_some_and(|end| end <= now.here())
}

#[component]
fn OnDesk(first: Filled, resume_opens: bool, ai: Ai) -> Element {
    let now = use_now();
    let id = use_hook(|| first.application.application_id.clone());
    let reading = Reading {
        resume: resume_opens.then_some("/profile/resume.pdf"),
        is_closed: is_over(&first, &now),
        ..Reading::default()
    };
    let desk = use_desk(first, reading);
    let Desk {
        mine,
        review,
        pen,
        phase,
        ..
    } = desk;
    let mut reading = pen.reading;

    let is_reading = phase() == Phase::Reading;
    let is_expired = is_over(&review.read(), &now);
    use_effect(use_reactive!(|is_expired| {
        if reading.peek().is_closed != is_expired {
            reading.write().is_closed = is_expired;
        }
    }));

    let saving = {
        let (id, device, mut known) = (id.clone(), use_device(), desk.known);
        use_autosave(desk.on_screen(), is_reading && !is_expired, move |draft| {
            let (id, device) = (id.clone(), device.clone());
            async move {
                save_edits(id.clone(), draft.clone()).await?;
                let_go_of(&*device, &id, &draft);
                // The page can be gone by now.
                if let Ok(mut known) = known.try_write() {
                    *known = edits_from(draft.edits);
                }
                Ok::<_, ApiError>(())
            }
        })
    };
    let is_writing = move || !matches!(saving.saved(), Saved::Untouched | Saved::Saved);
    let version = move || review.read().review_id.to_string();
    // Not even a yes has an answer to it while nobody knows whether it went.
    use_kept(pen, &id, version, move || {
        is_writing() && matches!(phase(), Phase::Reading | Phase::Checking)
    });

    let waiting = pen.waiting();
    let is_ready = waiting == 0 && !is_expired && is_reading;
    let is_guarded = use_guard(is_ready, (desk.laid)());
    use_effect(use_reactive!(|(waiting, is_expired, is_reading)| {
        if is_reading {
            let told = (!is_expired).then_some(Told::ToGo(waiting));
            mine.tell(&review.read().application, told);
        }
    }));

    let asks = use_signal(|| false);
    use_moves(mine, &id, move || {
        spawn(desk.catch_up());
    });
    use_proposals(desk, &id);

    let press = use_callback(move |()| {
        if waiting > 0 {
            pen.to_question(1);
        } else if is_ready && !is_guarded() {
            spawn(desk.send());
        }
    });
    use_keys(KEYS, move |key| {
        if !is_reading {
            return false;
        }
        if key == "mod+Enter" {
            press.call(());
            return true;
        }
        pen.walk(key)
    });

    let form = review.read();
    let title = name_of(&form.application);
    if !matches!(phase(), Phase::Reading | Phase::Leaving) {
        return rsx! {
            Head { title }
            After { phase: phase(), app: form.application.clone(), now }
        };
    }
    rsx! {
        Head { title }
        section {
            class: "pane is-open",
            class: if desk.flight.is_away() { "is-leaving" },
            "aria-labelledby": "form-title",
            Back { to: Place::Applications.path(), "Applications" }
            div { class: "pane-in",
                About { desk, now }
                News { desk, is_expired }
                Lines { desk, ai }
                Along { desk, now }
            }
            if is_expired {
                div { class: "act",
                    div { class: "act-in",
                        ButtonLink { to: "/applications/{id}", look: Look::Main, size: Size::Big, "Start it again" }
                    }
                }
            } else {
                Yes { desk, waiting, saved: saving.saved(), press, asks }
            }
        }
        DontSend { desk, asks }
    }
}

/// Shows what the person's AI proposes, once it does.
fn use_proposals(desk: Desk, id: &ApplicationId) {
    let id = id.clone();
    use_when_done(AiTaskKind::DraftAnswers, move |asked| {
        if !is_for(&asked, &id) {
            return;
        }
        let (id, mut trouble) = (id.clone(), desk.pen.trouble);
        spawn(async move {
            let read = patiently(
                async || form(id.clone()).await.map_err(ApiError::from),
                async |ms| dioxus_timers::sleep(Duration::from_millis(ms.into())).await,
            );
            match read.await {
                Ok(Some(Form { review: Some(now), .. })) => desk.propose(now),
                _ => {
                    let words = "Your AI has proposed answers, but they did not get here. Reload the page.";
                    trouble.set(Some(words.into()));
                }
            }
        });
    });
}

fn is_for(asked: &AiTaskInput, id: &ApplicationId) -> bool {
    matches!(asked, AiTaskInput::DraftAnswers { application_id } if application_id == id)
}

/// The job, what goes along, and until when it waits.
#[component]
fn About(desk: Desk, now: Now) -> Element {
    let form = desk.review.read();
    let (app, along) = (&form.application, &form.sent_with_it);
    let made_for_it = if along.tailored { ", made for this job" } else { "" };
    let until = day(&form.expires_at, &now.here().timezone());
    let waits = if is_over(&form, &now) {
        "Waited for you until"
    } else {
        "Waits for you until"
    };
    rsx! {
        PaneHead {
            id: "form-title",
            title: app.title.clone().unwrap_or_else(|| "Application".into()),
            company: app.company.clone().unwrap_or_default(),
            go: read_the_job(app.url.as_deref()),
            facts: vec![
                (Sign::File, format!("Goes with {}{made_for_it}", along.resume_file_name)),
                (Sign::When, format!("{waits} {until}")),
            ],
        }
    }
}

/// The company's own page of the job. The address came from outside, so it opens only when it is one of the web.
pub fn read_the_job(url: Option<&str>) -> Option<Element> {
    let url = url.filter(|url| url.starts_with("https://") || url.starts_with("http://"))?;
    Some(rsx! {
        Go { to: url, out: true, "Read the job" }
    })
}

/// What has to be known before the form is read on: that it is over, or that the company changed it.
#[component]
fn News(desk: Desk, is_expired: bool) -> Element {
    if is_expired {
        return rsx! {
            section { class: "became",
                Trouble { words: "This form has expired. It was not sent and not charged." }
            }
        };
    }
    let Some(added) = (desk.added)() else { return rsx! {} };
    let new = match added.len() {
        0 => ".".to_owned(),
        1 => ", and 1 question is new:".to_owned(),
        many => format!(
            ", and {} are new:",
            plural(i64::try_from(many).unwrap_or(i64::MAX), "question")
        ),
    };
    rsx! {
        section { class: "became",
            h3 { id: "changed", tabindex: "-1", "The company changed its form while you were reading" }
            p { "Nothing was sent. Your answers to the same questions are kept{new}" }
            for (id , label) in added {
                p { key: "{id}",
                    button { class: "link", r#type: "button", onclick: move |_| desk.pen.focus_field(&id), "{label}" }
                }
            }
        }
    }
}

#[component]
fn Lines(desk: Desk, ai: Ai) -> Element {
    let form = desk.review.read();
    // The help of their AI stands at the first question it was not asked about yet, and says so at the last one after.
    let lines = desk.pen.lines();
    let edits = desk.pen.edits.read();
    let open = lines
        .iter()
        .filter(|(_, waits)| *waits)
        .map(|(at, _)| &form.fields[*at]);
    let open: Vec<_> = open
        .filter(|field| is_open(field, &edits) && field.draft.is_none())
        .collect();
    let help = open.first().map(|first| {
        let id = form.application.application_id.clone();
        let has_drafts = form.fields.iter().any(|field| field.draft.is_some());
        let help = rsx! {
            Help { ai, id, count: open.len(), has_drafts, is_changed: desk.added.read().is_some() }
        };
        (first.field_id.clone(), help)
    });
    rsx! {
        Sheet { pen: desk.pen, help }
    }
}

/// Asks the person's AI for answers to what is still open.
#[component]
fn Help(
    ai: Ai,
    id: ApplicationId,
    /// How many open questions have no proposal.
    count: usize,
    has_drafts: bool,
    /// The company asks something else now than when the AI looked.
    is_changed: bool,
) -> Element {
    let own = id.clone();
    let going = ai.going(move |asked| is_for(asked, &own));
    // What it found is read after it is done.
    let is_drafting = going == Some(Going::Working) || (going == Some(Going::Done) && !has_drafts);
    if going == Some(Going::Done) && has_drafts && !is_changed {
        return rsx! {
            span { role: "status", "What your AI found stands beside the questions. The rest is for you." }
        };
    }
    let what = if count == 1 {
        "it".to_owned()
    } else {
        format!("{count} answers")
    };
    rsx! {
        div {
            if let Some(plan) = ai.plan() {
                Button {
                    busy: is_drafting.then_some("Drafting"),
                    onclick: move |_| ai.start([AiTaskInput::DraftAnswers { application_id: id.clone() }]),
                    "Draft {what} with {plan}"
                }
            } else {
                Link { class: "link", to: Place::Ai.path(), "Let your AI draft {what}" }
            }
            if let Some(Going::Failed(words)) = going {
                AiTrouble { words }
            }
        }
    }
}

/// What goes with the form and has no line in it, and what becomes of one that is left alone.
#[component]
fn Along(desk: Desk, now: Now) -> Element {
    let form = desk.review.read();
    let along = &form.sent_with_it;
    let details = [&along.name, &along.email, &along.phone, &along.place];
    let details: Vec<_> = details
        .into_iter()
        .filter(|one| !one.is_empty())
        .map(String::as_str)
        .collect();
    let until = day(&form.expires_at, &now.here().timezone());
    rsx! {
        section { class: "filled",
            h3 { class: "part-title", "Your details go along with it" }
            p { {details.join(", ")} }
            p { class: "soft gap",
                "After {until} it is closed, not sent and not charged. Some companies’ sites save a draft while you review it. \
                 Nothing is submitted until you approve."
            }
        }
    }
}

/// The foot: to the next open question, and once none is open, the yes.
#[component]
fn Yes(desk: Desk, waiting: usize, saved: Saved, press: Callback<()>, asks: Signal<bool>) -> Element {
    let Person(person) = use_context();
    let is_busy = desk.yes.is_busy();
    let button = if waiting > 0 {
        "Next question"
    } else {
        "Send application"
    };
    rsx! {
        FormFoot {
            foot: foot(waiting, &saved, desk.pen.trouble.read().as_deref(), person.read().left),
            is_open: waiting > 0,
            button,
            busy: is_busy.then_some("Sending"),
            onpress: press,
            flight: desk.flight,
            Button { look: Look::Bare, onclick: move |_| if !is_busy { asks.set(true) }, "Don’t send" }
        }
    }
}

/// The question about their no.
#[component]
fn DontSend(desk: Desk, asks: Signal<bool>) -> Element {
    let company = desk.review.read().application.company.clone();
    let company = company.unwrap_or_else(|| "the company".into());
    let reject = move |()| async move {
        desk.reject().await;
        asks.set(false);
    };
    rsx! {
        Dialog {
            id: "dont-send",
            open: asks(),
            title: "Don’t send this one?",
            onclose: move |()| asks.set(false),
            onsubmit: reject,
            foot: rsx! {
                Button { look: Look::Bad, size: Size::Big, submit: true, busy: desk.no.is_busy().then_some("Stopping it"), "Don’t send it" }
                Button { size: Size::Big, onclick: move |_| asks.set(false), "Keep reading" }
            },
            p {
                "The application to {company} ends here, and it is not charged. If their site kept a draft, it stays there without being \
                 submitted."
            }
        }
    }
}
