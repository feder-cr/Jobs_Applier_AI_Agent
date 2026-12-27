//! The list of applications: whose turn it is, what is under way, what was sent and what was not.
use super::follow::{Mine, use_mine};
use super::said::is_said;
use crate::answer::Head;
use crate::data::applications::my_applications;
use crate::route::Route;
use chrono::{DateTime, TimeZone, Utc};
use contract::{Application, ApplicationStatus};
#[cfg(feature = "server")]
use dioxus::fullstack::FullstackContext;
use dioxus::prelude::*;
use rules::words::{age, left, number};
use ui::{Button, ButtonLink, Empty, Group, Hint, Look, PaneBones, Row, Size, State, open_row, use_keys};

use crate::when::{Now, use_now};

const KEYS: &[Hint] = &[("j k", "next, previous application")];

/// Where an application is opened: its form while that waits to be read, and its story at any other time.
pub fn path_of(app: &Application) -> Route {
    let id = app.application_id.to_string();
    match app.status {
        ApplicationStatus::NeedsReview => Route::Review { id },
        _ => Route::Application { id },
    }
}

/// The whole address of all that were sent, or all that were not.
pub fn path_of_all(failed: bool, cursor: Option<String>) -> Route {
    let status = if failed { "failed" } else { "sent" };
    Route::AllApplications {
        status: Some(crate::address::Said(status.into())),
        cursor: cursor.map(crate::address::Said),
    }
}

/// The time at the end of a row: how long one still waits, or else how old it is.
fn when<Zone: TimeZone>(app: &Application, waits: bool, now: &DateTime<Zone>) -> String {
    match &app.review_expires_at {
        Some(until) if waits => {
            let left = left(until, now.with_timezone(&Utc));
            if left.is_empty() { "Closed".into() } else { left }
        }
        _ => age(app.sent_at.as_ref().unwrap_or(&app.updated_at), now),
    }
}

/// The application that is open.
fn open_id(route: &Route) -> Option<&str> {
    match route {
        Route::Application { id } | Route::Review { id } => Some(id),
        _ => None,
    }
}

/// The list stays while the pages take turns beside it, so opening another one changes nothing on the left.
#[component]
pub fn Beside() -> Element {
    let mine = use_mine(use_loader(my_applications)?);
    use_context_provider(|| mine);
    let route = use_route::<Route>();
    if route == (Route::Applications {}) && mine.list().is_empty() {
        return rsx! { Nothing {} };
    }
    let path = route.to_string();
    let opened = open_id(&route).unwrap_or_default().to_owned();
    rsx! {
        main { class: "two", id: "page",
            List { mine, route }
            // Another one is another form, with nothing left of the last one.
            for (path , opened) in [(path, opened)] {
                ErrorBoundary { key: "{path}", handle_error: move |error: ErrorContext| rsx! { Broken { error, id: opened.clone() } },
                    SuspenseBoundary { fallback: |_| rsx! { Coming {} },
                        // By this it finds its place again after it has waited, as in `lost.rs`.
                        i { hidden: true }
                        Outlet::<Route> {}
                    }
                }
            }
        }
    }
}

#[component]
fn Coming() -> Element {
    rsx! {
        p { class: "sr", role: "status", "Reading the application" }
        PaneBones {}
    }
}

#[component]
fn Nothing() -> Element {
    rsx! {
        Head { title: "Applications" }
        main { class: "one-empty", id: "page",
            Empty { title: "No applications yet", name: "Applications",
                p { "Pick the jobs you want. Their forms come here, filled in, and wait for you to read them before anything is sent." }
                div { class: "btns",
                    ButtonLink { to: "/jobs", look: Look::Main, size: Size::Big, "Find jobs" }
                }
            }
        }
    }
}

/// One application that did not open. The list beside it stays.
#[component]
fn Broken(error: ErrorContext, id: String) -> Element {
    #[cfg(feature = "server")]
    if let Some(error) = error.error() {
        FullstackContext::commit_error_status(error);
    }
    rsx! {
        Head { title: "Not opened" }
        super::Aside { title: "This did not open",
            div { role: "alert",
                p { class: "lead",
                    if is_said(&id) {
                        "Something on our side did not answer, so we do not know yet what came of your yes. It is never sent twice. Look \
                         again in a minute."
                    } else {
                        "Something on our side did not answer. Nothing was sent or changed because of it. If it happens again, wait a \
                         minute."
                    }
                }
            }
            div { class: "btns",
                Button { look: Look::Main, size: Size::Big, onclick: move |_| error.clear_errors(), "Try again" }
            }
        }
    }
}

