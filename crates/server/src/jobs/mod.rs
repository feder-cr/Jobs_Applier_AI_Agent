//! Open jobs: looking for them, and what a place is.

mod catalog;
mod places;
mod plan;
mod progress;
mod search;
#[cfg(test)]
mod tests;
mod ways;
mod words;

use contract::{ApiError, JobDetail, ListingId};
use store::text::plain_text;

pub use catalog::job_now;
pub use places::{Found, Where, ZIP_COUNTRIES, countries_in, country_name, country_of_code, find_place, is_state_code};
pub use search::search_jobs;
pub use ways::{Filter, WayOut, ways_out};
pub use words::LOGOS;

use crate::people::Person;
use crate::{Error, Result, Server, resumes};

pub async fn read_job(server: &Server, person: &Person, listing: &ListingId) -> Result<JobDetail> {
    let found = job_now(server, person.id, listing).await.map_err(|error| match error {
        Error::Service(error) if matches!(error.status(), Some(404 | 410)) => {
            ApiError::new(404, "job_not_found", "This job is not open any more.").into()
        }
        other => other,
    })?;
    let description = found.description.as_deref().map(plain_text);
    // Read alone, a job has all that it has in a list, and more.
    let job = words::job_of(server, serde_json::from_value(serde_json::to_value(&found)?)?);
    let (jobs, tailored_resume) = tokio::try_join!(
        search::with_theirs(server, person, vec![job]),
        resumes::tailored_state_for(server, person, listing),
    )?;
    let [job] = jobs.try_into().expect("each job that goes in comes back");
    Ok(JobDetail {
        job,
        description: description.filter(|text| !text.is_empty()),
        tailored_resume,
    })
}
