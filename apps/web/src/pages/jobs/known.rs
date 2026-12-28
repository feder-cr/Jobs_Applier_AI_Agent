//! What the page knows of the jobs it shows: the pages of one search, and what was learned of each job since.
use contract::{
    ApiError, ApplicationId, ApplicationStatus, Applied, Job, JobApplication, JobDetail, JobPage, ListingId,
};
use std::collections::{HashMap, HashSet};

/// The pages after the first. They belong to one search, and count for no other.
#[derive(Clone, Debug, PartialEq)]
pub struct Later<Search> {
    of: Option<Search>,
    jobs: Vec<Job>,
    next: Option<String>,
}

impl<Search> Default for Later<Search> {
    fn default() -> Self {
        Self {
            of: None,
            jobs: vec![],
            next: None,
        }
    }
}

impl<Search: PartialEq + Clone> Later<Search> {
    /// The next page came, for the search it was asked for.
    pub fn take_in(&mut self, of: &Search, page: JobPage) {
        if self.of.as_ref() != Some(of) {
            *self = Self {
                of: Some(of.clone()),
                ..Self::default()
            };
        }
        self.jobs.extend(page.jobs);
        self.next = page.next_cursor;
    }

    pub fn jobs(&self, of: &Search) -> &[Job] {
        if self.is_read(of) { &self.jobs } else { &[] }
    }

    /// Where the next page begins. Until a second one is read, the first one says it.
    pub fn next(&self, of: &Search, first: Option<String>) -> Option<String> {
        if self.is_read(of) { self.next.clone() } else { first }
    }

    pub fn is_read(&self, of: &Search) -> bool {
        self.of.as_ref() == Some(of)
    }
}

/// The job that is open until someone opens another. It is chosen once for each search and stays: a later page can bring a
/// better one, and would take away what they read.
#[derive(Clone, Debug, PartialEq)]
pub struct Begins<Search>(Option<(Search, ListingId)>);

impl<Search> Default for Begins<Search> {
    fn default() -> Self {
        Self(None)
    }
}

impl<Search: PartialEq + Clone> Begins<Search> {
    /// `jobs` are those that were found so far, in the order of the list.
    pub fn with(&mut self, of: &Search, jobs: &[Job]) -> Option<ListingId> {
        let first = jobs.first()?;
        let is_there = |id: &ListingId| jobs.iter().any(|job| job.listing_id == *id);
        let chosen = self.0.take().filter(|(search, id)| search == of && is_there(id));
        let (_, id) = self
            .0
            .insert(chosen.unwrap_or_else(|| (of.clone(), first.listing_id.clone())));
        Some(id.clone())
    }
}

/// What was learned of single jobs since the list was read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Learned {
    pub read: HashMap<ListingId, Result<JobDetail, ApiError>>,
    applied: HashMap<ListingId, JobApplication>,
}

impl Learned {
    /// What became of a yes. A job that was applied to before says so from now on too.
    pub fn take_in(&mut self, came: &[Applied]) {
        for one in came {
            let (listing_id, application) = match one {
                Applied::Started {
                    listing_id,
                    application,
                    ..
                } => (listing_id, Some(application)),
                Applied::NotStarted {
                    listing_id,
                    application,
                    ..
                } => (listing_id, application.as_ref()),
            };
            if let (Some(id), Some(application)) = (listing_id, application) {
                let now = JobApplication {
                    application_id: application.application_id.clone(),
                    status: application.status,
                };
                self.applied.insert(id.clone(), now);
            }
        }
    }

    /// How the application to this job stands now.
    pub fn moved(&mut self, id: ListingId, application_id: ApplicationId, status: ApplicationStatus) {
        self.applied.insert(id, JobApplication { application_id, status });
    }

    pub fn is_applied(&self, id: &ListingId) -> bool {
        self.applied.contains_key(id)
    }

    /// The job as it is now.
    pub fn now(&self, mut job: Job) -> Job {
        if let Some(application) = self.applied.get(&job.listing_id) {
            job.application = Some(application.clone());
        }
        if let Some(Ok(read)) = self.read.get(&job.listing_id) {
            job.score = job.score.or_else(|| read.job.score.clone());
            // What was compared stays as it came with the list, or a job would move away from under the finger that opens it.
            job.fit = job.fit.or_else(|| read.job.fit.clone());
        }
        job
    }

