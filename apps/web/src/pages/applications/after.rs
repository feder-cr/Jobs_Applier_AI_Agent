//! What the person sees once a form is off their desk: what happened, and the next one.
use super::follow::Mine;
use super::list::path_of;
use super::story::{Story, became};
use crate::when::Now;
use contract::{Application, ApplicationStatus};
use dioxus::prelude::*;
use rules::words::status_words;
use ui::{ButtonLink, Does, Hawk, Look, Mark, Size, State};

/// Where a form on the desk is in its short life there.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Reading,
    /// The yes was taken, and the hawk flies off with it.
    Leaving,
    Sent,
    Rejected,
    /// The answer was lost, and it may have gone.
    Checking,
    /// Decided on another device or in another tab, or closed.
    Elsewhere(Box<Application>),
}

impl Phase {
    /// For one that no longer waits, without a decision that was answered here.
    pub fn of(app: Application) -> Self {
        let is_no = app.failure.as_ref().is_some_and(|why| why.reason == "review_rejected");
        if is_no {
            Self::Rejected
        } else {
            Self::Elsewhere(Box::new(app))
        }
    }
}

/// The title and what stands under it.
fn words(phase: &Phase, app: &Application) -> (String, String) {
    let company = app.company.as_deref().unwrap_or("the company");
    match phase {
        Phase::Checking => (
            "Checking whether it went".into(),
            format!(
                "The answer from {company} got lost on the way. We are looking at what happened, and nothing is sent twice."
            ),
        ),
        Phase::Rejected => (
            "Not sent".into(),
            format!("Nothing went to {company}, and it is not charged."),
        ),
        Phase::Elsewhere(now) => (
            "This one is already decided".into(),
            // It was read already, so its form is not being filled in any more.
            format!(
                "It was handled on another device or in another tab. It now says: {}.",
                match now.status {
                    ApplicationStatus::Sending => "Sending".into(),
                    _ => status_words(now).0,
                }
            ),
        ),
        // What became of it since then stands here too, as the list hears of it.
        _ if matches!(app.status, ApplicationStatus::Sending | ApplicationStatus::NeedsReview) => (
            format!("On its way to {company}"),
            "You see here what becomes of it. If it does not arrive, it is not charged.".into(),
        ),
        _ => {
            let became = became(app, true);
            (became.title, became.text)
        }
    }
}

#[component]
pub fn After(phase: Phase, app: Application, now: Now) -> Element {
    let mine = use_context::<Mine>();
    let id = app.application_id.to_string();
    // As the list knows it now. Until it has heard of the yes, it still calls it waiting.
    let app = mine.find(&id).unwrap_or(app);
    let (title, says) = words(&phase, &app);
    if phase == Phase::Checking {
        return rsx! {
            super::Aside { title, focus: true,
                p { class: "lead", role: "status", "{says}" }
                p {
                    State { mark: Mark::Work, "Looking" }
                }
            }
        };
    }
    let next = mine.next_form(&id);
    let is_sent = phase == Phase::Sent;
    let is_moved = !matches!(app.status, ApplicationStatus::Sending | ApplicationStatus::NeedsReview);
    let hawk = is_sent.then(|| rsx! { Hawk { size: 72, does: Does::Land } });
    let look = if next.is_some() { Look::Plain } else { Look::Main };
    rsx! {
        super::Aside { title, focus: true, hawk,
            p { class: "lead", role: "status", "{says}" }
            div { class: "btns",
                if let Some(next) = &next {
                    ButtonLink { to: path_of(next), look: Look::Main, size: Size::Big, "Next form: {name(next)}" }
                }
                ButtonLink { to: "/jobs", look, size: Size::Big, "Back to jobs" }
                if is_moved {
                    ButtonLink { to: "/applications/{id}", look: Look::Bare, size: Size::Big,
                        if app.status == ApplicationStatus::Sent { "See what was sent" } else { "See what happened" }
                    }
                }
            }
            if is_sent {
                Story { app, is_out: true, now, title: "What happens" }
            }
        }
    }
}

fn name(app: &Application) -> &str {
    let title = app.title.as_deref().unwrap_or("Application");
    app.company.as_deref().unwrap_or(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::applications::tests::app;
    use contract::Failure;

    const AT: &str = "2026-12-23T08:00:00.000Z";

    #[test]
    fn after_the_yes_it_is_on_its_way_until_the_server_knows_more() {
        let title = |app: &Application| words(&Phase::Sent, app).0;
        assert_eq!(
            title(&app("a", ApplicationStatus::NeedsReview, AT)),
            "On its way to Crust"
        );
        assert_eq!(title(&app("a", ApplicationStatus::Sending, AT)), "On its way to Crust");
        assert_eq!(title(&app("a", ApplicationStatus::Sent, AT)), "Sent");
        assert_eq!(
            title(&app("a", ApplicationStatus::NotConfirmed, AT)),
            "May have arrived"
        );
        assert_eq!(title(&app("a", ApplicationStatus::Failed, AT)), "Not sent");
    }

    #[test]
    fn a_no_whose_answer_was_lost_is_still_their_no() {
        let failed = |reason: &str| Application {
            failure: Some(Failure {
                reason: reason.into(),
                message: "Words.".into(),
                can_retry: false,
            }),
            ..app("a", ApplicationStatus::Failed, AT)
        };
        assert_eq!(Phase::of(failed("review_rejected")), Phase::Rejected);
        let closed = Phase::of(failed("job_closed"));
        let says = words(&closed, &app("a", ApplicationStatus::NeedsReview, AT)).1;
        assert!(says.ends_with("It now says: Job closed."), "{says}");
        let sending = Phase::of(app("a", ApplicationStatus::Sending, AT));
        let says = words(&sending, &app("a", ApplicationStatus::NeedsReview, AT)).1;
        assert!(says.ends_with("It now says: Sending."), "{says}");
    }
}
