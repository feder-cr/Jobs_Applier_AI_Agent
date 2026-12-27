//! The one yes to a set of jobs: which request it is, what it says before, and what came of it.
use contract::{Applied, ApplyRefusal, Job, ListingId, RequestId};
use rules::words::plural;
use std::collections::HashMap;

/// The requests nobody has heard of yet. Pressed again after an answer that got lost, the same jobs are the same request,
/// and the server knows it by its id. So nothing is ever applied to twice.
#[derive(Default)]
pub struct Requests(HashMap<(bool, Vec<ListingId>), RequestId>);

impl Requests {
    pub fn id_for(&mut self, review: bool, jobs: &[ListingId], new: impl FnOnce() -> RequestId) -> RequestId {
        self.0.entry((review, jobs.to_vec())).or_insert_with(new).clone()
    }

    /// The server said what became of each job, so the next press is another yes.
    pub fn answered(&mut self, review: bool, jobs: &[ListingId]) {
        self.0.remove(&(review, jobs.to_vec()));
    }
}

/// An id that nobody has made before.
pub fn new_request() -> RequestId {
    #[cfg(target_arch = "wasm32")]
    return web_sys::window()
        .and_then(|window| window.crypto().ok())
        .map(|crypto| crypto.random_uuid().into())
        .unwrap_or_else(|| RequestId::new(""));
    // Nobody presses anything on the server, and it takes no request without an id.
    #[cfg(not(target_arch = "wasm32"))]
    RequestId::new("")
}

/// What became of each job so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome(Vec<Applied>);

pub fn listing(one: &Applied) -> Option<&ListingId> {
    let (Applied::Started { listing_id, .. } | Applied::NotStarted { listing_id, .. }) = one;
    listing_id.as_ref()
}

fn is_blind(one: &Applied) -> bool {
    matches!(
        one,
        Applied::NotStarted {
            code: ApplyRefusal::NotReviewable,
            ..
        }
    )
}

impl Outcome {
    /// What is said of a job later is what counts.
    pub fn take_in(&mut self, came: Vec<Applied>) {
        self.0
            .retain(|had| !came.iter().any(|one| listing(one) == listing(had)));
        self.0.extend(came);
    }

    pub fn started(&self) -> Vec<&Applied> {
        self.0
            .iter()
            .filter(|one| matches!(one, Applied::Started { .. }))
            .collect()
    }

    /// Those whose form cannot be shown before it goes. They wait for another yes.
    pub fn blind(&self) -> Vec<ListingId> {
        self.0
            .iter()
            .filter(|one| is_blind(one))
            .filter_map(listing)
            .cloned()
            .collect()
    }

    pub fn refused(&self) -> Vec<&Applied> {
        let is_refused = |one: &&Applied| matches!(one, Applied::NotStarted { .. }) && !is_blind(one);
        self.0.iter().filter(is_refused).collect()
    }

    /// Those of `jobs` nobody said anything of yet, in their order. Asked for again they are the same requests.
    pub fn rest(&self, jobs: &[Job]) -> Vec<ListingId> {
        let is_open = |id: &&ListingId| !self.0.iter().any(|one| listing(one) == Some(*id));
        jobs.iter()
            .map(|job| &job.listing_id)
            .filter(is_open)
            .cloned()
            .collect()
    }

    pub fn skip_blind(&mut self) {
        self.0.retain(|one| !is_blind(one));
    }

    pub fn title(&self) -> String {
        match self.started().len() {
            0 => "Nothing was started".into(),
            count => format!("{} on the way", plural(count as i64, "application")),
        }
    }

    /// Where the started ones can be followed.
    pub fn follow(&self) -> String {
        let started = self.started();
        let reviewed = started
            .iter()
            .filter(|one| matches!(one, Applied::Started { application, .. } if application.review))
            .count();
        match (reviewed, started.len() - reviewed) {
            (_, 0) => {
                "Each form shows up under Applications as soon as it is filled in. Nothing is sent until you have \
                       read it."
                    .into()
            }
            (0, _) => "They are being sent. You can follow them under Applications.".into(),
            (reviewed, rest) => {
                let forms = if reviewed == 1 {
                    "One form shows".into()
                } else {
                    format!("{reviewed} forms show")
                };
                let others = if rest == 1 { "The other is" } else { "The others are" };
                format!("{forms} up under Applications for you to read. {others} being sent.")
            }
        }
    }
}

