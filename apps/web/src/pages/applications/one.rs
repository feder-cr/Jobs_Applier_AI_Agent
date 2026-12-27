//! One application: where it stands, what there is to do, what happened, and what the company got.
use super::follow::{Mine, name_of, use_moves};
use super::questions::{Questions, version};
use super::retry::Retry;
use super::review::read_the_job;
use super::sheet::Given;
use super::story::{Story, became, is_out};
use crate::answer::Head;
use crate::data::applications::application;
use crate::when::{Now, use_now};
use contract::{ApplicationDetail, ApplicationId, ApplicationStatus};
use dioxus::prelude::*;
use rules::words::{day, plural};
use ui::{Back, ButtonLink, Look, PaneHead, Place, Sign, Size, State};

#[component]
pub fn Application(id: String) -> Element {
    let now = use_now();
    let mine = use_context::<Mine>();
    let id = ApplicationId::new(id);
    let asked = id.clone();
    let mut read = use_loader(move || application(asked.clone()))?;
    let own = id.clone();
    let look = use_callback(move |()| {
        let id = own.clone();
        spawn(async move {
            // Without an answer the page stays as it is.
            if let Ok(now @ Some(_)) = application(id).await
                && *read.peek() != now
            {
                read.set(now);
            }
        });
    });
    use_moves(mine, &id, move || look.call(()));

    let Some(detail) = read() else {
        return rsx! { super::Gone {} };
    };
    let app = detail.application.clone();
    let asks = app.status == ApplicationStatus::NeedsAnswers && !detail.questions.is_empty();
    let is_out = is_out(&detail, mine.is_approved(id.as_str()));
    let is_unsent = app.status == ApplicationStatus::Failed;
    let given = if is_unsent {
        "What was filled in"
    } else {
        "What was sent"
    };
    let head = rsx! {
        About { detail: detail.clone(), now }
        Stands { detail: detail.clone(), is_out, now }
    };
    let is_changed = move |()| {
        look.call(());
        mine.refresh.call(());
    };
    rsx! {
        Head { title: name_of(&app) }
        section { class: "pane is-open", "aria-labelledby": "app-title",
            Back { to: Place::Applications.path(), "Applications" }
            if asks {
                Questions { key: "{version(&detail.questions)}", detail: detail.clone(), onsent: is_changed, head,
                    Story { app, is_out, now }
                }
            } else {
                div { class: "pane-in",
                    {head}
                    Story { app, is_out, now }
                    if !detail.answers.is_empty() {
                        Given { title: given, answers: detail.answers }
                    }
                }
            }
        }
    }
}

/// The job, when it was sent, and what it cost.
#[component]
fn About(detail: ApplicationDetail, now: Now) -> Element {
    let app = detail.application;
    let mut facts = Vec::new();
    if let Some(sent) = &app.sent_at {
        facts.push((Sign::When, format!("Sent {}", now.ago(sent))));
    }
    match app.charged {
        Some(true) => facts.push((Sign::File, "It used one application".into())),
        Some(false) => facts.push((Sign::File, "Not charged".into())),
        None => {}
    }
    rsx! {
        PaneHead {
            id: "app-title",
            title: app.title.unwrap_or_else(|| "Application".into()),
            company: app.company.unwrap_or_default(),
            go: read_the_job(app.url.as_deref()),
            facts,
        }
    }
}

/// Where it stands and what to do now, if anything.
#[component]
fn Stands(detail: ApplicationDetail, is_out: bool, now: Now) -> Element {
    let app = &detail.application;
    let became = became(app, is_out);
    let is_review = app.status == ApplicationStatus::NeedsReview;
    let waits = is_review || app.status == ApplicationStatus::NeedsAnswers;
    let until = app.review_expires_at.as_ref().filter(|_| waits);
    rsx! {
        section { class: "became",
            h3 {
                State { mark: became.mark, "{became.title}" }
            }
            p {
                // With the questions under it, the foot counts them as they are answered.
                if waits && app.question_count > 0 && detail.questions.is_empty() {
                    b { {plural(app.question_count, "answer")} " to go. " }
                }
                if let Some(until) = until {
                    {format!("Open until {}. ", day(until, &now.here().timezone()))}
                }
                "{became.text}"
            }
            if is_review {
                ButtonLink { to: "/applications/{app.application_id}/review", look: Look::Main, size: Size::Big, "Review" }
            }
            if app.failure.as_ref().is_some_and(|failure| failure.can_retry) {
                Retry { app: app.clone() }
            }
        }
    }
}