#[component]
fn List(mine: Mine, route: Route) -> Element {
    let now = use_now();
    let open = open_id(&route).map(str::to_owned);
    let list = mine.list();
    let all = |failed: bool, count: i64, shown: usize| {
        let is_open = matches!(&route, Route::AllApplications { status, .. }
            if status.as_ref().is_some_and(|status| status.0 == "failed") == failed);
        usize::try_from(count).is_ok_and(|count| count > shown).then(|| {
            rsx! {
                ButtonLink {
                    to: path_of_all(failed, None),
                    look: Look::Bare,
                    size: Size::Small,
                    "aria-current": is_open.then_some("page"),
                    "Show all {number(count)}"
                }
            }
        })
    };
    let parts = [
        ("Your turn", &list.waiting, None),
        ("Under way", &list.sending, None),
        ("Sent", &list.sent, all(false, list.counts.sent, list.sent.len())),
        (
            "Not sent, not charged",
            &list.failed,
            all(true, list.counts.failed, list.failed.len()),
        ),
    ];
    rsx! {
        section { class: "list", "aria-label": "Applications",
            header { class: "list-head",
                h1 { "Applications" }
            }
            p { class: "sr", role: "status", "{mine.news}" }
            // In a form the same keys go through its lines.
            if !matches!(route, Route::Review { .. }) {
                Keys { mine, open: open.clone() }
            }
            div { class: "list-body",
                for (name , apps , end) in parts {
                    if !apps.is_empty() {
                        Group { key: "{name}", name, end,
                            Rows { apps: apps.clone(), open: open.clone(), now }
                        }
                    }
                }
            }
        }
    }
}

/// The one a step before or after the open one. The first when none of the list is open.
fn beside<'a>(all: impl Iterator<Item = &'a Application>, open: Option<&str>, step: isize) -> Option<&'a Application> {
    let all: Vec<_> = all.collect();
    let at = all.iter().position(|app| Some(app.application_id.as_str()) == open);
    let to = at.map_or(0, |at| at.saturating_add_signed(step));
    all.get(to.min(all.len().saturating_sub(1))).copied()
}

#[component]
fn Keys(mine: Mine, open: Option<String>) -> Element {
    use_keys(KEYS, move |key| {
        let step = match key {
            "j" => 1,
            "k" => -1,
            _ => return false,
        };
        let to = beside(mine.list().all(), open.as_deref(), step).map(path_of);
        if let Some(to) = to {
            open_row(to);
        }
        true
    });
    rsx! {}
}

/// Applications as rows, here and on the page with all of them.
#[component]
pub fn Rows(apps: Vec<Application>, #[props(default)] open: Option<String>, now: Now) -> Element {
    let mine = use_context::<Mine>();
    rsx! {
        for app in apps {
            One { key: "{app.application_id}", mine, now, open: open.as_deref() == Some(app.application_id.as_str()), app }
        }
    }
}

#[component]
fn One(mine: Mine, now: Now, open: bool, app: Application) -> Element {
    let (words, mark) = mine.stands(&app);
    let when = when(&app, mark == ui::Mark::Turn, &now.here());
    let to = path_of(&app);
    let title = app.title.or(app.url).unwrap_or_else(|| "Application".into());
    rsx! {
        Row {
            to,
            title,
            company: app.company.unwrap_or_default(),
            when,
            end: rsx! { State { mark, "{words}" } },
            open,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::applications::tests::app;
    use contract::Time;

    const AT: &str = "2026-12-23T08:00:00.000Z";

    #[test]
    fn one_that_waits_to_be_read_opens_as_its_form() {
        let address = |status| path_of(&app("app_1", status, AT)).to_string();
        assert_eq!(address(ApplicationStatus::NeedsReview), "/applications/app_1/review");
        for status in [
            ApplicationStatus::NeedsAnswers,
            ApplicationStatus::Sending,
            ApplicationStatus::Sent,
            ApplicationStatus::Failed,
        ] {
            assert_eq!(address(status), "/applications/app_1");
        }
        assert_eq!(
            path_of_all(true, Some("a b".into())).to_string(),
            "/applications/all?status=failed&cursor=a%2520b"
        );
    }

    #[test]
    fn a_row_says_how_long_it_still_waits_or_how_old_it_is() {
        let now: DateTime<Utc> = "2026-12-24T09:00:00Z".parse().expect("a moment");
        let until = |at: &str| Application {
            review_expires_at: Some(Time::new(at)),
            ..app("app_1", ApplicationStatus::NeedsReview, AT)
        };
        assert_eq!(when(&until("2026-12-26T09:00:00Z"), true, &now), "2 days left");
        assert_eq!(when(&until("2026-12-24T08:59:00Z"), true, &now), "Closed");
        // Its yes was given, so nothing of it waits.
        assert_eq!(when(&until("2026-12-26T09:00:00Z"), false, &now), "Yesterday");
        let sent = Application {
            sent_at: Some(Time::new("2026-12-24T06:00:00Z")),
            ..app("app_1", ApplicationStatus::Sent, AT)
        };
        assert_eq!(when(&sent, false, &now), "3 h");
    }

    #[test]
    fn the_keys_go_through_the_list_and_stop_at_its_ends() {
        let all = ["a", "b", "c"].map(|id| app(id, ApplicationStatus::Sent, AT));
        let to = |open, step| {
            let to = beside(all.iter(), open, step);
            to.map(|app| app.application_id.as_str())
        };
        assert_eq!(to(Some("a"), 1), Some("b"));
        assert_eq!(to(Some("c"), 1), Some("c"));
        assert_eq!(to(Some("a"), -1), Some("a"));
        assert_eq!(to(None, 1), Some("a"));
        assert!(beside([].iter(), None, 1).is_none());
    }
}
