//! What became of an application, in words that say what is known and no more.
use super::follow::mark;
use crate::when::Now;
use contract::{Application, ApplicationDetail, ApplicationStatus, Time};
use dioxus::prelude::*;
use rules::words::status_alone;
use ui::{Mark, State};

/// Whether its form is on the way to the company. One whose form is still being filled in has the same status, and
/// nothing in it was approved yet.
pub fn is_out(app: &ApplicationDetail, is_approved: bool) -> bool {
    app.application.status == ApplicationStatus::Sending
        && (!app.application.review || is_approved || !app.answers.is_empty())
}

/// Where it stands, and what that means.
#[derive(Debug, PartialEq)]
pub struct Became {
    pub mark: Mark,
    pub title: String,
    pub text: String,
}

pub fn became(app: &Application, is_out: bool) -> Became {
    let them = app.company.as_deref().unwrap_or("the company");
    let (words, tone) = status_alone(app.status);
    let (title, text) = match app.status {
        ApplicationStatus::NeedsReview => (
            "Ready for you to read".into(),
            "Nothing is submitted until you approve.".into(),
        ),
        ApplicationStatus::NeedsAnswers => (
            format!("{them} asks for more"),
            "Your resume and details do not say it. The application goes on once you answer.".into(),
        ),
        ApplicationStatus::Sending if is_out && app.review => (
            format!("On its way to {them}"),
            "You see here what becomes of it. If it does not arrive, it is not charged.".into(),
        ),
        ApplicationStatus::Sending if is_out => (
            "Sending".into(),
            "This can take a few minutes. You can close this page.".into(),
        ),
        ApplicationStatus::Sending => (
            words.into(),
            "It takes a few minutes. You can close this page: the form waits under Your turn when it is ready to read. \
             Nothing is sent before your yes."
                .into(),
        ),
        ApplicationStatus::Sent if app.confirmed == Some(true) => (
            "Sent and confirmed".into(),
            format!(
                "{} confirmed that it arrived.",
                app.company.as_deref().unwrap_or("The company")
            ),
        ),
        ApplicationStatus::Sent => (
            words.into(),
            format!(
                "No confirmation shown. Not every company’s site shows one. Look in your inbox for an email from {them}."
            ),
        ),
        ApplicationStatus::NotConfirmed => (
            words.into(),
            format!(
                "The company’s site stopped answering at the last step. Look in your inbox for an email from {them}. Do \
                 not apply again: they may have it already."
            ),
        ),
        ApplicationStatus::Failed => {
            let why = app.failure.as_ref().map(|failure| failure.message.clone());
            (words.into(), why.unwrap_or_default())
        }
    };
    let mark = match app.status {
        ApplicationStatus::Sent if app.confirmed == Some(true) => Mark::Sure,
        _ => mark(tone),
    };
    Became { mark, title, text }
}

/// One step of what happened. What is going on now has no time, and neither has a yes: nobody wrote down when.
type Step<'a> = (Mark, String, Option<&'a Time>);

pub fn steps(app: &Application, is_out: bool) -> Vec<Step<'_>> {
    use ApplicationStatus::{Failed, NeedsAnswers, NeedsReview, NotConfirmed, Sending, Sent};
    let them = app.company.as_deref().unwrap_or("The company");
    let begun = if app.review {
        "You asked for it to be prepared"
    } else {
        "You sent it without a review"
    };
    let mut steps = vec![(Mark::Sent, begun.to_owned(), Some(&app.created_at))];
    if app.review && (is_out || matches!(app.status, Sent | NotConfirmed)) {
        steps.push((Mark::Sent, "You read it and said yes".into(), None));
    }
    let moved = Some(&app.updated_at);
    steps.push(match app.status {
        Sending if is_out => (Mark::Work, "Sending".into(), None),
        Sending => (Mark::Work, "Working on the form".into(), None),
        NeedsReview => (Mark::Turn, "The form is filled in".into(), moved),
        NeedsAnswers => (Mark::Turn, format!("{them} asks for more"), moved),
        Sent => (Mark::Sent, "Sent".into(), app.sent_at.as_ref()),
        NotConfirmed => (Mark::Maybe, "It may have arrived".into(), moved),
        Failed => (Mark::Not, "Not sent".into(), moved),
    });
    if app.status == Sent && app.confirmed == Some(true) {
        steps.push((Mark::Sure, format!("{them} confirmed it"), None));
    }
    steps
}

