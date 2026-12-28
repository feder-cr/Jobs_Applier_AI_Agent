//! An application that was started here goes on while the page is open, and so do the words beside its job.
use super::known::Learned;
use crate::data::applications::{Everything, my_applications};
use crate::frame::Person;
use crate::pages::applications::Pace;
use contract::{ApplicationId, ApplicationStatus, Job, ListingId};
use dioxus::core::Task;
use dioxus::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use ui::device::Moment;
use ui::use_listening;

type OnItsWay = Vec<(ListingId, ApplicationId)>;

/// The jobs with an application on its way, each once.
fn on_their_way<'a>(jobs: impl Iterator<Item = &'a Job>) -> OnItsWay {
    let mut all: OnItsWay = jobs
        .filter_map(|job| Some((job, job.application.as_ref()?)))
        .filter(|(_, application)| application.status == ApplicationStatus::Sending)
        .map(|(job, application)| (job.listing_id.clone(), application.application_id.clone()))
        .collect();
    all.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    all.dedup();
    all
}

/// Those that are no longer on their way, and how they stand.
fn moved(going: &OnItsWay, now: &Everything) -> Vec<(ListingId, ApplicationId, ApplicationStatus)> {
    let stands = |(job, id): &(ListingId, ApplicationId)| {
        let status = now.find(id.as_str())?.status;
        (status != ApplicationStatus::Sending).then(|| (job.clone(), id.clone(), status))
    };
    going.iter().filter_map(stands).collect()
}

/// Asks how they stand while one of these jobs has an application on its way and somebody can see the page.
pub fn use_follow<'a>(jobs: impl Iterator<Item = &'a Job>, mut learned: Signal<Learned>) {
    let going = on_their_way(jobs);
    // Only someone who is signed in has applications.
    let person = try_use_context::<Person>();
    let mut is_seen = use_signal(|| true);
    let hear = use_callback(move |moment| {
        match moment {
            Moment::Hidden => is_seen.set(false),
            Moment::Seen | Moment::Online => is_seen.set(true),
            Moment::Leaving => {}
        }
        true
    });
    use_listening(move |device| device.on_moment(hear));

    let asking = use_hook(|| Rc::new(Cell::new(None::<Task>)));
    use_effect(use_reactive!(|going| {
        let is_seen = is_seen();
        if let Some(last) = asking.take() {
            last.cancel();
        }
        if going.is_empty() || !is_seen {
            return;
        }
        asking.set(Some(spawn(async move {
            let mut pace = Pace::default();
            loop {
                dioxus_timers::sleep(pace.next()).await;
                // Without an answer the words stay as they are, and the next look tells.
                let Ok(now) = my_applications().await else { continue };
                let waiting = u32::try_from(now.counts.waiting).unwrap_or(0);
                if let Some(Person(mut person)) = person.filter(|person| person.0.peek().waiting != waiting) {
                    person.write().waiting = waiting;
                }
                let moved = moved(&going, &now);
                if !moved.is_empty() {
                    let mut learned = learned.write();
                    for (job, id, status) in moved {
                        learned.moved(job, id, status);
                    }
                }
            }
        })));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::applications::tests::{app, everything};
    use serde_json::json;

    fn job(id: &str, status: Option<&str>) -> Job {
        let application = status.map(|status| json!({ "applicationId": format!("app_{id}"), "status": status }));
        serde_json::from_value(json!({
            "listingId": id, "title": "Baker", "company": "Northwind", "logo": null, "locations": [], "workplace": null,
            "employment": null, "salary": null, "postedAt": null, "url": "https://example.com",
            "application": application, "score": null,
        }))
        .expect("it is a job")
    }

    #[test]
    fn only_what_is_on_its_way_is_followed_and_only_until_it_arrives() {
        let jobs = [
            job("b", Some("sending")),
            job("a", Some("sending")),
            job("c", Some("sent")),
            job("d", None),
            job("b", Some("sending")),
        ];
        let going = on_their_way(jobs.iter());
        let ids: Vec<_> = going.iter().map(|(job, _)| job.as_str()).collect();
        assert_eq!(
            ids,
            ["a", "b"],
            "each once, in an order that does not change with the list"
        );

        let at = "2026-12-23T08:00:00.000Z";
        let now = everything(vec![
            app("app_a", ApplicationStatus::NeedsReview, at),
            app("app_b", ApplicationStatus::Sending, at),
        ]);
        let moved = moved(&going, &now);
        assert_eq!(moved.len(), 1);
        assert_eq!((moved[0].0.as_str(), moved[0].2), ("a", ApplicationStatus::NeedsReview));
    }
}
