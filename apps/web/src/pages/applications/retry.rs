//! The same job again, in the same way as before.
use super::follow::Mine;
use crate::data::jobs::apply;
use crate::data::to_its_end;
use crate::pages::jobs::new_request;
use contract::{ApiError, Application, Applied, ApplyInput, JobUrl, RequestId, WhichJob};
use dioxus::prelude::*;
use ui::{Button, ButtonLink, Look, News, Place, Trouble, tell_hawk, use_act};

/// None for one that has neither a listing nor an address any more.
fn job_of(app: &Application) -> Option<WhichJob> {
    match (&app.listing_id, &app.url) {
        (Some(id), _) => Some(WhichJob::Listing { listing_id: id.clone() }),
        (None, Some(url)) => Some(WhichJob::Address {
            job_url: JobUrl::new(url),
        }),
        (None, None) => None,
    }
}

/// The company asked for something that has a place in the details, so it comes before another try.
fn lacks_details(app: &Application) -> bool {
    let reason = app.failure.as_ref().map(|failure| failure.reason.as_str());
    reason == Some("missing_candidate_fields")
}

#[component]
pub fn Retry(app: Application) -> Element {
    let mine = use_context::<Mine>();
    let act = use_act();
    let mut trouble = use_signal(|| None::<String>);
    // Pressed twice, or after an answer that got lost, it asks for the same application and never for a second one.
    let mut request = use_signal(|| None::<RequestId>);
    let Some(job) = job_of(&app) else { return rsx! {} };
    let review = app.review;
    let again = move |_| {
        let job = job.clone();
        async move {
            if act.is_busy() {
                return;
            }
            trouble.set(None);
            let request_id = request.write().get_or_insert_with(new_request).clone();
            let asked = ApplyInput {
                request_id,
                review: Some(review),
                jobs: vec![job],
            };
            let asking = to_its_end(async move {
                let answer = apply(asked).await.map_err(ApiError::from);
                mine.look_again();
                answer
            });
            let answer = act.run(asking).await;
            let words = match answer.map(|answer| answer.results.into_iter().next()) {
                Ok(Some(Applied::Started { application, .. })) => {
                    if !review {
                        tell_hawk(News::Done);
                    }
                    _ = navigator().push(format!("/applications/{}", application.application_id));
                    return;
                }
                Ok(Some(Applied::NotStarted { message, .. })) => {
                    request.set(None);
                    message
                }
                Ok(None) => "This did not work. Try again in a minute.".into(),
                Err(refusal) => refusal.message,
            };
            trouble.set(Some(words));
        }
    };
    rsx! {
        div { class: "btns",
            if lacks_details(&app) {
                ButtonLink { to: Place::Profile.path(), look: Look::Main, "Add it to your details" }
                Button { busy: act.is_busy().then_some("Trying again"), onclick: again, "Try again" }
            } else {
                Button { look: Look::Main, busy: act.is_busy().then_some("Trying again"), onclick: again, "Try again" }
            }
            p { class: "soft",
                if review { "You read the form again before it goes." } else { "It goes out without a review, as before." }
            }
        }
        if let Some(words) = trouble() {
            Trouble { words }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::applications::tests::app;
    use contract::ApplicationStatus;

    #[test]
    fn it_is_the_listing_again_or_else_the_address_the_person_gave() {
        let failed = app("app_1", ApplicationStatus::Failed, "2026-12-23T08:00:00.000Z");
        let is_listing = |job| matches!(job, Some(WhichJob::Listing { listing_id }) if listing_id.as_str() == "job_1");
        assert!(is_listing(job_of(&failed)));
        let given = Application {
            listing_id: None,
            ..failed
        };
        assert!(
            matches!(job_of(&given), Some(WhichJob::Address { job_url }) if job_url.as_str() == "https://crust.example/jobs/1")
        );
        assert_eq!(job_of(&Application { url: None, ..given }), None);
    }

    #[test]
    fn only_what_the_details_have_a_place_for_leads_to_them() {
        let failed = |reason: &str| Application {
            failure: Some(contract::Failure {
                reason: reason.into(),
                message: String::new(),
                can_retry: true,
            }),
            ..app("app_1", ApplicationStatus::Failed, "2026-12-23T08:00:00.000Z")
        };
        assert!(lacks_details(&failed("missing_candidate_fields")));
        assert!(!lacks_details(&failed("site_unavailable")));
    }
}