#[component]
pub fn Story(
    app: Application,
    is_out: bool,
    now: Now,
    #[props(default = "What happened")] title: &'static str,
) -> Element {
    rsx! {
        section { class: "then",
            h3 { class: "part-title", "{title}" }
            ol { class: "story",
                for (at , (mark , words , time)) in steps(&app, is_out).into_iter().enumerate() {
                    li { key: "{at}",
                        State { mark, "" }
                        span { "{words}" }
                        if let Some(time) = time {
                            span { class: "soft", "{now.moment(time)}" }
                        } else if mark == Mark::Work {
                            span { class: "soft", "now" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::applications::tests::app;
    use contract::{Failure, GivenAnswer};

    const AT: &str = "2026-12-23T08:00:00.000Z";

    fn detail(application: Application, answered: bool) -> ApplicationDetail {
        let answer = GivenAnswer {
            label: "Name".into(),
            value: "Ada".into(),
        };
        ApplicationDetail {
            application,
            questions: vec![],
            answers: if answered { vec![answer] } else { vec![] },
        }
    }

    #[test]
    fn a_form_that_is_filled_in_is_not_called_sent() {
        let filling = detail(app("app_1", ApplicationStatus::Sending, AT), false);
        assert!(!is_out(&filling, false));
        let words = became(&filling.application, false);
        assert_eq!(words.title, "Filling in the form");
        assert!(words.text.ends_with("Nothing is sent before your yes."));

        assert!(is_out(&filling, true), "approved in this tab");
        let approved = detail(app("app_1", ApplicationStatus::Sending, AT), true);
        assert!(is_out(&approved, false), "approved elsewhere");
        assert_eq!(became(&approved.application, true).title, "On its way to Crust");
        let straight = Application {
            review: false,
            ..app("app_1", ApplicationStatus::Sending, AT)
        };
        assert!(is_out(&detail(straight, false), false));
        let waiting = detail(app("app_1", ApplicationStatus::NeedsReview, AT), true);
        assert!(!is_out(&waiting, false));
    }

    #[test]
    fn it_says_what_is_known_and_no_more() {
        let sent = app("app_1", ApplicationStatus::Sent, AT);
        let words = |app: &Application| became(app, false);
        assert_eq!(words(&sent).title, "Sent");
        assert!(words(&sent).text.starts_with("No confirmation shown."));
        let confirmed = Application {
            confirmed: Some(true),
            ..sent
        };
        assert_eq!(words(&confirmed).mark, Mark::Sure);
        assert_eq!(words(&confirmed).text, "Crust confirmed that it arrived.");
        let unsure = app("app_1", ApplicationStatus::NotConfirmed, AT);
        assert_eq!(words(&unsure).title, "May have arrived");
        assert!(words(&unsure).text.contains("Do not apply again"));
        let failed = Application {
            failure: Some(Failure {
                reason: "job_closed".into(),
                message: "The job is closed.".into(),
                can_retry: false,
            }),
            ..app("app_1", ApplicationStatus::Failed, AT)
        };
        assert_eq!(words(&failed).title, "Not sent");
        assert_eq!(words(&failed).text, "The job is closed.");
    }

    #[test]
    fn the_story_tells_of_a_yes_only_where_there_was_one() {
        let told = |app: Application, is_out| -> Vec<String> {
            steps(&app, is_out).into_iter().map(|(_, words, _)| words).collect()
        };
        let yes = "You read it and said yes";
        assert_eq!(
            told(app("app_1", ApplicationStatus::Sending, AT), false),
            ["You asked for it to be prepared", "Working on the form"]
        );
        assert_eq!(
            told(app("app_1", ApplicationStatus::Sending, AT), true),
            ["You asked for it to be prepared", yes, "Sending"]
        );
        assert_eq!(
            told(app("app_1", ApplicationStatus::Failed, AT), false),
            ["You asked for it to be prepared", "Not sent"]
        );
        let straight = Application {
            review: false,
            confirmed: Some(true),
            ..app("app_1", ApplicationStatus::Sent, AT)
        };
        assert_eq!(
            told(straight, false),
            ["You sent it without a review", "Sent", "Crust confirmed it"]
        );
    }
}