/// What the main button does, and with it the title over it.
pub fn button(jobs: usize, review: bool) -> String {
    let what = plural(jobs as i64, "application");
    if review {
        format!("Prepare {what}")
    } else {
        format!("Send {what} now")
    }
}

/// What it means to have every form shown first.
pub fn review_words(jobs: usize) -> &'static str {
    match jobs {
        1 => {
            "AIHawk fills in the form and waits. You read it, change what you like, and send it. One that fails is not \
             charged."
        }
        2 => {
            "AIHawk fills in both forms and waits. You read them, change what you like, and send them. One that fails is \
             not charged."
        }
        _ => {
            "AIHawk fills in the forms and waits. You read them, change what you like, and send them. One that fails is \
             not charged."
        }
    }
}

/// What it means to have none shown.
pub fn blind_words(jobs: usize) -> String {
    let (these, company) = match jobs {
        1 => ("this job".into(), "The company"),
        2 => ("both jobs".into(), "Each company"),
        _ => (format!("all {jobs} jobs"), "Each company"),
    };
    format!(
        "This is your yes for {these}. {company} gets the filled form without you seeing it first. One that fails is not \
         charged."
    )
}

/// Why these are too many: a title, and what helps. None when they are not.
pub fn too_many(jobs: usize, left: i64, on_sale: bool) -> Option<(String, String)> {
    let over = jobs as i64 - left;
    if over <= 0 {
        return None;
    }
    let (title, helps) = match (left, on_sale) {
        (0, true) => ("You have no applications left".into(), "A pack adds more.".into()),
        (0, false) => (
            "You have no applications left".into(),
            "Packs are not on sale yet.".into(),
        ),
        (_, true) => (picked(jobs, left), format!("Take {over} out, or get a pack.")),
        (_, false) => (
            picked(jobs, left),
            format!("Take {over} out. Packs are not on sale yet."),
        ),
    };
    Some((title, helps))
}

fn picked(jobs: usize, left: i64) -> String {
    format!("You picked {jobs} and have {} left", plural(left, "application"))
}

