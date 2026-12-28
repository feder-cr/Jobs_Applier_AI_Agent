//! The program is stopped in the middle, as when its computer is switched off: nothing in it runs on, and nobody tidies
//! up. What is in the database then has to be enough for whoever comes next. Each is stopped a little later every time,
//! until it comes to its end.

use std::collections::BTreeSet;
use std::sync::Arc;

use contract::{ApplicationStatus, ReviewDraftInput, ReviewId};
use serde_json::json;
use store::later::AtOnce;
use store::{Db, db};
use tokio::runtime::Builder;
use tokio::time::timeout;

use super::*;
use crate::service::twin::invented_form;
use crate::{Me, Server, outside};

const LATER_BY: Duration = Duration::from_millis(2);

impl Site {
    /// Does it with a program of its own, which is stopped after this long. Returns whether it came to its end.
    async fn stopped<Done>(
        &self,
        after: Duration,
        of: &SignedIn,
        work: impl FnOnce(Me) -> Done + Send + 'static,
    ) -> bool
    where
        Done: Future,
    {
        let (settings, service, person) = (self.server.settings.clone(), self.twin.clone(), of.person.clone());
        let program = move || {
            let program = Builder::new_current_thread().enable_all().build().unwrap();
            program.block_on(async {
                let server = Server {
                    db: Db::new(db::options(&settings.database_url).unwrap().application_name("stopped")),
                    settings,
                    outside: outside::client().unwrap(),
                    service,
                    later: Arc::new(AtOnce::default()),
                    underway: Arc::default(),
                };
                timeout(after, work(server.api_for(person))).await.is_ok()
            })
            // Whatever still runs in it ends here.
        };
        let ended = tokio::task::spawn_blocking(program).await.unwrap();
        // Postgres still does what it was sent last.
        let connected =
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND application_name = 'stopped'";
        while self.one::<i64>(connected).await > 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        ended
    }

    /// Minutes later the schedule comes by.
    async fn minutes_later(&self, of: &SignedIn) {
        self.run("UPDATE review_decisions SET created_at = now() - interval '3 minutes'")
            .await;
        self.all_due(of).await;
        self.refresh().await;
    }
}

#[tokio::test]
async fn wherever_an_application_is_stopped_each_job_is_sent_once_and_paid_for_once() {
    let test = Site::new().await;
    let jobs = ["job_austin", "job_berlin", "job_remote"];
    let mut after = Duration::ZERO;
    let mut ended = false;
    while !ended {
        let jane = test.ready(JANE).await;
        jane.service.cannot_be_reviewed("job_remote");
        let call = yes_to(listings(&jobs));
        let again = call.clone();
        ended = test.stopped(after, &jane, async |me: Me| me.apply(call).await).await;
        after += LATER_BY;

        test.minutes_later(&jane).await;
        let states = test.column(&jane, "state").await;
        let begun = states.iter().filter(|state| *state == "accepted").count();
        assert!(begun == 0 || begun == 2, "all of the call or nothing of it: {states:?}");
        assert_eq!(test.left(&jane).await, 25 - i64::try_from(begun).unwrap());
        // Whoever asked heard nothing, and asks again.
        let result = jane.api.apply(again).await.unwrap();
        assert_eq!(became(&result), ["ok", "ok", "not_reviewable"]);
        assert_eq!(test.left(&jane).await, 23);
        let arrived = jobs.map(|job| {
            let of_job = |(body, ids): (ApplicationBody, crate::service::ApplicationIds)| {
                (body.job == listings(&[job])[0]).then_some(ids.request_id)
            };
            sent_by(&jane).into_iter().filter_map(of_job).collect::<BTreeSet<_>>()
        });
        let rows = test.rows(&jane).await;
        let kept = rows.iter().filter(|row| row["state"] == "accepted");
        let kept: BTreeSet<Uuid> = kept.map(|row| given(row["id"].clone())).collect();
        assert_eq!((arrived[0].len(), arrived[1].len()), (1, 1));
        assert_eq!(&arrived[0] | &arrived[1], kept);
    }
}

/// A yes with the answers, or a no.
#[derive(Clone)]
struct Choice {
    id: ApplicationId,
    review_id: ReviewId,
    yes: Option<ReviewDraftInput>,
}

impl Choice {
    async fn make(self, me: Me) -> Reply<Application> {
        match self.yes {
            Some(yes) => me.approve(&self.id, yes).await,
            None => me.reject(&self.id, &self.review_id).await,
        }
    }
}

#[tokio::test]
async fn wherever_a_yes_or_a_no_is_stopped_it_is_made_once_and_can_be_made_again() {
    let test = Site::new().await;
    for (approves, left) in [(true, 24), (false, 25)] {
        let mut after = Duration::ZERO;
        let mut ended = false;
        while !ended {
            let jane = test.ready(JANE).await;
            let one = test.applied(&jane, "job_austin").await;
            let form = jane.service.ask_review(&one.sent_id, invented_form());
            let edits = json!([{ "fieldId": "weekends", "value": "1" }]);
            let choice = Choice {
                id: one.id.clone(),
                yes: approves.then(|| given(json!({ "reviewId": form.review_id, "edits": edits }))),
                review_id: ReviewId::new(form.review_id),
            };
            let first = choice.clone();
            ended = test.stopped(after, &jane, |me| first.make(me)).await;
            after += LATER_BY;

            test.minutes_later(&jane).await;
            let shown = jane.api.application(&one.id).await.unwrap().application.status;
            if jane.service.made(Call::Review).is_empty() {
                assert_eq!(shown, ApplicationStatus::NeedsReview);
                choice.make(test.server.api_for(jane.person.clone())).await.unwrap();
            } else {
                assert_ne!(shown, ApplicationStatus::NeedsReview);
            }
            assert_eq!(jane.service.made(Call::Review).len(), 1);
            assert_eq!(test.left(&jane).await, left);
        }
    }
}