    /// Each job once, in the order they came.
    pub fn all<'a>(&self, pages: impl IntoIterator<Item = &'a Job>) -> Vec<Job> {
        let mut seen = HashSet::new();
        let new = pages.into_iter().filter(|job| seen.insert(&job.listing_id));
        new.map(|job| self.now(job.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::ApplyResult;
    use serde_json::json;

    fn job(id: &str) -> Job {
        serde_json::from_value(json!({
            "listingId": id, "title": "Baker", "company": "Northwind", "logo": null, "locations": [], "workplace": null,
            "employment": null, "salary": null, "postedAt": null, "url": "https://example.com", "application": null,
            "score": null,
        }))
        .expect("it is a job")
    }

    fn page(ids: &[&str], next: Option<&str>) -> JobPage {
        JobPage {
            jobs: ids.iter().map(|id| job(id)).collect(),
            next_cursor: next.map(Into::into),
            unknown_places: vec![],
            from_elsewhere: false,
        }
    }

    fn named(jobs: &[Job]) -> String {
        jobs.iter().map(|job| job.listing_id.as_str()).collect()
    }

    #[test]
    fn later_pages_belong_to_one_search() {
        let first = || Some("two".to_owned());
        let mut later = Later::default();
        assert_eq!(later.next(&"baker", first()), first());
        later.take_in(&"baker", page(&["c"], Some("three")));
        later.take_in(&"baker", page(&["d"], None));
        assert_eq!(named(later.jobs(&"baker")), "cd");
        assert_eq!(later.next(&"baker", first()), None, "this was the end");

        assert_eq!(named(later.jobs(&"cook")), "");
        assert_eq!(later.next(&"cook", first()), first());
        later.take_in(&"cook", page(&["x"], None));
        assert_eq!(named(later.jobs(&"cook")), "x", "nothing of the bakers is left");
    }

    #[test]
    fn the_job_that_is_open_stays_when_a_better_one_comes() {
        let jobs = |ids: &str| ids.split(' ').map(job).collect::<Vec<_>>();
        let mut begins = Begins::default();
        let mut with = |search, jobs: &[Job]| begins.with(&search, jobs).map(|id| id.as_str().to_owned());
        assert_eq!(with("baker", &jobs("b c")).as_deref(), Some("b"));
        assert_eq!(
            with("baker", &jobs("a b c")).as_deref(),
            Some("b"),
            "a came with a later page"
        );
        assert_eq!(with("baker", &[]), None, "it is looked for again");
        assert_eq!(with("baker", &jobs("a b")).as_deref(), Some("b"));
        assert_eq!(with("cook", &jobs("a b")).as_deref(), Some("a"));
        assert_eq!(with("cook", &jobs("c d")).as_deref(), Some("c"), "a is gone");
    }

    #[test]
    fn a_job_that_comes_twice_is_there_once() {
        let pages = [page(&["a", "b"], None), page(&["b", "c"], None)];
        let all = Learned::default().all(pages.iter().flat_map(|page| &page.jobs));
        assert_eq!(named(&all), "abc");
    }

    #[test]
    fn what_was_applied_to_and_scored_since_shows_in_the_list() {
        let application = |status: &str| {
            json!({
                "applicationId": "app", "status": status, "listingId": "a", "title": null, "company": null, "url": null,
                "createdAt": "2026-12-24T10:00:00Z", "updatedAt": "2026-12-24T10:00:00Z", "sentAt": null,
                "confirmed": null, "failure": null, "charged": null, "questionCount": 0, "review": true,
                "reviewExpiresAt": null,
            })
        };
        let no = |id: &str, code: &str| json!({ "ok": false, "listingId": id, "jobUrl": null, "code": code, "message": "No." });
        let mut before = no("b", "already_applied");
        before["application"] = application("sent");
        let came: ApplyResult = serde_json::from_value(json!({
            "results": [
                { "ok": true, "listingId": "a", "jobUrl": null, "application": application("sending") },
                before,
                no("c", "job_closed"),
            ],
            "applicationsLeft": { "free": 1, "paid": 0, "total": 1 },
        }))
        .expect("it is an answer");
        let mut learned = Learned::default();
        learned.take_in(&came.results);
        let status = |id: &str| learned.now(job(id)).application.map(|application| application.status);
        assert_eq!(status("a"), Some(ApplicationStatus::Sending));
        assert_eq!(status("b"), Some(ApplicationStatus::Sent));
        assert_eq!(status("c"), None);
        learned.moved(
            ListingId::new("a"),
            ApplicationId::new("app"),
            ApplicationStatus::NeedsReview,
        );
        assert_eq!(
            learned.now(job("a")).application.map(|now| now.status),
            Some(ApplicationStatus::NeedsReview)
        );

        let mut scored = job("c");
        scored.score = Some(contract::Score {
            value: 4,
            reason: "It fits.".into(),
        });
        let read = JobDetail {
            job: scored.clone(),
            description: None,
            tailored_resume: None,
        };
        learned.read.insert(ListingId::new("c"), Ok(read));
        assert_eq!(learned.now(job("c")).score, scored.score);
    }

    #[test]
    fn a_job_stays_in_its_group_when_all_of_it_is_compared() {
        let fits = |value| Job {
            fit: Some(contract::JobMatch {
                value,
                reason: "Close to your work.".into(),
                has: vec![],
                lacks: vec![],
            }),
            ..job("a")
        };
        let read = JobDetail {
            job: fits(4),
            description: None,
            tailored_resume: None,
        };
        let mut learned = Learned::default();
        learned.read.insert(ListingId::new("a"), Ok(read));
        assert_eq!(learned.now(fits(3)).fit, fits(3).fit);
        assert_eq!(learned.now(job("a")).fit, fits(4).fit, "the list had not compared it");
    }
}