/// The job a result is about, out of those that were asked about.
pub fn job_of<'a>(one: &Applied, jobs: &'a [Job]) -> Option<&'a Job> {
    jobs.iter().find(|job| Some(&job.listing_id) == listing(one))
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::ApplyResult;
    use serde_json::{Value, json};
    use std::cell::Cell;

    fn ids(ids: &[&str]) -> Vec<ListingId> {
        ids.iter().map(|id| ListingId::new(*id)).collect()
    }

    fn started(id: &str, review: bool) -> Value {
        json!({ "ok": true, "listingId": id, "jobUrl": null, "application": {
            "applicationId": id, "status": "sending", "listingId": id, "title": "Baker", "company": "Northwind", "url": null,
            "createdAt": "2026-12-24T10:00:00Z", "updatedAt": "2026-12-24T10:00:00Z", "sentAt": null, "confirmed": null,
            "failure": null, "charged": null, "questionCount": 0, "review": review, "reviewExpiresAt": null,
        } })
    }

    fn refused(id: &str, code: &str) -> Value {
        json!({ "ok": false, "listingId": id, "jobUrl": null, "code": code, "message": "No." })
    }

    fn came(results: Vec<Value>) -> Vec<Applied> {
        let left = json!({ "free": 1, "paid": 0, "total": 1 });
        let result = json!({ "results": results, "applicationsLeft": left });
        serde_json::from_value::<ApplyResult>(result)
            .expect("it is an answer")
            .results
    }

    #[test]
    fn a_press_after_a_lost_answer_is_the_same_request_and_one_after_an_answer_is_not() {
        let made = Cell::new(0);
        let new = || {
            made.set(made.get() + 1);
            RequestId::new(made.get().to_string())
        };
        let mut requests = Requests::default();
        let jobs = ids(&["a", "b"]);
        let first = requests.id_for(true, &jobs, new);
        assert_eq!(
            requests.id_for(true, &jobs, new),
            first,
            "nobody knows what became of it"
        );
        assert_ne!(requests.id_for(false, &jobs, new), first, "sent unread is another yes");
        assert_ne!(requests.id_for(true, &jobs[..1], new), first);
        requests.answered(true, &jobs);
        assert_ne!(requests.id_for(true, &jobs, new), first);
    }

    #[test]
    fn what_came_is_told_apart_and_the_later_word_counts() {
        let mut outcome = Outcome::default();
        outcome.take_in(came(vec![
            started("a", true),
            refused("b", "not_reviewable"),
            refused("c", "job_closed"),
            refused("d", "not_reviewable"),
        ]));
        assert_eq!(outcome.title(), "1 application on the way");
        assert_eq!(outcome.blind(), ids(&["b", "d"]));
        assert_eq!(outcome.refused().len(), 1);

        outcome.take_in(came(vec![started("b", false), refused("d", "try_later")]));
        assert_eq!(outcome.title(), "2 applications on the way");
        assert_eq!(outcome.blind(), []);
        assert_eq!(outcome.refused().len(), 2);
        let mixed = "One form shows up under Applications for you to read. The other is being sent.";
        assert_eq!(outcome.follow(), mixed);
    }

    #[test]
    fn what_no_answer_came_for_can_be_asked_for_again_and_nothing_else() {
        let jobs = ["a", "b", "c", "d"].map(|id| {
            let job = json!({ "listingId": id, "title": "Baker", "company": "Northwind", "logo": null, "locations": [],
                "workplace": null, "employment": null, "salary": null, "postedAt": null, "url": "https://example.com",
                "application": null, "score": null });
            serde_json::from_value::<Job>(job).expect("it is a job")
        });
        let mut outcome = Outcome::default();
        outcome.take_in(came(vec![started("a", true), refused("b", "job_closed")]));
        assert_eq!(outcome.rest(&jobs), ids(&["c", "d"]));
        outcome.take_in(came(vec![started("c", true), started("d", true)]));
        assert_eq!(outcome.rest(&jobs), []);
    }

    #[test]
    fn what_is_skipped_is_not_sent() {
        let mut outcome = Outcome::default();
        outcome.take_in(came(vec![refused("b", "not_reviewable"), refused("c", "job_closed")]));
        outcome.skip_blind();
        assert_eq!(outcome.blind(), []);
        assert_eq!(
            (outcome.title().as_str(), outcome.refused().len()),
            ("Nothing was started", 1)
        );
    }

    #[test]
    fn it_says_whether_a_form_can_be_read_before_it_goes() {
        let follow = |results| {
            let mut outcome = Outcome::default();
            outcome.take_in(came(results));
            outcome.follow()
        };
        assert!(follow(vec![started("a", true)]).ends_with("Nothing is sent until you have read it."));
        assert!(follow(vec![started("a", false)]).starts_with("They are being sent."));
        assert_eq!(button(2, true), "Prepare 2 applications");
        assert_eq!(button(1, false), "Send 1 application now");
        assert!(blind_words(1).starts_with("This is your yes for this job. The company gets"));
        assert!(blind_words(2).starts_with("This is your yes for both jobs."));
        assert!(blind_words(3).starts_with("This is your yes for all 3 jobs. Each company gets"));
    }

    #[test]
    fn nobody_is_asked_to_send_more_than_they_have_left() {
        let words = |jobs, left, on_sale| too_many(jobs, left, on_sale);
        assert_eq!(words(2, 2, true), None);
        let said = |title: &str, helps: &str| Some((title.to_owned(), helps.to_owned()));
        assert_eq!(
            words(3, 1, true),
            said("You picked 3 and have 1 application left", "Take 2 out, or get a pack.")
        );
        assert_eq!(
            words(3, 1, false),
            said(
                "You picked 3 and have 1 application left",
                "Take 2 out. Packs are not on sale yet."
            )
        );
        assert_eq!(
            words(1, 0, true),
            said("You have no applications left", "A pack adds more.")
        );
        assert_eq!(
            words(1, 0, false),
            said("You have no applications left", "Packs are not on sale yet.")
        );
    }
}
