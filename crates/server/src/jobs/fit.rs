//! How well jobs fit a resume, by the plain rules of `matching`. A list says little of a job. So all are compared by what
//! it says, and then the best of them are read whole and compared again, as far as that goes in the time a page has.

use std::cmp::Reverse;
use std::time::Duration;

use contract::{Field, Job, Level, ListingId, ResumeFacts};
use futures_util::{StreamExt, stream};
use matching::{Matcher, Opening};
use store::later::later;
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::asker::Asker;
use super::catalog::{Needs, needs_known, needs_nothing, read_job};
use super::plan::{field_in, level_in};
use super::words::job_of;
use crate::service::{BRIEFLY, CatalogJob, ServiceError};
use crate::{Error, Server};

/// So many of a page get a closer look.
const BEST: usize = 20;
const AT_ONCE: usize = 8;
/// For all of them together. Whichever comes later counts by the list, and is known the next time.
const PATIENCE: Duration = Duration::from_millis(1500);
/// Such a job is other work, whatever it asks for.
const HOPELESS: u8 = 1;

/// A job of a list as the person reads it, and what the list says besides that counts for how well it fits.
#[derive(Debug, Clone)]
pub(super) struct Listed {
    pub job: Job,
    level: Option<Level>,
    field: Option<Field>,
    countries: Vec<String>,
    /// How well it fits, finer than the five values that people see. 0 until it was compared.
    points: u8,
}

impl Listed {
    pub fn of(server: &Server, job: CatalogJob) -> Self {
        Self {
            level: level_in(&job.job_type),
            field: job.role_family.as_ref().and_then(field_in),
            countries: job.countries.clone(),
            points: 0,
            job: job_of(server, job),
        }
    }

    pub fn compare(&mut self, resume: &Matcher, needs: Option<&Needs>) {
        let opening = Opening {
            title: &self.job.title,
            level: self.level,
            field: self.field,
            workplace: self.job.workplace,
            places: &self.job.locations,
            countries: &self.countries,
            skills: needs.map_or(&[], |needs| &needs.skills),
            asks: needs.map_or("", |needs| &needs.sentences),
        };
        let (points, fit) = (resume.points(&opening), resume.compare(&opening));
        self.points = points;
        self.job.fit = Some(fit);
    }

    fn is_hopeless(&self) -> bool {
        self.job.fit.as_ref().is_none_or(|fit| fit.value <= HOPELESS)
    }
}

/// The best first. Those that fit as well stay as they came.
pub(super) fn best_first(jobs: &mut [Listed]) {
    jobs.sort_by_key(|one| Reverse(one.points));
}

/// Puts to each job how well it fits. Nothing that goes wrong with it is a reason to show no jobs.
pub(super) async fn compare(server: &Server, asker: &Asker, facts: &ResumeFacts, jobs: &mut [Listed]) {
    let resume = Matcher::new(facts);
    let listings: Vec<_> = jobs.iter().map(|one| one.job.listing_id.clone()).collect();
    let known = needs_known(server, &listings).await;
    for one in &mut *jobs {
        one.compare(&resume, known.get(&one.job.listing_id));
    }
    let mut best: Vec<_> = jobs.iter().filter(|one| !one.is_hopeless()).collect();
    best.sort_by_key(|one| Reverse(one.points));
    let unread = best
        .iter()
        .take(BEST)
        .map(|one| &one.job.listing_id)
        .filter(|listing| !known.contains_key(*listing))
        .cloned()
        .collect();
    for (listing, needs) in read_soon(server, asker, unread).await {
        for one in jobs.iter_mut().filter(|one| one.job.listing_id == listing) {
            one.compare(&resume, Some(&needs));
        }
    }
}

/// What these jobs ask for, of those that can be read soon. Reading the others goes on behind the page, for whoever sees
/// them next.
async fn read_soon(server: &Server, asker: &Asker, unread: Vec<ListingId>) -> Vec<(ListingId, Needs)> {
    if unread.is_empty() {
        return Vec::new();
    }
    let (tell, mut told) = mpsc::unbounded_channel();
    let (here, asker) = (server.clone(), asker.clone());
    later(&*server.later, "jobs_not_compared", async move {
        let room = asker.room_to_compare(&here.db, unread.len()).await?;
        let service = here.service.service(asker.customer(), Some(BRIEFLY));
        let reads = unread.into_iter().take(room).map(async |listing| {
            let job = read_job(&here, &*service, &listing).await;
            (listing, job)
        });
        let mut reads = stream::iter(reads).buffer_unordered(AT_ONCE);
        while let Some((listing, job)) = reads.next().await {
            match job {
                // Nobody listens any more when the page is out.
                Ok(job) => drop(tell.send((listing, Needs::of(&job)))),
                Err(error) if is_gone(&error) => needs_nothing(&here, &listing).await,
                // The next ones would fare no better.
                Err(error) => return Err(Error::from(error)),
            }
        }
        Ok(())
    });
    let mut read = Vec::new();
    let all = async {
        while let Some(one) = told.recv().await {
            read.push(one);
        }
    };
    drop(timeout(PATIENCE, all).await);
    read
}

/// Closed since the list was made.
pub(super) fn is_gone(error: &ServiceError) -> bool {
    matches!(error.status(), Some(404 | 410))
}
